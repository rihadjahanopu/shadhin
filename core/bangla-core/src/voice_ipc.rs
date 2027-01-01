//! Authenticated per-user local IPC for streaming Voice preedit, commits, undo, and mic toggles
//! between the `bangla-gui` Voice Host and active OS IME adapters (`IBus`, `Wayland`, `Fcitx5`,
//! `Windows TSF`, and `macOS IMK`) without OS-wide global keyboard hooks.
//!
//! Enforces strict `#![deny(unsafe_code)]`: Unix sockets reside inside a `0o700` UID-owned
//! directory with `0o600` socket/inbox modes, and atomic `voice_inbox.tsv` fallback enables
//! read-only AppContainer (`S-1-15-2-1`) / Sandbox delivery on Windows and macOS.

use std::collections::VecDeque;
use std::fs;
#[cfg(unix)]
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
#[cfg(unix)]
use std::time::{Duration, Instant};

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};

use crate::config::{layout_to_str, str_to_layout};
use crate::layout::LayoutKind;
use unicode_normalization::UnicodeNormalization;

pub const MAX_VOICE_IPC_LINE_BYTES: usize = 16 * 1024;
const MAX_INBOX_FRAMES: usize = 32;

/// Operation carried by a Voice IPC frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum VoiceIpcOp {
    Preedit = 0,
    Commit = 1,
    ClearPreedit = 2,
    UndoLast = 3,
    DeletePrevWord = 4,
    DeleteLine = 5,
}

impl VoiceIpcOp {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Preedit => "preedit",
            Self::Commit => "commit",
            Self::ClearPreedit => "clear",
            Self::UndoLast => "undo_last",
            Self::DeletePrevWord => "delete_prev_word",
            Self::DeleteLine => "delete_line",
        }
    }

    pub fn from_wire(s: &str) -> Option<Self> {
        match s.trim() {
            "preedit" => Some(Self::Preedit),
            "commit" => Some(Self::Commit),
            "clear" => Some(Self::ClearPreedit),
            "undo_last" => Some(Self::UndoLast),
            "delete_prev_word" => Some(Self::DeletePrevWord),
            "delete_line" => Some(Self::DeleteLine),
            _ => None,
        }
    }
}

/// Inbound control request sent by an active OS IME adapter (`F7` / `Ctrl+Alt+V`,
/// `F8` TopBar toggle, `F9` Layout Viewer) to the GUI / Voice Host without global hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum VoiceInboundCommand {
    ToggleListening = 1,
    ToggleTopBar = 2,
    OpenLayoutViewer = 3,
    OpenEmojiPicker = 4,
}

impl VoiceInboundCommand {
    pub fn as_wire(self) -> &'static str {
        match self {
            Self::ToggleListening => "TOGGLE_VOICE",
            Self::ToggleTopBar => "TOGGLE_TOPBAR",
            Self::OpenLayoutViewer => "OPEN_LAYOUT_VIEWER",
            Self::OpenEmojiPicker => "OPEN_EMOJI_PICKER",
        }
    }

    pub fn from_wire(s: &str) -> Option<Self> {
        match s.trim() {
            "TOGGLE_VOICE" => Some(Self::ToggleListening),
            "TOGGLE_TOPBAR" => Some(Self::ToggleTopBar),
            "OPEN_LAYOUT_VIEWER" => Some(Self::OpenLayoutViewer),
            "OPEN_EMOJI_PICKER" => Some(Self::OpenEmojiPicker),
            _ => None,
        }
    }

    pub fn from_u8(code: u8) -> Option<Self> {
        match code {
            1 => Some(Self::ToggleListening),
            2 => Some(Self::ToggleTopBar),
            3 => Some(Self::OpenLayoutViewer),
            4 => Some(Self::OpenEmojiPicker),
            _ => None,
        }
    }
}

/// Compact line-framed UTF-8 NFC Voice IPC event (`<= 16 KiB`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceIpcFrame {
    pub seq: u64,
    pub utterance_id: u64,
    pub op: VoiceIpcOp,
    pub confidence_bps: u16,
    pub text: String,
}

impl VoiceIpcFrame {
    pub fn to_wire_line(&self) -> String {
        let escaped = escape_wire_text(&self.text);
        format!(
            "{}\t{}\t{}\t{}\t{}\n",
            self.seq,
            self.utterance_id,
            self.op.as_str(),
            self.confidence_bps.min(10_000),
            escaped
        )
    }

    pub fn from_wire_line(line: &str) -> Option<Self> {
        if line.len() > MAX_VOICE_IPC_LINE_BYTES {
            return None;
        }
        let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
        if trimmed.is_empty() || trimmed.starts_with('#') {
            return None;
        }
        let mut parts = trimmed.splitn(5, '\t');
        let seq = parts.next()?.parse::<u64>().ok()?;
        let utterance_id = parts.next()?.parse::<u64>().ok()?;
        let op = VoiceIpcOp::from_wire(parts.next()?)?;
        let confidence_bps = parts.next()?.parse::<u16>().ok()?.min(10_000);
        let text: String = unescape_wire_text(parts.next().unwrap_or(""))
            .nfc()
            .collect();
        Some(Self {
            seq,
            utterance_id,
            op,
            confidence_bps,
            text,
        })
    }
}

/// Resolves the per-user Voice IPC directory (`0o700` on Unix, AppContainer RX-safe on Windows).
pub fn default_voice_ipc_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .map(|p| PathBuf::from(p).join("Shadhin").join("voice"))
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME").filter(|v| !v.is_empty()).map(|h| {
            PathBuf::from(h)
                .join("Library")
                .join("Application Support")
                .join("Shadhin")
                .join("voice")
        })
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        if let Some(rt) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(rt).join("shadhin-voice"));
        }
        crate::config::default_config_dir().map(|d| d.join("voice-ipc"))
    }
}

fn ensure_private_dir(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

/// Publisher owned by the single `Shadhin` Voice Host broadcasting verified speech updates.
pub struct VoiceIpcPublisher {
    dir: PathBuf,
    next_seq: u64,
    recent: VecDeque<VoiceIpcFrame>,
    last_trigger_seq: u64,
    last_gui_cmd_seq: u64,
    #[cfg(unix)]
    listener: Option<UnixListener>,
    #[cfg(unix)]
    clients: Vec<UnixStream>,
    #[cfg(unix)]
    client_bufs: Vec<Vec<u8>>,
}

impl VoiceIpcPublisher {
    pub fn bind_default() -> Option<Self> {
        let dir = default_voice_ipc_dir()?;
        Self::bind_dir(dir).ok()
    }

    pub fn bind_dir(dir: PathBuf) -> std::io::Result<Self> {
        ensure_private_dir(&dir)?;

        let existing_max = read_inbox_frames(&dir.join("voice_inbox.tsv"))
            .last()
            .map_or(0, |f| f.seq);
        let trigger_seq = read_trigger_seq(&dir.join("voice_trigger.seq")).unwrap_or(0);
        let gui_cmd_seq = read_gui_cmd_entries(&dir.join("gui_cmd.seq"))
            .last()
            .map_or(0, |(s, _)| *s);

        #[cfg(unix)]
        let listener = {
            let sock_path = dir.join("voice_bus.sock");
            let _ = fs::remove_file(&sock_path);
            match UnixListener::bind(&sock_path) {
                Ok(l) => {
                    let _ = l.set_nonblocking(true);
                    let _ = fs::set_permissions(&sock_path, fs::Permissions::from_mode(0o600));
                    Some(l)
                }
                Err(_) => None,
            }
        };

        Ok(Self {
            dir,
            next_seq: existing_max.saturating_add(1),
            recent: VecDeque::with_capacity(MAX_INBOX_FRAMES),
            last_trigger_seq: trigger_seq,
            last_gui_cmd_seq: gui_cmd_seq,
            #[cfg(unix)]
            listener,
            #[cfg(unix)]
            clients: Vec::new(),
            #[cfg(unix)]
            client_bufs: Vec::new(),
        })
    }

    /// Publishes an event atomically to both `voice_inbox.tsv` and connected socket clients.
    pub fn publish(
        &mut self,
        op: VoiceIpcOp,
        utterance_id: u64,
        text: &str,
        confidence_bps: u16,
    ) -> VoiceIpcFrame {
        let frame = VoiceIpcFrame {
            seq: self.next_seq,
            utterance_id,
            op,
            confidence_bps: confidence_bps.min(10_000),
            text: text.nfc().collect(),
        };
        self.next_seq = self.next_seq.saturating_add(1);

        if self.recent.len() >= MAX_INBOX_FRAMES {
            self.recent.pop_front();
        }
        self.recent.push_back(frame.clone());
        let _ = write_inbox_atomic(&self.dir.join("voice_inbox.tsv"), &self.recent);

        #[cfg(unix)]
        self.broadcast_unix(&frame.to_wire_line());

        frame
    }

    /// Publishes an atomic one-shot commit (e.g. from the Emoji Picker) that survives a single
    /// focus-return `sync_baseline()` call and is claimed exclusively by the refocusing IME.
    pub fn publish_one_shot_commit(&mut self, text: &str, ttl_ms: u64) -> bool {
        let nfc: String = text.nfc().collect();
        if nfc.trim().is_empty() {
            return false;
        }
        let _ = ensure_private_dir(&self.dir);
        let expires_at_ms = now_unix_ms().saturating_add(ttl_ms.clamp(250, 30_000));
        let id = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        let payload = format!("{id}\t{expires_at_ms}\t{}\n", escape_wire_text(&nfc));
        write_bytes_atomic(&self.dir.join("one_shot_insert.tsv"), payload.as_bytes()).is_ok()
    }

    /// Drains any non-blocking hotkey toggle/GUI triggers requested by OS IME adapters.
    pub fn poll_inbound_commands(&mut self) -> Vec<VoiceInboundCommand> {
        let mut cmds = Vec::new();
        let cur_trig =
            read_trigger_seq(&self.dir.join("voice_trigger.seq")).unwrap_or(self.last_trigger_seq);
        if cur_trig > self.last_trigger_seq {
            self.last_trigger_seq = cur_trig;
            cmds.push(VoiceInboundCommand::ToggleListening);
        }
        for (seq, cmd) in read_gui_cmd_entries(&self.dir.join("gui_cmd.seq")) {
            if seq > self.last_gui_cmd_seq {
                self.last_gui_cmd_seq = seq;
                cmds.push(cmd);
            }
        }

        #[cfg(unix)]
        {
            self.accept_unix_clients();
            let mut buf = [0u8; 256];
            let mut i = 0usize;
            while i < self.clients.len() {
                let mut drop_client = false;
                match self.clients[i].read(&mut buf) {
                    Ok(0) => drop_client = true,
                    Ok(n) => {
                        for line in drain_newline_lines(&mut self.client_bufs[i], &buf[..n], 1024) {
                            if let Some(cmd) = VoiceInboundCommand::from_wire(&line) {
                                cmds.push(cmd);
                            }
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(_) => drop_client = true,
                }
                if drop_client {
                    self.clients.swap_remove(i);
                    self.client_bufs.swap_remove(i);
                } else {
                    i += 1;
                }
            }
        }

        cmds
    }

    #[cfg(unix)]
    fn accept_unix_clients(&mut self) {
        let Some(listener) = self.listener.as_ref() else {
            return;
        };
        while self.clients.len() < 32 {
            match listener.accept() {
                Ok((stream, _)) => {
                    let _ = stream.set_nonblocking(true);
                    self.clients.push(stream);
                    self.client_bufs.push(Vec::new());
                }
                Err(_) => break,
            }
        }
    }

    #[cfg(unix)]
    fn broadcast_unix(&mut self, line: &str) {
        self.accept_unix_clients();
        let bytes = line.as_bytes();
        let mut i = 0usize;
        while i < self.clients.len() {
            match self.clients[i].write_all(bytes) {
                Ok(()) => {
                    i += 1;
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    i += 1;
                }
                Err(_) => {
                    self.clients.swap_remove(i);
                    self.client_bufs.swap_remove(i);
                }
            }
        }
    }
}

/// Non-blocking client subscriber embedded cleanly inside OS IME adapters (`IBus`, `Wayland`,
/// `Windows TSF`, `Fcitx5` FFI, `macOS IMK` FFI).
#[derive(Debug)]
pub struct VoiceIpcSubscriber {
    dir: PathBuf,
    last_seq: u64,
    last_inbox_mtime: Option<SystemTime>,
    #[cfg(unix)]
    stream: Option<UnixStream>,
    #[cfg(unix)]
    read_buf: Vec<u8>,
    #[cfg(unix)]
    last_connect_attempt: Option<Instant>,
}

impl Default for VoiceIpcSubscriber {
    fn default() -> Self {
        Self::new()
    }
}

impl VoiceIpcSubscriber {
    pub fn new() -> Self {
        let dir = default_voice_ipc_dir()
            .unwrap_or_else(|| std::env::temp_dir().join("bangla-ime-voice"));
        Self::with_dir(dir)
    }

    pub fn with_dir(dir: PathBuf) -> Self {
        let mut sub = Self {
            dir,
            last_seq: 0,
            last_inbox_mtime: None,
            #[cfg(unix)]
            stream: None,
            #[cfg(unix)]
            read_buf: Vec::new(),
            #[cfg(unix)]
            last_connect_attempt: None,
        };
        sub.sync_baseline();
        sub
    }

    /// Snapshots current latest sequence on focus-in so stale voice text from another window
    /// is never replayed into a newly focused editor.
    pub fn sync_baseline(&mut self) {
        let inbox = self.dir.join("voice_inbox.tsv");
        let frames = read_inbox_frames(&inbox);
        if let Some(last) = frames.last() {
            self.last_seq = self.last_seq.max(last.seq);
        }
        self.last_inbox_mtime = fs::metadata(&inbox).ok().and_then(|m| m.modified().ok());
        #[cfg(unix)]
        self.read_buf.clear();
    }

    /// Polls any unseen Voice IPC frames in monotonic `seq` order cleanly without blocking.
    pub fn poll_events(&mut self) -> Vec<VoiceIpcFrame> {
        let mut out = Vec::new();

        #[cfg(unix)]
        {
            self.ensure_connected();
            if let Some(stream) = self.stream.as_mut() {
                let mut raw = [0u8; 4096];
                let mut broken = false;
                loop {
                    match stream.read(&mut raw) {
                        Ok(0) => {
                            broken = true;
                            break;
                        }
                        Ok(n) => {
                            for line in drain_newline_lines(
                                &mut self.read_buf,
                                &raw[..n],
                                MAX_VOICE_IPC_LINE_BYTES * 8,
                            ) {
                                if let Some(frame) = VoiceIpcFrame::from_wire_line(&line) {
                                    if frame.seq > self.last_seq {
                                        self.last_seq = frame.seq;
                                        out.push(frame);
                                    }
                                }
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                        Err(_) => {
                            broken = true;
                            break;
                        }
                    }
                }
                if broken {
                    self.stream = None;
                }
            }
        }

        // Atomic file fallback / catch-up (also serves read-only Windows AppContainer & macOS Sandbox).
        let inbox = self.dir.join("voice_inbox.tsv");
        if let Ok(meta) = fs::metadata(&inbox) {
            if let Ok(mtime) = meta.modified() {
                // Windows filesystems may preserve the same timestamp across fast atomic replacements.
                if cfg!(windows) || self.last_inbox_mtime != Some(mtime) {
                    self.last_inbox_mtime = Some(mtime);
                    for frame in read_inbox_frames(&inbox) {
                        if frame.seq > self.last_seq {
                            self.last_seq = frame.seq;
                            out.push(frame);
                        }
                    }
                }
            }
        }

        // Claim any fresh one-shot picker commit atomically (survives focus-in baseline reset).
        if let Some(frame) = claim_one_shot_insert(&self.dir) {
            out.push(frame);
        }

        out
    }

    /// Requests the active `bangla-gui` Voice Host to toggle listening via the authenticated bus.
    pub fn request_toggle_listening(&mut self) -> bool {
        self.request_command(VoiceInboundCommand::ToggleListening)
    }

    /// Sends a local non-blocking UI/Voice command from a focused OS IME adapter to `bangla-gui`.
    pub fn request_command(&mut self, cmd: VoiceInboundCommand) -> bool {
        #[cfg(unix)]
        {
            self.ensure_connected();
            if let Some(stream) = self.stream.as_mut() {
                let payload = format!("{}\n", cmd.as_wire());
                if stream.write_all(payload.as_bytes()).is_ok() {
                    return true;
                }
                self.stream = None;
            }
        }
        let _ = ensure_private_dir(&self.dir);
        if cmd == VoiceInboundCommand::ToggleListening {
            let trig_path = self.dir.join("voice_trigger.seq");
            let next = read_trigger_seq(&trig_path).unwrap_or(0).saturating_add(1);
            write_bytes_atomic(&trig_path, format!("{next}\n").as_bytes()).is_ok()
        } else {
            let cmd_path = self.dir.join("gui_cmd.seq");
            let mut entries = read_gui_cmd_entries(&cmd_path);
            let next = entries.last().map_or(1, |(s, _)| s.saturating_add(1));
            entries.push((next, cmd));
            if entries.len() > 16 {
                let drop_n = entries.len() - 16;
                entries.drain(0..drop_n);
            }
            let mut payload = String::new();
            for (s, c) in entries {
                payload.push_str(&format!("{s}\t{}\n", c.as_wire()));
            }
            write_bytes_atomic(&cmd_path, payload.as_bytes()).is_ok()
        }
    }

    #[cfg(unix)]
    fn ensure_connected(&mut self) {
        if self.stream.is_some() {
            return;
        }
        let now = Instant::now();
        if let Some(prev) = self.last_connect_attempt {
            if now.duration_since(prev) < Duration::from_millis(400) {
                return;
            }
        }
        self.last_connect_attempt = Some(now);
        let sock = self.dir.join("voice_bus.sock");
        if sock.exists() {
            if let Ok(stream) = UnixStream::connect(&sock) {
                let _ = stream.set_nonblocking(true);
                self.stream = Some(stream);
            }
        }
    }
}

#[cfg(unix)]
fn drain_newline_lines(buf: &mut Vec<u8>, chunk: &[u8], cap: usize) -> Vec<String> {
    if buf.len().saturating_add(chunk.len()) > cap {
        buf.clear();
        if chunk.len() > cap {
            return Vec::new();
        }
    }
    buf.extend_from_slice(chunk);
    let mut lines = Vec::new();
    while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
        let line = String::from_utf8_lossy(&buf[..pos]).into_owned();
        buf.drain(..=pos);
        lines.push(line);
    }
    lines
}

fn write_bytes_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    crate::fs_util::write_bytes_atomic_unique(path, "ipc.tmp", bytes, true)
}

fn write_inbox_atomic(path: &Path, frames: &VecDeque<VoiceIpcFrame>) -> std::io::Result<()> {
    let mut raw = String::new();
    for frame in frames {
        raw.push_str(&frame.to_wire_line());
    }
    write_bytes_atomic(path, raw.as_bytes())
}

/// Publishes the active Bangla/English mode & layout atomically in `<voice_ipc_dir>/ime_mode_state.tsv`
/// so the tray badge and active IME adapters stay synchronized when `F12` or `Ctrl+Shift+L` is pressed.
pub fn publish_live_ime_status(bangla_mode: bool, layout: LayoutKind) -> u64 {
    let Some(dir) = default_voice_ipc_dir() else {
        return 0;
    };
    let numeral = read_live_ime_status_full_from_dir(&dir)
        .map_or(crate::config::NumeralMode::Bengali, |(_, _, _, n)| n);
    publish_live_ime_status_full_to_dir(&dir, bangla_mode, layout, numeral)
}

pub fn publish_live_ime_status_to_dir(dir: &Path, bangla_mode: bool, layout: LayoutKind) -> u64 {
    let numeral = read_live_ime_status_full_from_dir(dir)
        .map_or(crate::config::NumeralMode::Bengali, |(_, _, _, n)| n);
    publish_live_ime_status_full_to_dir(dir, bangla_mode, layout, numeral)
}

/// Publishes `(bangla_mode, layout, numeral_mode)` atomically to `<voice_ipc_dir>/ime_mode_state.tsv`.
pub fn publish_live_ime_status_full(
    bangla_mode: bool,
    layout: LayoutKind,
    numeral_mode: crate::config::NumeralMode,
) -> u64 {
    let Some(dir) = default_voice_ipc_dir() else {
        return 0;
    };
    publish_live_ime_status_full_to_dir(&dir, bangla_mode, layout, numeral_mode)
}

pub fn publish_live_ime_status_full_to_dir(
    dir: &Path,
    bangla_mode: bool,
    layout: LayoutKind,
    numeral_mode: crate::config::NumeralMode,
) -> u64 {
    let _ = ensure_private_dir(dir);
    let path = dir.join("ime_mode_state.tsv");
    let prev_seq = read_live_ime_status_full_from_dir(dir).map_or(0, |(s, _, _, _)| s);
    let seq = prev_seq.saturating_add(1).max(now_unix_ms());
    let line = format!(
        "{seq}\t{}\t{}\t{}\n",
        u8::from(bangla_mode),
        layout_to_str(layout),
        numeral_mode.as_str()
    );
    let _ = write_bytes_atomic(&path, line.as_bytes());
    seq
}

/// Reads `(seq, bangla_mode, layout)` from `<voice_ipc_dir>/ime_mode_state.tsv`.
pub fn read_live_ime_status() -> Option<(u64, bool, LayoutKind)> {
    let (seq, mode, layout, _) = read_live_ime_status_full()?;
    Some((seq, mode, layout))
}

pub fn read_live_ime_status_from_dir(dir: &Path) -> Option<(u64, bool, LayoutKind)> {
    let (seq, mode, layout, _) = read_live_ime_status_full_from_dir(dir)?;
    Some((seq, mode, layout))
}

/// Reads `(seq, bangla_mode, layout, numeral_mode)` (defaults to `Bengali` on legacy 3-column files).
pub fn read_live_ime_status_full() -> Option<(u64, bool, LayoutKind, crate::config::NumeralMode)> {
    let dir = default_voice_ipc_dir()?;
    read_live_ime_status_full_from_dir(&dir)
}

pub fn read_live_ime_status_full_from_dir(
    dir: &Path,
) -> Option<(u64, bool, LayoutKind, crate::config::NumeralMode)> {
    let path = dir.join("ime_mode_state.tsv");
    let raw = crate::fs_util::read_bounded_regular_string(&path, 4096).ok()?;
    let line = raw.lines().next()?;
    let mut parts = line.split('\t');
    let seq = parts.next()?.trim().parse::<u64>().ok()?;
    let mode = parts.next()?.trim() == "1";
    let layout = str_to_layout(parts.next()?);
    let numeral = parts
        .next()
        .map(crate::config::NumeralMode::from_config_str)
        .unwrap_or(crate::config::NumeralMode::Bengali);
    Some((seq, mode, layout, numeral))
}

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn claim_one_shot_insert(dir: &Path) -> Option<VoiceIpcFrame> {
    let pending_path = dir.join("one_shot_insert.tsv");
    if !pending_path.exists() {
        return None;
    }
    let claim_path = crate::fs_util::unique_temp_path(&pending_path, "one_shot.claim");
    if fs::rename(&pending_path, &claim_path).is_err() {
        return None;
    }
    let raw = crate::fs_util::read_bounded_regular_string(&claim_path, 4096).ok();
    let _ = fs::remove_file(&claim_path);
    let raw = raw?;
    let mut parts = raw.lines().next()?.splitn(3, '\t');
    let id = parts.next()?.trim().parse::<u64>().ok()?;
    let expires_at_ms = parts.next()?.trim().parse::<u64>().ok()?;
    let escaped = parts.next()?;
    if now_unix_ms() > expires_at_ms {
        return None;
    }
    let text: String = unescape_wire_text(escaped).nfc().collect();
    if text.is_empty() {
        return None;
    }
    Some(VoiceIpcFrame {
        seq: 0,
        utterance_id: id,
        op: VoiceIpcOp::Commit,
        confidence_bps: 10_000,
        text,
    })
}

fn read_inbox_frames(path: &Path) -> Vec<VoiceIpcFrame> {
    let Ok(raw) = crate::fs_util::read_bounded_regular_string(
        path,
        MAX_VOICE_IPC_LINE_BYTES * MAX_INBOX_FRAMES,
    ) else {
        return Vec::new();
    };
    raw.lines()
        .filter_map(VoiceIpcFrame::from_wire_line)
        .collect()
}

fn read_trigger_seq(path: &Path) -> Option<u64> {
    crate::fs_util::read_bounded_regular_string(path, 256)
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()
}

fn read_gui_cmd_entries(path: &Path) -> Vec<(u64, VoiceInboundCommand)> {
    let Ok(raw) = crate::fs_util::read_bounded_regular_string(path, 2048) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in raw.lines() {
        let mut parts = line.split('\t');
        if let (Some(seq_s), Some(cmd_s)) = (parts.next(), parts.next()) {
            if let (Ok(seq), Some(cmd)) = (
                seq_s.trim().parse::<u64>(),
                VoiceInboundCommand::from_wire(cmd_s),
            ) {
                out.push((seq, cmd));
            }
        }
    }
    out
}

fn escape_wire_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars().take(2048) {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn unescape_wire_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_ipc_wire_roundtrip_and_pub_sub_baseline_work() {
        let dir =
            std::env::temp_dir().join(format!("bangla_voice_ipc_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        let mut pub_hub = VoiceIpcPublisher::bind_dir(dir.clone()).expect("bind publisher");
        let _stale = pub_hub.publish(VoiceIpcOp::Commit, 1, "পুরানো লেখা", 9100);

        let mut sub = VoiceIpcSubscriber::with_dir(dir.clone());
        // Focus-in baseline must NOT replay stale utterances from before focus.
        assert!(sub.poll_events().is_empty());

        let _fresh = pub_hub.publish(VoiceIpcOp::Commit, 2, "নতুন লাইন\nশেষ", 9650);
        let events = sub.poll_events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].op, VoiceIpcOp::Commit);
        assert_eq!(events[0].text, "নতুন লাইন\nশেষ");
        assert_eq!(events[0].confidence_bps, 9650);

        assert!(sub.request_toggle_listening());
        let inbound = pub_hub.poll_inbound_commands();
        assert_eq!(inbound, vec![VoiceInboundCommand::ToggleListening]);

        assert!(sub.request_command(VoiceInboundCommand::OpenEmojiPicker));
        let emoji_cmd = pub_hub.poll_inbound_commands();
        assert_eq!(emoji_cmd, vec![VoiceInboundCommand::OpenEmojiPicker]);

        // Focus-safe one-shot commit survives sync_baseline() and is claimed strictly once.
        assert!(pub_hub.publish_one_shot_commit("😊", 5000));
        sub.sync_baseline();
        let claimed = sub.poll_events();
        assert_eq!(claimed.len(), 1);
        assert_eq!(claimed[0].op, VoiceIpcOp::Commit);
        assert_eq!(claimed[0].text, "😊");
        assert!(sub.poll_events().is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}

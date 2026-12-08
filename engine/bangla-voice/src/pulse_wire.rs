use std::fs;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::error::VoiceError;

const PA_COMMAND_ERROR: u32 = 0;
const PA_COMMAND_REPLY: u32 = 2;
const PA_COMMAND_CREATE_RECORD_STREAM: u32 = 5;
const PA_COMMAND_DELETE_RECORD_STREAM: u32 = 6;
const PA_COMMAND_AUTH: u32 = 8;
const PA_COMMAND_SET_CLIENT_NAME: u32 = 9;
const PA_COMMAND_GET_SOURCE_INFO_LIST: u32 = 24;

const PA_PROTOCOL_VERSION: u32 = 13;
const PA_SAMPLE_S16LE: u8 = 3;
const PA_CHANNEL_MONO: u8 = 0;
const PA_INVALID_INDEX: u32 = u32::MAX;
const CONTROL_CHANNEL: u32 = u32::MAX;
const CAPTURE_RATE: u32 = 48_000;
const FRAG_BYTES: u32 = 1_920; // 20 ms mono S16LE @ 48 kHz

fn resolve_pulse_socket_path() -> Option<PathBuf> {
    if let Ok(srv) = std::env::var("PULSE_SERVER") {
        let trimmed = srv.trim();
        if let Some(p) = trimmed.strip_prefix("unix:") {
            let pb = PathBuf::from(p);
            if pb.exists() {
                return Some(pb);
            }
        } else if trimmed.starts_with('/') {
            let pb = PathBuf::from(trimmed);
            if pb.exists() {
                return Some(pb);
            }
        }
    }
    if let Some(rt) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        let pb = PathBuf::from(rt).join("pulse").join("native");
        if pb.exists() {
            return Some(pb);
        }
    }
    if let Some(uid) = current_uid_from_proc() {
        let pb = PathBuf::from(format!("/run/user/{uid}/pulse/native"));
        if pb.exists() {
            return Some(pb);
        }
    }
    None
}

fn current_uid_from_proc() -> Option<u32> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("Uid:") {
            return rest.split_whitespace().next()?.parse::<u32>().ok();
        }
    }
    None
}

fn read_pulse_cookie() -> Vec<u8> {
    let candidates = [
        std::env::var_os("PULSE_COOKIE").map(PathBuf::from),
        std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(|p| PathBuf::from(p).join("pulse").join("cookie")),
        std::env::var_os("HOME").filter(|v| !v.is_empty()).map(|p| {
            PathBuf::from(p)
                .join(".config")
                .join("pulse")
                .join("cookie")
        }),
    ];
    for path in candidates.into_iter().flatten() {
        if let Ok(bytes) = fs::read(path)
            && !bytes.is_empty()
        {
            return bytes;
        }
    }
    vec![0u8; 256]
}

struct TagWriter(Vec<u8>);

impl TagWriter {
    fn new() -> Self {
        Self(Vec::with_capacity(128))
    }

    fn u32(&mut self, v: u32) {
        self.0.push(b'L');
        self.0.extend_from_slice(&v.to_be_bytes());
    }

    fn str_opt(&mut self, s: Option<&str>) {
        match s {
            Some(txt) if !txt.is_empty() => {
                self.0.push(b't');
                self.0.extend_from_slice(txt.as_bytes());
                self.0.push(0);
            }
            _ => self.0.push(b'N'),
        }
    }

    fn bool(&mut self, v: bool) {
        self.0.push(if v { b'1' } else { b'0' });
    }

    fn arb(&mut self, data: &[u8]) {
        self.0.push(b'x');
        self.0.extend_from_slice(&(data.len() as u32).to_be_bytes());
        self.0.extend_from_slice(data);
    }

    fn sample_spec_s16le_mono_48k(&mut self) {
        self.0.push(b'a');
        self.0.push(PA_SAMPLE_S16LE);
        self.0.push(1);
        self.0.extend_from_slice(&CAPTURE_RATE.to_be_bytes());
    }

    fn channel_map_mono(&mut self) {
        self.0.push(b'm');
        self.0.push(1);
        self.0.push(PA_CHANNEL_MONO);
    }

    fn proplist(&mut self, pairs: &[(&str, &str)]) {
        self.0.push(b'P');
        for &(k, v) in pairs {
            self.str_opt(Some(k));
            let mut val = v.as_bytes().to_vec();
            val.push(0);
            self.u32(val.len() as u32);
            self.arb(&val);
        }
        self.0.push(b'N');
    }

    fn into_bytes(self) -> Vec<u8> {
        self.0
    }
}

struct TagReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> TagReader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    fn peek(&self) -> Option<u8> {
        self.buf.get(self.pos).copied()
    }

    fn u8_raw(&mut self) -> Option<u8> {
        let b = *self.buf.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }

    fn be_u32_raw(&mut self) -> Option<u32> {
        let s = self.buf.get(self.pos..self.pos + 4)?;
        self.pos += 4;
        Some(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn read_u32(&mut self) -> Option<u32> {
        if self.u8_raw()? != b'L' {
            return None;
        }
        self.be_u32_raw()
    }

    fn read_u8(&mut self) -> Option<u8> {
        if self.u8_raw()? != b'B' {
            return None;
        }
        self.u8_raw()
    }

    fn read_str_opt(&mut self) -> Option<Option<String>> {
        match self.u8_raw()? {
            b'N' => Some(None),
            b't' => {
                let start = self.pos;
                while self.pos < self.buf.len() && self.buf[self.pos] != 0 {
                    self.pos += 1;
                }
                if self.pos >= self.buf.len() {
                    return None;
                }
                let s = String::from_utf8_lossy(&self.buf[start..self.pos]).into_owned();
                self.pos += 1;
                Some(Some(s))
            }
            _ => None,
        }
    }

    fn skip_any(&mut self) -> Option<()> {
        self.skip_any_depth(0)
    }

    fn skip_any_depth(&mut self, depth: usize) -> Option<()> {
        if depth > 16 {
            return None;
        }
        let tag = self.u8_raw()?;
        match tag {
            b'N' | b'0' | b'1' => Some(()),
            b'B' => {
                self.pos = self.pos.checked_add(1)?;
                (self.pos <= self.buf.len()).then_some(())
            }
            b'L' | b'V' => {
                self.pos = self.pos.checked_add(4)?;
                (self.pos <= self.buf.len()).then_some(())
            }
            b'U' | b'T' => {
                self.pos = self.pos.checked_add(8)?;
                (self.pos <= self.buf.len()).then_some(())
            }
            b'a' => {
                self.pos = self.pos.checked_add(6)?;
                (self.pos <= self.buf.len()).then_some(())
            }
            b'm' => {
                let ch = usize::from(self.u8_raw()?);
                self.pos = self.pos.checked_add(ch)?;
                (self.pos <= self.buf.len()).then_some(())
            }
            b'v' => {
                let ch = usize::from(self.u8_raw()?);
                self.pos = self.pos.checked_add(ch * 4)?;
                (self.pos <= self.buf.len()).then_some(())
            }
            b't' => {
                while self.pos < self.buf.len() && self.buf[self.pos] != 0 {
                    self.pos += 1;
                }
                self.pos = self.pos.checked_add(1)?;
                (self.pos <= self.buf.len()).then_some(())
            }
            b'x' => {
                let n = self.be_u32_raw()? as usize;
                self.pos = self.pos.checked_add(n)?;
                (self.pos <= self.buf.len()).then_some(())
            }
            b'P' => loop {
                if self.peek()? == b'N' {
                    self.pos += 1;
                    return Some(());
                }
                self.skip_any_depth(depth + 1)?;
                self.skip_any_depth(depth + 1)?;
                self.skip_any_depth(depth + 1)?;
            },
            b'f' => {
                let _enc = self.read_u8()?;
                self.skip_any_depth(depth + 1)?;
                Some(())
            }
            _ => None,
        }
    }
}

fn write_packet(stream: &mut UnixStream, channel: u32, payload: &[u8]) -> Result<(), VoiceError> {
    let payload_len = u32::try_from(payload.len())
        .map_err(|_| VoiceError::Audio("Pulse packet payload exceeds 4 GiB limit".to_owned()))?;
    let mut pkt = Vec::with_capacity(20 + payload.len());
    pkt.extend_from_slice(&payload_len.to_be_bytes());
    pkt.extend_from_slice(&channel.to_be_bytes());
    pkt.extend_from_slice(&0u32.to_be_bytes());
    pkt.extend_from_slice(&0u32.to_be_bytes());
    pkt.extend_from_slice(&0u32.to_be_bytes());
    pkt.extend_from_slice(payload);
    stream
        .write_all(&pkt)
        .map_err(|e| VoiceError::Audio(format!("Pulse socket write failed: {e}")))
}

fn read_packet(stream: &mut UnixStream) -> std::io::Result<(u32, Vec<u8>)> {
    let mut hdr = [0u8; 20];
    stream.read_exact(&mut hdr)?;
    let len = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as usize;
    let chan = u32::from_be_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]);
    if len > 8 * 1024 * 1024 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Oversized Pulse frame",
        ));
    }
    let mut body = vec![0u8; len];
    if len > 0 {
        stream.read_exact(&mut body)?;
    }
    Ok((chan, body))
}

fn send_command_expect_reply(
    stream: &mut UnixStream,
    payload: &[u8],
    expected_tag: u32,
) -> Result<Vec<u8>, VoiceError> {
    const MAX_SKIPPED_PACKETS: usize = 1024;
    write_packet(stream, CONTROL_CHANNEL, payload)?;
    for _ in 0..MAX_SKIPPED_PACKETS {
        let (chan, body) = read_packet(stream)
            .map_err(|e| VoiceError::Audio(format!("Pulse reply read failed: {e}")))?;
        if chan != CONTROL_CHANNEL {
            continue;
        }
        let mut r = TagReader::new(&body);
        let Some(cmd) = r.read_u32() else {
            continue;
        };
        let Some(tag) = r.read_u32() else {
            continue;
        };
        if tag != expected_tag {
            continue;
        }
        if cmd == PA_COMMAND_ERROR {
            let err_code = r.read_u32().unwrap_or(u32::MAX);
            return Err(VoiceError::Audio(format!(
                "Pulse server error code {err_code}"
            )));
        }
        if cmd == PA_COMMAND_REPLY {
            return Ok(body);
        }
    }
    Err(VoiceError::Audio(
        "Pulse server exceeded control reply wait limit".to_owned(),
    ))
}

fn connect_authenticated() -> Result<UnixStream, VoiceError> {
    let sock_path = resolve_pulse_socket_path().ok_or_else(|| {
        VoiceError::Audio(
            "No PipeWire/PulseAudio native socket found in $XDG_RUNTIME_DIR/pulse/native"
                .to_owned(),
        )
    })?;
    let mut stream = UnixStream::connect(&sock_path).map_err(|e| {
        VoiceError::Audio(format!("Failed connecting to {}: {e}", sock_path.display()))
    })?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

    let cookie = read_pulse_cookie();
    let mut auth = TagWriter::new();
    auth.u32(PA_COMMAND_AUTH);
    auth.u32(0);
    auth.u32(PA_PROTOCOL_VERSION);
    auth.arb(&cookie);
    send_command_expect_reply(&mut stream, &auth.into_bytes(), 0)?;

    let mut name_cmd = TagWriter::new();
    name_cmd.u32(PA_COMMAND_SET_CLIENT_NAME);
    name_cmd.u32(1);
    name_cmd.proplist(&[("application.name", "bangla-voice")]);
    send_command_expect_reply(&mut stream, &name_cmd.into_bytes(), 1)?;

    Ok(stream)
}

/// Queries live PipeWire/PulseAudio recording sources directly over the native UNIX socket.
pub fn list_sources() -> Vec<String> {
    let Ok(mut stream) = connect_authenticated() else {
        return Vec::new();
    };
    let mut cmd = TagWriter::new();
    cmd.u32(PA_COMMAND_GET_SOURCE_INFO_LIST);
    cmd.u32(2);
    let Ok(reply) = send_command_expect_reply(&mut stream, &cmd.into_bytes(), 2) else {
        return Vec::new();
    };

    let mut r = TagReader::new(&reply);
    let _ = r.read_u32(); // PA_COMMAND_REPLY
    let _ = r.read_u32(); // tag 2

    let mut sources = Vec::new();
    while r.remaining() > 0 {
        let Some(_idx) = r.read_u32() else { break };
        let Some(name_opt) = r.read_str_opt() else {
            break;
        };
        if let Some(name) = name_opt
            && !name.ends_with(".monitor")
            && !sources.contains(&name)
        {
            sources.push(name);
        }
        // PulseAudio protocol v13 source_info has 13 fields after (index, name):
        // description, sample_spec, channel_map, owner_module, cvolume, mute,
        // monitor_of_sink, monitor_of_sink_name, latency, driver, flags,
        // proplist, configured_latency.
        for _ in 0..13 {
            if r.skip_any().is_none() {
                return sources;
            }
        }
    }
    sources
}

/// Captures 48 kHz mono PCM directly from PipeWire/PulseAudio over a pure-Rust UNIX stream.
pub fn spawn_pulse_capture(
    device_hint: &str,
    stop_flag: Arc<AtomicBool>,
    tx: mpsc::SyncSender<Vec<f32>>,
) -> Result<JoinHandle<()>, VoiceError> {
    let mut stream = connect_authenticated()?;
    let hint_opt = (!device_hint.is_empty() && device_hint != "System Default Microphone")
        .then_some(device_hint);

    let mut req = TagWriter::new();
    req.u32(PA_COMMAND_CREATE_RECORD_STREAM);
    req.u32(3);
    req.sample_spec_s16le_mono_48k();
    req.channel_map_mono();
    req.u32(PA_INVALID_INDEX);
    req.str_opt(hint_opt);
    req.u32(CAPTURE_RATE * 2); // maxlength: 1s buffer
    req.bool(false); // corked
    req.u32(FRAG_BYTES); // 20 ms fragments
    for _ in 0..7 {
        req.bool(false); // no_remap..variable_rate
    }
    req.bool(false); // peak_detect
    req.bool(true); // adjust_latency
    req.proplist(&[
        ("media.role", "speech"),
        ("application.name", "bangla-voice"),
    ]);
    req.u32(PA_INVALID_INDEX); // direct_on_input

    let reply = send_command_expect_reply(&mut stream, &req.into_bytes(), 3)?;
    let mut r = TagReader::new(&reply);
    let _ = r.read_u32(); // PA_COMMAND_REPLY
    let _ = r.read_u32(); // tag 3
    let stream_channel = r.read_u32().ok_or_else(|| {
        VoiceError::Audio(
            "Missing stream channel in PulseAudio CREATE_RECORD_STREAM reply".to_owned(),
        )
    })?;

    let _ = stream.set_read_timeout(Some(Duration::from_millis(80)));

    let handle = thread::Builder::new()
        .name("bangla-voice-pulse".to_owned())
        .spawn(move || {
            while !stop_flag.load(Ordering::Acquire) {
                match read_packet(&mut stream) {
                    Ok((chan, body)) => {
                        if chan == stream_channel && !body.is_empty() {
                            let mut floats = Vec::with_capacity(body.len() / 2);
                            for &[b0, b1] in body.as_chunks::<2>().0 {
                                let s = i16::from_le_bytes([b0, b1]);
                                floats.push(f32::from(s) / 32768.0);
                            }
                            if !floats.is_empty() {
                                let _ = tx.try_send(floats);
                            }
                        }
                    }
                    Err(err)
                        if matches!(
                            err.kind(),
                            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                        ) =>
                    {
                        continue;
                    }
                    Err(_) => break,
                }
            }
            let mut del = TagWriter::new();
            del.u32(PA_COMMAND_DELETE_RECORD_STREAM);
            del.u32(4);
            del.u32(stream_channel);
            let _ = write_packet(&mut stream, CONTROL_CHANNEL, &del.into_bytes());
        })
        .map_err(|e| VoiceError::Audio(format!("Failed spawning Pulse capture thread: {e}")))?;

    Ok(handle)
}

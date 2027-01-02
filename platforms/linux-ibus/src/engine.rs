//! IBus D-Bus protocol helpers, session state machine, and `zbus` service.
//!
//! Covers:
//! - GNOME Wayland (Mutter D-Bus IBus bridge — no `zwp_input_method_v2`)
//! - Linux X11 & XWayland (`XMODIFIERS=@im=ibus`, `GTK_IM_MODULE=ibus`, `QT_IM_MODULE=ibus`)
//! - GTK4 `text-input-v3` atomic preedit clearing before commits/resets

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bangla_core::{
    ConfigRevision, Engine, EngineAction, LayoutKind, VoiceIpcFrame, VoiceIpcOp, VoiceIpcSubscriber,
};

const IBUS_CONFIG_POLL_DEBOUNCE: Duration = Duration::from_millis(250);
use zbus::zvariant::{
    Array, Dict, OwnedObjectPath, OwnedValue, Signature, StructureBuilder, Value,
};
use zbus::{interface, object_server::SignalEmitter, Connection};

use crate::keymap::translate_ibus_key;

/// IBus client capability flags (`IBusCapabilite`).
pub const IBUS_CAP_PREEDIT_TEXT: u32 = 1 << 0;
pub const IBUS_CAP_FOCUS: u32 = 1 << 2;
pub const IBUS_CAP_SURROUNDING_TEXT: u32 = 1 << 4;

/// IBus preedit clear mode (`IBUS_ENGINE_PREEDIT_CLEAR`).
pub const IBUS_ENGINE_PREEDIT_CLEAR: u32 = 0;
pub const IBUS_ENGINE_PREEDIT_COMMIT: u32 = 1;

const IBUS_ATTR_TYPE_UNDERLINE: u32 = 1;
const IBUS_ATTR_UNDERLINE_SINGLE: u32 = 1;

/// High-level protocol outputs generated deterministically from engine actions.
/// Separated from D-Bus emission so protocol transitions can be unit-tested offline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IbusCommand {
    UpdatePreedit {
        text: String,
        cursor: u32,
    },
    HidePreedit,
    CommitText(String),
    DeleteSurrounding {
        offset: i32,
        n_chars: u32,
    },
    UpdateLookupTable {
        candidates: Vec<String>,
        cursor: u32,
    },
    HideLookupTable,
}

/// Pure-Rust IBus session state tracking client capabilities and preedit visibility.
#[derive(Debug)]
pub struct IbusSessionState {
    engine: Engine,
    last_config_rev: Option<ConfigRevision>,
    last_config_check: Option<Instant>,
    pinned_layout: Option<LayoutKind>,
    capabilities: u32,
    preedit_visible: bool,
    lookup_visible: bool,
    focused: bool,
    secure_input: bool,
    client_program: String,
    focus_epoch: u64,
    last_voice_chars: u32,
    last_voice_text: String,
    voice_sub: VoiceIpcSubscriber,
}

impl Default for IbusSessionState {
    fn default() -> Self {
        Self::new()
    }
}

impl IbusSessionState {
    fn lookup_table_style(&self) -> (bool, u32, bool) {
        let cfg = self.engine.config();
        let underline = cfg
            .linux_preedit_mode
            .should_underline_for_program(&self.client_program);
        (
            cfg.phonetic.horizontal_candidates,
            cfg.max_candidates as u32,
            underline,
        )
    }

    pub fn new() -> Self {
        #[cfg(not(test))]
        let engine = Engine::with_os_adapter_defaults();
        #[cfg(test)]
        let engine = Engine::new();
        let last_config_rev = None;
        Self {
            engine,
            last_config_rev,
            last_config_check: None,
            pinned_layout: None,
            capabilities: IBUS_CAP_PREEDIT_TEXT | IBUS_CAP_FOCUS,
            preedit_visible: false,
            lookup_visible: false,
            focused: false,
            secure_input: false,
            client_program: String::new(),
            focus_epoch: 0,
            last_voice_chars: 0,
            last_voice_text: String::new(),
            voice_sub: VoiceIpcSubscriber::new(),
        }
    }

    pub fn sync_config(&mut self) {
        self.focused = true;
        self.focus_epoch = self.focus_epoch.saturating_add(1);
        self.voice_sub.sync_baseline();
        self.last_config_check = Some(Instant::now());
        if self
            .engine
            .reload_default_config_if_revision_changed(&mut self.last_config_rev)
            .is_some()
        {
            if let Some(layout) = self.pinned_layout {
                self.engine.set_layout(layout);
            }
        }
    }

    fn sync_config_throttled(&mut self) {
        if self.engine.is_composing() {
            self.engine.sync_live_mode_if_changed();
            return;
        }
        let now = Instant::now();
        if self
            .last_config_check
            .is_some_and(|prev| now.duration_since(prev) < IBUS_CONFIG_POLL_DEBOUNCE)
        {
            return;
        }
        self.last_config_check = Some(now);
        if self
            .engine
            .reload_default_config_if_revision_changed(&mut self.last_config_rev)
            .is_some()
        {
            if let Some(layout) = self.pinned_layout {
                self.engine.set_layout(layout);
            }
        }
    }

    /// Tracks IBus `SetContentType(purpose, hints)` so password (`1`) / PIN (`2`) fields bypass
    /// Bengali composition cleanly while respecting `activation.respect_secure_fields`.
    pub fn set_content_type(&mut self, purpose: u32, _hints: u32) -> Vec<IbusCommand> {
        let is_secure = matches!(purpose, 1 | 2);
        self.secure_input = is_secure;
        if is_secure {
            self.engine.reset();
            let mut cmds = Vec::new();
            self.clear_preedit_cmds(&mut cmds);
            return cmds;
        }
        Vec::new()
    }

    pub fn pin_layout(&mut self, layout: LayoutKind) -> Vec<IbusCommand> {
        self.pinned_layout = Some(layout);
        self.set_layout(layout)
    }

    pub fn set_capabilities(&mut self, caps: u32) {
        self.capabilities = caps;
    }

    pub fn capabilities(&self) -> u32 {
        self.capabilities
    }

    pub fn set_layout(&mut self, layout: LayoutKind) -> Vec<IbusCommand> {
        let mut cmds = Vec::new();
        if self.preedit_visible {
            self.clear_preedit_cmds(&mut cmds);
        }
        self.engine.set_layout(layout);
        cmds
    }

    pub fn process_key(
        &mut self,
        keyval: u32,
        _keycode: u32,
        state: u32,
    ) -> (bool, Vec<IbusCommand>) {
        if self.secure_input && self.engine.config().respect_secure_fields {
            return (false, Vec::new());
        }
        self.sync_config_throttled();
        let Some(ev) = translate_ibus_key(keyval, state) else {
            return (false, Vec::new());
        };
        if let Some(cmd) = self
            .engine
            .match_host_command(ev.code, ev.ascii, ev.modifiers)
        {
            if ev.is_press {
                self.voice_sub.request_command(cmd);
            }
            return (true, Vec::new());
        }
        let action = self.engine.process_key(ev);
        let cmds = self.translate_action(&action);
        (action.consume, cmds)
    }

    /// Polls any pending Voice IPC events when focused without blocking D-Bus dispatch.
    pub fn poll_voice_commands(&mut self) -> Vec<IbusCommand> {
        if !self.focused {
            return Vec::new();
        }
        let frames = self.voice_sub.poll_events();
        let mut cmds = Vec::new();
        for frame in &frames {
            cmds.extend(self.apply_voice_frame(frame));
        }
        cmds
    }

    /// Translates a `VoiceIpcFrame` atomically into IBus preedit, commit, or undo commands.
    pub fn apply_voice_frame(&mut self, frame: &VoiceIpcFrame) -> Vec<IbusCommand> {
        let mut cmds = Vec::new();
        match frame.op {
            VoiceIpcOp::Preedit => {
                if self.lookup_visible {
                    self.lookup_visible = false;
                    cmds.push(IbusCommand::HideLookupTable);
                }
                if frame.text.is_empty() {
                    self.clear_preedit_cmds(&mut cmds);
                } else {
                    self.preedit_visible = true;
                    cmds.push(IbusCommand::UpdatePreedit {
                        cursor: frame.text.chars().count() as u32,
                        text: frame.text.clone(),
                    });
                }
            }
            VoiceIpcOp::ClearPreedit => {
                self.clear_preedit_cmds(&mut cmds);
            }
            VoiceIpcOp::Commit => {
                self.clear_preedit_cmds(&mut cmds);
                if !frame.text.is_empty() {
                    self.last_voice_chars = frame.text.chars().count() as u32;
                    self.last_voice_text = frame.text.clone();
                    cmds.push(IbusCommand::CommitText(frame.text.clone()));
                }
            }
            VoiceIpcOp::UndoLast => {
                self.clear_preedit_cmds(&mut cmds);
                if self.last_voice_chars > 0 {
                    let n = self.last_voice_chars;
                    self.last_voice_chars = 0;
                    self.last_voice_text.clear();
                    cmds.push(IbusCommand::DeleteSurrounding {
                        offset: -(n as i32),
                        n_chars: n,
                    });
                }
            }
            VoiceIpcOp::DeletePrevWord => {
                self.clear_preedit_cmds(&mut cmds);
                if !self.last_voice_text.is_empty() {
                    let trimmed = self.last_voice_text.trim_end_matches(' ');
                    let cut_idx = trimmed.rfind([' ', '\t', '\n', '\r']).map_or(0, |i| i + 1);
                    let del_chars = self.last_voice_text[cut_idx..].chars().count() as u32;
                    self.last_voice_text.truncate(cut_idx);
                    self.last_voice_chars = self.last_voice_text.chars().count() as u32;
                    if del_chars > 0 {
                        cmds.push(IbusCommand::DeleteSurrounding {
                            offset: -(del_chars as i32),
                            n_chars: del_chars,
                        });
                    }
                }
            }
            VoiceIpcOp::DeleteLine => {
                self.clear_preedit_cmds(&mut cmds);
                if !self.last_voice_text.is_empty() {
                    let cut_idx = self
                        .last_voice_text
                        .rfind(['\n', '\r'])
                        .map_or(0, |i| i + 1);
                    let del_chars = self.last_voice_text[cut_idx..].chars().count() as u32;
                    self.last_voice_text.truncate(cut_idx);
                    self.last_voice_chars = self.last_voice_text.chars().count() as u32;
                    if del_chars > 0 {
                        cmds.push(IbusCommand::DeleteSurrounding {
                            offset: -(del_chars as i32),
                            n_chars: del_chars,
                        });
                    }
                }
            }
        }
        cmds
    }

    pub fn candidate_clicked(&mut self, index: u32) -> Vec<IbusCommand> {
        match self.engine.select_candidate(index as usize) {
            Some(action) => self.translate_action(&action),
            None => Vec::new(),
        }
    }

    /// GTK4 `text-input-v3` and XWayland require atomic clearing of preedit
    /// and lookup state on FocusOut / Reset so stale underscores never linger.
    pub fn reset_or_focus_out(&mut self) -> Vec<IbusCommand> {
        self.focused = false;
        self.engine.reset();
        let mut cmds = Vec::new();
        self.clear_preedit_cmds(&mut cmds);
        cmds
    }

    fn hide_preedit_only_cmds(&mut self, cmds: &mut Vec<IbusCommand>) {
        if self.preedit_visible {
            self.preedit_visible = false;
            cmds.push(IbusCommand::UpdatePreedit {
                text: String::new(),
                cursor: 0,
            });
            cmds.push(IbusCommand::HidePreedit);
        }
    }

    fn clear_preedit_cmds(&mut self, cmds: &mut Vec<IbusCommand>) {
        if self.lookup_visible {
            self.lookup_visible = false;
            cmds.push(IbusCommand::HideLookupTable);
        }
        self.hide_preedit_only_cmds(cmds);
    }

    fn sync_lookup_cmds(&mut self, action: &EngineAction, cmds: &mut Vec<IbusCommand>) {
        if !action.candidates.is_empty() {
            self.lookup_visible = true;
            cmds.push(IbusCommand::UpdateLookupTable {
                candidates: action.candidates.clone(),
                cursor: action.selected_candidate as u32,
            });
        } else if self.lookup_visible {
            self.lookup_visible = false;
            cmds.push(IbusCommand::HideLookupTable);
        }
    }

    fn translate_action(&mut self, action: &EngineAction) -> Vec<IbusCommand> {
        let mut cmds = Vec::new();
        if !action.consume {
            self.sync_lookup_cmds(action, &mut cmds);
            return cmds;
        }

        // Atomic ordering for GTK `text-input-v3` and XWayland:
        // Always clear active preedit/lookup BEFORE emitting CommitText.
        if !action.commit.is_empty() {
            self.clear_preedit_cmds(&mut cmds);
            cmds.push(IbusCommand::CommitText(action.commit.clone()));
        }

        if action.preedit.is_empty() {
            self.hide_preedit_only_cmds(&mut cmds);
        } else if (self.capabilities & IBUS_CAP_PREEDIT_TEXT) != 0 {
            self.preedit_visible = true;
            cmds.push(IbusCommand::UpdatePreedit {
                text: action.preedit.clone(),
                cursor: action.cursor_chars as u32,
            });
        }
        self.sync_lookup_cmds(action, &mut cmds);
        cmds
    }
}

/// Encodes an `IBusAttrList` D-Bus Variant: `(sa{sv}av)`.
pub fn encode_ibus_attr_list(char_len: u32, underline: bool) -> zbus::Result<OwnedValue> {
    let empty_attachments = Dict::new(&Signature::Str, &Signature::Variant);
    let mut attrs = Array::new(&Signature::Variant);
    if underline && char_len > 0 {
        let attr_attachments = Dict::new(&Signature::Str, &Signature::Variant);
        let attr = StructureBuilder::new()
            .add_field("IBusAttribute")
            .append_field(Value::Dict(attr_attachments))
            .add_field(IBUS_ATTR_TYPE_UNDERLINE)
            .add_field(IBUS_ATTR_UNDERLINE_SINGLE)
            .add_field(0u32)
            .add_field(char_len)
            .build()?;
        attrs.append(Value::Value(Box::new(Value::Structure(attr))))?;
    }
    let list = StructureBuilder::new()
        .add_field("IBusAttrList")
        .append_field(Value::Dict(empty_attachments))
        .append_field(Value::Array(attrs))
        .build()?;
    OwnedValue::try_from(Value::Structure(list)).map_err(Into::into)
}

/// Encodes an `IBusText` D-Bus Variant: `(sa{sv}sv)`.
pub fn encode_ibus_text(text: &str, underline: bool) -> zbus::Result<OwnedValue> {
    let attachments = Dict::new(&Signature::Str, &Signature::Variant);
    let char_len = text.chars().count() as u32;
    let attr_list = encode_ibus_attr_list(char_len, underline)?;
    let ibus_text = StructureBuilder::new()
        .add_field("IBusText")
        .append_field(Value::Dict(attachments))
        .add_field(text)
        .append_field(Value::Value(Box::new(Value::from(attr_list))))
        .build()?;
    OwnedValue::try_from(Value::Structure(ibus_text)).map_err(Into::into)
}

/// Encodes an `IBusLookupTable` D-Bus Variant: `(sa{sv}uubbiav)`.
pub fn encode_ibus_lookup_table(candidates: &[String], cursor: u32) -> zbus::Result<OwnedValue> {
    encode_ibus_lookup_table_styled(candidates, cursor, false, 9)
}

/// Encodes an `IBusLookupTable` honoring `horizontal_candidates` orientation and `page_size`.
pub fn encode_ibus_lookup_table_styled(
    candidates: &[String],
    cursor: u32,
    horizontal: bool,
    page_size: u32,
) -> zbus::Result<OwnedValue> {
    let attachments = Dict::new(&Signature::Str, &Signature::Variant);
    let mut cand_values = Array::new(&Signature::Variant);
    for cand in candidates {
        let encoded = encode_ibus_text(cand, false)?;
        cand_values.append(Value::Value(Box::new(Value::from(encoded))))?;
    }
    let empty_labels = Array::new(&Signature::Variant);
    let orientation = if horizontal { 0i32 } else { 1i32 };
    let table = StructureBuilder::new()
        .add_field("IBusLookupTable")
        .append_field(Value::Dict(attachments))
        .add_field(page_size.clamp(1, 9)) // page_size
        .add_field(cursor) // cursor_pos
        .add_field(true) // cursor_visible
        .add_field(true) // round
        .add_field(orientation) // 0 = horizontal, 1 = vertical
        .append_field(Value::Array(cand_values))
        .append_field(Value::Array(empty_labels))
        .build()?;
    OwnedValue::try_from(Value::Structure(table)).map_err(Into::into)
}

/// Live `org.freedesktop.IBus.Engine` D-Bus object for a single input context.
pub struct BanglaIbusEngine {
    state: Arc<Mutex<IbusSessionState>>,
    object_path: Option<String>,
    active_paths: Option<Arc<Mutex<Vec<String>>>>,
}

impl BanglaIbusEngine {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(IbusSessionState::new())),
            object_path: None,
            active_paths: None,
        }
    }

    pub fn with_registration(object_path: String, active_paths: Arc<Mutex<Vec<String>>>) -> Self {
        Self {
            state: Arc::new(Mutex::new(IbusSessionState::new())),
            object_path: Some(object_path),
            active_paths: Some(active_paths),
        }
    }

    async fn emit_commands(
        emitter: &SignalEmitter<'_>,
        cmds: Vec<IbusCommand>,
        lookup_style: (bool, u32, bool),
    ) -> zbus::fdo::Result<()> {
        let (horizontal, page_size, underline_preedit) = lookup_style;
        for cmd in cmds {
            match cmd {
                IbusCommand::HideLookupTable => {
                    Self::hide_lookup_table(emitter).await?;
                }
                IbusCommand::HidePreedit => {
                    Self::hide_preedit_text(emitter).await?;
                }
                IbusCommand::UpdatePreedit { text, cursor } => {
                    let ibus_text = encode_ibus_text(&text, underline_preedit && !text.is_empty())
                        .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
                    let visible = !text.is_empty();
                    Self::update_preedit_text(
                        emitter,
                        ibus_text,
                        cursor,
                        visible,
                        IBUS_ENGINE_PREEDIT_CLEAR,
                    )
                    .await?;
                }
                IbusCommand::CommitText(text) => {
                    let ibus_text = encode_ibus_text(&text, false)
                        .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
                    Self::commit_text(emitter, ibus_text).await?;
                }
                IbusCommand::DeleteSurrounding { offset, n_chars } => {
                    Self::delete_surrounding_text(emitter, offset, n_chars).await?;
                }
                IbusCommand::UpdateLookupTable { candidates, cursor } => {
                    let table =
                        encode_ibus_lookup_table_styled(&candidates, cursor, horizontal, page_size)
                            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
                    Self::update_lookup_table(emitter, table, true).await?;
                }
            }
        }
        Ok(())
    }
}

impl Default for BanglaIbusEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[interface(name = "org.freedesktop.IBus.Engine")]
impl BanglaIbusEngine {
    async fn process_key_event(
        &self,
        keyval: u32,
        keycode: u32,
        state: u32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<bool> {
        let (consumed, cmds, lookup_style) = {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| zbus::fdo::Error::Failed("engine lock poisoned".into()))?;
            let (consumed, cmds) = guard.process_key(keyval, keycode, state);
            let style = guard.lookup_table_style();
            (consumed, cmds, style)
        };
        Self::emit_commands(&emitter, cmds, lookup_style).await?;
        Ok(consumed)
    }

    async fn set_capabilities(&self, cap: u32) -> zbus::fdo::Result<()> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| zbus::fdo::Error::Failed("engine lock poisoned".into()))?;
        guard.set_capabilities(cap);
        Ok(())
    }

    async fn set_content_type(
        &self,
        purpose: u32,
        hints: u32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let (cmds, lookup_style) = {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| zbus::fdo::Error::Failed("engine lock poisoned".into()))?;
            let c = guard.set_content_type(purpose, hints);
            (c, guard.lookup_table_style())
        };
        if !cmds.is_empty() {
            Self::emit_commands(&emitter, cmds, lookup_style).await?;
        }
        Ok(())
    }

    async fn set_cursor_location(
        &self,
        _x: i32,
        _y: i32,
        _w: i32,
        _h: i32,
    ) -> zbus::fdo::Result<()> {
        Ok(())
    }

    async fn focus_in(&self) -> zbus::fdo::Result<()> {
        if let Ok(mut guard) = self.state.lock() {
            guard.sync_config();
        }
        Ok(())
    }

    async fn focus_in_id(&self, _object_path: &str, client: &str) -> zbus::fdo::Result<()> {
        if let Ok(mut guard) = self.state.lock() {
            guard.client_program = client.to_owned();
            guard.sync_config();
        }
        Ok(())
    }

    async fn focus_out(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let (cmds, lookup_style) = {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| zbus::fdo::Error::Failed("engine lock poisoned".into()))?;
            (guard.reset_or_focus_out(), guard.lookup_table_style())
        };
        Self::emit_commands(&emitter, cmds, lookup_style).await
    }

    async fn focus_out_id(
        &self,
        _object_path: &str,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let (cmds, lookup_style) = {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| zbus::fdo::Error::Failed("engine lock poisoned".into()))?;
            (guard.reset_or_focus_out(), guard.lookup_table_style())
        };
        Self::emit_commands(&emitter, cmds, lookup_style).await
    }

    async fn destroy(
        &self,
        #[zbus(object_server)] server: &zbus::ObjectServer,
    ) -> zbus::fdo::Result<()> {
        if let Ok(mut guard) = self.state.lock() {
            let _ = guard.reset_or_focus_out();
        }
        if let Some(ref path) = self.object_path {
            if let Some(ref paths_arc) = self.active_paths {
                if let Ok(mut paths) = paths_arc.lock() {
                    paths.retain(|p| p != path);
                }
            }
            let _ = server.remove::<BanglaIbusEngine, _>(path.as_str()).await;
        }
        Ok(())
    }

    async fn reset(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let (cmds, lookup_style) = {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| zbus::fdo::Error::Failed("engine lock poisoned".into()))?;
            (guard.reset_or_focus_out(), guard.lookup_table_style())
        };
        Self::emit_commands(&emitter, cmds, lookup_style).await
    }

    async fn enable(&self) -> zbus::fdo::Result<()> {
        if let Ok(mut guard) = self.state.lock() {
            guard.sync_config();
        }
        Ok(())
    }

    async fn disable(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let (cmds, lookup_style) = {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| zbus::fdo::Error::Failed("engine lock poisoned".into()))?;
            (guard.reset_or_focus_out(), guard.lookup_table_style())
        };
        Self::emit_commands(&emitter, cmds, lookup_style).await
    }

    async fn candidate_clicked(
        &self,
        index: u32,
        _button: u32,
        _state: u32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let (cmds, lookup_style) = {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| zbus::fdo::Error::Failed("engine lock poisoned".into()))?;
            (guard.candidate_clicked(index), guard.lookup_table_style())
        };
        Self::emit_commands(&emitter, cmds, lookup_style).await
    }

    async fn property_activate(
        &self,
        prop_name: &str,
        _prop_state: u32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let layout = match prop_name {
            "layout.phonetic" => Some(LayoutKind::Phonetic),
            "layout.sylheti_phonetic" => Some(LayoutKind::SylhetiPhonetic),
            "layout.probhat" => Some(LayoutKind::Probhat),
            "layout.jatiya" => Some(LayoutKind::Jatiya),
            _ => None,
        };
        if let Some(layout) = layout {
            let (cmds, lookup_style) = {
                let mut guard = self
                    .state
                    .lock()
                    .map_err(|_| zbus::fdo::Error::Failed("engine lock poisoned".into()))?;
                (guard.set_layout(layout), guard.lookup_table_style())
            };
            Self::emit_commands(&emitter, cmds, lookup_style).await?;
        }
        Ok(())
    }

    #[zbus(signal)]
    async fn commit_text(emitter: &SignalEmitter<'_>, text: OwnedValue) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn update_preedit_text(
        emitter: &SignalEmitter<'_>,
        text: OwnedValue,
        cursor_pos: u32,
        visible: bool,
        mode: u32,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn hide_preedit_text(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn update_lookup_table(
        emitter: &SignalEmitter<'_>,
        lookup_table: OwnedValue,
        visible: bool,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn hide_lookup_table(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn delete_surrounding_text(
        emitter: &SignalEmitter<'_>,
        offset_from_cursor: i32,
        nchars: u32,
    ) -> zbus::Result<()>;
}

impl BanglaIbusEngine {
    /// Flushes any pending Voice IPC events across active IBus engine object paths on `conn`.
    pub async fn flush_voice_paths(conn: &Connection, paths: &Arc<Mutex<Vec<String>>>) {
        let path_list = match paths.lock() {
            Ok(g) => g.clone(),
            Err(_) => return,
        };
        for path in path_list {
            if let Ok(iface) = conn
                .object_server()
                .interface::<_, BanglaIbusEngine>(path.as_str())
                .await
            {
                let (cmds, lookup_style) = {
                    let instance = iface.get().await;
                    let Ok(mut st) = instance.state.lock() else {
                        continue;
                    };
                    (st.poll_voice_commands(), st.lookup_table_style())
                };
                if !cmds.is_empty() {
                    let _ = Self::emit_commands(iface.signal_emitter(), cmds, lookup_style).await;
                }
            }
        }
    }
}

/// `org.freedesktop.IBus.Factory` interface that creates `BanglaIbusEngine` instances on demand.
pub struct BanglaIbusFactory {
    next_id: AtomicU64,
    active_paths: Arc<Mutex<Vec<String>>>,
}

impl BanglaIbusFactory {
    pub fn new() -> Self {
        Self {
            next_id: AtomicU64::new(1),
            active_paths: Arc::new(Mutex::new(
                vec!["/org/freedesktop/IBus/Engine/1".to_owned()],
            )),
        }
    }

    pub fn with_shared_paths(active_paths: Arc<Mutex<Vec<String>>>) -> Self {
        Self {
            next_id: AtomicU64::new(1),
            active_paths,
        }
    }
}

impl Default for BanglaIbusFactory {
    fn default() -> Self {
        Self::new()
    }
}

#[interface(name = "org.freedesktop.IBus.Factory")]
impl BanglaIbusFactory {
    async fn create_engine(
        &self,
        engine_name: &str,
        #[zbus(object_server)] server: &zbus::ObjectServer,
    ) -> zbus::fdo::Result<OwnedObjectPath> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let path_str = format!("/org/freedesktop/IBus/Engine/{id}");
        let engine =
            BanglaIbusEngine::with_registration(path_str.clone(), self.active_paths.clone());
        if engine_name.contains("sylheti") {
            if let Ok(mut guard) = engine.state.lock() {
                guard.pin_layout(LayoutKind::SylhetiPhonetic);
            }
        } else if engine_name.contains("probhat") {
            if let Ok(mut guard) = engine.state.lock() {
                guard.pin_layout(LayoutKind::Probhat);
            }
        } else if engine_name.contains("jatiya") {
            if let Ok(mut guard) = engine.state.lock() {
                guard.pin_layout(LayoutKind::Jatiya);
            }
        }
        let path = OwnedObjectPath::try_from(path_str.clone())
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        server
            .at(path.clone(), engine)
            .await
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        if let Ok(mut paths) = self.active_paths.lock() {
            if !paths.contains(&path_str) {
                paths.push(path_str);
            }
        }
        Ok(path)
    }
}

/// Parse an IBus address file (`~/.config/ibus/bus/<machine>-<display>-<screen>`)
/// to locate `IBUS_ADDRESS=` when not already set in the environment.
pub fn parse_ibus_bus_file(contents: &str) -> Option<String> {
    for line in contents.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("IBUS_ADDRESS=") {
            let val = rest.trim().trim_matches('\'').trim_matches('"');
            if !val.is_empty() && !val.contains("fcitx_random_string") {
                return Some(val.to_string());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_and_pin_content_types_bypass_composition() {
        let mut session = IbusSessionState::new();
        session.sync_config();
        let (consumed, _) = session.process_key(b'a' as u32, 0, 0);
        assert!(consumed);
        let clear_cmds = session.set_content_type(1, 0);
        assert!(!clear_cmds.is_empty());
        let (consumed_pw, cmds_pw) = session.process_key(b'k' as u32, 0, 0);
        assert!(!consumed_pw);
        assert!(cmds_pw.is_empty());
        let _ = session.set_content_type(2, 0);
        assert!(!session.process_key(b'1' as u32, 0, 0).0);
        let _ = session.set_content_type(0, 0);
        assert!(session.process_key(b'a' as u32, 0, 0).0);
    }
    use crate::keymap::XK_SPACE;

    #[test]
    fn gtk_text_input_v3_clears_preedit_before_commit() {
        let mut session = IbusSessionState::new();
        for b in b"amar" {
            let (consumed, cmds) = session.process_key(*b as u32, 0, 0);
            assert!(consumed);
            assert!(cmds
                .iter()
                .any(|c| matches!(c, IbusCommand::UpdatePreedit { .. })));
        }

        let (consumed, cmds) = session.process_key(XK_SPACE, 0, 0);
        assert!(consumed);

        let hide_preedit_idx = cmds
            .iter()
            .position(|c| matches!(c, IbusCommand::HidePreedit))
            .expect("must hide preedit before commit");
        let commit_idx = cmds
            .iter()
            .position(|c| matches!(c, IbusCommand::CommitText(_)))
            .expect("must emit CommitText");
        assert!(
            hide_preedit_idx < commit_idx,
            "preedit must be cleared before CommitText to prevent GTK4 text-input-v3 duplication"
        );
    }

    #[test]
    fn focus_out_clears_preedit_and_lookup_atomically() {
        let mut session = IbusSessionState::new();
        session.process_key(b'b' as u32, 0, 0);
        session.process_key(b'a' as u32, 0, 0);

        let cmds = session.reset_or_focus_out();
        assert!(cmds.contains(&IbusCommand::HideLookupTable));
        assert!(cmds.contains(&IbusCommand::HidePreedit));

        let cmds_after = session.reset_or_focus_out();
        assert!(
            cmds_after.is_empty(),
            "idempotent reset should not spam D-Bus"
        );
    }

    #[test]
    fn encodes_valid_ibus_text_and_lookup_table() {
        let text = encode_ibus_text("বাংলা", true).expect("IBusText encodes cleanly");
        assert!(format!("{text:?}").contains("IBusText"));

        let table =
            encode_ibus_lookup_table(&["বাংলা".into(), "বাঙলা".into()], 0).expect("lookup encodes");
        assert!(format!("{table:?}").contains("IBusLookupTable"));
    }

    #[test]
    fn parses_ibus_bus_file_address() {
        let sample = "# IBus bus info\nIBUS_ADDRESS=unix:abstract=/tmp/ibus-1000/dbus-abc\nIBUS_DAEMON_PID=1234\n";
        assert_eq!(
            parse_ibus_bus_file(sample).as_deref(),
            Some("unix:abstract=/tmp/ibus-1000/dbus-abc")
        );
        let fcitx_hijacked = "IBUS_ADDRESS=unix:path=/run/user/1000/bus,fcitx_random_string=abc\n";
        assert_eq!(parse_ibus_bus_file(fcitx_hijacked), None);
    }

    #[test]
    fn voice_ipc_preedit_commit_and_undo_emit_atomic_ibus_commands() {
        let mut session = IbusSessionState::new();
        let pre = VoiceIpcFrame {
            seq: 1,
            utterance_id: 1,
            op: VoiceIpcOp::Preedit,
            confidence_bps: 9100,
            text: "বাংলা".to_owned(),
        };
        let pre_cmds = session.apply_voice_frame(&pre);
        assert!(matches!(
            pre_cmds.as_slice(),
            [IbusCommand::UpdatePreedit { text, .. }] if text == "বাংলা"
        ));

        let com = VoiceIpcFrame {
            seq: 2,
            utterance_id: 1,
            op: VoiceIpcOp::Commit,
            confidence_bps: 9600,
            text: "বাংলা।".to_owned(),
        };
        let com_cmds = session.apply_voice_frame(&com);
        let hide_pos = com_cmds
            .iter()
            .position(|c| matches!(c, IbusCommand::HidePreedit))
            .expect("clear preedit before commit");
        let commit_pos = com_cmds
            .iter()
            .position(|c| matches!(c, IbusCommand::CommitText(t) if t == "বাংলা।"))
            .expect("commit voice utterance");
        assert!(hide_pos < commit_pos);

        let undo = VoiceIpcFrame {
            seq: 3,
            utterance_id: 1,
            op: VoiceIpcOp::UndoLast,
            confidence_bps: 10_000,
            text: String::new(),
        };
        let undo_cmds = session.apply_voice_frame(&undo);
        assert_eq!(
            undo_cmds,
            vec![IbusCommand::DeleteSurrounding {
                offset: -6,
                n_chars: 6,
            }]
        );
    }

    #[test]
    fn next_word_standby_shows_lookup_without_preedit_and_clears_on_enter() {
        let mut session = IbusSessionState::new();
        for b in b"ami" {
            let (consumed, _) = session.process_key(*b as u32, 0, 0);
            assert!(consumed);
        }
        let (consumed_sp, sp_cmds) = session.process_key(XK_SPACE, 0, 0);
        assert!(consumed_sp);
        assert!(
            sp_cmds
                .iter()
                .any(|c| matches!(c, IbusCommand::UpdateLookupTable { candidates, .. } if !candidates.is_empty())),
            "IBus must keep next-word lookup visible after Space: {sp_cmds:?}"
        );

        let (enter_consumed, enter_cmds) = session.process_key(0xFF0D, 0, 0);
        assert!(
            !enter_consumed,
            "Enter in standby must pass through to editor"
        );
        assert!(enter_cmds.contains(&IbusCommand::HideLookupTable));
    }

    #[test]
    fn f12_toggles_english_passthrough_and_bangla_cleanly() {
        let mut session = IbusSessionState::new();
        session.engine.set_bangla_mode(false);
        let (en_consumed, en_cmds) = session.process_key(b'k' as u32, 0, 0);
        assert!(!en_consumed);
        assert!(en_cmds.is_empty());

        let (f12_on, _) = session.process_key(0xFFC9, 0, 0); // XK_F12
        assert!(f12_on);
        assert!(session.engine.bangla_mode());

        let (bn_consumed, bn_cmds) = session.process_key(b'k' as u32, 0, 0);
        assert!(bn_consumed);
        assert!(!bn_cmds.is_empty());

        // Shift+F7 must NOT trigger voice toggle, whereas unmodified F7 does.
        let (shift_f7_consumed, _) = session.process_key(0xFFC4, 0, crate::keymap::IBUS_SHIFT_MASK);
        assert!(!shift_f7_consumed);
        let (plain_f7_consumed, _) = session.process_key(0xFFC4, 0, 0);
        assert!(plain_f7_consumed);

        // Ctrl+Alt+E matches Emoji Picker host command even while in English mode.
        session.engine.set_bangla_mode(false);
        let (emoji_hk_consumed, _) = session.process_key(
            b'e' as u32,
            0,
            crate::keymap::IBUS_CONTROL_MASK | crate::keymap::IBUS_MOD1_MASK,
        );
        assert!(emoji_hk_consumed);
    }

    #[test]
    fn linux_preedit_mode_controls_ibus_underline_attr() {
        let mut session = IbusSessionState::new();
        session.client_program = "firefox".to_owned();
        assert!(session.lookup_table_style().2);

        session.client_program = "deepin-editor".to_owned();
        assert!(!session.lookup_table_style().2);

        let mut cfg = bangla_core::AppConfig {
            linux_preedit_mode: bangla_core::LinuxPreeditMode::Inline,
            ..Default::default()
        };
        session.engine.apply_config(&cfg);
        assert!(session.lookup_table_style().2);

        cfg.linux_preedit_mode = bangla_core::LinuxPreeditMode::Plain;
        session.engine.apply_config(&cfg);
        session.client_program = "firefox".to_owned();
        assert!(!session.lookup_table_style().2);

        let plain = encode_ibus_text("রাব্বি", false).expect("plain IBusText");
        let underlined = encode_ibus_text("রাব্বি", true).expect("underlined IBusText");
        assert_ne!(format!("{plain:?}"), format!("{underlined:?}"));
    }
}

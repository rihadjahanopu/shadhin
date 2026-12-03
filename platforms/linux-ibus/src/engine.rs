//! IBus D-Bus protocol helpers, session state machine, and `zbus` service.
//!
//! Covers:
//! - GNOME Wayland (Mutter D-Bus IBus bridge — no `zwp_input_method_v2`)
//! - Linux X11 & XWayland (`XMODIFIERS=@im=ibus`, `GTK_IM_MODULE=ibus`, `QT_IM_MODULE=ibus`)
//! - GTK4 `text-input-v3` atomic preedit clearing before commits/resets

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use bangla_core::{Engine, EngineAction, LayoutKind};
use zbus::zvariant::{Array, Dict, OwnedObjectPath, OwnedValue, Signature, StructureBuilder, Value};
use zbus::{interface, object_server::SignalEmitter};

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
    UpdatePreedit { text: String, cursor: u32 },
    HidePreedit,
    CommitText(String),
    UpdateLookupTable { candidates: Vec<String>, cursor: u32 },
    HideLookupTable,
}

/// Pure-Rust IBus session state tracking client capabilities and preedit visibility.
#[derive(Debug)]
pub struct IbusSessionState {
    engine: Engine,
    last_config_mtime: Option<SystemTime>,
    pinned_layout: Option<LayoutKind>,
    capabilities: u32,
    preedit_visible: bool,
    lookup_visible: bool,
}

impl Default for IbusSessionState {
    fn default() -> Self {
        Self::new()
    }
}

impl IbusSessionState {
    pub fn new() -> Self {
        let mut engine = Engine::new();
        let mut last_config_mtime = None;
        engine.reload_default_config_if_changed(&mut last_config_mtime);
        Self {
            engine,
            last_config_mtime,
            pinned_layout: None,
            capabilities: IBUS_CAP_PREEDIT_TEXT | IBUS_CAP_FOCUS,
            preedit_visible: false,
            lookup_visible: false,
        }
    }

    pub fn sync_config(&mut self) {
        if self
            .engine
            .reload_default_config_if_changed(&mut self.last_config_mtime)
        {
            if let Some(layout) = self.pinned_layout {
                self.engine.set_layout(layout);
            }
        }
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

    pub fn process_key(&mut self, keyval: u32, _keycode: u32, state: u32) -> (bool, Vec<IbusCommand>) {
        let Some(ev) = translate_ibus_key(keyval, state) else {
            return (false, Vec::new());
        };
        let action = self.engine.process_key(ev);
        let cmds = self.translate_action(&action);
        (action.consume, cmds)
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
        self.engine.reset();
        let mut cmds = Vec::new();
        self.clear_preedit_cmds(&mut cmds);
        cmds
    }

    fn clear_preedit_cmds(&mut self, cmds: &mut Vec<IbusCommand>) {
        if self.lookup_visible {
            self.lookup_visible = false;
            cmds.push(IbusCommand::HideLookupTable);
        }
        if self.preedit_visible {
            self.preedit_visible = false;
            cmds.push(IbusCommand::UpdatePreedit {
                text: String::new(),
                cursor: 0,
            });
            cmds.push(IbusCommand::HidePreedit);
        }
    }

    fn translate_action(&mut self, action: &EngineAction) -> Vec<IbusCommand> {
        let mut cmds = Vec::new();
        if !action.consume {
            return cmds;
        }

        // Atomic ordering for GTK `text-input-v3` and XWayland:
        // Always clear active preedit/lookup BEFORE emitting CommitText.
        if !action.commit.is_empty() {
            self.clear_preedit_cmds(&mut cmds);
            cmds.push(IbusCommand::CommitText(action.commit.clone()));
        }

        if action.preedit.is_empty() {
            self.clear_preedit_cmds(&mut cmds);
        } else {
            if (self.capabilities & IBUS_CAP_PREEDIT_TEXT) != 0 {
                self.preedit_visible = true;
                cmds.push(IbusCommand::UpdatePreedit {
                    text: action.preedit.clone(),
                    cursor: action.cursor_chars as u32,
                });
            }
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
    let attachments = Dict::new(&Signature::Str, &Signature::Variant);
    let mut cand_values = Array::new(&Signature::Variant);
    for cand in candidates {
        let encoded = encode_ibus_text(cand, false)?;
        cand_values.append(Value::Value(Box::new(Value::from(encoded))))?;
    }
    let empty_labels = Array::new(&Signature::Variant);
    let table = StructureBuilder::new()
        .add_field("IBusLookupTable")
        .append_field(Value::Dict(attachments))
        .add_field(9u32) // page_size
        .add_field(cursor) // cursor_pos
        .add_field(true) // cursor_visible
        .add_field(true) // round
        .add_field(1i32) // orientation: vertical
        .append_field(Value::Array(cand_values))
        .append_field(Value::Array(empty_labels))
        .build()?;
    OwnedValue::try_from(Value::Structure(table)).map_err(Into::into)
}

/// Live `org.freedesktop.IBus.Engine` D-Bus object for a single input context.
pub struct BanglaIbusEngine {
    state: Arc<Mutex<IbusSessionState>>,
}

impl BanglaIbusEngine {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(IbusSessionState::new())),
        }
    }

    async fn emit_commands(
        emitter: &SignalEmitter<'_>,
        cmds: Vec<IbusCommand>,
    ) -> zbus::fdo::Result<()> {
        for cmd in cmds {
            match cmd {
                IbusCommand::HideLookupTable => {
                    Self::hide_lookup_table(emitter).await?;
                }
                IbusCommand::HidePreedit => {
                    Self::hide_preedit_text(emitter).await?;
                }
                IbusCommand::UpdatePreedit { text, cursor } => {
                    let ibus_text = encode_ibus_text(&text, !text.is_empty())
                        .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
                    let visible = !text.is_empty();
                    Self::update_preedit_text(emitter, ibus_text, cursor, visible).await?;
                }
                IbusCommand::CommitText(text) => {
                    let ibus_text = encode_ibus_text(&text, false)
                        .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
                    Self::commit_text(emitter, ibus_text).await?;
                }
                IbusCommand::UpdateLookupTable { candidates, cursor } => {
                    let table = encode_ibus_lookup_table(&candidates, cursor)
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
        let (consumed, cmds) = {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| zbus::fdo::Error::Failed("engine lock poisoned".into()))?;
            guard.process_key(keyval, keycode, state)
        };
        Self::emit_commands(&emitter, cmds).await?;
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

    async fn focus_in(&self) -> zbus::fdo::Result<()> {
        if let Ok(mut guard) = self.state.lock() {
            guard.sync_config();
        }
        Ok(())
    }

    async fn focus_out(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let cmds = {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| zbus::fdo::Error::Failed("engine lock poisoned".into()))?;
            guard.reset_or_focus_out()
        };
        Self::emit_commands(&emitter, cmds).await
    }

    async fn reset(
        &self,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let cmds = {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| zbus::fdo::Error::Failed("engine lock poisoned".into()))?;
            guard.reset_or_focus_out()
        };
        Self::emit_commands(&emitter, cmds).await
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
        let cmds = {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| zbus::fdo::Error::Failed("engine lock poisoned".into()))?;
            guard.reset_or_focus_out()
        };
        Self::emit_commands(&emitter, cmds).await
    }

    async fn candidate_clicked(
        &self,
        index: u32,
        _button: u32,
        _state: u32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let cmds = {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| zbus::fdo::Error::Failed("engine lock poisoned".into()))?;
            guard.candidate_clicked(index)
        };
        Self::emit_commands(&emitter, cmds).await
    }

    async fn property_activate(
        &self,
        prop_name: &str,
        _prop_state: u32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let layout = match prop_name {
            "layout.phonetic" => Some(LayoutKind::Phonetic),
            "layout.probhat" => Some(LayoutKind::Probhat),
            "layout.jatiya" => Some(LayoutKind::Jatiya),
            _ => None,
        };
        if let Some(layout) = layout {
            let cmds = {
                let mut guard = self
                    .state
                    .lock()
                    .map_err(|_| zbus::fdo::Error::Failed("engine lock poisoned".into()))?;
                guard.set_layout(layout)
            };
            Self::emit_commands(&emitter, cmds).await?;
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
}

/// `org.freedesktop.IBus.Factory` interface that creates `BanglaIbusEngine` instances on demand.
pub struct BanglaIbusFactory {
    next_id: AtomicU64,
}

impl BanglaIbusFactory {
    pub fn new() -> Self {
        Self {
            next_id: AtomicU64::new(1),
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
        let engine = BanglaIbusEngine::new();
        if engine_name.contains("probhat") {
            if let Ok(mut guard) = engine.state.lock() {
                guard.pin_layout(LayoutKind::Probhat);
            }
        } else if engine_name.contains("jatiya") {
            if let Ok(mut guard) = engine.state.lock() {
                guard.pin_layout(LayoutKind::Jatiya);
            }
        }
        let path = OwnedObjectPath::try_from(path_str)
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        server
            .at(path.clone(), engine)
            .await
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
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
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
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
        assert!(cmds_after.is_empty(), "idempotent reset should not spam D-Bus");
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
    }
}

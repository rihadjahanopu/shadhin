//! Pure-Rust state machine & Wayland protocol translation for `bangla-wayland`.
//!
//! Handles:
//! - Double-buffered `zwp_input_method_v2` `activate` / `deactivate` / `done` transitions
//! - Exact compositor `done` serial counting (required for `zwp_input_method_v2::commit(serial)`)
//! - GTK4 `text-input-v3` preedit/surrounding-text quirk mitigation (explicit clear + reset on deactivate)
//! - Forwarding unconsumed key presses/releases via `zwp_virtual_keyboard_v1` while dropping
//!   matched releases of IME-consumed keys

pub mod keymap;

use std::collections::HashSet;
use std::time::{Duration, Instant};

use bangla_core::{
    ConfigRevision, Engine, EngineAction, VoiceIpcFrame, VoiceIpcOp, VoiceIpcSubscriber,
};

const WAYLAND_CONFIG_POLL_DEBOUNCE: Duration = Duration::from_millis(250);

use crate::keymap::evdev_to_key_event;

/// Protocol output emitted by `WaylandImeState` after processing compositor events or keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WaylandCommand {
    /// Set preedit string with byte cursor range (`0, 0` clears preedit).
    SetPreedit {
        text: String,
        cursor_begin: i32,
        cursor_end: i32,
    },
    /// Commit finalized UTF-8 text to the focused application.
    CommitString(String),
    /// Atomically apply queued `set_preedit_string` / `commit_string` requests with `done` serial.
    CommitState(u32),
    /// Forward an unconsumed key event via `zwp_virtual_keyboard_v1`.
    ForwardVirtualKey { time: u32, key: u32, pressed: bool },
    /// Delete committed UTF-8 bytes before cursor (`zwp_input_method_v2::delete_surrounding_text`).
    DeleteSurroundingBytes(u32),
    /// Update active popup visibility / candidate list.
    UpdateCandidates {
        candidates: Vec<String>,
        selected: usize,
    },
}

/// Deterministic `zwp_input_method_v2` protocol state machine.
#[derive(Debug)]
pub struct WaylandImeState {
    engine: Engine,
    last_config_rev: Option<ConfigRevision>,
    last_config_check: Option<Instant>,
    active: bool,
    pending_active: Option<bool>,
    surrounding_supported: bool,
    pending_surrounding_seen: bool,
    secure_input: bool,
    pending_secure_input: bool,
    focus_epoch: u64,
    done_serial: u32,
    mods_depressed: u32,
    mods_latched: u32,
    mods_locked: u32,
    preedit_visible: bool,
    candidates_visible: bool,
    /// Evdev keys whose Press was consumed by the IME, so matching Release is swallowed.
    consumed_keys: HashSet<u32>,
    last_voice_bytes: u32,
    last_voice_text: String,
    voice_sub: VoiceIpcSubscriber,
}

impl Default for WaylandImeState {
    fn default() -> Self {
        Self::new()
    }
}

impl WaylandImeState {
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
            active: false,
            pending_active: None,
            surrounding_supported: false,
            pending_surrounding_seen: false,
            secure_input: false,
            pending_secure_input: false,
            focus_epoch: 0,
            done_serial: 0,
            mods_depressed: 0,
            mods_latched: 0,
            mods_locked: 0,
            preedit_visible: false,
            candidates_visible: false,
            consumed_keys: HashSet::new(),
            last_voice_bytes: 0,
            last_voice_text: String::new(),
            voice_sub: VoiceIpcSubscriber::new(),
        }
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn done_serial(&self) -> u32 {
        self.done_serial
    }

    pub fn surrounding_supported(&self) -> bool {
        self.surrounding_supported
    }

    pub fn on_activate(&mut self) {
        self.pending_active = Some(true);
        self.pending_surrounding_seen = false;
        self.pending_secure_input = false;
    }

    pub fn on_deactivate(&mut self) {
        self.pending_active = Some(false);
        self.pending_secure_input = false;
    }

    pub fn on_surrounding_text(&mut self) {
        self.pending_surrounding_seen = true;
    }

    /// Double-buffered `zwp_text_input_v3::content_purpose` (`8 = Password`, `9 = Pin`).
    pub fn on_content_type(&mut self, purpose_raw: u32) {
        self.pending_secure_input = matches!(purpose_raw, 8 | 9);
    }

    /// Commits double-buffered state on `zwp_input_method_v2::done` and increments `done_serial`.
    pub fn on_done(&mut self) -> Vec<WaylandCommand> {
        self.done_serial = self.done_serial.wrapping_add(1);
        let mut cmds = Vec::new();

        if let Some(next_active) = self.pending_active.take() {
            let was_active = self.active;
            self.active = next_active;
            if next_active {
                self.focus_epoch = self.focus_epoch.saturating_add(1);
                self.surrounding_supported = self.pending_surrounding_seen;
                self.secure_input = self.pending_secure_input;
                self.voice_sub.sync_baseline();
                self.last_config_check = Some(Instant::now());
                let _ = self
                    .engine
                    .reload_default_config_if_revision_changed(&mut self.last_config_rev);
            } else {
                self.secure_input = false;
            }
            if was_active && !next_active {
                self.engine.reset();
                self.consumed_keys.clear();
                if self.preedit_visible {
                    self.preedit_visible = false;
                    cmds.push(WaylandCommand::SetPreedit {
                        text: String::new(),
                        cursor_begin: 0,
                        cursor_end: 0,
                    });
                    cmds.push(WaylandCommand::CommitState(self.done_serial));
                }
                cmds.push(WaylandCommand::UpdateCandidates {
                    candidates: Vec::new(),
                    selected: 0,
                });
            }
        }
        cmds
    }

    pub fn on_unavailable(&mut self) -> Vec<WaylandCommand> {
        self.active = false;
        self.pending_active = None;
        self.engine.reset();
        self.consumed_keys.clear();
        self.preedit_visible = false;
        self.candidates_visible = false;
        vec![WaylandCommand::UpdateCandidates {
            candidates: Vec::new(),
            selected: 0,
        }]
    }

    pub fn on_modifiers(&mut self, depressed: u32, latched: u32, locked: u32) {
        self.mods_depressed = depressed;
        self.mods_latched = latched;
        self.mods_locked = locked;
    }

    /// Processes a grabbed hardware key event.
    pub fn on_key(&mut self, time: u32, key: u32, pressed: bool) -> Vec<WaylandCommand> {
        if !pressed {
            if self.consumed_keys.remove(&key) {
                return Vec::new();
            }
            return vec![WaylandCommand::ForwardVirtualKey {
                time,
                key,
                pressed: false,
            }];
        }

        if !self.active || (self.secure_input && self.engine.config().respect_secure_fields) {
            return vec![WaylandCommand::ForwardVirtualKey {
                time,
                key,
                pressed: true,
            }];
        }

        if !self.engine.is_composing() {
            let now = Instant::now();
            if self
                .last_config_check
                .is_none_or(|prev| now.duration_since(prev) >= WAYLAND_CONFIG_POLL_DEBOUNCE)
            {
                self.last_config_check = Some(now);
                let _ = self
                    .engine
                    .reload_default_config_if_revision_changed(&mut self.last_config_rev);
            }
        }

        let mods = crate::keymap::xkb_mods_to_modifiers(
            self.mods_depressed,
            self.mods_latched,
            self.mods_locked,
        );

        let Some(ev) = evdev_to_key_event(
            key,
            self.mods_depressed,
            self.mods_latched,
            self.mods_locked,
            true,
        ) else {
            return vec![WaylandCommand::ForwardVirtualKey {
                time,
                key,
                pressed: true,
            }];
        };

        if let Some(cmd) = self.engine.match_host_command(ev.code, ev.ascii, mods) {
            self.voice_sub.request_command(cmd);
            self.consumed_keys.insert(key);
            return Vec::new();
        }

        let action = self.engine.process_key(ev);
        if !action.consume {
            let mut cmds = Vec::new();
            if self.candidates_visible || !action.candidates.is_empty() {
                self.candidates_visible = !action.candidates.is_empty();
                cmds.push(WaylandCommand::UpdateCandidates {
                    candidates: action.candidates,
                    selected: action.selected_candidate,
                });
            }
            cmds.push(WaylandCommand::ForwardVirtualKey {
                time,
                key,
                pressed: true,
            });
            return cmds;
        }

        self.consumed_keys.insert(key);
        self.commands_from_action(&action)
    }

    fn commands_from_action(&mut self, action: &EngineAction) -> Vec<WaylandCommand> {
        let mut cmds = Vec::new();

        // Clear any existing preedit before committing, then set new preedit (if any),
        // and apply atomically with `done_serial`.
        if self.preedit_visible && !action.commit.is_empty() {
            cmds.push(WaylandCommand::SetPreedit {
                text: String::new(),
                cursor_begin: 0,
                cursor_end: 0,
            });
            self.preedit_visible = false;
        }

        if !action.commit.is_empty() {
            cmds.push(WaylandCommand::CommitString(action.commit.clone()));
        }

        if action.preedit.is_empty() {
            if self.preedit_visible {
                self.preedit_visible = false;
                cmds.push(WaylandCommand::SetPreedit {
                    text: String::new(),
                    cursor_begin: 0,
                    cursor_end: 0,
                });
            }
        } else {
            self.preedit_visible = true;
            let byte_pos = char_to_byte_idx(&action.preedit, action.cursor_chars);
            cmds.push(WaylandCommand::SetPreedit {
                text: action.preedit.clone(),
                cursor_begin: byte_pos,
                cursor_end: byte_pos,
            });
        }

        cmds.push(WaylandCommand::CommitState(self.done_serial));
        self.candidates_visible = !action.candidates.is_empty();
        cmds.push(WaylandCommand::UpdateCandidates {
            candidates: action.candidates.clone(),
            selected: action.selected_candidate,
        });
        cmds
    }

    /// Drains unseen Voice IPC events non-blockingly when compositor input method is active.
    pub fn poll_voice_commands(&mut self) -> Vec<WaylandCommand> {
        if !self.active {
            return Vec::new();
        }
        let frames = self.voice_sub.poll_events();
        let mut cmds = Vec::new();
        for frame in &frames {
            cmds.extend(self.apply_voice_frame(frame));
        }
        cmds
    }

    /// Translates a `VoiceIpcFrame` into atomic `zwp_input_method_v2` commands + `CommitState`.
    pub fn apply_voice_frame(&mut self, frame: &VoiceIpcFrame) -> Vec<WaylandCommand> {
        let mut cmds = Vec::new();
        match frame.op {
            VoiceIpcOp::Preedit => {
                if frame.text.is_empty() {
                    if self.preedit_visible {
                        self.preedit_visible = false;
                        cmds.push(WaylandCommand::SetPreedit {
                            text: String::new(),
                            cursor_begin: 0,
                            cursor_end: 0,
                        });
                    }
                } else {
                    self.preedit_visible = true;
                    let bytes = frame.text.len() as i32;
                    cmds.push(WaylandCommand::SetPreedit {
                        text: frame.text.clone(),
                        cursor_begin: bytes,
                        cursor_end: bytes,
                    });
                }
            }
            VoiceIpcOp::ClearPreedit => {
                if self.preedit_visible {
                    self.preedit_visible = false;
                    cmds.push(WaylandCommand::SetPreedit {
                        text: String::new(),
                        cursor_begin: 0,
                        cursor_end: 0,
                    });
                }
            }
            VoiceIpcOp::Commit => {
                if self.preedit_visible {
                    self.preedit_visible = false;
                    cmds.push(WaylandCommand::SetPreedit {
                        text: String::new(),
                        cursor_begin: 0,
                        cursor_end: 0,
                    });
                }
                if !frame.text.is_empty() {
                    self.last_voice_bytes = frame.text.len() as u32;
                    self.last_voice_text = frame.text.clone();
                    cmds.push(WaylandCommand::CommitString(frame.text.clone()));
                }
            }
            VoiceIpcOp::UndoLast => {
                if self.preedit_visible {
                    self.preedit_visible = false;
                    cmds.push(WaylandCommand::SetPreedit {
                        text: String::new(),
                        cursor_begin: 0,
                        cursor_end: 0,
                    });
                }
                if self.surrounding_supported && self.last_voice_bytes > 0 {
                    let n = self.last_voice_bytes;
                    self.last_voice_bytes = 0;
                    self.last_voice_text.clear();
                    cmds.push(WaylandCommand::DeleteSurroundingBytes(n));
                }
            }
            VoiceIpcOp::DeletePrevWord => {
                if self.preedit_visible {
                    self.preedit_visible = false;
                    cmds.push(WaylandCommand::SetPreedit {
                        text: String::new(),
                        cursor_begin: 0,
                        cursor_end: 0,
                    });
                }
                if self.surrounding_supported && !self.last_voice_text.is_empty() {
                    let trimmed = self.last_voice_text.trim_end_matches(' ');
                    let cut_idx = trimmed
                        .rfind(|c: char| matches!(c, ' ' | '\t' | '\n' | '\r'))
                        .map_or(0, |i| i + 1);
                    let del_bytes = (self.last_voice_text.len() - cut_idx) as u32;
                    self.last_voice_text.truncate(cut_idx);
                    self.last_voice_bytes = self.last_voice_text.len() as u32;
                    if del_bytes > 0 {
                        cmds.push(WaylandCommand::DeleteSurroundingBytes(del_bytes));
                    }
                }
            }
            VoiceIpcOp::DeleteLine => {
                if self.preedit_visible {
                    self.preedit_visible = false;
                    cmds.push(WaylandCommand::SetPreedit {
                        text: String::new(),
                        cursor_begin: 0,
                        cursor_end: 0,
                    });
                }
                if self.surrounding_supported && !self.last_voice_text.is_empty() {
                    let cut_idx = self
                        .last_voice_text
                        .rfind(|c: char| matches!(c, '\n' | '\r'))
                        .map_or(0, |i| i + 1);
                    let del_bytes = (self.last_voice_text.len() - cut_idx) as u32;
                    self.last_voice_text.truncate(cut_idx);
                    self.last_voice_bytes = self.last_voice_text.len() as u32;
                    if del_bytes > 0 {
                        cmds.push(WaylandCommand::DeleteSurroundingBytes(del_bytes));
                    }
                }
            }
        }
        if !cmds.is_empty() {
            cmds.push(WaylandCommand::CommitState(self.done_serial));
        }
        cmds
    }
}

fn char_to_byte_idx(s: &str, char_idx: usize) -> i32 {
    let byte_idx = s
        .char_indices()
        .nth(char_idx)
        .map(|(i, _)| i)
        .unwrap_or(s.len());
    byte_idx as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wayland_password_and_pin_content_purpose_forward_keys_verbatim() {
        let mut state = WaylandImeState::new();
        state.on_activate();
        state.on_content_type(8); // zwp_text_input_v3::content_purpose::password
        let _ = state.on_done();
        let cmds = state.on_key(10, 30, true); // evdev 'a'
        assert!(matches!(
            cmds.as_slice(),
            [WaylandCommand::ForwardVirtualKey {
                key: 30,
                pressed: true,
                ..
            }]
        ));
        state.on_activate();
        state.on_content_type(0); // normal
        let _ = state.on_done();
        let normal_cmds = state.on_key(20, 30, true);
        assert!(!normal_cmds
            .iter()
            .any(|c| matches!(c, WaylandCommand::ForwardVirtualKey { .. })));
    }

    #[test]
    fn serial_increments_and_deactivate_clears_preedit() {
        let mut ime = WaylandImeState::new();
        ime.on_activate();
        ime.on_surrounding_text();
        assert!(!ime.is_active(), "double-buffered: inactive until done");
        ime.on_done();
        assert!(ime.is_active());
        assert_eq!(ime.done_serial(), 1);
        assert!(ime.surrounding_supported());

        // Type 'k' (evdev 37)
        let cmds = ime.on_key(10, 37, true);
        assert!(cmds
            .iter()
            .any(|c| matches!(c, WaylandCommand::SetPreedit { text, .. } if text == "ক")));
        assert!(cmds.contains(&WaylandCommand::CommitState(1)));

        // Release 'k' must be swallowed, not forwarded via virtual keyboard.
        assert!(ime.on_key(11, 37, false).is_empty());

        // Deactivate mid-composition must clear preedit and increment serial cleanly.
        ime.on_deactivate();
        let deactivate_cmds = ime.on_done();
        assert!(!ime.is_active());
        assert_eq!(ime.done_serial(), 2);
        assert!(deactivate_cmds.contains(&WaylandCommand::SetPreedit {
            text: String::new(),
            cursor_begin: 0,
            cursor_end: 0,
        }));
        assert!(deactivate_cmds.contains(&WaylandCommand::CommitState(2)));
    }

    #[test]
    fn unconsumed_space_or_inactive_key_forwards_to_virtual_keyboard() {
        let mut ime = WaylandImeState::new();
        ime.on_activate();
        ime.on_done();

        // Empty buffer + Space (evdev 57) -> unconsumed, forwarded via virtual keyboard
        let cmds = ime.on_key(20, 57, true);
        assert_eq!(
            cmds,
            vec![WaylandCommand::ForwardVirtualKey {
                time: 20,
                key: 57,
                pressed: true,
            }]
        );
        let rel_cmds = ime.on_key(25, 57, false);
        assert_eq!(
            rel_cmds,
            vec![WaylandCommand::ForwardVirtualKey {
                time: 25,
                key: 57,
                pressed: false,
            }]
        );
    }

    #[test]
    fn atomic_preedit_clear_precedes_commit_on_space() {
        let mut ime = WaylandImeState::new();
        ime.on_activate();
        ime.on_done();

        ime.on_key(1, 30, true); // 'a'
        ime.on_key(2, 50, true); // 'm'
        ime.on_key(3, 30, true); // 'a'
        ime.on_key(4, 19, true); // 'r'

        let cmds = ime.on_key(5, 57, true); // Space
        let clear_pos = cmds
            .iter()
            .position(|c| matches!(c, WaylandCommand::SetPreedit { text, .. } if text.is_empty()))
            .expect("clears preedit before commit");
        let commit_pos = cmds
            .iter()
            .position(|c| matches!(c, WaylandCommand::CommitString(_)))
            .expect("commits string");
        assert!(clear_pos < commit_pos);
    }

    #[test]
    fn voice_ipc_preedit_commit_and_undo_work_over_wayland() {
        let mut ime = WaylandImeState::new();
        ime.on_activate();
        ime.on_surrounding_text();
        ime.on_done();

        let pre = VoiceIpcFrame {
            seq: 1,
            utterance_id: 1,
            op: VoiceIpcOp::Preedit,
            confidence_bps: 9000,
            text: "বাংলা".to_owned(),
        };
        let pre_cmds = ime.apply_voice_frame(&pre);
        assert!(pre_cmds
            .iter()
            .any(|c| matches!(c, WaylandCommand::SetPreedit { text, .. } if text == "বাংলা")));
        assert!(pre_cmds
            .iter()
            .any(|c| matches!(c, WaylandCommand::CommitState(1))));

        let com = VoiceIpcFrame {
            seq: 2,
            utterance_id: 1,
            op: VoiceIpcOp::Commit,
            confidence_bps: 9600,
            text: "বাংলা।".to_owned(),
        };
        let com_cmds = ime.apply_voice_frame(&com);
        let clear_pos = com_cmds
            .iter()
            .position(|c| matches!(c, WaylandCommand::SetPreedit { text, .. } if text.is_empty()))
            .expect("clear preedit before commit");
        let commit_pos = com_cmds
            .iter()
            .position(|c| matches!(c, WaylandCommand::CommitString(t) if t == "বাংলা।"))
            .expect("commit string");
        assert!(clear_pos < commit_pos);

        let undo = VoiceIpcFrame {
            seq: 3,
            utterance_id: 1,
            op: VoiceIpcOp::UndoLast,
            confidence_bps: 10_000,
            text: String::new(),
        };
        let undo_cmds = ime.apply_voice_frame(&undo);
        assert!(undo_cmds.contains(&WaylandCommand::DeleteSurroundingBytes("বাংলা।".len() as u32)));
    }

    #[test]
    fn next_word_standby_emits_candidates_and_clears_on_enter() {
        let mut ime = WaylandImeState::new();
        ime.on_activate();
        ime.on_done();

        ime.on_key(1, 30, true); // 'a'
        ime.on_key(2, 50, true); // 'm'
        ime.on_key(3, 23, true); // 'i'
        let sp_cmds = ime.on_key(4, 57, true); // Space
        assert!(sp_cmds.iter().any(|c| matches!(
            c,
            WaylandCommand::UpdateCandidates { candidates, .. } if !candidates.is_empty()
        )));

        let enter_cmds = ime.on_key(5, 28, true); // Enter in standby
        assert!(enter_cmds.iter().any(|c| matches!(
            c,
            WaylandCommand::UpdateCandidates { candidates, .. } if candidates.is_empty()
        )));
        assert!(enter_cmds.iter().any(|c| matches!(
            c,
            WaylandCommand::ForwardVirtualKey {
                key: 28,
                pressed: true,
                ..
            }
        )));
    }

    #[test]
    fn f12_toggles_english_passthrough_to_bangla() {
        let mut ime = WaylandImeState::new();
        ime.on_activate();
        ime.on_done();
        ime.engine.apply_config(&bangla_core::AppConfig::default());
        ime.engine.set_bangla_mode(false);

        let en = ime.on_key(1, 37, true); // 'k' in English pass-through
        assert!(en.iter().any(|c| matches!(
            c,
            WaylandCommand::ForwardVirtualKey {
                key: 37,
                pressed: true,
                ..
            }
        )));

        let f12 = ime.on_key(2, 88, true); // KEY_F12
        assert!(!f12
            .iter()
            .any(|c| matches!(c, WaylandCommand::ForwardVirtualKey { .. })));
        assert!(ime.engine.bangla_mode());

        let bn = ime.on_key(3, 37, true); // 'k' in Bangla mode
        assert!(bn
            .iter()
            .any(|c| matches!(c, WaylandCommand::SetPreedit { text, .. } if text == "ক")));

        // Shift+F7 (evdev 65 with Shift mask 1) forwards rather than triggering F7 voice hotkey.
        ime.on_modifiers(1, 0, 0);
        let shift_f7 = ime.on_key(4, 65, true);
        assert!(shift_f7.iter().any(|c| matches!(
            c,
            WaylandCommand::ForwardVirtualKey {
                key: 65,
                pressed: true,
                ..
            }
        )));

        // Ctrl+Alt+E intercepts and triggers Emoji Picker host command even in English mode.
        ime.engine.set_bangla_mode(false);
        ime.on_modifiers(
            crate::keymap::XKB_MOD_CTRL | crate::keymap::XKB_MOD_ALT,
            0,
            0,
        );
        let emoji_cmd = ime.on_key(5, 18, true); // KEY_E
        assert!(emoji_cmd.is_empty());
        assert!(ime.on_key(5, 18, false).is_empty());
    }
}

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
use std::time::SystemTime;

use bangla_core::{Engine, EngineAction};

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
    ForwardVirtualKey {
        time: u32,
        key: u32,
        pressed: bool,
    },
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
    last_config_mtime: Option<SystemTime>,
    active: bool,
    pending_active: Option<bool>,
    surrounding_supported: bool,
    pending_surrounding_seen: bool,
    done_serial: u32,
    mods_depressed: u32,
    mods_latched: u32,
    mods_locked: u32,
    preedit_visible: bool,
    /// Evdev keys whose Press was consumed by the IME, so matching Release is swallowed.
    consumed_keys: HashSet<u32>,
}

impl Default for WaylandImeState {
    fn default() -> Self {
        Self::new()
    }
}

impl WaylandImeState {
    pub fn new() -> Self {
        let mut engine = Engine::new();
        let mut last_config_mtime = None;
        engine.reload_default_config_if_changed(&mut last_config_mtime);
        Self {
            engine,
            last_config_mtime,
            active: false,
            pending_active: None,
            surrounding_supported: false,
            pending_surrounding_seen: false,
            done_serial: 0,
            mods_depressed: 0,
            mods_latched: 0,
            mods_locked: 0,
            preedit_visible: false,
            consumed_keys: HashSet::new(),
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
    }

    pub fn on_deactivate(&mut self) {
        self.pending_active = Some(false);
    }

    pub fn on_surrounding_text(&mut self) {
        self.pending_surrounding_seen = true;
    }

    /// Commits double-buffered state on `zwp_input_method_v2::done` and increments `done_serial`.
    pub fn on_done(&mut self) -> Vec<WaylandCommand> {
        self.done_serial = self.done_serial.wrapping_add(1);
        let mut cmds = Vec::new();

        if let Some(next_active) = self.pending_active.take() {
            let was_active = self.active;
            self.active = next_active;
            if next_active {
                self.surrounding_supported = self.pending_surrounding_seen;
                self.engine
                    .reload_default_config_if_changed(&mut self.last_config_mtime);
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

        if !self.active {
            return vec![WaylandCommand::ForwardVirtualKey {
                time,
                key,
                pressed: true,
            }];
        }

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

        let action = self.engine.process_key(ev);
        if !action.consume {
            return vec![WaylandCommand::ForwardVirtualKey {
                time,
                key,
                pressed: true,
            }];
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
        cmds.push(WaylandCommand::UpdateCandidates {
            candidates: action.candidates.clone(),
            selected: action.selected_candidate,
        });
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
        assert!(cmds.iter().any(|c| matches!(c, WaylandCommand::SetPreedit { text, .. } if text == "ক")));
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
}

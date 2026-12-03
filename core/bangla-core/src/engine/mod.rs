use std::collections::VecDeque;
use std::path::Path;
use std::sync::Arc;

use bitflags::bitflags;

use crate::dict::Dict;
use crate::error::BanglaError;
use crate::layout::{map_fixed_ascii, LayoutKind};
use crate::phonetic::PhoneticTransliterator;

/// Maximum phonetic raw ASCII buffer length before forcing a commit to prevent unbounded state.
pub const MAX_RAW_BUFFER_LEN: usize = 64;

/// Maximum number of candidates exposed per composition state.
pub const MAX_CANDIDATES: usize = 9;

/// Bounded per-session count of explicitly preferred candidate overrides.
pub const MAX_RECENT_PICKS: usize = 64;

bitflags! {
    /// Keyboard modifier flags normalized across X11, Wayland, Windows, and macOS.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub struct Modifiers: u32 {
        const SHIFT = 1 << 0;
        const CTRL  = 1 << 1;
        const ALT   = 1 << 2;
        const SUPER = 1 << 3;
    }
}

/// Platform-independent logical key codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum KeyCode {
    Char = 0,
    Backspace = 1,
    Enter = 2,
    Space = 3,
    Escape = 4,
    Tab = 5,
    Up = 6,
    Down = 7,
    Left = 8,
    Right = 9,
    PageUp = 10,
    PageDown = 11,
    Unknown = 255,
}

impl KeyCode {
    pub fn from_u32(val: u32) -> Self {
        match val {
            0 => Self::Char,
            1 => Self::Backspace,
            2 => Self::Enter,
            3 => Self::Space,
            4 => Self::Escape,
            5 => Self::Tab,
            6 => Self::Up,
            7 => Self::Down,
            8 => Self::Left,
            9 => Self::Right,
            10 => Self::PageUp,
            11 => Self::PageDown,
            _ => Self::Unknown,
        }
    }
}

/// Normalized input event passed from platform frontends to `Engine`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyEvent {
    pub code: KeyCode,
    pub ascii: u8,
    pub modifiers: Modifiers,
    pub is_press: bool,
}

/// Engine configuration options.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineConfig {
    pub layout: LayoutKind,
    pub max_candidates: usize,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            layout: LayoutKind::Phonetic,
            max_candidates: MAX_CANDIDATES,
        }
    }
}

/// Resulting UI/text mutation produced for a single `KeyEvent`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EngineAction {
    pub consume: bool,
    pub preedit: String,
    pub commit: String,
    pub candidates: Vec<String>,
    pub selected_candidate: usize,
    pub cursor_chars: usize,
}

/// Stateful Bengali IME session.
#[derive(Debug)]
pub struct Engine {
    dict: Arc<Dict>,
    transliterator: PhoneticTransliterator,
    config: EngineConfig,
    raw_buffer: String,
    preedit: String,
    candidates: Vec<String>,
    selected_candidate: usize,
    recent_picks: VecDeque<String>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    /// Creates an engine using the built-in offline seed FST dictionary.
    pub fn new() -> Self {
        Self::with_dict(Arc::new(Dict::embedded()), EngineConfig::default())
    }

    /// Creates an engine using an explicit memory-mapped `.fst` dictionary file.
    pub fn with_dict_path(path: &Path) -> Result<Self, BanglaError> {
        let dict = Arc::new(Dict::from_mmap_path(path)?);
        Ok(Self::with_dict(dict, EngineConfig::default()))
    }

    /// Creates an engine sharing an existing dictionary handle.
    pub fn with_dict(dict: Arc<Dict>, config: EngineConfig) -> Self {
        Self {
            dict,
            transliterator: PhoneticTransliterator,
            config,
            raw_buffer: String::with_capacity(MAX_RAW_BUFFER_LEN),
            preedit: String::new(),
            candidates: Vec::new(),
            selected_candidate: 0,
            recent_picks: VecDeque::with_capacity(MAX_RECENT_PICKS),
        }
    }

    pub fn layout(&self) -> LayoutKind {
        self.config.layout
    }

    pub fn set_layout(&mut self, layout: LayoutKind) {
        if self.config.layout != layout {
            self.reset();
            self.config.layout = layout;
        }
    }

    pub fn is_composing(&self) -> bool {
        !self.raw_buffer.is_empty()
    }

    pub fn raw_buffer(&self) -> &str {
        &self.raw_buffer
    }

    pub fn preedit(&self) -> &str {
        &self.preedit
    }

    pub fn candidates(&self) -> &[String] {
        &self.candidates
    }

    pub fn selected_candidate(&self) -> usize {
        self.selected_candidate
    }

    /// Clears active composition without committing text.
    pub fn reset(&mut self) -> EngineAction {
        self.raw_buffer.clear();
        self.preedit.clear();
        self.candidates.clear();
        self.selected_candidate = 0;
        EngineAction::default()
    }

    /// Flushes the currently active composition as committed text (e.g. on FocusOut).
    pub fn commit_preedit(&mut self) -> EngineAction {
        if self.raw_buffer.is_empty() {
            return EngineAction::default();
        }
        let commit = self.selected_text().to_owned();
        if self.selected_candidate > 0 {
            self.record_recent_pick(&commit);
        }
        self.raw_buffer.clear();
        self.preedit.clear();
        self.candidates.clear();
        self.selected_candidate = 0;
        EngineAction {
            consume: true,
            commit,
            ..EngineAction::default()
        }
    }

    /// Selects a candidate by zero-based index and commits it immediately.
    pub fn select_candidate(&mut self, index: usize) -> Option<EngineAction> {
        let chosen = self.candidates.get(index)?.clone();
        if index > 0 {
            self.record_recent_pick(&chosen);
        }
        self.raw_buffer.clear();
        self.preedit.clear();
        self.candidates.clear();
        self.selected_candidate = 0;
        Some(EngineAction {
            consume: true,
            commit: chosen,
            ..EngineAction::default()
        })
    }

    /// Processes a single normalized key event.
    pub fn process_key(&mut self, ev: KeyEvent) -> EngineAction {
        if !ev.is_press {
            return EngineAction {
                consume: false,
                preedit: self.preedit.clone(),
                candidates: self.candidates.clone(),
                selected_candidate: self.selected_candidate,
                cursor_chars: self.preedit.chars().count(),
                commit: String::new(),
            };
        }

        // Never intercept Ctrl/Alt/Super shortcuts so application hotkeys remain intact.
        if ev
            .modifiers
            .intersects(Modifiers::CTRL | Modifiers::ALT | Modifiers::SUPER)
        {
            // Allow Alt+1..=9 candidate selection while composing.
            if ev.modifiers == Modifiers::ALT && self.is_composing() && (b'1'..=b'9').contains(&ev.ascii) {
                let idx = (ev.ascii - b'1') as usize;
                if let Some(action) = self.select_candidate(idx) {
                    return action;
                }
            }
            return self.current_unconsumed_action();
        }

        if self.config.layout != LayoutKind::Phonetic {
            return self.process_fixed_layout(ev);
        }

        match ev.code {
            KeyCode::Backspace => {
                if self.raw_buffer.is_empty() {
                    return EngineAction::default();
                }
                self.raw_buffer.pop();
                self.recompute_phonetic();
                EngineAction {
                    consume: true,
                    preedit: self.preedit.clone(),
                    commit: String::new(),
                    candidates: self.candidates.clone(),
                    selected_candidate: self.selected_candidate,
                    cursor_chars: self.preedit.chars().count(),
                }
            }
            KeyCode::Escape => {
                if self.raw_buffer.is_empty() {
                    return EngineAction::default();
                }
                let mut action = self.reset();
                action.consume = true;
                action
            }
            KeyCode::Enter => {
                if self.raw_buffer.is_empty() {
                    return EngineAction::default();
                }
                self.commit_preedit()
            }
            KeyCode::Space => {
                if self.raw_buffer.is_empty() {
                    return EngineAction::default();
                }
                let chosen = self.selected_text().to_owned();
                if self.selected_candidate > 0 {
                    self.record_recent_pick(&chosen);
                }
                let mut commit = chosen;
                commit.push(' ');
                self.reset();
                EngineAction {
                    consume: true,
                    commit,
                    ..EngineAction::default()
                }
            }
            KeyCode::Down | KeyCode::Tab => {
                if self.candidates.is_empty() {
                    return self.current_unconsumed_action();
                }
                self.selected_candidate = (self.selected_candidate + 1) % self.candidates.len();
                self.preedit = self.selected_text().to_owned();
                EngineAction {
                    consume: true,
                    preedit: self.preedit.clone(),
                    commit: String::new(),
                    candidates: self.candidates.clone(),
                    selected_candidate: self.selected_candidate,
                    cursor_chars: self.preedit.chars().count(),
                }
            }
            KeyCode::Up => {
                if self.candidates.is_empty() {
                    return self.current_unconsumed_action();
                }
                self.selected_candidate = if self.selected_candidate == 0 {
                    self.candidates.len() - 1
                } else {
                    self.selected_candidate - 1
                };
                self.preedit = self.selected_text().to_owned();
                EngineAction {
                    consume: true,
                    preedit: self.preedit.clone(),
                    commit: String::new(),
                    candidates: self.candidates.clone(),
                    selected_candidate: self.selected_candidate,
                    cursor_chars: self.preedit.chars().count(),
                }
            }
            KeyCode::Char => self.process_phonetic_ascii(ev.ascii),
            _ => self.current_unconsumed_action(),
        }
    }

    fn process_fixed_layout(&mut self, ev: KeyEvent) -> EngineAction {
        if ev.code != KeyCode::Char {
            return EngineAction::default();
        }
        let ch = ev.ascii as char;
        if let Some(mapped) = map_fixed_ascii(self.config.layout, ch) {
            EngineAction {
                consume: true,
                commit: mapped.to_owned(),
                ..EngineAction::default()
            }
        } else {
            EngineAction::default()
        }
    }

    fn process_phonetic_ascii(&mut self, ascii: u8) -> EngineAction {
        let ch = ascii as char;
        if is_phonetic_composition_char(ch) {
            let mut auto_commit = String::new();
            if self.raw_buffer.len() >= MAX_RAW_BUFFER_LEN {
                auto_commit = self.selected_text().to_owned();
                self.raw_buffer.clear();
            }
            self.raw_buffer.push(ch);
            self.recompute_phonetic();
            return EngineAction {
                consume: true,
                preedit: self.preedit.clone(),
                commit: auto_commit,
                candidates: self.candidates.clone(),
                selected_candidate: self.selected_candidate,
                cursor_chars: self.preedit.chars().count(),
            };
        }

        // Period (`।` or `.`) and punctuation handling:
        if ch == '.' {
            if self.raw_buffer.is_empty() {
                return EngineAction {
                    consume: true,
                    commit: "।".to_owned(),
                    ..EngineAction::default()
                };
            }
            let mut commit = self.selected_text().to_owned();
            commit.push('।');
            self.reset();
            return EngineAction {
                consume: true,
                commit,
                ..EngineAction::default()
            };
        }

        // Single `,` commits active composition + `,`, unless user types `,` after trailing `,` (`,,` = Hasanta).
        if ch == ',' {
            if self.raw_buffer.ends_with(',') {
                self.raw_buffer.push(',');
                self.recompute_phonetic();
                return EngineAction {
                    consume: true,
                    preedit: self.preedit.clone(),
                    candidates: self.candidates.clone(),
                    selected_candidate: self.selected_candidate,
                    cursor_chars: self.preedit.chars().count(),
                    commit: String::new(),
                };
            }
            if !self.raw_buffer.is_empty() {
                self.raw_buffer.push(',');
                self.recompute_phonetic();
                return EngineAction {
                    consume: true,
                    preedit: self.preedit.clone(),
                    candidates: self.candidates.clone(),
                    selected_candidate: self.selected_candidate,
                    cursor_chars: self.preedit.chars().count(),
                    commit: String::new(),
                };
            }
            return EngineAction::default();
        }

        if ch.is_ascii_punctuation() || ch == ' ' {
            if self.raw_buffer.is_empty() {
                return EngineAction::default();
            }
            let mut commit = self.selected_text().to_owned();
            commit.push(ch);
            self.reset();
            return EngineAction {
                consume: true,
                commit,
                ..EngineAction::default()
            };
        }

        self.current_unconsumed_action()
    }

    fn recompute_phonetic(&mut self) {
        if self.raw_buffer.is_empty() {
            self.preedit.clear();
            self.candidates.clear();
            self.selected_candidate = 0;
            return;
        }
        let max_cands = self.config.max_candidates.clamp(1, MAX_CANDIDATES);
        self.candidates = self
            .transliterator
            .candidates(&self.raw_buffer, &self.dict, max_cands);

        // Promote the most recently chosen session override (if any) among candidates.
        for recent in &self.recent_picks {
            if let Some(pos) = self.candidates.iter().position(|c| c == recent) {
                if pos > 0 {
                    let chosen = self.candidates.remove(pos);
                    self.candidates.insert(0, chosen);
                }
                break;
            }
        }

        self.selected_candidate = 0;
        self.preedit = self
            .candidates
            .first()
            .cloned()
            .unwrap_or_else(|| self.transliterator.transliterate(&self.raw_buffer));
    }

    fn record_recent_pick(&mut self, word: &str) {
        if word.is_empty() {
            return;
        }
        if let Some(pos) = self.recent_picks.iter().position(|w| w == word) {
            self.recent_picks.remove(pos);
        } else if self.recent_picks.len() >= MAX_RECENT_PICKS {
            self.recent_picks.pop_back();
        }
        self.recent_picks.push_front(word.to_owned());
    }

    fn selected_text(&self) -> &str {
        self.candidates
            .get(self.selected_candidate)
            .map(String::as_str)
            .unwrap_or(&self.preedit)
    }

    fn current_unconsumed_action(&self) -> EngineAction {
        EngineAction {
            consume: false,
            preedit: self.preedit.clone(),
            commit: String::new(),
            candidates: self.candidates.clone(),
            selected_candidate: self.selected_candidate,
            cursor_chars: self.preedit.chars().count(),
        }
    }
}

fn is_phonetic_composition_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '`' | '^' | ':' | '\'')
}

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use bitflags::bitflags;
use unicode_normalization::UnicodeNormalization;

use crate::config::{
    config_dir_mtime, config_dir_revision, default_config_dir, load_config_dir,
    migrate_legacy_config_if_needed, AppConfig, ConfigRevision, FixedLayoutOptions, HotkeyBinding,
    LinuxPreeditMode, LocaleVariant, NumeralMode, PhoneticOptions, MAX_AUTOCORRECT_RULES,
};
use crate::dict::{
    fold_bengali_key, BigramModel, Dict, BIGRAM_FILENAME, USER_OVERLAY_FST_FILENAME,
};
use crate::emoji::{lookup_entry_by_glyph, search_emojis, suggest_context_emojis, EmojiPrefs};
use crate::error::BanglaError;
use crate::layout::{map_fixed_ascii_with_options, LayoutKind};
use crate::phonetic::PhoneticTransliterator;
use crate::predict::{
    predict_next_words_with_model, rank_fixed_completions, rank_scored_phonetic_candidates,
    FixedGuessInput, ScoredGuessInput,
};
use crate::smart_cache::{current_unix_secs, SmartCache, SmartCacheStats, SMART_CACHE_FILENAME};
use crate::snippets::{expand_snippet_placeholders, to_ascii_digits};
use crate::syloti::{contains_syloti_nagri, SylotiTransliterator};
use crate::voice_ipc::{
    publish_live_ime_status_full, read_live_ime_status_full, VoiceInboundCommand,
};

/// Maximum phonetic raw ASCII buffer length before forcing a commit to prevent unbounded state.
pub const MAX_RAW_BUFFER_LEN: usize = 64;

/// Maximum number of candidates exposed per composition state.
pub const MAX_CANDIDATES: usize = 9;

/// Bounded per-session count of explicitly preferred candidate overrides.
pub const MAX_RECENT_PICKS: usize = 64;

/// Bounded per-session count of user-added custom vocabulary words.
pub const MAX_USER_WORDS: usize = 512;

/// Bounded per-session count of tracked word-to-word context bigrams.
pub const MAX_SESSION_BIGRAMS: usize = 256;

bitflags! {
    /// Keyboard modifier flags normalized across X11, Wayland, Windows, and macOS.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub struct Modifiers: u32 {
        const SHIFT  = 1 << 0;
        const CTRL   = 1 << 1;
        const ALT    = 1 << 2;
        const SUPER  = 1 << 3;
        const KEYPAD = 1 << 4;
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
    Function = 12,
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
            12 => Self::Function,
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
    pub phonetic: PhoneticOptions,
    pub fixed: FixedLayoutOptions,
    pub locale: LocaleVariant,
    pub enable_mode_hotkey: bool,
    pub mode_hotkey: HotkeyBinding,
    pub cycle_layout_hotkey: HotkeyBinding,
    pub toggle_topbar_hotkey: HotkeyBinding,
    pub layout_viewer_hotkey: HotkeyBinding,
    pub voice_hotkey: HotkeyBinding,
    pub emoji_picker_hotkey: HotkeyBinding,
    pub track_mode_per_window: bool,
    pub numeral_mode: NumeralMode,
    pub enabled_phonetic: bool,
    pub enabled_sylheti_phonetic: bool,
    pub enabled_probhat: bool,
    pub enabled_jatiya: bool,
    pub respect_secure_fields: bool,
    pub linux_preedit_mode: LinuxPreeditMode,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            layout: LayoutKind::Phonetic,
            max_candidates: MAX_CANDIDATES,
            phonetic: PhoneticOptions::default(),
            fixed: FixedLayoutOptions::default(),
            locale: LocaleVariant::BnBd,
            enable_mode_hotkey: true,
            mode_hotkey: HotkeyBinding::F12,
            cycle_layout_hotkey: HotkeyBinding::CtrlShiftL,
            toggle_topbar_hotkey: HotkeyBinding::F8,
            layout_viewer_hotkey: HotkeyBinding::F9,
            voice_hotkey: HotkeyBinding::F7,
            emoji_picker_hotkey: HotkeyBinding::CtrlAltE,
            track_mode_per_window: false,
            numeral_mode: NumeralMode::Bengali,
            enabled_phonetic: true,
            enabled_sylheti_phonetic: false,
            enabled_probhat: true,
            enabled_jatiya: true,
            respect_secure_fields: true,
            linux_preedit_mode: LinuxPreeditMode::Auto,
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

#[derive(Debug, Default)]
struct EngineScratch {
    stem_buf: String,
    lower_buf: String,
}

#[derive(Debug, Clone)]
struct LastCommitInfo {
    raw_ascii: String,
    committed: String,
    auto_replaced: bool,
    committed_at: u64,
}

/// Stateful Bengali IME session.
#[derive(Debug)]
pub struct Engine {
    dict: Arc<Dict>,
    syloti_dict: Option<Arc<Dict>>,
    bigram_model: Option<Arc<BigramModel>>,
    bigram_mtime: Option<SystemTime>,
    overlay_mtime: Option<SystemTime>,
    transliterator: PhoneticTransliterator,
    syloti_transliterator: SylotiTransliterator,
    config: EngineConfig,
    raw_buffer: String,
    preedit: String,
    candidates: Vec<String>,
    selected_candidate: usize,
    recent_picks: VecDeque<String>,
    user_dict: HashMap<String, u64>,
    autocorrect_rules: HashMap<String, String>,
    prev_committed_word: String,
    prev2_committed_word: String,
    session_bigrams: HashMap<(String, String), u64>,
    smart_cache: SmartCache,
    emoji_prefs: EmojiPrefs,
    shadow_fixed_word: String,
    standby_candidates: bool,
    standby_selected: bool,
    bangla_mode: bool,
    startup_mode_applied: bool,
    sync_live_ipc: bool,
    last_live_mode_seq: u64,
    pending_fixed_kar: Option<char>,
    pending_fixed_chandrabindu: bool,
    last_commit_info: Option<LastCommitInfo>,
    pending_correction_from: Option<(String, String, u64)>,
    scratch: EngineScratch,
}

impl Drop for Engine {
    fn drop(&mut self) {
        if self.config.phonetic.smart_cache_enabled {
            let _ = self.smart_cache.flush();
        }
    }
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
            syloti_dict: None,
            bigram_model: None,
            bigram_mtime: None,
            overlay_mtime: None,
            transliterator: PhoneticTransliterator,
            syloti_transliterator: SylotiTransliterator,
            config,
            raw_buffer: String::with_capacity(MAX_RAW_BUFFER_LEN),
            preedit: String::new(),
            candidates: Vec::new(),
            selected_candidate: 0,
            recent_picks: VecDeque::with_capacity(MAX_RECENT_PICKS),
            user_dict: HashMap::new(),
            autocorrect_rules: HashMap::new(),
            prev_committed_word: String::new(),
            prev2_committed_word: String::new(),
            session_bigrams: HashMap::new(),
            smart_cache: SmartCache::new(),
            emoji_prefs: EmojiPrefs::new(),
            shadow_fixed_word: String::new(),
            standby_candidates: false,
            standby_selected: false,
            bangla_mode: true,
            startup_mode_applied: false,
            sync_live_ipc: false,
            last_live_mode_seq: 0,
            pending_fixed_kar: None,
            pending_fixed_chandrabindu: false,
            last_commit_info: None,
            pending_correction_from: None,
            scratch: EngineScratch::default(),
        }
    }

    /// Creates an engine configured for OS IME adapters: starts in English pass-through
    /// (`AppConfig::default().start_bangla_mode == false`, pressing `F12` starts Bangla)
    /// when running in production, while keeping `true` in unit tests.
    pub fn with_os_adapter_defaults() -> Self {
        let mut engine = Self::new();
        engine.sync_startup_mode();
        engine
    }

    /// Loads per-user `config.ini` & binds live tray mode synchronization for OS adapters.
    pub fn sync_startup_mode(&mut self) {
        if cfg!(test) {
            self.bangla_mode = true;
            self.sync_live_ipc = false;
            return;
        }
        self.sync_live_ipc = true;
        crate::snippets::sync_unix_local_timezone_offset();
        migrate_legacy_config_if_needed();
        let cfg = default_config_dir()
            .map(|d| load_config_dir(&d))
            .unwrap_or_default();
        self.apply_config(&cfg);
        self.bangla_mode = cfg.start_bangla_mode;
        self.startup_mode_applied = true;
        if let Some((seq, mode, layout, numeral)) = read_live_ime_status_full() {
            self.last_live_mode_seq = seq;
            if !self.config.track_mode_per_window {
                self.bangla_mode = mode;
            }
            self.config.layout = layout;
            self.config.numeral_mode = numeral;
        } else {
            self.last_live_mode_seq = publish_live_ime_status_full(
                self.bangla_mode,
                self.config.layout,
                self.config.numeral_mode,
            );
        }
        if let Some(dir) = default_config_dir() {
            self.sync_overlay_from_dir(&dir);
            self.attach_cache_dir(&dir);
        }
    }

    pub fn bangla_mode(&self) -> bool {
        self.bangla_mode
    }

    /// Explicitly switches between English pass-through (`false`) and Bangla input (`true`),
    /// flushing any pending preedit cleanly when turning Bangla mode off.
    pub fn set_bangla_mode(&mut self, active: bool) -> EngineAction {
        self.startup_mode_applied = true;
        if self.bangla_mode == active {
            return EngineAction::default();
        }
        let action = if !active {
            self.commit_preedit()
        } else {
            EngineAction::default()
        };
        self.bangla_mode = active;
        if self.sync_live_ipc {
            self.last_live_mode_seq = publish_live_ime_status_full(
                self.bangla_mode,
                self.config.layout,
                self.config.numeral_mode,
            );
        }
        EngineAction {
            consume: true,
            ..action
        }
    }

    pub fn numeral_mode(&self) -> NumeralMode {
        self.config.numeral_mode
    }

    /// Sets digit output mode (`Bengali` `০-৯` vs `Ascii` `0-9`) and broadcasts over live IPC.
    pub fn set_numeral_mode(&mut self, mode: NumeralMode) {
        if self.config.numeral_mode != mode {
            self.config.numeral_mode = mode;
            if self.sync_live_ipc {
                self.last_live_mode_seq = publish_live_ime_status_full(
                    self.bangla_mode,
                    self.config.layout,
                    self.config.numeral_mode,
                );
            }
        }
    }

    /// Toggles digit output mode between `০-৯` and `0-9`.
    pub fn toggle_numeral_mode(&mut self) -> NumeralMode {
        let next = self.config.numeral_mode.toggled();
        self.set_numeral_mode(next);
        next
    }

    /// Removes `word` from persistent learned tables (`SmartCache`) and refreshes candidates.
    pub fn forget_learned_word(&mut self, word: &str) -> bool {
        let removed = self.smart_cache.forget_word(word);
        if removed {
            self.recent_picks.retain(|w| w != word);
            if !self.raw_buffer.is_empty() {
                self.recompute_phonetic();
            }
        }
        removed
    }

    /// Re-opens the immediately committed word with raw phonetic transliteration promoted to `#1`
    /// (SwiftKey-style Backspace Undo-Autocorrect).
    pub fn undo_last_autocorrect(&mut self) -> Option<EngineAction> {
        let info = self.last_commit_info.take()?;
        let now = current_unix_secs();
        if !info.auto_replaced || now.saturating_sub(info.committed_at) > 15 {
            return None;
        }
        if self.config.phonetic.learn_corrections {
            self.pending_correction_from =
                Some((info.raw_ascii.clone(), info.committed.clone(), now));
        }
        let raw_text = self
            .transliterator
            .transliterate_with_options(&info.raw_ascii, self.config.phonetic);
        self.raw_buffer = info.raw_ascii;
        self.recompute_phonetic();
        if let Some(pos) = self.candidates.iter().position(|c| c == &raw_text) {
            self.candidates.remove(pos);
        }
        self.candidates.insert(0, raw_text.clone());
        self.candidates
            .truncate(self.config.max_candidates.clamp(1, MAX_CANDIDATES));
        self.selected_candidate = 0;
        self.preedit = raw_text;
        Some(EngineAction {
            consume: true,
            preedit: self.preedit.clone(),
            commit: String::new(),
            candidates: self.candidates.clone(),
            selected_candidate: 0,
            cursor_chars: self.preedit.chars().count(),
        })
    }

    /// Returns the immediately previous auto-replaced commit `(raw_ascii, committed)` if undoable.
    pub fn last_auto_replaced(&self) -> Option<(&str, &str)> {
        let info = self.last_commit_info.as_ref()?;
        info.auto_replaced
            .then_some((info.raw_ascii.as_str(), info.committed.as_str()))
    }

    /// Returns whether a corpus bigram model (`BNBG0001`) is currently loaded.
    pub fn has_bigram_model(&self) -> bool {
        self.bigram_model.is_some()
    }

    /// Pulls any external Bangla/English, layout, or numeral change made from `bangla-gui`.
    pub fn sync_live_mode_if_changed(&mut self) {
        if !self.sync_live_ipc {
            return;
        }
        if let Some((seq, mode, layout, numeral)) = read_live_ime_status_full() {
            if seq > self.last_live_mode_seq {
                self.last_live_mode_seq = seq;
                if !self.config.track_mode_per_window && self.bangla_mode != mode {
                    if !mode {
                        let _ = self.commit_preedit();
                    }
                    self.bangla_mode = mode;
                }
                if self.config.layout != layout {
                    self.apply_layout_change(layout);
                }
                self.config.numeral_mode = numeral;
            }
        }
    }

    /// Matches non-text host hotkey commands (`voice_hotkey`, `toggle_topbar_hotkey`,
    /// `layout_viewer_hotkey`) consistently across platforms without OS-wide hooks.
    pub fn match_host_command(
        &self,
        code: KeyCode,
        ascii: u8,
        modifiers: Modifiers,
    ) -> Option<VoiceInboundCommand> {
        if (self.config.enable_mode_hotkey
            && self
                .config
                .mode_hotkey
                .matches_key_event(code, ascii, modifiers))
            || self
                .config
                .cycle_layout_hotkey
                .matches_key_event(code, ascii, modifiers)
        {
            return None;
        }
        if self
            .config
            .voice_hotkey
            .matches_key_event(code, ascii, modifiers)
        {
            Some(VoiceInboundCommand::ToggleListening)
        } else if self
            .config
            .toggle_topbar_hotkey
            .matches_key_event(code, ascii, modifiers)
        {
            Some(VoiceInboundCommand::ToggleTopBar)
        } else if self
            .config
            .layout_viewer_hotkey
            .matches_key_event(code, ascii, modifiers)
        {
            Some(VoiceInboundCommand::OpenLayoutViewer)
        } else if self
            .config
            .emoji_picker_hotkey
            .matches_key_event(code, ascii, modifiers)
        {
            Some(VoiceInboundCommand::OpenEmojiPicker)
        } else {
            None
        }
    }

    pub fn config(&self) -> &EngineConfig {
        &self.config
    }

    pub fn set_phonetic_options(&mut self, opts: PhoneticOptions) {
        self.config.phonetic = opts;
        if self.config.layout.is_phonetic() && !self.raw_buffer.is_empty() {
            self.recompute_phonetic();
        }
    }

    pub fn set_fixed_options(&mut self, opts: FixedLayoutOptions) {
        if opts.modern_kar_reorder {
            self.pending_fixed_kar = None;
            self.pending_fixed_chandrabindu = false;
        }
        self.config.fixed = opts;
    }

    /// Applies an `AppConfig` snapshot cleanly without resetting unrelated dictionary state.
    pub fn apply_config(&mut self, cfg: &AppConfig) {
        let layout_changed = self.config.layout != cfg.layout;
        if layout_changed {
            self.apply_layout_change(cfg.layout);
        }
        let recompute_active =
            !layout_changed && self.config.layout.is_phonetic() && !self.raw_buffer.is_empty();
        self.config.max_candidates = cfg.max_candidates.clamp(1, MAX_CANDIDATES);
        self.config.phonetic = cfg.phonetic;
        if cfg.fixed.modern_kar_reorder {
            self.pending_fixed_kar = None;
        }
        self.config.fixed = cfg.fixed;
        self.config.locale = cfg.locale;
        self.config.enable_mode_hotkey = cfg.enable_mode_hotkey;
        self.config.mode_hotkey = cfg.mode_hotkey;
        self.config.cycle_layout_hotkey = cfg.cycle_layout_hotkey;
        self.config.toggle_topbar_hotkey = cfg.toggle_topbar_hotkey;
        self.config.layout_viewer_hotkey = cfg.layout_viewer_hotkey;
        self.config.voice_hotkey = cfg.voice.voice_hotkey;
        self.config.emoji_picker_hotkey = cfg.emoji_picker_hotkey;
        self.config.track_mode_per_window = cfg.track_mode_per_window;
        self.config.numeral_mode = cfg.numeral_mode;
        self.config.enabled_phonetic = cfg.enabled_phonetic;
        self.config.enabled_sylheti_phonetic = cfg.enabled_sylheti_phonetic;
        self.config.enabled_probhat = cfg.enabled_probhat;
        self.config.enabled_jatiya = cfg.enabled_jatiya;
        self.config.respect_secure_fields = cfg.activation.respect_secure_fields;
        self.config.linux_preedit_mode = cfg.linux_preedit_mode;
        if !self.startup_mode_applied && self.sync_live_ipc {
            self.bangla_mode = cfg.start_bangla_mode;
            self.startup_mode_applied = true;
        }

        self.autocorrect_rules.clear();
        for (roman, bangla) in cfg.autocorrect_rules.iter().take(MAX_AUTOCORRECT_RULES) {
            self.add_autocorrect_rule(roman, bangla);
        }

        self.user_dict.clear();
        for (word, freq) in cfg.user_words.iter().take(MAX_USER_WORDS) {
            self.add_user_word(word, *freq);
        }

        if recompute_active {
            self.recompute_phonetic();
        }
    }

    /// Registers a custom Roman-to-Bengali AutoCorrect rule in bounded memory.
    pub fn add_autocorrect_rule(&mut self, roman: &str, bangla: &str) -> bool {
        let r = roman.trim();
        let folded = fold_bengali_key(bangla.trim());
        let b = folded.as_ref();
        if r.is_empty() || b.is_empty() {
            return false;
        }
        if !self.autocorrect_rules.contains_key(r)
            && self.autocorrect_rules.len() >= MAX_AUTOCORRECT_RULES
        {
            return false;
        }
        self.autocorrect_rules.insert(r.to_owned(), b.to_owned());
        true
    }

    /// Clears in-memory session overrides, bigrams, custom words, and AutoCorrect rules.
    pub fn clear_user_data(&mut self) {
        self.recent_picks.clear();
        self.session_bigrams.clear();
        self.user_dict.clear();
        self.autocorrect_rules.clear();
        self.prev_committed_word.clear();
        self.prev2_committed_word.clear();
        self.shadow_fixed_word.clear();
        self.clear_standby();
    }

    /// Clears learned word frequencies/contexts in memory and deletes `learned_cache.bin`.
    pub fn clear_learned_cache(&mut self) {
        self.clear_user_data();
        self.smart_cache.clear_all();
    }

    /// Binds and loads `dir/learned_cache.bin` and `dir/emoji_prefs.tsv` for persistent suggestions.
    pub fn attach_cache_dir(&mut self, dir: &Path) {
        if self.config.phonetic.smart_cache_enabled {
            self.smart_cache
                .load_from_path(&dir.join(SMART_CACHE_FILENAME));
        }
        self.emoji_prefs = EmojiPrefs::open_in_dir(dir);
    }

    /// Returns the active emoji preferences & recency tracker bound to this engine.
    pub fn emoji_prefs(&self) -> &EmojiPrefs {
        &self.emoji_prefs
    }

    /// Records an emoji pick into persistent recency/frecency preferences.
    pub fn record_emoji_pick(&mut self, glyph: &str) {
        let now = current_unix_secs();
        self.emoji_prefs.record_pick(glyph, now);
        if !self.prev_committed_word.is_empty() {
            self.emoji_prefs
                .record_word_emoji(&self.prev_committed_word, glyph, now);
        }
        let _ = self.emoji_prefs.save();
    }

    /// Flushes any dirty learned word cache entries cleanly to disk.
    pub fn flush_cache(&mut self) -> Result<(), BanglaError> {
        self.smart_cache.flush()
    }

    /// Returns statistics for the adaptive smart word cache.
    pub fn cache_stats(&self) -> SmartCacheStats {
        self.smart_cache.stats()
    }

    /// Records a committed external sentence (e.g. Voice dictation) into the smart cache.
    pub fn record_external_sentence(&mut self, sentence: &str) {
        if !self.config.phonetic.smart_cache_enabled || !self.config.phonetic.enable_bigrams {
            return;
        }
        let now = current_unix_secs();
        let mut prev2 = String::new();
        let mut prev1 = String::new();
        for raw_tok in sentence.split_whitespace() {
            let trimmed = raw_tok.trim_matches(|c: char| {
                matches!(c, '।' | ',' | '!' | '?' | ';' | ':' | '"' | '\'')
            });
            if !trimmed.is_empty() {
                if contains_syloti_nagri(trimmed) {
                    prev2.clear();
                    prev1.clear();
                    continue;
                }
                let p2 = (!prev2.is_empty()).then_some(prev2.as_str());
                let p1 = (!prev1.is_empty()).then_some(prev1.as_str());
                self.smart_cache.record_word(p2, p1, trimmed, 1.0, now);
                if !prev1.is_empty() {
                    let key = (prev1.clone(), trimmed.to_owned());
                    if self.session_bigrams.contains_key(&key)
                        || self.session_bigrams.len() < MAX_SESSION_BIGRAMS
                    {
                        let slot = self.session_bigrams.entry(key).or_insert(0);
                        *slot = slot.saturating_add(1);
                    }
                }
                if raw_tok.ends_with(['।', '!', '?']) {
                    prev2.clear();
                    prev1.clear();
                } else {
                    prev2 = prev1;
                    prev1 = trimmed.to_owned();
                }
            }
        }
        self.smart_cache.maybe_flush(now);
    }

    /// Checks `dir`'s dual-signal [`ConfigRevision`] (`config_epoch.seq` + `(mtime, len)`
    /// fingerprint) and reloads config + custom rules only when modified. Returns the loaded
    /// [`AppConfig`] so platform adapters (e.g. Windows TSF popup style) never double-read disk.
    pub fn reload_from_dir_if_revision_changed(
        &mut self,
        dir: &Path,
        last_rev: &mut Option<ConfigRevision>,
    ) -> Option<AppConfig> {
        let current = config_dir_revision(dir);
        let reloaded_cfg = if current.is_some() && current != *last_rev {
            let cfg = load_config_dir(dir);
            self.apply_config(&cfg);
            *last_rev = current;
            Some(cfg)
        } else {
            None
        };
        if self.config.phonetic.smart_cache_enabled {
            if self.smart_cache.disk_path().is_none() {
                self.attach_cache_dir(dir);
            } else {
                let _ = self.smart_cache.reload_if_changed();
            }
        }
        if !self.emoji_prefs.has_disk_path() {
            self.emoji_prefs = EmojiPrefs::open_in_dir(dir);
        } else {
            self.emoji_prefs.reload_if_changed();
        }
        self.sync_overlay_from_dir(dir);
        self.sync_bigram_from_dir(dir);
        reloaded_cfg
    }

    /// Cheaply checks `dir` mtime and reloads config + custom rules only when changed.
    pub fn reload_from_dir_if_changed(
        &mut self,
        dir: &Path,
        last_mtime: &mut Option<SystemTime>,
    ) -> bool {
        let current = config_dir_mtime(dir);
        let reloaded = if current.is_some() && current != *last_mtime {
            let cfg = load_config_dir(dir);
            self.apply_config(&cfg);
            *last_mtime = current;
            true
        } else {
            false
        };
        if self.config.phonetic.smart_cache_enabled {
            if self.smart_cache.disk_path().is_none() {
                self.attach_cache_dir(dir);
            } else {
                let _ = self.smart_cache.reload_if_changed();
            }
        }
        if !self.emoji_prefs.has_disk_path() {
            self.emoji_prefs = EmojiPrefs::open_in_dir(dir);
        } else {
            self.emoji_prefs.reload_if_changed();
        }
        self.sync_overlay_from_dir(dir);
        self.sync_bigram_from_dir(dir);
        reloaded
    }

    fn sync_bigram_from_dir(&mut self, dir: &Path) {
        let bigram_path = dir.join(BIGRAM_FILENAME);
        if let Ok(meta) = fs::metadata(&bigram_path) {
            let modified = meta.modified().ok();
            if modified != self.bigram_mtime || self.bigram_model.is_none() {
                if let Ok(model) = BigramModel::from_mmap_path(&bigram_path) {
                    self.bigram_model = Some(Arc::new(model));
                    self.bigram_mtime = modified;
                }
            }
        } else if self.bigram_model.is_some() {
            self.bigram_model = None;
            self.bigram_mtime = None;
        }
    }

    /// Loads or replaces an optional memory-mapped personal overlay `.fst` dictionary.
    pub fn load_overlay_fst_path(&mut self, path: &Path) -> Result<(), BanglaError> {
        let next = self.dict.with_overlay_path(path)?;
        self.dict = Arc::new(next);
        self.overlay_mtime = fs::metadata(path).and_then(|m| m.modified()).ok();
        Ok(())
    }

    /// Detaches any optional local overlay `.fst` dictionary cleanly.
    pub fn clear_overlay_fst(&mut self) {
        if self.dict.overlay_len() > 0 || self.overlay_mtime.is_some() {
            self.dict = Arc::new(self.dict.without_overlay());
            self.overlay_mtime = None;
        }
    }

    /// Returns `(seed_words, overlay_words)` counts for diagnostics and Settings UI.
    pub fn dict_stats(&self) -> (usize, usize) {
        (self.dict.seed_len(), self.dict.overlay_len())
    }

    /// Returns the number of entries in the embedded Syloti Nagri seed FST dictionary.
    pub fn syloti_dict_len(&self) -> usize {
        self.syloti_dict
            .as_deref()
            .unwrap_or_else(|| Dict::embedded_syloti())
            .seed_len()
    }

    fn ensure_syloti_dict(&mut self) -> Arc<Dict> {
        if let Some(d) = &self.syloti_dict {
            return Arc::clone(d);
        }
        let d = Arc::new(Dict::embedded_syloti().clone());
        self.syloti_dict = Some(Arc::clone(&d));
        d
    }

    fn transliterate_for_active_layout(&self, input: &str, opts: PhoneticOptions) -> String {
        if self.config.layout == LayoutKind::SylhetiPhonetic {
            self.syloti_transliterator
                .transliterate_with_options(input, opts)
        } else {
            self.transliterator.transliterate_with_options(input, opts)
        }
    }

    fn sync_overlay_from_dir(&mut self, dir: &Path) {
        let overlay_path = dir.join(USER_OVERLAY_FST_FILENAME);
        if let Ok(meta) = fs::metadata(&overlay_path) {
            let modified = meta.modified().ok();
            if modified != self.overlay_mtime || self.dict.overlay_len() == 0 {
                if let Ok(next) = self.dict.with_overlay_path(&overlay_path) {
                    self.dict = Arc::new(next);
                    self.overlay_mtime = modified;
                }
            }
        } else if self.dict.overlay_len() > 0 || self.overlay_mtime.is_some() {
            self.clear_overlay_fst();
        }
    }

    /// Convenience helper reloading from `default_config_dir()` using [`ConfigRevision`].
    pub fn reload_default_config_if_revision_changed(
        &mut self,
        last_rev: &mut Option<ConfigRevision>,
    ) -> Option<AppConfig> {
        if cfg!(test) {
            return None;
        }
        crate::snippets::sync_unix_local_timezone_offset();
        let reloaded = default_config_dir()
            .and_then(|dir| self.reload_from_dir_if_revision_changed(&dir, last_rev));
        self.sync_live_mode_if_changed();
        reloaded
    }

    /// Convenience helper reloading from `default_config_dir()` if present and modified.
    pub fn reload_default_config_if_changed(
        &mut self,
        last_mtime: &mut Option<SystemTime>,
    ) -> bool {
        if cfg!(test) {
            return false;
        }
        crate::snippets::sync_unix_local_timezone_offset();
        let reloaded = if let Some(dir) = default_config_dir() {
            self.reload_from_dir_if_changed(&dir, last_mtime)
        } else {
            false
        };
        self.sync_live_mode_if_changed();
        reloaded
    }

    /// Registers a runtime user-defined Bengali word in the bounded session overlay lexicon.
    ///
    /// Returns `false` if the word is empty or the bounded capacity (`MAX_USER_WORDS`)
    /// is full for new keys.
    pub fn add_user_word(&mut self, word: &str, freq: u64) -> bool {
        let folded = fold_bengali_key(word.trim());
        let key = folded.as_ref();
        if key.is_empty() {
            return false;
        }
        if !self.user_dict.contains_key(key) && self.user_dict.len() >= MAX_USER_WORDS {
            return false;
        }
        self.user_dict.insert(key.to_owned(), freq.max(1));
        true
    }

    pub fn last_committed_word(&self) -> &str {
        &self.prev_committed_word
    }

    pub fn layout(&self) -> LayoutKind {
        self.config.layout
    }

    pub fn set_layout(&mut self, layout: LayoutKind) {
        if self.config.layout != layout {
            self.apply_layout_change(layout);
            if self.sync_live_ipc {
                self.last_live_mode_seq = publish_live_ime_status_full(
                    self.bangla_mode,
                    self.config.layout,
                    self.config.numeral_mode,
                );
            }
        }
    }

    fn apply_layout_change(&mut self, layout: LayoutKind) {
        let crosses_script = (self.config.layout == LayoutKind::SylhetiPhonetic)
            != (layout == LayoutKind::SylhetiPhonetic);
        self.reset();
        self.last_commit_info = None;
        self.pending_correction_from = None;
        if crosses_script {
            self.prev_committed_word.clear();
            self.prev2_committed_word.clear();
        }
        self.config.layout = layout;
    }

    /// Cycles through enabled layouts (`Phonetic -> SylhetiPhonetic -> Probhat -> Jatiya`),
    /// flushing active preedit text before switching and publishing updated state over IPC.
    pub fn cycle_enabled_layout(&mut self) -> EngineAction {
        let mut enabled = Vec::with_capacity(4);
        if self.config.enabled_phonetic {
            enabled.push(LayoutKind::Phonetic);
        }
        if self.config.enabled_sylheti_phonetic {
            enabled.push(LayoutKind::SylhetiPhonetic);
        }
        if self.config.enabled_probhat {
            enabled.push(LayoutKind::Probhat);
        }
        if self.config.enabled_jatiya {
            enabled.push(LayoutKind::Jatiya);
        }
        if enabled.is_empty() {
            enabled.push(self.config.layout);
        }
        let next = if let Some(pos) = enabled.iter().position(|&l| l == self.config.layout) {
            enabled[(pos + 1) % enabled.len()]
        } else {
            enabled[0]
        };
        if next == self.config.layout {
            return EngineAction {
                consume: true,
                ..EngineAction::default()
            };
        }
        let flushed = self.commit_preedit();
        self.apply_layout_change(next);
        if self.sync_live_ipc {
            self.last_live_mode_seq = publish_live_ime_status_full(
                self.bangla_mode,
                self.config.layout,
                self.config.numeral_mode,
            );
        }
        EngineAction {
            consume: true,
            ..flushed
        }
    }

    pub fn is_composing(&self) -> bool {
        !self.raw_buffer.is_empty() || self.pending_fixed_kar.is_some() || self.standby_selected
    }

    pub fn has_candidates(&self) -> bool {
        !self.candidates.is_empty()
    }

    pub fn has_pending_fixed_word(&self) -> bool {
        !self.shadow_fixed_word.is_empty()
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
        self.standby_candidates = false;
        self.standby_selected = false;
        self.shadow_fixed_word.clear();
        self.pending_fixed_kar = None;
        self.pending_fixed_chandrabindu = false;
        EngineAction::default()
    }

    /// Flushes the currently active composition as committed text (e.g. on FocusOut).
    pub fn commit_preedit(&mut self) -> EngineAction {
        if let Some(kar) = self.pending_fixed_kar.take() {
            return self.flush_pending_fixed_kar(kar, true, None, false);
        }
        if self.standby_selected {
            return self.commit_standby_selection(false);
        }
        if self.raw_buffer.is_empty() {
            if !self.shadow_fixed_word.is_empty() {
                let w = std::mem::take(&mut self.shadow_fixed_word);
                self.record_committed_word_with_weight(&w, true, 1.0);
            }
            self.clear_standby();
            return EngineAction::default();
        }
        let commit = self.selected_text().to_owned();
        let weight = if self.selected_candidate > 0 {
            self.record_recent_pick(&commit);
            3.0
        } else {
            1.0
        };
        self.commit_chosen_token(&commit, true, weight);
        self.raw_buffer.clear();
        self.preedit.clear();
        self.candidates.clear();
        self.selected_candidate = 0;
        self.standby_candidates = false;
        self.standby_selected = false;
        EngineAction {
            consume: true,
            commit,
            ..EngineAction::default()
        }
    }

    /// Selects a candidate by zero-based index and commits it immediately.
    pub fn select_candidate(&mut self, index: usize) -> Option<EngineAction> {
        let chosen = self.candidates.get(index)?.clone();
        if self.standby_candidates && self.raw_buffer.is_empty() {
            self.selected_candidate = index;
            self.standby_selected = true;
            return Some(self.commit_standby_selection(false));
        }
        if index > 0 {
            self.record_recent_pick(&chosen);
        }
        self.commit_chosen_token(&chosen, false, 3.0);
        self.raw_buffer.clear();
        self.preedit.clear();
        self.candidates.clear();
        self.selected_candidate = 0;
        self.standby_candidates = false;
        self.standby_selected = false;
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

        self.sync_live_mode_if_changed();

        if self.config.enable_mode_hotkey
            && self
                .config
                .mode_hotkey
                .matches_key_event(ev.code, ev.ascii, ev.modifiers)
        {
            return self.set_bangla_mode(!self.bangla_mode);
        }

        if self
            .config
            .cycle_layout_hotkey
            .matches_key_event(ev.code, ev.ascii, ev.modifiers)
        {
            return self.cycle_enabled_layout();
        }

        if !self.bangla_mode {
            return EngineAction::default();
        }

        if ev.code == KeyCode::Function {
            return self.current_unconsumed_action();
        }

        // Never intercept Ctrl/Alt/Super shortcuts so application hotkeys remain intact,
        // except Ctrl+Backspace during active composition which clears the raw word in one stroke.
        if ev
            .modifiers
            .intersects(Modifiers::CTRL | Modifiers::ALT | Modifiers::SUPER)
        {
            if ev.modifiers == Modifiers::CTRL
                && ev.code == KeyCode::Backspace
                && !self.raw_buffer.is_empty()
            {
                let mut action = self.reset();
                action.consume = true;
                return action;
            }
            // Allow Alt+1..=9 candidate selection while composing or when standby guesses show.
            if ev.modifiers == Modifiers::ALT
                && (self.is_composing() || self.has_candidates())
                && (b'1'..=b'9').contains(&ev.ascii)
            {
                let idx = (ev.ascii - b'1') as usize;
                if let Some(action) = self.select_candidate(idx) {
                    return action;
                }
            }
            return self.current_unconsumed_action();
        }

        if !self.config.layout.is_phonetic() {
            return self.process_fixed_layout(ev);
        }

        if self.raw_buffer.is_empty() && self.standby_candidates {
            match ev.code {
                KeyCode::Down => return self.step_standby_selection(true),
                KeyCode::Up => return self.step_standby_selection(false),
                KeyCode::Tab => {
                    if self.config.phonetic.tab_browses_candidates {
                        return self.step_standby_selection(true);
                    }
                    self.clear_standby();
                    return EngineAction::default();
                }
                KeyCode::Escape => {
                    self.clear_standby();
                    return EngineAction {
                        consume: true,
                        ..EngineAction::default()
                    };
                }
                KeyCode::Backspace => {
                    if self.standby_selected {
                        self.standby_selected = false;
                        self.preedit.clear();
                        return self.action_with_candidates(true, String::new());
                    }
                    self.clear_standby();
                    return EngineAction::default();
                }
                KeyCode::Enter => {
                    if self.standby_selected {
                        return self.commit_standby_selection(false);
                    }
                    self.clear_standby();
                    self.prev_committed_word.clear();
                    self.prev2_committed_word.clear();
                    return EngineAction::default();
                }
                KeyCode::Space => {
                    if self.standby_selected {
                        return self.commit_standby_selection(true);
                    }
                    self.clear_standby();
                    return EngineAction::default();
                }
                KeyCode::Char => {
                    self.clear_standby();
                }
                _ => {
                    self.clear_standby();
                    return EngineAction::default();
                }
            }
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
                let weight = if self.selected_candidate > 0 {
                    self.record_recent_pick(&chosen);
                    3.0
                } else {
                    1.0
                };
                let ends_sentence = chosen.ends_with(['।', '!', '?']);
                self.commit_chosen_token(&chosen, ends_sentence, weight);
                let mut commit = chosen;
                commit.push(' ');
                self.reset();
                if !ends_sentence {
                    self.populate_next_word_standby();
                }
                EngineAction {
                    consume: true,
                    commit,
                    candidates: self.candidates.clone(),
                    ..EngineAction::default()
                }
            }
            KeyCode::Down => {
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
            KeyCode::Tab => {
                if !self.config.phonetic.tab_browses_candidates || self.candidates.is_empty() {
                    return self.current_unconsumed_action();
                }
                if ev.modifiers.contains(Modifiers::SHIFT) {
                    self.selected_candidate = if self.selected_candidate == 0 {
                        self.candidates.len() - 1
                    } else {
                        self.selected_candidate - 1
                    };
                } else {
                    self.selected_candidate = (self.selected_candidate + 1) % self.candidates.len();
                }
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
            KeyCode::Char => self.process_phonetic_ascii(ev.ascii, ev.modifiers),
            _ => self.current_unconsumed_action(),
        }
    }

    fn process_fixed_layout(&mut self, ev: KeyEvent) -> EngineAction {
        match ev.code {
            KeyCode::Backspace => {
                if self.pending_fixed_kar.is_some() {
                    if self.pending_fixed_chandrabindu {
                        self.pending_fixed_chandrabindu = false;
                        self.preedit = self
                            .pending_fixed_kar
                            .map(|k| k.to_string())
                            .unwrap_or_default();
                    } else {
                        self.pending_fixed_kar = None;
                        self.preedit.clear();
                    }
                    return EngineAction {
                        consume: true,
                        preedit: self.preedit.clone(),
                        cursor_chars: self.preedit.chars().count(),
                        ..EngineAction::default()
                    };
                }
                if self.standby_selected {
                    self.standby_selected = false;
                    self.preedit.clear();
                    return self.action_with_candidates(true, String::new());
                }
                if !self.shadow_fixed_word.is_empty() {
                    self.shadow_fixed_word.pop();
                    self.refresh_fixed_completions();
                    return self.action_with_candidates(false, String::new());
                }
                if self.standby_candidates {
                    self.clear_standby();
                }
                return EngineAction::default();
            }
            KeyCode::Escape => {
                if self.pending_fixed_kar.take().is_some() {
                    self.pending_fixed_chandrabindu = false;
                    self.preedit.clear();
                    self.clear_standby();
                    return EngineAction {
                        consume: true,
                        ..EngineAction::default()
                    };
                }
                if self.standby_candidates {
                    self.clear_standby();
                    return EngineAction {
                        consume: true,
                        ..EngineAction::default()
                    };
                }
                return EngineAction::default();
            }
            KeyCode::Down => {
                if self.pending_fixed_kar.is_none() && self.standby_candidates {
                    return self.step_standby_selection(true);
                }
                return EngineAction::default();
            }
            KeyCode::Up => {
                if self.pending_fixed_kar.is_none() && self.standby_candidates {
                    return self.step_standby_selection(false);
                }
                return EngineAction::default();
            }
            KeyCode::Tab => {
                if self.pending_fixed_kar.is_none()
                    && self.standby_candidates
                    && self.config.phonetic.tab_browses_candidates
                {
                    return self.step_standby_selection(true);
                }
                self.clear_standby();
                return EngineAction::default();
            }
            KeyCode::Enter => {
                if let Some(kar) = self.pending_fixed_kar.take() {
                    return self.flush_pending_fixed_kar(kar, true, None, false);
                }
                if self.standby_selected {
                    return self.commit_standby_selection(false);
                }
                if !self.shadow_fixed_word.is_empty() {
                    let w = std::mem::take(&mut self.shadow_fixed_word);
                    self.record_committed_word_with_weight(&w, true, 1.0);
                } else {
                    self.prev_committed_word.clear();
                    self.prev2_committed_word.clear();
                }
                self.clear_standby();
                return EngineAction::default();
            }
            KeyCode::Space => {
                if let Some(kar) = self.pending_fixed_kar.take() {
                    return self.flush_pending_fixed_kar(kar, false, Some(' '), true);
                }
                if self.standby_selected {
                    return self.commit_standby_selection(true);
                }
                if !self.shadow_fixed_word.is_empty() {
                    let w = std::mem::take(&mut self.shadow_fixed_word);
                    self.record_committed_word_with_weight(&w, false, 1.0);
                }
                self.clear_standby();
                self.populate_next_word_standby();
                if !self.candidates.is_empty() {
                    return EngineAction {
                        consume: true,
                        commit: " ".to_owned(),
                        candidates: self.candidates.clone(),
                        ..EngineAction::default()
                    };
                }
                return EngineAction::default();
            }
            KeyCode::Char => {
                if self.standby_selected {
                    self.standby_selected = false;
                    self.preedit.clear();
                }
            }
            _ => {
                self.clear_standby();
                self.shadow_fixed_word.clear();
                return EngineAction::default();
            }
        }

        let ch = ev.ascii as char;
        let use_bn_digits =
            self.config.fixed.bengali_numpad && self.config.numeral_mode == NumeralMode::Bengali;
        let mapped = map_fixed_ascii_with_options(self.config.layout, ch, use_bn_digits);

        let Some(mapped) = mapped else {
            if let Some(kar) = self.pending_fixed_kar.take() {
                return self.flush_pending_fixed_kar(
                    kar,
                    matches!(ch, '.' | '!' | '?'),
                    Some(ch),
                    false,
                );
            }
            if !self.shadow_fixed_word.is_empty() {
                let w = std::mem::take(&mut self.shadow_fixed_word);
                self.record_committed_word_with_weight(&w, matches!(ch, '.' | '!' | '?'), 1.0);
            }
            self.clear_standby();
            return EngineAction::default();
        };

        // Classic fixed typing (`modern_kar_reorder == false`): allow pre-base kars (`ি`, `ে`, `ৈ`)
        // typed immediately before a consonant to swap cleanly into canonical NFC order.
        if !self.config.fixed.modern_kar_reorder && self.pending_fixed_kar.is_none() {
            if let Some(kar) = single_prebase_kar(mapped) {
                self.pending_fixed_kar = Some(kar);
                self.preedit = kar.to_string();
                return EngineAction {
                    consume: true,
                    preedit: self.preedit.clone(),
                    cursor_chars: 1,
                    ..EngineAction::default()
                };
            }
        }

        if let Some(kar) = self.pending_fixed_kar {
            if self.config.fixed.fix_chandrabindu && mapped == "ঁ" {
                self.pending_fixed_chandrabindu = true;
                self.preedit = format!("{kar}ঁ");
                return EngineAction {
                    consume: true,
                    preedit: self.preedit.clone(),
                    cursor_chars: self.preedit.chars().count(),
                    ..EngineAction::default()
                };
            }
        }

        if let Some(pending) = self.pending_fixed_kar.take() {
            let had_cb = std::mem::take(&mut self.pending_fixed_chandrabindu);
            self.preedit.clear();
            let mut combined = String::with_capacity(mapped.len() + 8);
            let starts_with_cons = mapped.chars().next().is_some_and(is_bengali_consonant);
            if starts_with_cons {
                combined.push_str(mapped);
                combined.push(pending);
                if had_cb {
                    combined.push('ঁ');
                }
            } else {
                combined.push(pending);
                if had_cb {
                    combined.push('ঁ');
                }
                combined.push_str(mapped);
            }
            let out: String = combined.nfc().collect();
            self.record_fixed_committed_fragment(&out);
            return self.action_with_candidates(true, out);
        }

        self.record_fixed_committed_fragment(mapped);
        self.action_with_candidates(true, mapped.to_owned())
    }

    fn process_phonetic_ascii(&mut self, ascii: u8, modifiers: Modifiers) -> EngineAction {
        let ch = ascii as char;

        if self.shortcode_mode_active() {
            if ch == ':' {
                return self.commit_preedit();
            }
            if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '+' | '-') {
                if self.raw_buffer.len() < 25 {
                    return self.push_phonetic_char(ch.to_ascii_lowercase());
                }
                return self.current_unconsumed_action();
            }
            if ch.is_ascii_punctuation() || ch == ' ' {
                let mut buf = [0u8; 4];
                let s = ch.encode_utf8(&mut buf);
                return self.flush_phonetic_with_suffix(s, matches!(ch, '!' | '?'));
            }
            return self.current_unconsumed_action();
        }

        if self.config.phonetic.smart_emoji_enabled
            && self.config.phonetic.smart_emoji_shortcode
            && self.raw_buffer == ":"
            && ch.is_ascii_alphanumeric()
        {
            return self.push_phonetic_char(ch.to_ascii_lowercase());
        }

        // Avro PDF Tip (p. 8): Numpad decimal `.` always emits a literal ASCII dot `.` cleanly.
        if modifiers.contains(Modifiers::KEYPAD) && ch == '.' {
            return self.flush_phonetic_with_suffix(".", true);
        }

        // Keep active URLs (`https://...`, `google.com/...`) and emails (`user@...`)
        // intact while typing instead of splitting on `.`, `/`, `:`, or `_`.
        if (self.is_active_url_buffer() || self.is_active_email_buffer())
            && self.allows_codemix_char(ch)
        {
            return self.push_phonetic_char(ch);
        }

        // Preserve explicitly picked non-default candidate when typing trailing `.` or `,`.
        if self.selected_candidate > 0 && matches!(ch, '.' | ',') && !self.raw_buffer.is_empty() {
            let prefix = self.flush_phonetic_with_suffix("", false).commit;
            let mut next = self.push_phonetic_char(ch);
            if !prefix.is_empty() {
                next.commit = format!("{prefix}{}", next.commit);
            }
            return next;
        }

        // Handle pending trailing `.` (`।` vs `.` vs `...` vs live domain like `google.com`).
        if self.raw_buffer.ends_with('.') {
            if matches!(ch, '`' | '.') {
                return self.push_phonetic_char(ch);
            }
            if self.allows_domain_continuation(ch) {
                return self.push_phonetic_char(ch);
            }
            let prefix_commit = self.flush_phonetic_with_suffix("", true).commit;
            let mut next = self.process_phonetic_ascii(ascii, modifiers);
            if !prefix_commit.is_empty() {
                next.commit = format!("{prefix_commit}{}", next.commit);
                next.consume = true;
            }
            return next;
        }

        // Handle pending single `,` (`,`, vs `,,` Hasanta) cleanly in preedit.
        if self.raw_buffer.ends_with(',') && !self.raw_buffer.ends_with(",,") {
            if ch == ',' {
                return self.push_phonetic_char(ch);
            }
            if ch == ' ' {
                return self.flush_phonetic_with_suffix(" ", false);
            }
            let prefix_commit = self.flush_phonetic_with_suffix("", false).commit;
            let mut next = self.process_phonetic_ascii(ascii, modifiers);
            if !prefix_commit.is_empty() {
                next.commit = format!("{prefix_commit}{}", next.commit);
                next.consume = true;
            }
            return next;
        }

        if self.allows_codemix_char(ch) {
            return self.push_phonetic_char(ch);
        }

        if is_phonetic_composition_char(ch) {
            return self.push_phonetic_char(ch);
        }

        if ch == '$' {
            return self.flush_phonetic_with_suffix("৳", false);
        }

        if ch == '|' && self.config.phonetic.pipe_to_dot {
            return self.flush_phonetic_with_suffix(".", true);
        }

        if ch.is_ascii_punctuation() || ch == ' ' {
            if self.raw_buffer.is_empty() {
                if matches!(ch, '!' | '?') {
                    self.prev_committed_word.clear();
                    self.prev2_committed_word.clear();
                }
                return EngineAction::default();
            }
            let mut buf = [0u8; 4];
            let s = ch.encode_utf8(&mut buf);
            return self.flush_phonetic_with_suffix(s, matches!(ch, '!' | '?'));
        }

        self.current_unconsumed_action()
    }

    fn push_phonetic_char(&mut self, ch: char) -> EngineAction {
        let mut auto_commit = String::new();
        if self.raw_buffer.len() >= MAX_RAW_BUFFER_LEN {
            auto_commit = self.selected_text().to_owned();
            self.raw_buffer.clear();
        }
        self.raw_buffer.push(ch);
        self.recompute_phonetic();
        EngineAction {
            consume: true,
            preedit: self.preedit.clone(),
            commit: auto_commit,
            candidates: self.candidates.clone(),
            selected_candidate: self.selected_candidate,
            cursor_chars: self.preedit.chars().count(),
        }
    }

    fn flush_phonetic_with_suffix(&mut self, suffix: &str, ends_sentence: bool) -> EngineAction {
        if self.raw_buffer.is_empty() {
            if ends_sentence {
                self.prev_committed_word.clear();
                self.prev2_committed_word.clear();
            }
            return EngineAction {
                consume: true,
                commit: suffix.to_owned(),
                ..EngineAction::default()
            };
        }
        let word = self.selected_text().to_owned();
        let weight = if self.selected_candidate > 0 {
            self.record_recent_pick(&word);
            3.0
        } else {
            1.0
        };
        let sentence_ended = ends_sentence
            || word.ends_with('।')
            || suffix == "।"
            || suffix == "."
            || suffix == "!"
            || suffix == "?";
        self.commit_chosen_token(&word, sentence_ended, weight);
        let mut commit = word;
        commit.push_str(suffix);
        self.reset();
        EngineAction {
            consume: true,
            commit,
            ..EngineAction::default()
        }
    }

    fn recompute_phonetic(&mut self) {
        if self.raw_buffer.is_empty() {
            self.preedit.clear();
            self.candidates.clear();
            self.selected_candidate = 0;
            self.standby_candidates = false;
            self.standby_selected = false;
            return;
        }
        self.standby_candidates = false;
        self.standby_selected = false;
        let max_cands = self.config.max_candidates.clamp(1, MAX_CANDIDATES);

        if self.shortcode_mode_active() {
            let query = &self.raw_buffer[1..];
            let mut cands = Vec::with_capacity(max_cands);
            for m in search_emojis(query, None, &self.emoji_prefs, max_cands) {
                if !cands.contains(&m.rendered) {
                    cands.push(m.rendered);
                }
            }
            if cands.is_empty() {
                cands.push(self.raw_buffer.clone());
            }
            self.candidates = cands;
            self.selected_candidate = 0;
            self.preedit = self.raw_buffer.clone();
            return;
        }

        // If `raw_buffer` ends with pending punctuation (`.` -> `।`, or single `,` -> `,`),
        // rank/predict using the clean word stem and re-attach the punctuation suffix cleanly.
        let mut stem_buf = std::mem::take(&mut self.scratch.stem_buf);
        stem_buf.clear();
        let active_url_or_email = self.is_active_url_buffer() || self.is_active_email_buffer();
        let punct_tail: &'static str = if active_url_or_email {
            stem_buf.push_str(&self.raw_buffer);
            ""
        } else if let Some(stem) = self.raw_buffer.strip_suffix('.') {
            if !stem.ends_with('.') && !stem.is_empty() {
                stem_buf.push_str(stem);
                if self.codemix_live_enabled()
                    && crate::phonetic::classify_codemix(stem)
                        == Some(crate::phonetic::CodeMixKind::Primary)
                {
                    "."
                } else {
                    "।"
                }
            } else {
                stem_buf.push_str(&self.raw_buffer);
                ""
            }
        } else if let Some(stem) = self.raw_buffer.strip_suffix(',') {
            if !stem.ends_with(',') && !stem.is_empty() {
                stem_buf.push_str(stem);
                ","
            } else {
                stem_buf.push_str(&self.raw_buffer);
                ""
            }
        } else {
            stem_buf.push_str(&self.raw_buffer);
            ""
        };

        let mut eff_opts = self.config.phonetic;
        if !eff_opts.show_preview {
            // Classic Avro Phonetic (No Suggestion) renders direct transliteration without dictionary overrides.
            eff_opts.dictionary_prediction = false;
        }

        // Split non-codemix dot-joined tokens (e.g. forgotten space in `ami.tumi`, or intermediate
        // `google.c` before `.com` finishes) so Bengali prose always keeps `।` between words.
        let mut seg_prefix = String::new();
        let mut rank_stem = stem_buf.as_str();
        if self.codemix_live_enabled()
            && eff_opts.show_preview
            && !active_url_or_email
            && stem_buf.contains('.')
            && !stem_buf.contains("..")
            && !stem_buf.contains('`')
            && !stem_buf.contains(",,")
            && crate::phonetic::classify_codemix(&stem_buf)
                != Some(crate::phonetic::CodeMixKind::Primary)
        {
            if let Some((left, right)) = stem_buf.rsplit_once('.') {
                if !left.is_empty() && !right.is_empty() {
                    for seg in left.split('.') {
                        if seg.is_empty() {
                            seg_prefix.push('।');
                        } else if crate::phonetic::classify_codemix(seg)
                            == Some(crate::phonetic::CodeMixKind::Primary)
                        {
                            seg_prefix.push_str(seg);
                            seg_prefix.push('.');
                        } else {
                            seg_prefix
                                .push_str(&self.transliterate_for_active_layout(seg, eff_opts));
                            seg_prefix.push('।');
                        }
                    }
                    rank_stem = right;
                }
            }
        }

        let (mut cands, autocorrect_hit) = if !rank_stem.is_empty() {
            self.compute_ranked_candidates_for(rank_stem, max_cands, eff_opts)
        } else {
            (Vec::new(), None)
        };
        let preserved_ac = autocorrect_hit.map(|hit| format!("{seg_prefix}{hit}{punct_tail}"));
        if !seg_prefix.is_empty() || !punct_tail.is_empty() {
            if cands.is_empty() {
                cands.push(self.transliterate_for_active_layout(rank_stem, eff_opts));
            }
            for c in &mut cands {
                if !seg_prefix.is_empty() {
                    c.insert_str(0, &seg_prefix);
                }
                if !punct_tail.is_empty() {
                    c.push_str(punct_tail);
                }
            }
        }
        if self.config.layout != LayoutKind::SylhetiPhonetic
            && self.smart_emoji_inline_active()
            && eff_opts.show_preview
            && punct_tail.is_empty()
            && seg_prefix.is_empty()
            && !active_url_or_email
        {
            if let Some(primary) = cands.first().cloned() {
                if let Some(emoji) = suggest_context_emojis(None, &primary, &self.emoji_prefs, 1)
                    .into_iter()
                    .next()
                {
                    if !cands.contains(&emoji) {
                        if cands.len() < max_cands {
                            cands.push(emoji);
                        } else if max_cands >= 2 {
                            cands[max_cands - 1] = emoji;
                        }
                    }
                }
            }
        }
        self.scratch.stem_buf = stem_buf;

        let primary_or_best = if !eff_opts.show_preview {
            self.transliterate_for_active_layout(&self.raw_buffer, eff_opts)
        } else {
            cands
                .first()
                .cloned()
                .unwrap_or_else(|| self.transliterate_for_active_layout(&self.raw_buffer, eff_opts))
        };
        let primary_or_best = if self.config.numeral_mode == NumeralMode::Ascii {
            for c in &mut cands {
                if preserved_ac.as_deref() != Some(c.as_str()) {
                    *c = to_ascii_digits(c);
                }
            }
            if preserved_ac.as_deref() == Some(primary_or_best.as_str()) {
                primary_or_best
            } else {
                to_ascii_digits(&primary_or_best)
            }
        } else {
            primary_or_best
        };
        if eff_opts.show_preview {
            self.candidates = cands;
        } else {
            self.candidates.clear();
        }
        self.selected_candidate = 0;
        self.preedit = primary_or_best;
    }

    fn compute_ranked_candidates_for(
        &mut self,
        raw_stem: &str,
        max_cands: usize,
        opts: PhoneticOptions,
    ) -> (Vec<String>, Option<String>) {
        let now = current_unix_secs();
        if self.config.layout == LayoutKind::SylhetiPhonetic {
            let syl_dict = self.ensure_syloti_dict();
            let cache_opt = self
                .config
                .phonetic
                .smart_cache_enabled
                .then_some(&mut self.smart_cache);
            let scored = self.syloti_transliterator.scored_candidates_with_context(
                raw_stem,
                &syl_dict,
                &self.user_dict,
                cache_opt,
                now,
                max_cands,
                opts,
            );
            let words: Vec<String> = scored.into_iter().map(|s| s.word).collect();
            return (words, None);
        }
        let scored_cands = self.transliterator.scored_candidates_with_context(
            raw_stem,
            &self.dict,
            &self.user_dict,
            self.config
                .phonetic
                .smart_cache_enabled
                .then_some(&self.smart_cache),
            now,
            max_cands,
            opts,
        );

        let autocorrect_hit = if opts.auto_correct && !self.autocorrect_rules.is_empty() {
            if let Some(exact) = self.autocorrect_rules.get(raw_stem) {
                Some(expand_snippet_placeholders(exact, now))
            } else if !opts.case_sensitive_shortcuts {
                let mut lower_buf = std::mem::take(&mut self.scratch.lower_buf);
                lower_buf.clear();
                lower_buf.push_str(raw_stem);
                lower_buf.make_ascii_lowercase();
                let hit = self
                    .autocorrect_rules
                    .get(&lower_buf)
                    .map(|val| expand_snippet_placeholders(val, now));
                self.scratch.lower_buf = lower_buf;
                hit
            } else {
                None
            }
        } else {
            None
        }
        .filter(|hit| !contains_syloti_nagri(hit));

        let prev2 =
            (!self.prev2_committed_word.is_empty()).then_some(self.prev2_committed_word.as_str());
        let prev1 =
            (!self.prev_committed_word.is_empty()).then_some(self.prev_committed_word.as_str());

        let mut ranked = rank_scored_phonetic_candidates(ScoredGuessInput {
            raw_buffer: raw_stem,
            scored_candidates: scored_cands,
            dict: &self.dict,
            bigram_model: self.bigram_model.as_deref(),
            cache: &mut self.smart_cache,
            user_dict: &self.user_dict,
            session_bigrams: &self.session_bigrams,
            recent_picks: &self.recent_picks,
            prev2,
            prev1,
            autocorrect_hit: autocorrect_hit.as_deref(),
            opts,
            max_candidates: max_cands,
            now_secs: now,
        });
        ranked.retain(|w| !contains_syloti_nagri(w));
        (ranked, autocorrect_hit)
    }

    fn record_committed_word_with_weight(&mut self, word: &str, ends_sentence: bool, weight: f32) {
        if self.config.layout == LayoutKind::SylhetiPhonetic || contains_syloti_nagri(word) {
            self.prev_committed_word.clear();
            self.prev2_committed_word.clear();
            return;
        }
        if !self.config.phonetic.enable_bigrams {
            self.prev_committed_word.clear();
            self.prev2_committed_word.clear();
            return;
        }
        let word = word
            .trim()
            .trim_end_matches(['।', '.', ',', ':', ';', '!', '?']);
        let now = current_unix_secs();
        if self.config.phonetic.smart_cache_enabled && !word.is_empty() {
            let p2 = (!self.prev2_committed_word.is_empty())
                .then_some(self.prev2_committed_word.as_str());
            let p1 =
                (!self.prev_committed_word.is_empty()).then_some(self.prev_committed_word.as_str());
            self.smart_cache.record_word(p2, p1, word, weight, now);
            self.smart_cache.maybe_flush(now);
        }
        if !word.is_empty() && !self.prev_committed_word.is_empty() {
            let key = (self.prev_committed_word.clone(), word.to_owned());
            if self.session_bigrams.contains_key(&key)
                || self.session_bigrams.len() < MAX_SESSION_BIGRAMS
            {
                let entry = self.session_bigrams.entry(key).or_insert(0);
                *entry = entry.saturating_add(1);
            }
        }
        if ends_sentence || word.is_empty() {
            self.prev2_committed_word.clear();
            self.prev_committed_word.clear();
        } else {
            self.prev2_committed_word =
                std::mem::replace(&mut self.prev_committed_word, word.to_owned());
        }
    }

    fn clear_standby(&mut self) {
        if self.standby_candidates || self.standby_selected {
            self.standby_candidates = false;
            self.standby_selected = false;
            self.candidates.clear();
            self.selected_candidate = 0;
            if self.raw_buffer.is_empty() && self.pending_fixed_kar.is_none() {
                self.preedit.clear();
            }
        }
    }

    fn populate_next_word_standby(&mut self) {
        self.clear_standby();
        if self.config.layout == LayoutKind::SylhetiPhonetic {
            return;
        }
        if !self.config.phonetic.show_preview || self.prev_committed_word.is_empty() {
            return;
        }
        let max_cands = self.config.max_candidates.clamp(1, MAX_CANDIDATES);
        let p2 =
            (!self.prev2_committed_word.is_empty()).then_some(self.prev2_committed_word.as_str());
        let p1 = Some(self.prev_committed_word.as_str());
        let emoji_cands = if self.smart_emoji_standby_active() {
            suggest_context_emojis(p2, &self.prev_committed_word, &self.emoji_prefs, 2)
        } else {
            Vec::new()
        };
        let word_limit = if emoji_cands.is_empty() {
            max_cands
        } else {
            max_cands.saturating_sub(emoji_cands.len()).max(1)
        };
        let mut cands =
            if self.config.phonetic.next_word_prediction && self.config.phonetic.enable_bigrams {
                predict_next_words_with_model(
                    p2,
                    p1,
                    &mut self.smart_cache,
                    self.bigram_model.as_deref(),
                    &self.session_bigrams,
                    word_limit,
                    current_unix_secs(),
                    self.config.phonetic.smart_cache_enabled,
                )
            } else {
                Vec::new()
            };
        for emoji in emoji_cands {
            if cands.len() < max_cands && !cands.contains(&emoji) {
                cands.push(emoji);
            }
        }
        cands.retain(|w| !contains_syloti_nagri(w));
        if !cands.is_empty() {
            self.candidates = cands;
            self.selected_candidate = 0;
            self.standby_candidates = true;
            self.standby_selected = false;
        }
    }

    fn shortcode_mode_active(&self) -> bool {
        self.config.phonetic.smart_emoji_enabled
            && self.config.phonetic.smart_emoji_shortcode
            && self.raw_buffer.len() >= 2
            && self.raw_buffer.starts_with(':')
            && self.raw_buffer.as_bytes()[1].is_ascii_alphanumeric()
    }

    fn codemix_live_enabled(&self) -> bool {
        self.config.phonetic.smart_english_passthrough && self.config.phonetic.show_preview
    }

    fn is_active_url_buffer(&self) -> bool {
        if !self.codemix_live_enabled() {
            return false;
        }
        if self.raw_buffer.contains("://") {
            return true;
        }
        if let Some((host, _)) = self.raw_buffer.split_once('/') {
            return host.contains('.')
                && crate::phonetic::classify_codemix(host)
                    == Some(crate::phonetic::CodeMixKind::Primary);
        }
        false
    }

    fn is_active_email_buffer(&self) -> bool {
        if !self.codemix_live_enabled() {
            return false;
        }
        if let Some((local, _)) = self.raw_buffer.split_once('@') {
            return !local.is_empty()
                && local
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'+'));
        }
        false
    }

    fn allows_domain_continuation(&self, ch: char) -> bool {
        if !self.codemix_live_enabled() || !ch.is_ascii_alphabetic() {
            return false;
        }
        let bytes = self.raw_buffer.as_bytes();
        if bytes.len() < 2
            || bytes[bytes.len() - 1] != b'.'
            || !bytes[bytes.len() - 2].is_ascii_alphanumeric()
            || !bytes.iter().any(|b| b.is_ascii_alphabetic())
        {
            return false;
        }
        !bytes.iter().any(|b| matches!(b, b'`' | b'^' | b','))
    }

    fn allows_codemix_char(&self, ch: char) -> bool {
        if !self.codemix_live_enabled() || self.raw_buffer.is_empty() {
            return false;
        }
        if self.raw_buffer.contains('`')
            || self.raw_buffer.contains(",,")
            || self.raw_buffer.contains('^')
        {
            return false;
        }
        if self.is_active_url_buffer() {
            return ch.is_ascii_alphanumeric()
                || matches!(
                    ch,
                    '.' | '_' | '-' | ':' | '/' | '?' | '=' | '&' | '%' | '#' | '+' | '~'
                );
        }
        if self.is_active_email_buffer() {
            return ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-' | '+');
        }
        if ch == '/' {
            let lower = self.raw_buffer.to_ascii_lowercase();
            if matches!(
                lower.as_str(),
                "http:" | "https:" | "ftp:" | "http:/" | "https:/" | "ftp:/"
            ) {
                return true;
            }
            return self.raw_buffer.contains('.')
                && crate::phonetic::classify_codemix(&self.raw_buffer)
                    == Some(crate::phonetic::CodeMixKind::Primary);
        }
        if ch == '@' {
            return self
                .raw_buffer
                .bytes()
                .last()
                .is_some_and(|b| b.is_ascii_alphanumeric())
                && self
                    .raw_buffer
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'+'));
        }
        if ch == '_' {
            return self
                .raw_buffer
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                && self.raw_buffer.bytes().any(|b| b.is_ascii_alphanumeric());
        }
        false
    }

    fn smart_emoji_standby_active(&self) -> bool {
        self.config.phonetic.smart_emoji_enabled && self.config.phonetic.smart_emoji_standby
    }

    fn smart_emoji_inline_active(&self) -> bool {
        self.config.phonetic.smart_emoji_enabled && self.config.phonetic.smart_emoji_inline
    }

    fn commit_chosen_token(&mut self, token: &str, ends_sentence: bool, weight: f32) {
        if lookup_entry_by_glyph(token).is_some() {
            self.record_emoji_pick(token);
            self.prev_committed_word.clear();
            self.prev2_committed_word.clear();
            self.last_commit_info = None;
            return;
        }
        if self.config.layout == LayoutKind::SylhetiPhonetic || contains_syloti_nagri(token) {
            self.prev_committed_word.clear();
            self.prev2_committed_word.clear();
            self.last_commit_info = None;
            self.pending_correction_from = None;
            return;
        }
        let now = current_unix_secs();
        let raw_copy = self.raw_buffer.clone();
        if !raw_copy.is_empty() && !raw_copy.starts_with(':') {
            let clean_raw = raw_copy.trim_end_matches('.').trim_end_matches(',');
            let clean_tok = token
                .trim()
                .trim_end_matches(['।', '.', ',', ':', ';', '!', '?']);
            let is_codemix_primary = self.codemix_live_enabled()
                && crate::phonetic::classify_codemix(clean_raw)
                    == Some(crate::phonetic::CodeMixKind::Primary)
                && clean_tok == clean_raw;
            if is_codemix_primary {
                // Keep URLs, emails, identifiers, and acronyms out of Bengali learning/bigrams.
                self.prev_committed_word.clear();
                self.prev2_committed_word.clear();
                self.last_commit_info = None;
                return;
            }
            let raw_render = self.transliterate_for_active_layout(clean_raw, self.config.phonetic);
            let auto_replaced = clean_tok != raw_render;
            self.last_commit_info = Some(LastCommitInfo {
                raw_ascii: clean_raw.to_owned(),
                committed: clean_tok.to_owned(),
                auto_replaced,
                committed_at: now,
            });
            if self.config.phonetic.smart_cache_enabled
                && self.config.phonetic.learn_roman_picks
                && !clean_raw.is_empty()
                && !clean_raw.contains('.')
            {
                if let Some((prev_raw, rejected, ts)) = self.pending_correction_from.take() {
                    if prev_raw == clean_raw && now.saturating_sub(ts) <= 15 {
                        self.smart_cache
                            .record_correction(clean_raw, &rejected, clean_tok, now);
                    } else {
                        self.smart_cache
                            .record_roman_pick(clean_raw, clean_tok, weight, now);
                    }
                } else {
                    self.smart_cache
                        .record_roman_pick(clean_raw, clean_tok, weight, now);
                }
            }
        }
        self.record_committed_word_with_weight(token, ends_sentence, weight);
    }

    fn record_fixed_committed_fragment(&mut self, fragment: &str) {
        let end_sentence =
            fragment.contains('।') || fragment.contains('!') || fragment.contains('?');
        let has_punct = end_sentence
            || fragment.contains(',')
            || fragment.contains(';')
            || fragment.contains(':');
        if has_punct {
            let trimmed = fragment.trim_matches(|c: char| {
                !c.is_alphanumeric() && !matches!(c, '\u{0980}'..='\u{09FF}')
            });
            if !trimmed.is_empty() {
                self.shadow_fixed_word.push_str(trimmed);
            }
            if !self.shadow_fixed_word.is_empty() {
                let w = std::mem::take(&mut self.shadow_fixed_word);
                self.record_committed_word_with_weight(&w, end_sentence, 1.0);
            }
            self.clear_standby();
            return;
        }
        if self.shadow_fixed_word.len() + fragment.len() > MAX_RAW_BUFFER_LEN * 2 {
            self.shadow_fixed_word.clear();
        }
        self.shadow_fixed_word.push_str(fragment);
        self.refresh_fixed_completions();
    }

    fn refresh_fixed_completions(&mut self) {
        if !self.config.phonetic.show_preview || !self.config.phonetic.dictionary_prediction {
            self.clear_standby();
            return;
        }
        let max_cands = self.config.max_candidates.clamp(1, MAX_CANDIDATES);
        let p2 =
            (!self.prev2_committed_word.is_empty()).then_some(self.prev2_committed_word.as_str());
        let p1 =
            (!self.prev_committed_word.is_empty()).then_some(self.prev_committed_word.as_str());
        let mut cands = rank_fixed_completions(FixedGuessInput {
            shadow_prefix: &self.shadow_fixed_word,
            dict: &self.dict,
            cache: &mut self.smart_cache,
            prev2: p2,
            prev1: p1,
            max_candidates: max_cands,
            now_secs: current_unix_secs(),
            use_cache: self.config.phonetic.smart_cache_enabled,
        });
        if self.smart_emoji_inline_active() && !self.shadow_fixed_word.is_empty() {
            if let Some(emoji) =
                suggest_context_emojis(None, &self.shadow_fixed_word, &self.emoji_prefs, 1)
                    .into_iter()
                    .next()
            {
                if !cands.contains(&emoji) {
                    if cands.len() < max_cands {
                        cands.push(emoji);
                    } else if max_cands >= 2 {
                        cands[max_cands - 1] = emoji;
                    }
                }
            }
        }
        cands.retain(|w| !contains_syloti_nagri(w));
        self.candidates = cands;
        self.selected_candidate = 0;
        self.standby_candidates = !self.candidates.is_empty();
        self.standby_selected = false;
    }

    fn step_standby_selection(&mut self, forward: bool) -> EngineAction {
        if self.candidates.is_empty() {
            return EngineAction::default();
        }
        if !self.standby_selected {
            self.standby_selected = true;
            self.selected_candidate = if forward {
                0
            } else {
                self.candidates.len() - 1
            };
        } else if forward {
            self.selected_candidate = (self.selected_candidate + 1) % self.candidates.len();
        } else if self.selected_candidate == 0 {
            self.selected_candidate = self.candidates.len() - 1;
        } else {
            self.selected_candidate -= 1;
        }
        let cand = self
            .candidates
            .get(self.selected_candidate)
            .map(String::as_str)
            .unwrap_or("");
        self.preedit = if !self.config.layout.is_phonetic() && !self.shadow_fixed_word.is_empty() {
            cand.strip_prefix(&self.shadow_fixed_word)
                .unwrap_or(cand)
                .to_owned()
        } else {
            cand.to_owned()
        };
        self.action_with_candidates(true, String::new())
    }

    fn commit_standby_selection(&mut self, trailing_space: bool) -> EngineAction {
        let full_word = self
            .candidates
            .get(self.selected_candidate)
            .cloned()
            .unwrap_or_default();
        let mut commit = if !self.config.layout.is_phonetic() && !self.shadow_fixed_word.is_empty()
        {
            full_word
                .strip_prefix(&self.shadow_fixed_word)
                .unwrap_or(&full_word)
                .to_owned()
        } else {
            full_word.clone()
        };
        let is_emoji = lookup_entry_by_glyph(&full_word).is_some();
        if !is_emoji {
            self.record_recent_pick(&full_word);
        }
        self.commit_chosen_token(&full_word, !trailing_space, 3.0);
        self.shadow_fixed_word.clear();
        self.preedit.clear();
        self.clear_standby();
        if trailing_space && !commit.is_empty() {
            commit.push(' ');
            if !is_emoji {
                self.populate_next_word_standby();
            }
        }
        EngineAction {
            consume: true,
            commit,
            candidates: self.candidates.clone(),
            ..EngineAction::default()
        }
    }

    fn flush_pending_fixed_kar(
        &mut self,
        kar: char,
        sentence_end: bool,
        suffix: Option<char>,
        recompute_standby: bool,
    ) -> EngineAction {
        let mut commit = kar.to_string();
        if std::mem::take(&mut self.pending_fixed_chandrabindu) {
            commit.push('ঁ');
        }
        let commit_nfc: String = commit.nfc().collect();
        let full = format!("{}{}", self.shadow_fixed_word, commit_nfc);
        self.shadow_fixed_word.clear();
        self.record_committed_word_with_weight(&full, sentence_end, 1.0);
        self.preedit.clear();
        self.clear_standby();
        let out_commit = match suffix {
            Some(ch) => {
                let mut with_suffix = commit_nfc;
                with_suffix.push(ch);
                with_suffix.nfc().collect()
            }
            None => commit_nfc,
        };
        if recompute_standby {
            self.populate_next_word_standby();
        }
        EngineAction {
            consume: true,
            commit: out_commit,
            candidates: self.candidates.clone(),
            ..EngineAction::default()
        }
    }

    fn action_with_candidates(&self, consume: bool, commit: String) -> EngineAction {
        EngineAction {
            consume,
            preedit: self.preedit.clone(),
            commit,
            candidates: self.candidates.clone(),
            selected_candidate: self.selected_candidate,
            cursor_chars: self.preedit.chars().count(),
        }
    }

    fn record_recent_pick(&mut self, word: &str) {
        if word.is_empty() || contains_syloti_nagri(word) {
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
    ch.is_ascii_alphanumeric() || matches!(ch, '`' | '^' | ':' | '.' | ',')
}

fn single_prebase_kar(s: &str) -> Option<char> {
    let mut chars = s.chars();
    let ch = chars.next()?;
    if chars.next().is_none() && matches!(ch, 'ি' | 'ে' | 'ৈ') {
        Some(ch)
    } else {
        None
    }
}

fn is_bengali_consonant(ch: char) -> bool {
    matches!(ch, 'ক'..='হ' | '\u{09DC}' | '\u{09DD}' | '\u{09DF}')
}

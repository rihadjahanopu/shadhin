use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::activation::ActivationConfig;
use crate::dict::fold_bengali_key;
use crate::engine::{KeyCode, Modifiers, MAX_CANDIDATES, MAX_USER_WORDS};
use crate::layout::LayoutKind;

/// Current configuration schema version persisted in `settings.ini`.
pub const CONFIG_SCHEMA_VERSION: u32 = 2;

/// Maximum serialized config/TSV payload accepted during parsing.
pub const MAX_CONFIG_BYTES: usize = 256 * 1024;

/// Diagnostics returned when loading configuration with self-healing backup recovery.
#[derive(Debug, Clone)]
pub struct ConfigLoadReport {
    pub config: AppConfig,
    pub schema_version_read: u32,
    pub recovered_from_backup: bool,
    pub corrupt_preserved: bool,
    pub used_defaults: bool,
}

/// Maximum bounded user AutoCorrect entries.
pub const MAX_AUTOCORRECT_RULES: usize = 2048;

/// Built-in default visual theme presets (plus user-customizable `Custom` palette).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeKind {
    AvroClassicBlue,
    #[default]
    GraphiteDark,
    EmeraldBangla,
    DaylightPaper,
    Custom,
}

impl ThemeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AvroClassicBlue => "avro_classic_blue",
            Self::GraphiteDark => "graphite_dark",
            Self::EmeraldBangla => "emerald_bangla",
            Self::DaylightPaper => "daylight_paper",
            Self::Custom => "custom",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::AvroClassicBlue => "Avro Classic Blue",
            Self::GraphiteDark => "Modern Graphite Dark",
            Self::EmeraldBangla => "Emerald Bangla",
            Self::DaylightPaper => "Daylight Paper",
            Self::Custom => "Custom Theme",
        }
    }

    pub fn from_config_str(val: &str) -> Self {
        match val.trim() {
            "avro_classic_blue" => Self::AvroClassicBlue,
            "emerald_bangla" => Self::EmeraldBangla,
            "daylight_paper" => Self::DaylightPaper,
            "custom" => Self::Custom,
            _ => Self::GraphiteDark,
        }
    }

    pub const ALL: &'static [Self] = &[
        Self::AvroClassicBlue,
        Self::GraphiteDark,
        Self::EmeraldBangla,
        Self::DaylightPaper,
        Self::Custom,
    ];
}

/// Active digit output mode (`Bengali` `০-৯` vs `Ascii` `0-9`), toggleable live from Top Bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum NumeralMode {
    #[default]
    Bengali = 0,
    Ascii = 1,
}

impl NumeralMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bengali => "bengali",
            Self::Ascii => "ascii",
        }
    }

    pub fn from_config_str(val: &str) -> Self {
        match val.trim() {
            "ascii" | "english" | "en" | "0" => Self::Ascii,
            _ => Self::Bengali,
        }
    }

    pub fn from_u8(val: u8) -> Self {
        if val == 1 {
            Self::Ascii
        } else {
            Self::Bengali
        }
    }

    pub fn toggled(self) -> Self {
        match self {
            Self::Bengali => Self::Ascii,
            Self::Ascii => Self::Bengali,
        }
    }
}

/// Companion UI language selector (`English` or `বাংলা`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UiLanguage {
    #[default]
    English,
    Bengali,
}

/// Linux preedit rendering mode shared by Fcitx5, IBus, and Settings UI (`settings.ini`).
/// Keeps `bangla_core.h` FFI ABI untouched while preventing Qt/DTK underline shaping breaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LinuxPreeditMode {
    /// Automatic per-app selection: Plain (no underline) for Qt/DTK editors, Inline elsewhere.
    #[default]
    Auto,
    /// Classic underlined inline client preedit everywhere.
    Inline,
    /// Inline client preedit without underline (preserves HarfBuzz Indic shaping).
    Plain,
    /// External IM popup panel (avoids inline preedit events entirely).
    Panel,
}

impl LinuxPreeditMode {
    pub const ALL: &'static [Self] = &[Self::Auto, Self::Inline, Self::Plain, Self::Panel];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Inline => "inline",
            Self::Plain => "plain",
            Self::Panel => "panel",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (Recommended)",
            Self::Inline => "Inline (Underline)",
            Self::Plain => "Plain (No Underline)",
            Self::Panel => "Panel (Popup)",
        }
    }

    pub fn from_config_str(val: &str) -> Self {
        match val.trim().to_ascii_lowercase().as_str() {
            "inline" | "underline" => Self::Inline,
            "plain" | "no_underline" | "nounderline" => Self::Plain,
            "panel" | "external" | "popup" => Self::Panel,
            _ => Self::Auto,
        }
    }

    /// Returns true if `program` identifies a Qt/DTK editor where underlined inline preedit
    /// can split HarfBuzz Indic conjunct shaping.
    pub fn is_qt_or_dtk_program(program: &str) -> bool {
        if program.is_empty() {
            return false;
        }
        let lower = program.to_ascii_lowercase();
        const NEEDLES: &[&str] = &[
            "deepin-editor",
            "dde-",
            "dtk",
            "kate",
            "kwrite",
            "konsole",
            "qterminal",
            "featherpad",
            "qtcreator",
            "kdevelop",
            "texstudio",
            "keepassxc",
            "qownnotes",
            "falkon",
            "okular",
        ];
        NEEDLES.iter().any(|n| lower.contains(n))
    }

    /// Resolves whether inline preedit should attach an underline attribute for `program`.
    pub fn should_underline_for_program(self, program: &str) -> bool {
        match self {
            Self::Auto => !Self::is_qt_or_dtk_program(program),
            Self::Inline => true,
            Self::Plain | Self::Panel => false,
        }
    }
}

impl UiLanguage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Bengali => "bn",
        }
    }

    pub fn from_config_str(val: &str) -> Self {
        match val.trim() {
            "bn" | "bengali" => Self::Bengali,
            _ => Self::English,
        }
    }
}

/// Top bar close button action parity with Avro Keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CloseAction {
    #[default]
    JumpToTray,
    Exit,
}

impl CloseAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::JumpToTray => "jump_to_tray",
            Self::Exit => "exit",
        }
    }

    pub fn from_config_str(val: &str) -> Self {
        match val.trim() {
            "exit" => Self::Exit,
            _ => Self::JumpToTray,
        }
    }
}

/// Candidate and preview typography scale.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CandidateScale {
    Compact,
    #[default]
    Standard,
    Comfortable,
}

impl CandidateScale {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Standard => "standard",
            Self::Comfortable => "comfortable",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Compact => "Compact",
            Self::Standard => "Standard",
            Self::Comfortable => "Comfortable",
        }
    }

    pub fn from_config_str(val: &str) -> Self {
        match val.trim() {
            "compact" => Self::Compact,
            "comfortable" => Self::Comfortable,
            _ => Self::Standard,
        }
    }

    pub const ALL: &'static [Self] = &[Self::Compact, Self::Standard, Self::Comfortable];
}

/// Regional Bengali script/locale profile tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LocaleVariant {
    #[default]
    BnBd,
    BnIn,
}

impl LocaleVariant {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BnBd => "bn-BD",
            Self::BnIn => "bn-IN",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::BnBd => "Bengali (Bangladesh — bn-BD)",
            Self::BnIn => "Bengali (India — bn-IN)",
        }
    }

    pub fn from_config_str(val: &str) -> Self {
        match val.trim() {
            "bn-IN" => Self::BnIn,
            _ => Self::BnBd,
        }
    }

    pub const ALL: &'static [Self] = &[Self::BnBd, Self::BnIn];
}

/// Global Output encoding display mode (`Unicode` is always used for OS IME commits).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutputEncoding {
    #[default]
    Unicode,
    LegacyAnsiHelper,
}

impl OutputEncoding {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unicode => "unicode",
            Self::LegacyAnsiHelper => "ansi_helper",
        }
    }

    pub fn from_config_str(val: &str) -> Self {
        match val.trim() {
            "ansi_helper" => Self::LegacyAnsiHelper,
            _ => Self::Unicode,
        }
    }
}

/// Avro-compatible mode/layout hotkey selections.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HotkeyBinding {
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    #[default]
    F12,
    CtrlSpace,
    CtrlShiftL,
    CtrlShiftE,
    CtrlAltE,
    CtrlAltV,
    AltShiftB,
    SuperSpaceHint,
    Disabled,
}

impl HotkeyBinding {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::F1 => "F1",
            Self::F2 => "F2",
            Self::F3 => "F3",
            Self::F4 => "F4",
            Self::F5 => "F5",
            Self::F6 => "F6",
            Self::F7 => "F7",
            Self::F8 => "F8",
            Self::F9 => "F9",
            Self::F10 => "F10",
            Self::F11 => "F11",
            Self::F12 => "F12",
            Self::CtrlSpace => "Ctrl+Space",
            Self::CtrlShiftL => "Ctrl+Shift+L",
            Self::CtrlShiftE => "Ctrl+Shift+E",
            Self::CtrlAltE => "Ctrl+Alt+E",
            Self::CtrlAltV => "Ctrl+Alt+V",
            Self::AltShiftB => "Alt+Shift+B",
            Self::SuperSpaceHint => "Super+Space",
            Self::Disabled => "Disabled",
        }
    }

    pub fn from_config_str(val: &str) -> Self {
        match val.trim() {
            "F1" => Self::F1,
            "F2" => Self::F2,
            "F3" => Self::F3,
            "F4" => Self::F4,
            "F5" => Self::F5,
            "F6" => Self::F6,
            "F7" => Self::F7,
            "F8" => Self::F8,
            "F9" => Self::F9,
            "F10" => Self::F10,
            "F11" => Self::F11,
            "Ctrl+Space" => Self::CtrlSpace,
            "Ctrl+Shift+L" => Self::CtrlShiftL,
            "Ctrl+Shift+E" => Self::CtrlShiftE,
            "Ctrl+Alt+E" => Self::CtrlAltE,
            "Ctrl+Alt+V" => Self::CtrlAltV,
            "Alt+Shift+B" => Self::AltShiftB,
            "Super+Space" => Self::SuperSpaceHint,
            "Disabled" => Self::Disabled,
            _ => Self::F12,
        }
    }

    pub const MODE_SWITCH_PRESETS: &'static [Self] = &[
        Self::F12,
        Self::CtrlSpace,
        Self::F1,
        Self::F2,
        Self::F3,
        Self::F4,
        Self::F5,
        Self::F6,
        Self::F7,
        Self::F8,
        Self::F9,
        Self::F10,
        Self::F11,
        Self::SuperSpaceHint,
        Self::Disabled,
    ];

    pub const ACTION_PRESETS: &'static [Self] = &[
        Self::CtrlShiftL,
        Self::AltShiftB,
        Self::F8,
        Self::F9,
        Self::F10,
        Self::F11,
        Self::Disabled,
    ];

    pub const VOICE_PRESETS: &'static [Self] = &[
        Self::F7,
        Self::CtrlAltV,
        Self::F6,
        Self::F8,
        Self::F9,
        Self::Disabled,
    ];

    pub const EMOJI_PRESETS: &'static [Self] = &[
        Self::CtrlAltE,
        Self::F6,
        Self::CtrlShiftE,
        Self::F10,
        Self::F11,
        Self::Disabled,
    ];

    /// Returns function key index (`1..=12`) if this binding is `F1..=F12`.
    pub fn fn_key_number(self) -> Option<u8> {
        match self {
            Self::F1 => Some(1),
            Self::F2 => Some(2),
            Self::F3 => Some(3),
            Self::F4 => Some(4),
            Self::F5 => Some(5),
            Self::F6 => Some(6),
            Self::F7 => Some(7),
            Self::F8 => Some(8),
            Self::F9 => Some(9),
            Self::F10 => Some(10),
            Self::F11 => Some(11),
            Self::F12 => Some(12),
            _ => None,
        }
    }

    /// Matches modifier+key hotkeys (`Ctrl+Alt+V`, `Ctrl+Shift+L`, `Ctrl+Space`, `Alt+Shift+B`)
    /// from platform-normalized `(ascii, ctrl, alt, shift, super_key)` flags.
    pub fn matches_combo(
        self,
        ascii: u8,
        ctrl: bool,
        alt: bool,
        shift: bool,
        super_key: bool,
    ) -> bool {
        match self {
            Self::CtrlSpace => ctrl && !alt && !shift && !super_key && ascii == b' ',
            Self::CtrlShiftL => {
                ctrl && shift && !alt && !super_key && ascii.eq_ignore_ascii_case(&b'l')
            }
            Self::CtrlShiftE => {
                ctrl && shift && !alt && !super_key && ascii.eq_ignore_ascii_case(&b'e')
            }
            Self::CtrlAltE => {
                ctrl && alt && !shift && !super_key && ascii.eq_ignore_ascii_case(&b'e')
            }
            Self::CtrlAltV => {
                ctrl && alt && !shift && !super_key && ascii.eq_ignore_ascii_case(&b'v')
            }
            Self::AltShiftB => {
                alt && shift && !ctrl && !super_key && ascii.eq_ignore_ascii_case(&b'b')
            }
            Self::SuperSpaceHint => super_key && !ctrl && !alt && !shift && ascii == b' ',
            _ => false,
        }
    }

    /// Unified key matcher handling both single function keys (`F1..=F12`) and modifier combos.
    pub fn matches_key_event(self, code: KeyCode, ascii: u8, mods: Modifiers) -> bool {
        if let Some(fn_num) = self.fn_key_number() {
            return code == KeyCode::Function && ascii == fn_num && mods.is_empty();
        }
        self.matches_combo(
            ascii,
            mods.contains(Modifiers::CTRL),
            mods.contains(Modifiers::ALT),
            mods.contains(Modifiers::SHIFT),
            mods.contains(Modifiers::SUPER),
        )
    }
}

/// Anti-hallucination strictness policy for the Bengali Voice Typing engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VoiceStrictness {
    FastStreaming,
    #[default]
    Balanced,
    Strict99,
}

impl VoiceStrictness {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::FastStreaming => "fast_streaming",
            Self::Balanced => "balanced",
            Self::Strict99 => "strict_99",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::FastStreaming => "Fast Streaming (CTC Only)",
            Self::Balanced => "Balanced (>= 0.72 Confidence)",
            Self::Strict99 => "Strict 99% Safe Abstain (>= 0.85)",
        }
    }

    pub fn from_config_str(val: &str) -> Self {
        match val.trim() {
            "fast_streaming" => Self::FastStreaming,
            "strict_99" => Self::Strict99,
            _ => Self::Balanced,
        }
    }

    pub const ALL: &'static [Self] = &[Self::Balanced, Self::Strict99, Self::FastStreaming];
}

/// Configuration for the offline Bengali Voice Typing engine (`engine/bangla-voice`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceOptions {
    pub enabled: bool,
    pub strictness: VoiceStrictness,
    pub abstain_threshold_pct: u8,
    pub auto_punctuate: bool,
    pub spoken_commands: bool,
    pub second_pass_verifier: bool,
    pub noise_suppression: bool,
    pub numeral_normalize: bool,
    pub realtime_word_commit: bool,
    pub voice_hotkey: HotkeyBinding,
    pub active_model_pack: String,
    pub mic_device: String,
}

impl Default for VoiceOptions {
    fn default() -> Self {
        Self {
            enabled: true,
            strictness: VoiceStrictness::Balanced,
            abstain_threshold_pct: 72,
            auto_punctuate: true,
            spoken_commands: true,
            second_pass_verifier: true,
            noise_suppression: true,
            numeral_normalize: false,
            realtime_word_commit: true,
            voice_hotkey: HotkeyBinding::F7,
            active_model_pack: "zipformer-bn-int8".to_owned(),
            mic_device: String::new(),
        }
    }
}

/// Options specific to Avro Phonetic transliteration and suggestions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhoneticOptions {
    pub show_preview: bool,
    pub horizontal_candidates: bool,
    pub tab_browses_candidates: bool,
    pub auto_vowel_forming: bool,
    pub auto_correct: bool,
    pub old_style_reph: bool,
    pub pipe_to_dot: bool,
    pub dictionary_prediction: bool,
    pub enable_suffix_synthesis: bool,
    pub enable_bigrams: bool,
    pub smart_cache_enabled: bool,
    pub next_word_prediction: bool,
    pub fuzzy_max_distance: u8,
    pub auto_apply_typo_correction: bool,
    pub case_sensitive_shortcuts: bool,
    pub character_mode_default: bool,
    pub jo_nukta_shift_j: bool,
    pub smart_english_passthrough: bool,
    pub context_agreement_ranking: bool,
    pub learn_corrections: bool,
    pub learn_roman_picks: bool,
    pub smart_emoji_enabled: bool,
    pub smart_emoji_shortcode: bool,
    pub smart_emoji_standby: bool,
    pub smart_emoji_inline: bool,
}

impl Default for PhoneticOptions {
    fn default() -> Self {
        Self {
            show_preview: true,
            horizontal_candidates: true,
            tab_browses_candidates: true,
            auto_vowel_forming: true,
            auto_correct: true,
            old_style_reph: false,
            pipe_to_dot: true,
            dictionary_prediction: true,
            enable_suffix_synthesis: true,
            enable_bigrams: true,
            smart_cache_enabled: true,
            next_word_prediction: true,
            fuzzy_max_distance: 1,
            auto_apply_typo_correction: false,
            case_sensitive_shortcuts: false,
            character_mode_default: true,
            jo_nukta_shift_j: true,
            smart_english_passthrough: true,
            context_agreement_ranking: true,
            learn_corrections: true,
            learn_roman_picks: true,
            smart_emoji_enabled: true,
            smart_emoji_shortcode: true,
            smart_emoji_standby: true,
            smart_emoji_inline: true,
        }
    }
}

/// Options specific to Fixed Layouts (`Probhat` / `Jatiya`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixedLayoutOptions {
    pub modern_kar_reorder: bool,
    pub auto_vowel_forming: bool,
    pub fix_chandrabindu: bool,
    pub old_style_reph: bool,
    pub bengali_numpad: bool,
}

impl Default for FixedLayoutOptions {
    fn default() -> Self {
        Self {
            modern_kar_reorder: true,
            auto_vowel_forming: true,
            fix_chandrabindu: true,
            old_style_reph: false,
            bengali_numpad: true,
        }
    }
}

/// Complete Avro Keyboard parity configuration synchronized between GUI, Tray, and IME adapters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppConfig {
    // Schema & Auto-Activation Precedence
    pub config_schema_version: u32,
    pub activation: ActivationConfig,

    // General
    pub layout: LayoutKind,
    pub max_candidates: usize,
    pub auto_apply_settings: bool,
    pub start_bangla_mode: bool,
    pub run_at_startup: bool,
    pub show_splash: bool,
    pub onboarding_done: bool,
    pub check_for_updates: bool,
    pub start_in_tray: bool,
    pub track_mode_per_window: bool,
    pub enabled_phonetic: bool,
    pub enabled_sylheti_phonetic: bool,
    pub enabled_probhat: bool,
    pub enabled_jatiya: bool,

    // Interface
    pub theme: ThemeKind,
    pub custom_accent_hex: String,
    pub custom_bg_hex: String,
    pub ui_language: UiLanguage,
    pub onboarding_completed: bool,
    pub numeral_mode: NumeralMode,
    pub top_bar_opacity_pct: u8,
    pub fade_when_inactive: bool,
    pub always_on_top: bool,
    pub remember_top_bar_pos: bool,
    pub top_bar_x: i32,
    pub top_bar_y: i32,
    pub close_action: CloseAction,
    pub confirm_on_exit: bool,
    pub candidate_scale: CandidateScale,
    pub ui_font: String,
    pub syloti_font: String,
    pub linux_preedit_mode: LinuxPreeditMode,

    // Global Hotkeys
    pub enable_mode_hotkey: bool,
    pub mode_hotkey: HotkeyBinding,
    pub cycle_layout_hotkey: HotkeyBinding,
    pub toggle_topbar_hotkey: HotkeyBinding,
    pub layout_viewer_hotkey: HotkeyBinding,
    pub emoji_picker_hotkey: HotkeyBinding,
    pub emoji_copy_fallback: bool,

    // Phonetic & Fixed Engine Options
    pub phonetic: PhoneticOptions,
    pub fixed: FixedLayoutOptions,
    pub voice: VoiceOptions,

    // Global Output & Locale
    pub output_encoding: OutputEncoding,
    pub locale: LocaleVariant,

    // User Tables
    pub autocorrect_rules: Vec<(String, String)>,
    pub user_words: Vec<(String, u64)>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            config_schema_version: CONFIG_SCHEMA_VERSION,
            activation: ActivationConfig::default(),
            layout: LayoutKind::Phonetic,
            max_candidates: MAX_CANDIDATES,
            auto_apply_settings: true,
            start_bangla_mode: false,
            run_at_startup: false,
            show_splash: false,
            onboarding_done: false,
            check_for_updates: false,
            start_in_tray: false,
            track_mode_per_window: false,
            enabled_phonetic: true,
            enabled_sylheti_phonetic: false,
            enabled_probhat: true,
            enabled_jatiya: true,
            theme: ThemeKind::GraphiteDark,
            custom_accent_hex: "#14B8A6".to_owned(),
            custom_bg_hex: "#181A20".to_owned(),
            ui_language: UiLanguage::English,
            onboarding_completed: false,
            numeral_mode: NumeralMode::Bengali,
            top_bar_opacity_pct: 92,
            fade_when_inactive: true,
            always_on_top: true,
            remember_top_bar_pos: true,
            top_bar_x: -1,
            top_bar_y: -1,
            close_action: CloseAction::JumpToTray,
            confirm_on_exit: false,
            candidate_scale: CandidateScale::Standard,
            ui_font: "Noto Sans Bengali".to_owned(),
            syloti_font: "Noto Sans Syloti Nagri".to_owned(),
            linux_preedit_mode: LinuxPreeditMode::Auto,
            enable_mode_hotkey: true,
            mode_hotkey: HotkeyBinding::F12,
            cycle_layout_hotkey: HotkeyBinding::CtrlShiftL,
            toggle_topbar_hotkey: HotkeyBinding::F8,
            layout_viewer_hotkey: HotkeyBinding::F9,
            emoji_picker_hotkey: HotkeyBinding::CtrlAltE,
            emoji_copy_fallback: true,
            phonetic: PhoneticOptions::default(),
            fixed: FixedLayoutOptions::default(),
            voice: VoiceOptions::default(),
            output_encoding: OutputEncoding::Unicode,
            locale: LocaleVariant::BnBd,
            autocorrect_rules: Vec::new(),
            user_words: Vec::new(),
        }
    }
}

impl AppConfig {
    /// Serializes settings into a deterministic, human-readable INI string.
    pub fn to_ini(&self) -> String {
        let mut out = String::with_capacity(1024);
        out.push_str("# Shadhin Configuration (shared by GUI, Tray & OS IME adapters)\n");
        out.push_str(&format!(
            "config_schema_version={}\n",
            CONFIG_SCHEMA_VERSION
        ));
        out.push_str(&format!(
            "activation.auto_activate={}\n",
            self.activation.auto_activate
        ));
        out.push_str(&format!(
            "activation.manual_override_cooldown_secs={}\n",
            self.activation.manual_override_cooldown_secs.clamp(5, 3600)
        ));
        out.push_str(&format!(
            "activation.respect_secure_fields={}\n",
            self.activation.respect_secure_fields
        ));
        let overrides_val = self.activation.to_ini_value();
        if !overrides_val.is_empty() {
            out.push_str(&format!("activation.app_overrides={overrides_val}\n"));
        }
        out.push_str(&format!("layout={}\n", layout_to_str(self.layout)));
        out.push_str(&format!(
            "max_candidates={}\n",
            self.max_candidates.clamp(1, MAX_CANDIDATES)
        ));
        out.push_str(&format!(
            "auto_apply_settings={}\n",
            self.auto_apply_settings
        ));
        out.push_str(&format!("start_bangla_mode={}\n", self.start_bangla_mode));
        out.push_str(&format!("run_at_startup={}\n", self.run_at_startup));
        out.push_str(&format!("show_splash={}\n", self.show_splash));
        out.push_str(&format!("onboarding_done={}\n", self.onboarding_done));
        out.push_str(&format!("check_for_updates={}\n", self.check_for_updates));
        out.push_str(&format!("start_in_tray={}\n", self.start_in_tray));
        out.push_str(&format!(
            "track_mode_per_window={}\n",
            self.track_mode_per_window
        ));
        out.push_str(&format!("enabled_phonetic={}\n", self.enabled_phonetic));
        out.push_str(&format!(
            "enabled_sylheti_phonetic={}\n",
            self.enabled_sylheti_phonetic
        ));
        out.push_str(&format!("enabled_probhat={}\n", self.enabled_probhat));
        out.push_str(&format!("enabled_jatiya={}\n", self.enabled_jatiya));

        out.push_str(&format!("theme={}\n", self.theme.as_str()));
        out.push_str(&format!(
            "custom_accent_hex={}\n",
            sanitize_hex_color(&self.custom_accent_hex, "#14B8A6")
        ));
        out.push_str(&format!(
            "custom_bg_hex={}\n",
            sanitize_hex_color(&self.custom_bg_hex, "#181A20")
        ));
        out.push_str(&format!("ui_language={}\n", self.ui_language.as_str()));
        out.push_str(&format!(
            "onboarding_completed={}\n",
            self.onboarding_completed
        ));
        out.push_str(&format!("numeral_mode={}\n", self.numeral_mode.as_str()));
        out.push_str(&format!(
            "linux_preedit_mode={}\n",
            self.linux_preedit_mode.as_str()
        ));
        out.push_str(&format!(
            "top_bar_opacity_pct={}\n",
            self.top_bar_opacity_pct.clamp(25, 100)
        ));
        out.push_str(&format!("fade_when_inactive={}\n", self.fade_when_inactive));
        out.push_str(&format!("always_on_top={}\n", self.always_on_top));
        out.push_str(&format!(
            "remember_top_bar_pos={}\n",
            self.remember_top_bar_pos
        ));
        out.push_str(&format!("top_bar_x={}\n", self.top_bar_x));
        out.push_str(&format!("top_bar_y={}\n", self.top_bar_y));
        out.push_str(&format!("close_action={}\n", self.close_action.as_str()));
        out.push_str(&format!("confirm_on_exit={}\n", self.confirm_on_exit));
        out.push_str(&format!(
            "candidate_scale={}\n",
            self.candidate_scale.as_str()
        ));
        out.push_str(&format!(
            "ui_font={}\n",
            sanitize_single_line(&self.ui_font)
        ));
        out.push_str(&format!(
            "syloti_font={}\n",
            sanitize_single_line(&self.syloti_font)
        ));

        out.push_str(&format!("enable_mode_hotkey={}\n", self.enable_mode_hotkey));
        out.push_str(&format!("mode_hotkey={}\n", self.mode_hotkey.as_str()));
        out.push_str(&format!(
            "cycle_layout_hotkey={}\n",
            self.cycle_layout_hotkey.as_str()
        ));
        out.push_str(&format!(
            "toggle_topbar_hotkey={}\n",
            self.toggle_topbar_hotkey.as_str()
        ));
        out.push_str(&format!(
            "layout_viewer_hotkey={}\n",
            self.layout_viewer_hotkey.as_str()
        ));
        out.push_str(&format!(
            "emoji_picker_hotkey={}\n",
            self.emoji_picker_hotkey.as_str()
        ));
        out.push_str(&format!(
            "emoji_copy_fallback={}\n",
            self.emoji_copy_fallback
        ));

        out.push_str(&format!(
            "phonetic.show_preview={}\n",
            self.phonetic.show_preview
        ));
        out.push_str(&format!(
            "phonetic.horizontal_candidates={}\n",
            self.phonetic.horizontal_candidates
        ));
        out.push_str(&format!(
            "phonetic.tab_browses_candidates={}\n",
            self.phonetic.tab_browses_candidates
        ));
        out.push_str(&format!(
            "phonetic.auto_vowel_forming={}\n",
            self.phonetic.auto_vowel_forming
        ));
        out.push_str(&format!(
            "phonetic.auto_correct={}\n",
            self.phonetic.auto_correct
        ));
        out.push_str(&format!(
            "phonetic.old_style_reph={}\n",
            self.phonetic.old_style_reph
        ));
        out.push_str(&format!(
            "phonetic.pipe_to_dot={}\n",
            self.phonetic.pipe_to_dot
        ));
        out.push_str(&format!(
            "phonetic.dictionary_prediction={}\n",
            self.phonetic.dictionary_prediction
        ));
        out.push_str(&format!(
            "phonetic.enable_suffix_synthesis={}\n",
            self.phonetic.enable_suffix_synthesis
        ));
        out.push_str(&format!(
            "phonetic.enable_bigrams={}\n",
            self.phonetic.enable_bigrams
        ));
        out.push_str(&format!(
            "phonetic.smart_cache_enabled={}\n",
            self.phonetic.smart_cache_enabled
        ));
        out.push_str(&format!(
            "phonetic.next_word_prediction={}\n",
            self.phonetic.next_word_prediction
        ));
        out.push_str(&format!(
            "phonetic.fuzzy_max_distance={}\n",
            self.phonetic.fuzzy_max_distance.min(2)
        ));
        out.push_str(&format!(
            "phonetic.auto_apply_typo_correction={}\n",
            self.phonetic.auto_apply_typo_correction
        ));
        out.push_str(&format!(
            "phonetic.case_sensitive_shortcuts={}\n",
            self.phonetic.case_sensitive_shortcuts
        ));
        out.push_str(&format!(
            "phonetic.character_mode_default={}\n",
            self.phonetic.character_mode_default
        ));
        out.push_str(&format!(
            "phonetic.jo_nukta_shift_j={}\n",
            self.phonetic.jo_nukta_shift_j
        ));
        out.push_str(&format!(
            "phonetic.smart_english_passthrough={}\n",
            self.phonetic.smart_english_passthrough
        ));
        out.push_str(&format!(
            "phonetic.context_agreement_ranking={}\n",
            self.phonetic.context_agreement_ranking
        ));
        out.push_str(&format!(
            "phonetic.learn_corrections={}\n",
            self.phonetic.learn_corrections
        ));
        out.push_str(&format!(
            "phonetic.learn_roman_picks={}\n",
            self.phonetic.learn_roman_picks
        ));
        out.push_str(&format!(
            "phonetic.smart_emoji_enabled={}\n",
            self.phonetic.smart_emoji_enabled
        ));
        out.push_str(&format!(
            "phonetic.smart_emoji_shortcode={}\n",
            self.phonetic.smart_emoji_shortcode
        ));
        out.push_str(&format!(
            "phonetic.smart_emoji_standby={}\n",
            self.phonetic.smart_emoji_standby
        ));
        out.push_str(&format!(
            "phonetic.smart_emoji_inline={}\n",
            self.phonetic.smart_emoji_inline
        ));

        out.push_str(&format!(
            "fixed.modern_kar_reorder={}\n",
            self.fixed.modern_kar_reorder
        ));
        out.push_str(&format!(
            "fixed.auto_vowel_forming={}\n",
            self.fixed.auto_vowel_forming
        ));
        out.push_str(&format!(
            "fixed.fix_chandrabindu={}\n",
            self.fixed.fix_chandrabindu
        ));
        out.push_str(&format!(
            "fixed.old_style_reph={}\n",
            self.fixed.old_style_reph
        ));
        out.push_str(&format!(
            "fixed.bengali_numpad={}\n",
            self.fixed.bengali_numpad
        ));

        out.push_str(&format!(
            "output_encoding={}\n",
            self.output_encoding.as_str()
        ));
        out.push_str(&format!("locale={}\n", self.locale.as_str()));

        out.push_str(&format!("voice.enabled={}\n", self.voice.enabled));
        out.push_str(&format!(
            "voice.strictness={}\n",
            self.voice.strictness.as_str()
        ));
        out.push_str(&format!(
            "voice.abstain_threshold_pct={}\n",
            self.voice.abstain_threshold_pct.clamp(50, 98)
        ));
        out.push_str(&format!(
            "voice.auto_punctuate={}\n",
            self.voice.auto_punctuate
        ));
        out.push_str(&format!(
            "voice.spoken_commands={}\n",
            self.voice.spoken_commands
        ));
        out.push_str(&format!(
            "voice.second_pass_verifier={}\n",
            self.voice.second_pass_verifier
        ));
        out.push_str(&format!(
            "voice.noise_suppression={}\n",
            self.voice.noise_suppression
        ));
        out.push_str(&format!(
            "voice.numeral_normalize={}\n",
            self.voice.numeral_normalize
        ));
        out.push_str(&format!(
            "voice.realtime_word_commit={}\n",
            self.voice.realtime_word_commit
        ));
        out.push_str(&format!(
            "voice.voice_hotkey={}\n",
            self.voice.voice_hotkey.as_str()
        ));
        out.push_str(&format!(
            "voice.active_model_pack={}\n",
            sanitize_single_line(&self.voice.active_model_pack)
        ));
        out.push_str(&format!(
            "voice.mic_device={}\n",
            sanitize_single_line(&self.voice.mic_device)
        ));
        out
    }

    /// Parses bounded key=value settings, keeping safe defaults for missing or malformed lines.
    pub fn from_ini(raw: &str) -> Self {
        let mut cfg = Self::default();
        if raw.len() > MAX_CONFIG_BYTES {
            return cfg;
        }
        let mut saw_any_key = false;
        let mut saw_onboarding = false;
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
                continue;
            }
            let Some((k, v)) = trimmed.split_once('=') else {
                continue;
            };
            saw_any_key = true;
            let key = k.trim();
            let val = v.trim();
            match key {
                "layout" => cfg.layout = str_to_layout(val),
                "max_candidates" => {
                    if let Ok(n) = val.parse::<usize>() {
                        cfg.max_candidates = n.clamp(1, MAX_CANDIDATES);
                    }
                }
                "auto_apply_settings" => {
                    cfg.auto_apply_settings = parse_bool(val, cfg.auto_apply_settings)
                }
                "start_bangla_mode" => {
                    cfg.start_bangla_mode = parse_bool(val, cfg.start_bangla_mode)
                }
                "run_at_startup" => cfg.run_at_startup = parse_bool(val, cfg.run_at_startup),
                "show_splash" => cfg.show_splash = parse_bool(val, cfg.show_splash),
                "onboarding_done" => {
                    saw_onboarding = true;
                    cfg.onboarding_done = parse_bool(val, cfg.onboarding_done);
                }
                "check_for_updates" => {
                    cfg.check_for_updates = parse_bool(val, cfg.check_for_updates)
                }
                "start_in_tray" => cfg.start_in_tray = parse_bool(val, cfg.start_in_tray),
                "track_mode_per_window" => {
                    cfg.track_mode_per_window = parse_bool(val, cfg.track_mode_per_window)
                }
                "enabled_phonetic" => cfg.enabled_phonetic = parse_bool(val, cfg.enabled_phonetic),
                "enabled_sylheti_phonetic" => {
                    cfg.enabled_sylheti_phonetic = parse_bool(val, cfg.enabled_sylheti_phonetic)
                }
                "enabled_probhat" => cfg.enabled_probhat = parse_bool(val, cfg.enabled_probhat),
                "enabled_jatiya" => cfg.enabled_jatiya = parse_bool(val, cfg.enabled_jatiya),
                "theme" => cfg.theme = ThemeKind::from_config_str(val),
                "top_bar_opacity_pct" => {
                    if let Ok(n) = val.parse::<u8>() {
                        cfg.top_bar_opacity_pct = n.clamp(25, 100);
                    }
                }
                "fade_when_inactive" => {
                    cfg.fade_when_inactive = parse_bool(val, cfg.fade_when_inactive)
                }
                "always_on_top" => cfg.always_on_top = parse_bool(val, cfg.always_on_top),
                "remember_top_bar_pos" => {
                    cfg.remember_top_bar_pos = parse_bool(val, cfg.remember_top_bar_pos)
                }
                "top_bar_x" => {
                    if let Ok(x) = val.parse::<i32>() {
                        cfg.top_bar_x = x;
                    }
                }
                "top_bar_y" => {
                    if let Ok(y) = val.parse::<i32>() {
                        cfg.top_bar_y = y;
                    }
                }
                "close_action" => cfg.close_action = CloseAction::from_config_str(val),
                "confirm_on_exit" => cfg.confirm_on_exit = parse_bool(val, cfg.confirm_on_exit),
                "candidate_scale" => cfg.candidate_scale = CandidateScale::from_config_str(val),
                "ui_font" => {
                    let clean = sanitize_single_line(val);
                    if !clean.is_empty() {
                        cfg.ui_font = clean;
                    }
                }
                "syloti_font" => {
                    let clean = sanitize_single_line(val);
                    if !clean.is_empty() {
                        cfg.syloti_font = clean;
                    }
                }
                "enable_mode_hotkey" => {
                    cfg.enable_mode_hotkey = parse_bool(val, cfg.enable_mode_hotkey)
                }
                "mode_hotkey" => cfg.mode_hotkey = HotkeyBinding::from_config_str(val),
                "cycle_layout_hotkey" => {
                    cfg.cycle_layout_hotkey = HotkeyBinding::from_config_str(val)
                }
                "toggle_topbar_hotkey" => {
                    cfg.toggle_topbar_hotkey = HotkeyBinding::from_config_str(val)
                }
                "layout_viewer_hotkey" => {
                    cfg.layout_viewer_hotkey = HotkeyBinding::from_config_str(val)
                }
                "emoji_picker_hotkey" => {
                    cfg.emoji_picker_hotkey = HotkeyBinding::from_config_str(val)
                }
                "emoji_copy_fallback" => {
                    cfg.emoji_copy_fallback = parse_bool(val, cfg.emoji_copy_fallback)
                }
                "phonetic.show_preview" => {
                    cfg.phonetic.show_preview = parse_bool(val, cfg.phonetic.show_preview)
                }
                "phonetic.horizontal_candidates" => {
                    cfg.phonetic.horizontal_candidates =
                        parse_bool(val, cfg.phonetic.horizontal_candidates)
                }
                "phonetic.tab_browses_candidates" => {
                    cfg.phonetic.tab_browses_candidates =
                        parse_bool(val, cfg.phonetic.tab_browses_candidates)
                }
                "phonetic.auto_vowel_forming" => {
                    cfg.phonetic.auto_vowel_forming =
                        parse_bool(val, cfg.phonetic.auto_vowel_forming)
                }
                "phonetic.auto_correct" => {
                    cfg.phonetic.auto_correct = parse_bool(val, cfg.phonetic.auto_correct)
                }
                "phonetic.old_style_reph" => {
                    cfg.phonetic.old_style_reph = parse_bool(val, cfg.phonetic.old_style_reph)
                }
                "phonetic.pipe_to_dot" => {
                    cfg.phonetic.pipe_to_dot = parse_bool(val, cfg.phonetic.pipe_to_dot)
                }
                "phonetic.dictionary_prediction" => {
                    cfg.phonetic.dictionary_prediction =
                        parse_bool(val, cfg.phonetic.dictionary_prediction)
                }
                "phonetic.enable_suffix_synthesis" => {
                    cfg.phonetic.enable_suffix_synthesis =
                        parse_bool(val, cfg.phonetic.enable_suffix_synthesis)
                }
                "phonetic.enable_bigrams" => {
                    cfg.phonetic.enable_bigrams = parse_bool(val, cfg.phonetic.enable_bigrams)
                }
                "phonetic.smart_cache_enabled" => {
                    cfg.phonetic.smart_cache_enabled =
                        parse_bool(val, cfg.phonetic.smart_cache_enabled)
                }
                "phonetic.next_word_prediction" => {
                    cfg.phonetic.next_word_prediction =
                        parse_bool(val, cfg.phonetic.next_word_prediction)
                }
                "phonetic.fuzzy_max_distance" => {
                    if let Ok(d) = val.parse::<u8>() {
                        cfg.phonetic.fuzzy_max_distance = d.min(2);
                    }
                }
                "phonetic.auto_apply_typo_correction" => {
                    cfg.phonetic.auto_apply_typo_correction =
                        parse_bool(val, cfg.phonetic.auto_apply_typo_correction)
                }
                "phonetic.case_sensitive_shortcuts" => {
                    cfg.phonetic.case_sensitive_shortcuts =
                        parse_bool(val, cfg.phonetic.case_sensitive_shortcuts)
                }
                "phonetic.character_mode_default" => {
                    cfg.phonetic.character_mode_default =
                        parse_bool(val, cfg.phonetic.character_mode_default)
                }
                "phonetic.jo_nukta_shift_j" => {
                    cfg.phonetic.jo_nukta_shift_j = parse_bool(val, cfg.phonetic.jo_nukta_shift_j)
                }
                "phonetic.smart_english_passthrough" => {
                    cfg.phonetic.smart_english_passthrough =
                        parse_bool(val, cfg.phonetic.smart_english_passthrough)
                }
                "phonetic.context_agreement_ranking" => {
                    cfg.phonetic.context_agreement_ranking =
                        parse_bool(val, cfg.phonetic.context_agreement_ranking)
                }
                "phonetic.learn_corrections" => {
                    cfg.phonetic.learn_corrections = parse_bool(val, cfg.phonetic.learn_corrections)
                }
                "phonetic.learn_roman_picks" => {
                    cfg.phonetic.learn_roman_picks = parse_bool(val, cfg.phonetic.learn_roman_picks)
                }
                "custom_accent_hex" => {
                    cfg.custom_accent_hex = sanitize_hex_color(val, &cfg.custom_accent_hex)
                }
                "custom_bg_hex" => cfg.custom_bg_hex = sanitize_hex_color(val, &cfg.custom_bg_hex),
                "ui_language" => cfg.ui_language = UiLanguage::from_config_str(val),
                "onboarding_completed" => {
                    cfg.onboarding_completed = parse_bool(val, cfg.onboarding_completed)
                }
                "numeral_mode" => cfg.numeral_mode = NumeralMode::from_config_str(val),
                "linux_preedit_mode" => {
                    cfg.linux_preedit_mode = LinuxPreeditMode::from_config_str(val)
                }
                "phonetic.smart_emoji_enabled" => {
                    cfg.phonetic.smart_emoji_enabled =
                        parse_bool(val, cfg.phonetic.smart_emoji_enabled)
                }
                "phonetic.smart_emoji_shortcode" => {
                    cfg.phonetic.smart_emoji_shortcode =
                        parse_bool(val, cfg.phonetic.smart_emoji_shortcode)
                }
                "phonetic.smart_emoji_standby" => {
                    cfg.phonetic.smart_emoji_standby =
                        parse_bool(val, cfg.phonetic.smart_emoji_standby)
                }
                "phonetic.smart_emoji_inline" => {
                    cfg.phonetic.smart_emoji_inline =
                        parse_bool(val, cfg.phonetic.smart_emoji_inline)
                }
                "fixed.modern_kar_reorder" => {
                    cfg.fixed.modern_kar_reorder = parse_bool(val, cfg.fixed.modern_kar_reorder)
                }
                "fixed.auto_vowel_forming" => {
                    cfg.fixed.auto_vowel_forming = parse_bool(val, cfg.fixed.auto_vowel_forming)
                }
                "fixed.fix_chandrabindu" => {
                    cfg.fixed.fix_chandrabindu = parse_bool(val, cfg.fixed.fix_chandrabindu)
                }
                "fixed.old_style_reph" => {
                    cfg.fixed.old_style_reph = parse_bool(val, cfg.fixed.old_style_reph)
                }
                "fixed.bengali_numpad" => {
                    cfg.fixed.bengali_numpad = parse_bool(val, cfg.fixed.bengali_numpad)
                }
                "output_encoding" => cfg.output_encoding = OutputEncoding::from_config_str(val),
                "locale" => cfg.locale = LocaleVariant::from_config_str(val),
                "voice.enabled" => cfg.voice.enabled = parse_bool(val, cfg.voice.enabled),
                "voice.strictness" => cfg.voice.strictness = VoiceStrictness::from_config_str(val),
                "voice.abstain_threshold_pct" => {
                    if let Ok(pct) = val.parse::<u8>() {
                        cfg.voice.abstain_threshold_pct = pct.clamp(50, 98);
                    }
                }
                "voice.auto_punctuate" => {
                    cfg.voice.auto_punctuate = parse_bool(val, cfg.voice.auto_punctuate)
                }
                "voice.spoken_commands" => {
                    cfg.voice.spoken_commands = parse_bool(val, cfg.voice.spoken_commands)
                }
                "voice.second_pass_verifier" => {
                    cfg.voice.second_pass_verifier = parse_bool(val, cfg.voice.second_pass_verifier)
                }
                "voice.noise_suppression" => {
                    cfg.voice.noise_suppression = parse_bool(val, cfg.voice.noise_suppression)
                }
                "voice.numeral_normalize" => {
                    cfg.voice.numeral_normalize = parse_bool(val, cfg.voice.numeral_normalize)
                }
                "voice.realtime_word_commit" => {
                    cfg.voice.realtime_word_commit = parse_bool(val, cfg.voice.realtime_word_commit)
                }
                "voice.voice_hotkey" => {
                    cfg.voice.voice_hotkey = HotkeyBinding::from_config_str(val)
                }
                "voice.active_model_pack" => {
                    let clean = sanitize_single_line(val);
                    if !clean.is_empty() {
                        cfg.voice.active_model_pack = clean;
                    }
                }
                "voice.mic_device" => cfg.voice.mic_device = sanitize_single_line(val),
                "config_schema_version" => {
                    if let Ok(v) = val.parse::<u32>() {
                        cfg.config_schema_version = v.clamp(1, CONFIG_SCHEMA_VERSION);
                    }
                }
                "activation.auto_activate" => {
                    cfg.activation.auto_activate = parse_bool(val, cfg.activation.auto_activate)
                }
                "activation.manual_override_cooldown_secs" => {
                    if let Ok(v) = val.parse::<u32>() {
                        cfg.activation.manual_override_cooldown_secs = v.clamp(5, 3600);
                    }
                }
                "activation.respect_secure_fields" => {
                    cfg.activation.respect_secure_fields =
                        parse_bool(val, cfg.activation.respect_secure_fields)
                }
                "activation.app_overrides" => {
                    cfg.activation.app_overrides = ActivationConfig::parse_app_overrides(val);
                }
                _ => {}
            }
        }
        if saw_any_key && !saw_onboarding {
            cfg.onboarding_done = true;
        }
        cfg
    }
}

pub fn sanitize_hex_color(raw: &str, fallback: &str) -> String {
    let s = raw.trim().trim_start_matches('#');
    if s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        format!("#{}", s.to_ascii_uppercase())
    } else {
        fallback.to_owned()
    }
}

pub fn layout_to_str(layout: LayoutKind) -> &'static str {
    match layout {
        LayoutKind::Phonetic => "phonetic",
        LayoutKind::Probhat => "probhat",
        LayoutKind::Jatiya => "jatiya",
        LayoutKind::UniJoy => "unijoy",
        LayoutKind::InScript => "inscript",
        LayoutKind::MunirOptima => "munir_optima",
        LayoutKind::Bornona => "bornona",
        LayoutKind::SylhetiPhonetic => "sylheti_phonetic",
    }
}

pub fn str_to_layout(val: &str) -> LayoutKind {
    match val.trim() {
        "probhat" => LayoutKind::Probhat,
        "jatiya" => LayoutKind::Jatiya,
        "unijoy" => LayoutKind::UniJoy,
        "inscript" => LayoutKind::InScript,
        "munir_optima" => LayoutKind::MunirOptima,
        "bornona" => LayoutKind::Bornona,
        "sylheti_phonetic" | "sylheti" | "syloti_nagri" | "syloti" => LayoutKind::SylhetiPhonetic,
        _ => LayoutKind::Phonetic,
    }
}

pub fn autocorrect_to_tsv(rules: &[(String, String)]) -> String {
    let mut out = String::new();
    for (roman, bangla) in rules.iter().take(MAX_AUTOCORRECT_RULES) {
        let r = sanitize_tsv_cell(roman);
        let b = sanitize_tsv_cell(bangla);
        if !r.is_empty() && !b.is_empty() {
            out.push_str(&r);
            out.push('\t');
            out.push_str(&b);
            out.push('\n');
        }
    }
    out
}

pub fn autocorrect_from_tsv(raw: &str) -> Vec<(String, String)> {
    let mut rules = Vec::new();
    let mut seen = HashSet::new();
    if raw.len() > MAX_CONFIG_BYTES {
        return rules;
    }
    for line in raw.lines() {
        if rules.len() >= MAX_AUTOCORRECT_RULES {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((left, right)) = trimmed.split_once('\t') else {
            continue;
        };
        let roman = sanitize_tsv_cell(left);
        let bangla = fold_bengali_key(&sanitize_tsv_cell(right)).into_owned();
        if !roman.is_empty() && !bangla.is_empty() && seen.insert(roman.clone()) {
            rules.push((roman, bangla));
        }
    }
    rules
}

pub fn user_words_to_tsv(words: &[(String, u64)]) -> String {
    let mut out = String::new();
    for (word, freq) in words.iter().take(MAX_USER_WORDS) {
        let w = sanitize_tsv_cell(word);
        if !w.is_empty() {
            out.push_str(&w);
            out.push('\t');
            out.push_str(&(*freq).max(1).to_string());
            out.push('\n');
        }
    }
    out
}

pub fn user_words_from_tsv(raw: &str) -> Vec<(String, u64)> {
    let mut words = Vec::new();
    let mut seen = HashSet::new();
    if raw.len() > MAX_CONFIG_BYTES {
        return words;
    }
    for line in raw.lines() {
        if words.len() >= MAX_USER_WORDS {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let (w_raw, f_raw) = trimmed.split_once('\t').unwrap_or((trimmed, "10000"));
        let word = fold_bengali_key(&sanitize_tsv_cell(w_raw)).into_owned();
        let freq = f_raw.trim().parse::<u64>().unwrap_or(10_000).max(1);
        if !word.is_empty() && seen.insert(word.clone()) {
            words.push((word, freq));
        }
    }
    words
}

/// Resolves standard per-user configuration directory without any OS-global hooks or elevation.
pub fn default_config_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .map(|p| PathBuf::from(p).join("Shadhin"))
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME").filter(|v| !v.is_empty()).map(|h| {
            PathBuf::from(h)
                .join("Library")
                .join("Application Support")
                .join("Shadhin")
        })
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(|p| PathBuf::from(p).join("shadhin"))
            .or_else(|| {
                std::env::var_os("HOME")
                    .filter(|v| !v.is_empty())
                    .map(|h| PathBuf::from(h).join(".config").join("shadhin"))
            })
    }
}

/// Resolves legacy pre-Shadhin configuration directory for automatic first-run migration.
pub fn legacy_config_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .map(|p| PathBuf::from(p).join("BanglaIME"))
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME").filter(|v| !v.is_empty()).map(|h| {
            PathBuf::from(h)
                .join("Library")
                .join("Application Support")
                .join("BanglaIME")
        })
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(|p| PathBuf::from(p).join("bangla-ime"))
            .or_else(|| {
                std::env::var_os("HOME")
                    .filter(|v| !v.is_empty())
                    .map(|h| PathBuf::from(h).join(".config").join("bangla-ime"))
            })
    }
}

/// Copies settings, autocorrect rules, and personal words from legacy `bangla-ime` into `shadhin`
/// once when `settings.ini` does not yet exist in `default_config_dir()`, intentionally leaving old
/// pre-parity caches behind so `BNWC0002` initializes cleanly.
pub fn migrate_legacy_config_if_needed() {
    let Some(new_dir) = default_config_dir() else {
        return;
    };
    if new_dir.join("settings.ini").exists() {
        return;
    }
    let Some(old_dir) = legacy_config_dir() else {
        return;
    };
    if !old_dir.exists() {
        return;
    }
    if fs::create_dir_all(&new_dir).is_err() {
        return;
    }
    for name in ["settings.ini", "autocorrect.tsv", "user_words.tsv"] {
        let src = old_dir.join(name);
        let dst = new_dir.join(name);
        if src.is_file() && !dst.exists() {
            if let Ok(bytes) = crate::fs_util::read_bounded_regular_bytes(&src, MAX_CONFIG_BYTES) {
                let _ = atomic_write(&dst, &bytes);
            }
        }
    }
    if !new_dir.join("settings.ini").exists() && old_dir.join("config.ini").is_file() {
        if let Ok(bytes) = crate::fs_util::read_bounded_regular_bytes(
            &old_dir.join("config.ini"),
            MAX_CONFIG_BYTES,
        ) {
            let _ = atomic_write(&new_dir.join("settings.ini"), &bytes);
        }
    }
}

/// Commit-barrier sidecar written last by [`save_config_dir_with_revision`].
pub const CONFIG_EPOCH_FILENAME: &str = "config_epoch.seq";

/// Dual-signal revision combining a monotonic save counter (`config_epoch.seq`) with a
/// `(mtime, byte_len)` fingerprint across config files so both same-tick rapid saves and
/// external manual edits trigger reliable zero-restart reloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ConfigRevision {
    pub epoch_seq: Option<u64>,
    pub file_fingerprint: u64,
}

fn fnv1a_u64(hash: &mut u64, value: u64) {
    for b in value.to_le_bytes() {
        *hash ^= u64::from(b);
        *hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
}

fn read_config_epoch(dir: &Path) -> Option<u64> {
    let raw =
        crate::fs_util::read_bounded_regular_string(&dir.join(CONFIG_EPOCH_FILENAME), 64).ok()?;
    raw.trim().parse::<u64>().ok()
}

/// Returns the combined `(epoch_seq, file_fingerprint)` revision for `dir`, if any config file exists.
pub fn config_dir_revision(dir: &Path) -> Option<ConfigRevision> {
    let epoch_seq = read_config_epoch(dir);
    let mut hash = 0xCBF2_9CE4_8422_2325u64;
    let mut found_any = epoch_seq.is_some();
    for (idx, file) in [
        "settings.ini",
        "config.ini",
        "autocorrect.tsv",
        "user_words.tsv",
        crate::dict::USER_OVERLAY_FST_FILENAME,
    ]
    .iter()
    .enumerate()
    {
        if let Ok(meta) = fs::metadata(dir.join(file)) {
            found_any = true;
            fnv1a_u64(&mut hash, idx as u64 + 1);
            fnv1a_u64(&mut hash, meta.len());
            let nanos = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0);
            fnv1a_u64(&mut hash, nanos);
        }
    }
    found_any.then_some(ConfigRevision {
        epoch_seq,
        file_fingerprint: hash,
    })
}

/// Returns newest modification timestamp across config files in `dir`, if any exist.
pub fn config_dir_mtime(dir: &Path) -> Option<SystemTime> {
    let mut latest: Option<SystemTime> = None;
    for file in [
        "settings.ini",
        "config.ini",
        "autocorrect.tsv",
        "user_words.tsv",
        crate::dict::USER_OVERLAY_FST_FILENAME,
    ] {
        if let Ok(meta) = fs::metadata(dir.join(file)) {
            if let Ok(modified) = meta.modified() {
                latest = Some(match latest {
                    Some(prev) if prev > modified => prev,
                    _ => modified,
                });
            }
        }
    }
    latest
}

fn read_valid_ini(path: &Path) -> Option<Result<String, ()>> {
    let bytes = match crate::fs_util::read_bounded_regular_bytes(path, MAX_CONFIG_BYTES) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(_) => return Some(Err(())),
    };
    if bytes.is_empty() || bytes.contains(&0) {
        return Some(Err(()));
    }
    match String::from_utf8(bytes) {
        Ok(s) => Some(Ok(s)),
        Err(_) => Some(Err(())),
    }
}

/// Loads `AppConfig` + AutoCorrect + Personal Words with self-healing backup recovery.
/// If `settings.ini` is corrupted (invalid UTF-8, NUL bytes, empty, or oversized), preserves it as
/// `settings.ini.corrupt` (never silently destroying evidence) and recovers from `settings.ini.bak`.
pub fn load_config_dir_with_report(dir: &Path) -> ConfigLoadReport {
    let ini_path = dir.join("settings.ini");
    let bak_path = dir.join("settings.ini.bak");
    let legacy_path = dir.join("config.ini");

    let mut recovered_from_backup = false;
    let mut corrupt_preserved = false;
    let mut used_defaults = false;

    let raw_ini = match read_valid_ini(&ini_path) {
        Some(Ok(s)) => Some(s),
        Some(Err(())) => {
            let corrupt_path = dir.join("settings.ini.corrupt");
            let _ = fs::copy(&ini_path, &corrupt_path);
            corrupt_preserved = true;
            match read_valid_ini(&bak_path) {
                Some(Ok(bak)) => {
                    recovered_from_backup = true;
                    Some(bak)
                }
                _ => read_valid_ini(&legacy_path).and_then(Result::ok),
            }
        }
        None => match read_valid_ini(&legacy_path) {
            Some(Ok(s)) => Some(s),
            _ => match read_valid_ini(&bak_path) {
                Some(Ok(bak)) => {
                    recovered_from_backup = true;
                    Some(bak)
                }
                _ => None,
            },
        },
    };

    let mut cfg = match raw_ini {
        Some(raw) => AppConfig::from_ini(&raw),
        None => {
            used_defaults = true;
            AppConfig::default()
        }
    };
    let schema_version_read = cfg.config_schema_version;
    cfg.config_schema_version = CONFIG_SCHEMA_VERSION;

    if let Some(ac) = read_bounded(&dir.join("autocorrect.tsv")) {
        cfg.autocorrect_rules = autocorrect_from_tsv(&ac);
    }
    if let Some(uw) = read_bounded(&dir.join("user_words.tsv")) {
        cfg.user_words = user_words_from_tsv(&uw);
    }

    ConfigLoadReport {
        config: cfg,
        schema_version_read,
        recovered_from_backup,
        corrupt_preserved,
        used_defaults,
    }
}

/// Loads `AppConfig` + AutoCorrect + Personal Words from `dir` with bounded self-healing checks.
pub fn load_config_dir(dir: &Path) -> AppConfig {
    load_config_dir_with_report(dir).config
}

/// Persists `AppConfig` atomically (`sync_all` + rename) inside `dir`, retaining `settings.ini.bak`,
/// and advances `config_epoch.seq` last as a cross-process commit barrier.
pub fn save_config_dir_with_revision(
    dir: &Path,
    cfg: &AppConfig,
) -> std::io::Result<ConfigRevision> {
    fs::create_dir_all(dir)?;
    crate::fs_util::write_bytes_atomic_with_backup(
        &dir.join("settings.ini"),
        &dir.join("settings.ini.bak"),
        "config",
        cfg.to_ini().as_bytes(),
        true,
    )?;
    atomic_write(
        &dir.join("autocorrect.tsv"),
        autocorrect_to_tsv(&cfg.autocorrect_rules).as_bytes(),
    )?;
    atomic_write(
        &dir.join("user_words.tsv"),
        user_words_to_tsv(&cfg.user_words).as_bytes(),
    )?;
    let next_epoch = read_config_epoch(dir).unwrap_or(0).saturating_add(1);
    let epoch_bytes = format!("{next_epoch}\n");
    atomic_write(&dir.join(CONFIG_EPOCH_FILENAME), epoch_bytes.as_bytes())?;
    Ok(config_dir_revision(dir).unwrap_or(ConfigRevision {
        epoch_seq: Some(next_epoch),
        file_fingerprint: 0,
    }))
}

/// Persists `AppConfig` atomically (`sync_all` + rename) inside `dir`, retaining `settings.ini.bak`.
pub fn save_config_dir(dir: &Path, cfg: &AppConfig) -> std::io::Result<()> {
    let _ = save_config_dir_with_revision(dir, cfg)?;
    Ok(())
}

fn read_bounded(path: &Path) -> Option<String> {
    crate::fs_util::read_bounded_regular_string(path, MAX_CONFIG_BYTES).ok()
}

fn atomic_write(path: &Path, data: &[u8]) -> std::io::Result<()> {
    crate::fs_util::write_bytes_atomic_unique(path, "config", data, true)
}

fn parse_bool(val: &str, fallback: bool) -> bool {
    match val.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => true,
        "false" | "0" | "no" | "off" => false,
        _ => fallback,
    }
}

fn sanitize_single_line(s: &str) -> String {
    s.chars()
        .filter(|&c| !c.is_control())
        .take(128)
        .collect::<String>()
        .trim()
        .to_owned()
}

fn sanitize_tsv_cell(s: &str) -> String {
    s.chars()
        .filter(|&c| !c.is_control() && c != '\t')
        .take(128)
        .collect::<String>()
        .trim()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activation::AppOverrideMode;

    #[test]
    fn corrupt_config_recovers_from_backup_and_preserves_evidence() {
        let dir = std::env::temp_dir().join(format!("shadhin_cfg_heal_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");

        let mut cfg = AppConfig {
            layout: LayoutKind::Probhat,
            activation: ActivationConfig {
                auto_activate: false,
                manual_override_cooldown_secs: 90,
                respect_secure_fields: true,
                app_overrides: vec![("keepassxc".to_owned(), AppOverrideMode::ForceEnglish)],
            },
            ..AppConfig::default()
        };
        save_config_dir(&dir, &cfg).expect("initial save");

        // Second save snapshots the previous valid settings.ini into settings.ini.bak.
        cfg.layout = LayoutKind::Jatiya;
        save_config_dir(&dir, &cfg).expect("second save");
        assert!(dir.join("settings.ini.bak").is_file());

        // Corrupt live settings.ini with NUL bytes / invalid UTF-8.
        fs::write(dir.join("settings.ini"), [0xFF, 0xFE, 0x00, b'x']).expect("corrupt");

        let report = load_config_dir_with_report(&dir);
        assert!(report.corrupt_preserved);
        assert!(report.recovered_from_backup);
        assert!(!report.used_defaults);
        assert!(dir.join("settings.ini.corrupt").is_file());
        assert_eq!(report.config.layout, LayoutKind::Probhat);
        assert_eq!(report.config.config_schema_version, CONFIG_SCHEMA_VERSION);
        assert!(!report.config.activation.auto_activate);
        assert_eq!(report.config.activation.manual_override_cooldown_secs, 90);
        assert_eq!(
            report.config.activation.override_for("keepassxc.exe"),
            Some(AppOverrideMode::ForceEnglish)
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn config_epoch_advances_on_same_tick_saves_and_external_edit_triggers_fingerprint() {
        let dir = std::env::temp_dir().join(format!("shadhin_cfg_rev_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");

        let mut cfg = AppConfig::default();
        let rev1 = save_config_dir_with_revision(&dir, &cfg).expect("save 1");
        assert_eq!(rev1.epoch_seq, Some(1));

        // Second immediate save (same clock tick on coarse filesystems) strictly advances epoch.
        cfg.phonetic.character_mode_default = false;
        let rev2 = save_config_dir_with_revision(&dir, &cfg).expect("save 2");
        assert_eq!(rev2.epoch_seq, Some(2));
        assert_ne!(rev1, rev2);

        // External manual edit without bumping config_epoch.seq still flips file_fingerprint.
        let mut edited = cfg.to_ini();
        edited.push_str("\n# external edit\n");
        fs::write(dir.join("settings.ini"), edited.as_bytes()).expect("external edit");
        let rev3 = config_dir_revision(&dir).expect("rev3");
        assert_eq!(rev3.epoch_seq, Some(2));
        assert_ne!(rev3.file_fingerprint, rev2.file_fingerprint);
        assert_ne!(rev3, rev2);

        // auto_apply_settings round-trips cleanly and defaults to true.
        assert!(AppConfig::default().auto_apply_settings);
        let loaded = load_config_dir(&dir);
        assert!(loaded.auto_apply_settings);
        cfg.auto_apply_settings = false;
        save_config_dir(&dir, &cfg).expect("save auto_apply false");
        assert!(!load_config_dir(&dir).auto_apply_settings);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn linux_preedit_mode_roundtrips_and_detects_qt_editors() {
        let mut cfg = AppConfig::default();
        assert_eq!(cfg.linux_preedit_mode, LinuxPreeditMode::Auto);
        assert!(!LinuxPreeditMode::Auto.should_underline_for_program("deepin-editor"));
        assert!(!LinuxPreeditMode::Auto.should_underline_for_program("org.kde.kate"));
        assert!(LinuxPreeditMode::Auto.should_underline_for_program("firefox"));
        assert!(LinuxPreeditMode::Inline.should_underline_for_program("deepin-editor"));
        assert!(!LinuxPreeditMode::Plain.should_underline_for_program("firefox"));
        assert!(!LinuxPreeditMode::Panel.should_underline_for_program("firefox"));

        cfg.linux_preedit_mode = LinuxPreeditMode::Plain;
        let parsed = AppConfig::from_ini(&cfg.to_ini());
        assert_eq!(parsed.linux_preedit_mode, LinuxPreeditMode::Plain);
        assert_eq!(
            LinuxPreeditMode::from_config_str("PANEL"),
            LinuxPreeditMode::Panel
        );
        assert_eq!(
            LinuxPreeditMode::from_config_str("garbage"),
            LinuxPreeditMode::Auto
        );
    }
}

#![deny(unsafe_code)]

pub mod activation;
pub mod config;
pub mod conjuncts;
pub mod dict;
pub mod emoji;
pub mod engine;
pub mod error;
pub(crate) mod fs_util;
pub mod layout;
pub mod numwords;
pub mod phonetic;
pub mod predict;
pub mod smart_cache;
pub mod snippets;
pub mod syloti;
pub mod voice_ipc;

pub use activation::{
    sanitize_app_id, ActivationAdapter, ActivationConfig, ActivationDiagnostic,
    ActivationErrorCode, ActivationMachine, ActivationOutcome, ActivationPolicy, ActivationRequest,
    ActivationState, ActivationTier, AppOverrideMode, TierResult, MAX_APP_OVERRIDES,
};
pub use config::{
    autocorrect_from_tsv, autocorrect_to_tsv, config_dir_mtime, config_dir_revision,
    default_config_dir, layout_to_str, legacy_config_dir, load_config_dir,
    load_config_dir_with_report, migrate_legacy_config_if_needed, sanitize_hex_color,
    save_config_dir, save_config_dir_with_revision, str_to_layout, user_words_from_tsv,
    user_words_to_tsv, AppConfig, CandidateScale, CloseAction, ConfigLoadReport, ConfigRevision,
    FixedLayoutOptions, HotkeyBinding, LinuxPreeditMode, LocaleVariant, NumeralMode,
    OutputEncoding, PhoneticOptions, ThemeKind, UiLanguage, VoiceOptions, VoiceStrictness,
    CONFIG_EPOCH_FILENAME, CONFIG_SCHEMA_VERSION, MAX_AUTOCORRECT_RULES, MAX_CONFIG_BYTES,
};
pub use conjuncts::{search_conjuncts, ConjunctEntry, CONJUNCT_CATALOG};
pub use dict::{
    compile_bigrams_tsv_to_bin, compile_clean_wordlists_to_fst, fold_bengali_key,
    sanitize_lexicon_token, BigramEdge, BigramModel, Dict, DictCandidate, LexiconBuildStats,
    BIGRAM_FILENAME, BIGRAM_MAGIC, FST_MAGIC, MAX_BIGRAM_FILE_BYTES, MAX_LEVENSHTEIN_DISTANCE,
    MAX_LEVENSHTEIN_QUERY_BYTES, MAX_LEVENSHTEIN_STATES, SYLOTI_FST_MAGIC,
    USER_OVERLAY_FST_FILENAME,
};
pub use emoji::{
    apply_skin_tone, lookup_entry_by_glyph, lookup_entry_by_shortcode, search_emojis,
    strip_skin_tones, suggest_context_emojis, EmojiCategory, EmojiEntry, EmojiMatch, EmojiPrefs,
    RecentEmoji, SkinTone, EMOJI_CATALOG, EMOJI_PREFS_FILENAME, MAX_RECENT_EMOJIS,
};
pub use engine::{
    Engine, EngineAction, EngineConfig, KeyCode, KeyEvent, Modifiers, MAX_CANDIDATES,
    MAX_RAW_BUFFER_LEN, MAX_RECENT_PICKS, MAX_SESSION_BIGRAMS, MAX_USER_WORDS,
};
pub use error::BanglaError;
pub use layout::{
    layout_keycaps, map_fixed_ascii, map_fixed_ascii_with_options, CustomLayout, KeycapSpec,
    LayoutKind, CUSTOM_LAYOUT_FILENAME,
};
pub use numwords::{number_to_bengali_words, parse_and_spell_bengali_number};
pub use phonetic::{
    builtin_shortcuts, classify_codemix, normalize_voice_orthography, productive_suffixes,
    rescore_asr_sentence, rescore_asr_sentence_with_confidences, rescore_asr_word,
    rescore_asr_word_with_confidence, AsrSentenceRescore, AsrWordCorrection, CaseContrastEntry,
    CodeMixKind, ConsonantGroup, ConsonantKeyEntry, ContextRuleCard, MistakeTrickEntry,
    PhoneticTransliterator, PracticeDrill, SpecialSignEntry, StarterWordEntry, VowelGuideEntry,
    CASE_CONTRASTS, CONSONANT_GROUPS, CONTEXT_RULES, MISTAKE_TRICKS, PRACTICE_DRILLS,
    SPECIAL_SIGNS, STARTER_WORDS, VOWEL_GUIDE,
};
pub use smart_cache::{
    current_unix_secs, decayed_score_at, is_learnable_roman_key, is_learnable_token, LearnedEntry,
    SmartCache, SmartCacheStats, DECAY_HALF_LIFE_SECS, MAX_CACHE_FILE_BYTES, MAX_LEARNED_BIGRAMS,
    MAX_LEARNED_ROMAN_PICKS, MAX_LEARNED_TRIGRAMS, MAX_LEARNED_UNIGRAMS, SMART_CACHE_FILENAME,
    SMART_CACHE_LEGACY_MAGIC, SMART_CACHE_MAGIC,
};
pub use snippets::{
    expand_snippet_placeholders, expand_snippet_placeholders_with_offset, local_utc_offset_secs,
    parse_tzif_utc_offset_at, set_local_utc_offset_secs, sync_unix_local_timezone_offset,
    to_ascii_digits, to_bengali_digits,
};
pub use syloti::{
    bengali_to_syloti, contains_syloti_nagri, is_syloti_char, is_valid_syloti_word,
    search_syloti_conjuncts, SylotiConjunctEntry, SylotiTransliterator, SYLOTI_CONJUNCT_CATALOG,
};
pub use voice_ipc::{
    default_voice_ipc_dir, publish_live_ime_status, publish_live_ime_status_full,
    publish_live_ime_status_full_to_dir, read_live_ime_status, read_live_ime_status_full,
    read_live_ime_status_full_from_dir, VoiceInboundCommand, VoiceIpcFrame, VoiceIpcOp,
    VoiceIpcPublisher, VoiceIpcSubscriber,
};

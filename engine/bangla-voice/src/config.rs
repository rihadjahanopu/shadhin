use std::path::PathBuf;

use bangla_core::{VoiceOptions, VoiceStrictness};

/// Runtime configuration for the 4-stage Bengali Voice-to-Text pipeline.
#[derive(Debug, Clone, PartialEq)]
pub struct VoiceEngineConfig {
    pub enabled: bool,
    pub strictness: VoiceStrictness,
    pub abstain_threshold: f32,
    pub auto_punctuate: bool,
    pub spoken_commands: bool,
    pub second_pass_verifier: bool,
    pub noise_suppression: bool,
    pub numeral_normalize: bool,
    pub realtime_word_commit: bool,
    pub partial_emit_ms: usize,
    pub provisional_threshold: f32,
    pub capture_sample_rate: usize,
    pub target_sample_rate: usize,
    pub vad_onset_prob: f32,
    pub vad_hangover_prob: f32,
    pub min_speech_ms: usize,
    pub pre_roll_ms: usize,
    pub endpoint_silence_ms: usize,
    pub max_utterance_ms: usize,
    pub max_no_speech_prob: f32,
    pub min_avg_logprob: f32,
    pub max_compression_ratio: f32,
    pub active_model_pack: String,
    pub mic_device: String,
    pub models_dir: PathBuf,
}

impl Default for VoiceEngineConfig {
    fn default() -> Self {
        Self::from_core_options(&VoiceOptions::default())
    }
}

impl VoiceEngineConfig {
    /// Builds runtime thresholds deterministically from persisted `VoiceOptions`.
    pub fn from_core_options(opts: &VoiceOptions) -> Self {
        let user_pct =
            (f32::from(opts.abstain_threshold_pct.clamp(50, 98)) / 100.0).clamp(0.50, 0.98);
        let (
            abstain_threshold,
            provisional_threshold,
            min_speech_ms,
            partial_emit_ms,
            endpoint_silence_ms,
        ) = match opts.strictness {
            VoiceStrictness::Strict99 => (user_pct.max(0.85), 0.55, 160, 240, 680),
            VoiceStrictness::Balanced => (user_pct.clamp(0.62, 0.80), 0.45, 140, 200, 650),
            VoiceStrictness::FastStreaming => (0.60, 0.40, 120, 180, 520),
        };
        Self {
            enabled: opts.enabled,
            strictness: opts.strictness,
            abstain_threshold,
            auto_punctuate: opts.auto_punctuate,
            spoken_commands: opts.spoken_commands,
            second_pass_verifier: opts.second_pass_verifier
                && opts.strictness != VoiceStrictness::FastStreaming,
            noise_suppression: opts.noise_suppression,
            numeral_normalize: opts.numeral_normalize,
            realtime_word_commit: opts.realtime_word_commit,
            partial_emit_ms,
            provisional_threshold,
            capture_sample_rate: 48_000,
            target_sample_rate: 16_000,
            vad_onset_prob: 0.62,
            vad_hangover_prob: 0.42,
            min_speech_ms,
            pre_roll_ms: 300,
            endpoint_silence_ms,
            max_utterance_ms: 15_000,
            max_no_speech_prob: 0.55,
            min_avg_logprob: -0.85,
            max_compression_ratio: 2.20,
            active_model_pack: opts.active_model_pack.clone(),
            mic_device: opts.mic_device.clone(),
            models_dir: default_models_dir(),
        }
    }
}

/// Resolves the per-user offline ASR model cache directory without root permissions.
pub fn default_models_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .map(|p| PathBuf::from(p).join("BanglaIME").join("models"))
            .unwrap_or_else(|| std::env::temp_dir().join("bangla-ime-models"))
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(|h| {
                PathBuf::from(h)
                    .join("Library")
                    .join("Application Support")
                    .join("BanglaIME")
                    .join("models")
            })
            .unwrap_or_else(|| std::env::temp_dir().join("bangla-ime-models"))
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(|p| PathBuf::from(p).join("bangla-ime").join("models"))
            .or_else(|| {
                std::env::var_os("HOME").filter(|v| !v.is_empty()).map(|h| {
                    PathBuf::from(h)
                        .join(".local")
                        .join("share")
                        .join("bangla-ime")
                        .join("models")
                })
            })
            .unwrap_or_else(|| std::env::temp_dir().join("bangla-ime-models"))
    }
}

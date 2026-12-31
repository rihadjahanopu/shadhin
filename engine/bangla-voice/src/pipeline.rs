use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use bangla_core::{AppConfig, Dict, SmartCache, current_unix_secs, default_config_dir};

use crate::asr_ctc::{AsrDecoderBackend, ZipformerCtcEngine};
use crate::asr_whisper::WhisperBnVerifier;
use crate::audio::VoiceResampler;
use crate::commands::VoiceCommand;
use crate::config::VoiceEngineConfig;
use crate::denoise::SpeechDenoiser;
use crate::error::VoiceError;
use crate::hallucination_guard::{AbstainReason, GuardVerdict, HallucinationGuard, RawHypothesis};
use crate::models::{ModelPackStatus, find_file_in_pack_dir, inspect_all_packs};
use crate::postprocess::{
    PostprocessContext, finalize_bengali_utterance, finalize_bengali_utterance_with_options,
};
use crate::vad::{SileroVadOnnx, SpeechSegment, VadEvent, VoiceActivityDetector};

/// Incremental events emitted by `VoicePipeline` to GPUI host & OS IME IPC adapters.
#[derive(Debug, Clone, PartialEq)]
pub enum VoicePipelineEvent {
    ListeningStarted,
    Energy {
        rms: f32,
        rnnoise_speech_prob: f32,
        in_speech: bool,
    },
    Preedit {
        text: String,
        confidence: f32,
    },
    Commit {
        utterance_id: u64,
        text: String,
        confidence: f32,
        verified_ratio: f32,
        lexicon_corrections: usize,
        latency_ms: u64,
    },
    Abstained {
        reason: AbstainReason,
        message_bn: String,
        confidence: f32,
    },
    Command(VoiceCommand),
    ShortNoiseIgnored {
        duration_ms: usize,
    },
}

/// Live telemetry & accuracy diagnostics displayed in Settings -> Voice & Floating Bar.
#[derive(Debug, Clone, Default)]
pub struct VoiceStats {
    pub accepted_count: u64,
    pub abstained_count: u64,
    pub dropped_short_clicks: u64,
    pub last_rms: f32,
    pub last_speech_prob: f32,
    pub last_confidence: f32,
    pub last_latency_ms: u64,
    pub first_partial_latency_ms: u64,
    pub last_abstain_reason: Option<AbstainReason>,
    pub runtime_ready: bool,
    pub runtime_note: String,
    pub last_decode_error: Option<String>,
}

/// Complete 4-stage Bengali Voice-to-Text engine orchestrator.
pub struct VoicePipeline {
    cfg: VoiceEngineConfig,
    dict: Arc<Dict>,
    user_words: Vec<(String, u64)>,
    autocorrect_rules: Vec<(String, String)>,
    bigrams: HashMap<(String, String), u64>,
    smart_cache: Option<SmartCache>,
    smart_cache_enabled: bool,
    denoiser: SpeechDenoiser,
    resampler: VoiceResampler,
    vad: VoiceActivityDetector,
    primary_backend: Option<Box<dyn AsrDecoderBackend>>,
    verifier_backend: Option<Box<dyn AsrDecoderBackend>>,
    uses_custom_backends: bool,
    next_utterance_id: u64,
    last_raw_hypothesis: Option<RawHypothesis>,
    speech_started_at: Option<Instant>,
    first_partial_recorded: bool,
    prev_provisional_words: Vec<String>,
    committed_prefix_words: usize,
    pub stats: VoiceStats,
}

struct LoadedBackends {
    primary: Option<Box<dyn AsrDecoderBackend>>,
    verifier: Option<Box<dyn AsrDecoderBackend>>,
    runtime_ready: bool,
    runtime_note: String,
}

fn load_runtime_backends(cfg: &VoiceEngineConfig, vad_tag: &str) -> LoadedBackends {
    let mut primary: Option<Box<dyn AsrDecoderBackend>> = None;
    let mut verifier: Option<Box<dyn AsrDecoderBackend>> = None;
    let mut runtime_ready = false;

    let primary_dir = cfg.models_dir.join(&cfg.active_model_pack);
    let mut runtime_note = match ZipformerCtcEngine::load(&primary_dir) {
        Ok(engine) => {
            primary = Some(Box::new(engine));
            runtime_ready = true;
            format!(
                "Pure-Rust Neural Active: {} + {vad_tag}",
                cfg.active_model_pack
            )
        }
        Err(err) => {
            format!("Pure-Rust Engine Ready ({vad_tag}); primary model unavailable ({err})")
        }
    };

    if cfg.second_pass_verifier {
        let verifier_dir = cfg.models_dir.join("whisper-turbo-bn-q5");
        if let Ok(w) = WhisperBnVerifier::load(&verifier_dir) {
            verifier = Some(Box::new(w));
            if runtime_ready {
                runtime_note = format!(
                    "Pure-Rust Dual-Engine: {} + whisper-turbo + {vad_tag}",
                    cfg.active_model_pack
                );
            }
        }
    }
    LoadedBackends {
        primary,
        verifier,
        runtime_ready,
        runtime_note,
    }
}

fn scrub_pcm_samples(samples: &[f32]) -> Vec<f32> {
    samples
        .iter()
        .map(|&s| {
            if s.is_finite() {
                s.clamp(-1.0, 1.0)
            } else {
                0.0
            }
        })
        .collect()
}

impl VoicePipeline {
    /// Creates a new `VoicePipeline`, probing ONNX Runtime & downloaded model packs gracefully.
    pub fn new(app_cfg: &AppConfig, dict: Arc<Dict>) -> Result<Self, VoiceError> {
        let cfg = VoiceEngineConfig::from_core_options(&app_cfg.voice);
        let resampler = VoiceResampler::new(cfg.capture_sample_rate, cfg.target_sample_rate)?;

        let mut silero = None;
        let vad_dir = cfg.models_dir.join("silero-vad-v5");
        if let Some(vad_onnx) = find_file_in_pack_dir(&vad_dir, "silero_vad.onnx")
            && let Ok(loaded_vad) = SileroVadOnnx::load(&vad_onnx)
        {
            silero = Some(loaded_vad);
        }

        let vad_tag = if silero.is_some() {
            "Pure-Rust Silero VAD v5"
        } else {
            "Acoustic VAD"
        };
        let loaded = load_runtime_backends(&cfg, vad_tag);

        let denoiser = SpeechDenoiser::new(cfg.noise_suppression, cfg.capture_sample_rate);
        let vad = VoiceActivityDetector::new(&cfg, silero);
        let smart_cache_enabled =
            app_cfg.phonetic.smart_cache_enabled && app_cfg.phonetic.enable_bigrams;
        let smart_cache = if !cfg!(test) && smart_cache_enabled {
            default_config_dir().map(|dir| SmartCache::open_in_dir(&dir))
        } else {
            None
        };

        Ok(Self {
            cfg,
            dict,
            user_words: app_cfg.user_words.clone(),
            autocorrect_rules: app_cfg.autocorrect_rules.clone(),
            bigrams: HashMap::new(),
            smart_cache,
            smart_cache_enabled,
            denoiser,
            resampler,
            vad,
            primary_backend: loaded.primary,
            verifier_backend: loaded.verifier,
            uses_custom_backends: false,
            next_utterance_id: 1,
            last_raw_hypothesis: None,
            speech_started_at: None,
            first_partial_recorded: false,
            prev_provisional_words: Vec::new(),
            committed_prefix_words: 0,
            stats: VoiceStats {
                runtime_ready: loaded.runtime_ready,
                runtime_note: loaded.runtime_note,
                ..VoiceStats::default()
            },
        })
    }

    /// Creates a deterministic pipeline with custom/injected ASR backends (used in tests & eval).
    pub fn with_backends(
        cfg: VoiceEngineConfig,
        dict: Arc<Dict>,
        primary: Box<dyn AsrDecoderBackend>,
        verifier: Option<Box<dyn AsrDecoderBackend>>,
    ) -> Result<Self, VoiceError> {
        let resampler = VoiceResampler::new(cfg.capture_sample_rate, cfg.target_sample_rate)?;
        let denoiser = SpeechDenoiser::new(cfg.noise_suppression, cfg.capture_sample_rate);
        let vad = VoiceActivityDetector::new(&cfg, None);
        Ok(Self {
            cfg,
            dict,
            user_words: Vec::new(),
            autocorrect_rules: Vec::new(),
            bigrams: HashMap::new(),
            smart_cache: None,
            smart_cache_enabled: false,
            denoiser,
            resampler,
            vad,
            primary_backend: Some(primary),
            verifier_backend: verifier,
            uses_custom_backends: true,
            next_utterance_id: 1,
            last_raw_hypothesis: None,
            speech_started_at: None,
            first_partial_recorded: false,
            prev_provisional_words: Vec::new(),
            committed_prefix_words: 0,
            stats: VoiceStats {
                runtime_ready: true,
                runtime_note: "Custom injected backend".to_owned(),
                ..VoiceStats::default()
            },
        })
    }

    pub fn apply_app_config(&mut self, app_cfg: &AppConfig) {
        let prev_rate = self.cfg.capture_sample_rate;
        let mut updated = VoiceEngineConfig::from_core_options(&app_cfg.voice);
        updated.models_dir = self.cfg.models_dir.clone();
        updated.capture_sample_rate = prev_rate;
        let pack_changed = updated.active_model_pack != self.cfg.active_model_pack
            || updated.second_pass_verifier != self.cfg.second_pass_verifier;
        self.denoiser.set_enabled(updated.noise_suppression);
        self.cfg = updated;
        self.user_words = app_cfg.user_words.clone();
        self.autocorrect_rules = app_cfg.autocorrect_rules.clone();
        self.smart_cache_enabled =
            app_cfg.phonetic.smart_cache_enabled && app_cfg.phonetic.enable_bigrams;
        if pack_changed && !self.uses_custom_backends {
            let vad_dir = self.cfg.models_dir.join("silero-vad-v5");
            let has_silero = find_file_in_pack_dir(&vad_dir, "silero_vad.onnx").is_some();
            let vad_tag = if has_silero {
                "Pure-Rust Silero VAD v5"
            } else {
                "Acoustic VAD"
            };
            let loaded = load_runtime_backends(&self.cfg, vad_tag);
            self.primary_backend = loaded.primary;
            self.verifier_backend = loaded.verifier;
            self.stats.runtime_ready = loaded.runtime_ready;
            self.stats.runtime_note = loaded.runtime_note;
        }
    }

    pub fn model_statuses(&self) -> Vec<ModelPackStatus> {
        inspect_all_packs(&self.cfg.models_dir)
    }

    /// Aligns the frontend HPF, denoiser, and resampler with the live microphone's sample rate.
    pub fn set_capture_sample_rate(&mut self, sample_rate_hz: usize) -> Result<(), VoiceError> {
        if sample_rate_hz == 0 {
            return Err(VoiceError::Config(
                "Capture sample rate must be positive".to_owned(),
            ));
        }
        if sample_rate_hz == self.cfg.capture_sample_rate {
            return Ok(());
        }
        self.resampler = VoiceResampler::new(sample_rate_hz, self.cfg.target_sample_rate)?;
        self.denoiser = SpeechDenoiser::new(self.cfg.noise_suppression, sample_rate_hz);
        self.cfg.capture_sample_rate = sample_rate_hz;
        Ok(())
    }

    pub fn config(&self) -> &VoiceEngineConfig {
        &self.cfg
    }

    pub fn peek_last_raw_hypothesis(&self) -> Option<&RawHypothesis> {
        self.last_raw_hypothesis.as_ref()
    }

    pub fn reset(&mut self) {
        self.denoiser.reset();
        self.vad.reset();
        if let Some(p) = self.primary_backend.as_mut() {
            p.reset_stream();
        }
        self.reset_streaming_agreement();
        self.stats.last_rms = 0.0;
        self.stats.last_speech_prob = 0.0;
    }

    fn reset_streaming_agreement(&mut self) {
        self.speech_started_at = None;
        self.first_partial_recorded = false;
        self.prev_provisional_words.clear();
        self.committed_prefix_words = 0;
    }

    /// Feeds incoming `capture_sample_rate` (default 48 kHz) mono PCM chunks through RNNoise,
    /// FFT resampling, Silero VAD, Dual ASR, Hallucination Guard, and `bangla-core` FST rescorer.
    pub fn push_capture_audio(
        &mut self,
        samples: &[f32],
    ) -> Result<Vec<VoicePipelineEvent>, VoiceError> {
        let clean = scrub_pcm_samples(samples);
        let batch = self.denoiser.process_chunk(&clean);
        self.stats.last_rms = batch.rms_level;
        self.stats.last_speech_prob = batch.rnnoise_speech_prob;

        let mut events = Vec::new();
        if batch.samples_48k.is_empty() {
            return Ok(events);
        }

        let resampled_16k = self.resampler.push_and_resample(&batch.samples_48k)?;
        let vad_events = self
            .vad
            .push_16k(&resampled_16k, Some(batch.rnnoise_speech_prob));

        events.push(VoicePipelineEvent::Energy {
            rms: batch.rms_level,
            rnnoise_speech_prob: batch.rnnoise_speech_prob,
            in_speech: self.vad.is_in_speech(),
        });

        self.handle_vad_events(vad_events, &mut events);
        Ok(events)
    }

    /// Feeds pre-resampled 16 kHz audio directly (useful for WAV evaluation & adversarial suites).
    pub fn push_16k_audio(&mut self, samples_16k: &[f32]) -> Vec<VoicePipelineEvent> {
        let clean = scrub_pcm_samples(samples_16k);
        let mut events = Vec::new();
        let vad_events = self.vad.push_16k(&clean, None);
        self.handle_vad_events(vad_events, &mut events);
        events
    }

    /// Flushes any active buffered speech at mic-stop or end of audio clip.
    pub fn flush(&mut self) -> Result<Vec<VoicePipelineEvent>, VoiceError> {
        let mut events = Vec::new();
        let denoise_tail = self.denoiser.flush();
        if !denoise_tail.samples_48k.is_empty() {
            let tail_16k = self.resampler.resample_clip(&denoise_tail.samples_48k)?;
            let evs = self
                .vad
                .push_16k(&tail_16k, Some(denoise_tail.rnnoise_speech_prob));
            self.handle_vad_events(evs, &mut events);
        }
        let vad_tail = self.vad.flush();
        self.handle_vad_events(vad_tail, &mut events);
        Ok(events)
    }

    /// Directly evaluates raw decoder hypotheses through the Anti-Hallucination & Lexicon pipeline.
    pub fn evaluate_hypotheses(
        &mut self,
        primary: RawHypothesis,
        verifier: Option<RawHypothesis>,
        is_final: bool,
        elapsed_ms: u64,
    ) -> Vec<VoicePipelineEvent> {
        let pre_lex = finalize_bengali_utterance(
            &primary.text,
            &PostprocessContext {
                dict: &self.dict,
                user_words: &self.user_words,
                autocorrect: &self.autocorrect_rules,
                bigrams: Some(&self.bigrams),
                spoken_commands: self.cfg.spoken_commands,
                auto_punctuate: false,
                is_final: false,
            },
        );

        let guard = HallucinationGuard::new(&self.cfg);
        let verdict = if is_final {
            guard.evaluate(
                &primary,
                verifier.as_ref(),
                pre_lex.verified_ratio,
                pre_lex.total_words,
            )
        } else {
            guard.evaluate_provisional(&primary, self.cfg.provisional_threshold)
        };

        match verdict {
            GuardVerdict::Abstained {
                reason, confidence, ..
            } => {
                if !is_final {
                    return Vec::new();
                }
                self.stats.abstained_count += 1;
                self.stats.last_confidence = confidence;
                self.stats.last_abstain_reason = Some(reason);
                vec![VoicePipelineEvent::Abstained {
                    reason,
                    message_bn: reason.user_hint_bn().to_owned(),
                    confidence,
                }]
            }
            GuardVerdict::Accepted {
                text, confidence, ..
            } => {
                let post = finalize_bengali_utterance_with_options(
                    &text,
                    &PostprocessContext {
                        dict: &self.dict,
                        user_words: &self.user_words,
                        autocorrect: &self.autocorrect_rules,
                        bigrams: Some(&self.bigrams),
                        spoken_commands: is_final && self.cfg.spoken_commands,
                        auto_punctuate: self.cfg.auto_punctuate,
                        is_final,
                    },
                    is_final && self.cfg.numeral_normalize,
                );

                if !is_final {
                    if post.text.is_empty() {
                        return Vec::new();
                    }
                    if !self.first_partial_recorded
                        && let Some(t0) = self.speech_started_at
                    {
                        self.first_partial_recorded = true;
                        self.stats.first_partial_latency_ms = t0.elapsed().as_millis() as u64;
                    }
                    return self.process_provisional_with_agreement(
                        &post.text,
                        confidence,
                        pre_lex.verified_ratio,
                        elapsed_ms,
                    );
                }

                let mut out = Vec::new();
                let final_text = if self.committed_prefix_words > 0 {
                    slice_uncommitted_words(&post.text, self.committed_prefix_words)
                } else {
                    post.text
                };
                if !final_text.is_empty() {
                    self.record_session_bigrams(&final_text);
                    let id = self.next_utterance_id;
                    self.next_utterance_id += 1;
                    self.stats.accepted_count += 1;
                    self.stats.last_confidence = confidence;
                    self.stats.last_abstain_reason = None;
                    self.stats.last_latency_ms = elapsed_ms;
                    out.push(VoicePipelineEvent::Commit {
                        utterance_id: id,
                        text: final_text,
                        confidence,
                        verified_ratio: post.verified_ratio,
                        lexicon_corrections: post.lexicon_corrections,
                        latency_ms: elapsed_ms,
                    });
                }
                for cmd in post.commands {
                    out.push(VoicePipelineEvent::Command(cmd));
                }
                out
            }
        }
    }

    fn process_provisional_with_agreement(
        &mut self,
        text: &str,
        confidence: f32,
        verified_ratio: f32,
        elapsed_ms: u64,
    ) -> Vec<VoicePipelineEvent> {
        let cur_words: Vec<String> = text.split_whitespace().map(ToOwned::to_owned).collect();
        let mut out = Vec::new();

        if self.cfg.realtime_word_commit
            && cur_words.len() >= 3
            && self.prev_provisional_words.len() >= 3
            && confidence >= self.cfg.abstain_threshold
        {
            let max_stable = cur_words
                .len()
                .min(self.prev_provisional_words.len())
                .saturating_sub(1);
            let mut lcp = 0usize;
            while lcp < max_stable && cur_words[lcp] == self.prev_provisional_words[lcp] {
                lcp += 1;
            }
            if lcp > self.committed_prefix_words {
                let mut safe_end = self.committed_prefix_words;
                for w in &cur_words[self.committed_prefix_words..lcp] {
                    if is_potential_spoken_command_word(w) {
                        break;
                    }
                    safe_end += 1;
                }
                if safe_end > self.committed_prefix_words {
                    let locked_slice = &cur_words[self.committed_prefix_words..safe_end];
                    let commit_text = format!("{} ", locked_slice.join(" "));
                    self.committed_prefix_words = safe_end;
                    self.record_session_bigrams(&commit_text);
                    let id = self.next_utterance_id;
                    self.next_utterance_id += 1;
                    self.stats.accepted_count += 1;
                    self.stats.last_confidence = confidence;
                    self.stats.last_abstain_reason = None;
                    self.stats.last_latency_ms = elapsed_ms;
                    out.push(VoicePipelineEvent::Commit {
                        utterance_id: id,
                        text: commit_text,
                        confidence,
                        verified_ratio,
                        lexicon_corrections: 0,
                        latency_ms: elapsed_ms,
                    });
                }
            }
        }

        self.prev_provisional_words = cur_words;
        let tail = if self.committed_prefix_words > 0 {
            slice_uncommitted_words(text, self.committed_prefix_words)
        } else {
            text.to_owned()
        };
        if !tail.is_empty() {
            out.push(VoicePipelineEvent::Preedit {
                text: tail,
                confidence,
            });
        }
        out
    }

    fn handle_vad_events(&mut self, vad_events: Vec<VadEvent>, out: &mut Vec<VoicePipelineEvent>) {
        for ev in vad_events {
            match ev {
                VadEvent::SpeechStarted {
                    pre_roll_and_onset_16k,
                } => {
                    self.reset_streaming_agreement();
                    self.speech_started_at = Some(Instant::now());
                    if let Some(primary) = self.primary_backend.as_mut()
                        && primary.supports_incremental()
                    {
                        primary.begin_stream();
                        let _ = primary.push_stream_audio(&pre_roll_and_onset_16k, false);
                    }
                    out.push(VoicePipelineEvent::ListeningStarted);
                }
                VadEvent::StreamChunk(chunk) => {
                    let t0 = Instant::now();
                    let hyp_opt = if let Some(primary) = self.primary_backend.as_mut()
                        && primary.supports_incremental()
                    {
                        match primary.push_stream_audio(&chunk, false) {
                            Ok(opt) => {
                                self.stats.last_decode_error = None;
                                opt
                            }
                            Err(err) => {
                                self.stats.last_decode_error = Some(err.to_string());
                                None
                            }
                        }
                    } else {
                        None
                    };
                    if let Some(hyp) = hyp_opt {
                        self.last_raw_hypothesis = Some(hyp.clone());
                        let elapsed_ms = t0.elapsed().as_millis() as u64;
                        out.extend(self.evaluate_hypotheses(hyp, None, false, elapsed_ms));
                    }
                }
                VadEvent::ShortNoiseDropped { duration_ms } => {
                    if let Some(primary) = self.primary_backend.as_mut() {
                        primary.reset_stream();
                    }
                    self.reset_streaming_agreement();
                    self.stats.dropped_short_clicks += 1;
                    out.push(VoicePipelineEvent::ShortNoiseIgnored { duration_ms });
                }
                VadEvent::Partial(seg) => {
                    let incremental = self
                        .primary_backend
                        .as_ref()
                        .is_some_and(|p| p.supports_incremental());
                    if incremental {
                        let t0 = Instant::now();
                        let hyp_opt = self.primary_backend.as_mut().and_then(|p| {
                            match p.push_stream_audio(&[], true) {
                                Ok(opt) => {
                                    self.stats.last_decode_error = None;
                                    opt
                                }
                                Err(err) => {
                                    self.stats.last_decode_error = Some(err.to_string());
                                    None
                                }
                            }
                        });
                        if let Some(hyp) = hyp_opt {
                            self.last_raw_hypothesis = Some(hyp.clone());
                            let elapsed_ms = t0.elapsed().as_millis() as u64;
                            out.extend(self.evaluate_hypotheses(hyp, None, false, elapsed_ms));
                        }
                    } else if seg.duration_ms <= 12_000 {
                        self.decode_segment_and_push(&seg, false, out);
                    }
                }
                VadEvent::UtteranceComplete(seg) => {
                    self.decode_segment_and_push(&seg, true, out);
                    self.reset_streaming_agreement();
                }
            }
        }
    }

    fn decode_segment_and_push(
        &mut self,
        seg: &SpeechSegment,
        is_final: bool,
        out: &mut Vec<VoicePipelineEvent>,
    ) {
        let Some(primary) = self.primary_backend.as_mut() else {
            return;
        };
        let t0 = Instant::now();
        let primary_res = if is_final && primary.supports_incremental() {
            primary.finish_stream(&seg.samples_16k)
        } else {
            primary.decode_segment(&seg.samples_16k)
        };
        let primary_hyp = match primary_res {
            Ok(hyp) => {
                self.stats.last_decode_error = None;
                self.last_raw_hypothesis = Some(hyp.clone());
                hyp
            }
            Err(err) => {
                self.stats.last_decode_error = Some(err.to_string());
                return;
            }
        };

        let verifier_hyp =
            if is_final && self.cfg.second_pass_verifier && primary_hyp.mean_token_prob < 0.94 {
                self.verifier_backend
                    .as_mut()
                    .and_then(|v| v.decode_segment(&seg.samples_16k).ok())
            } else {
                None
            };

        let elapsed_ms = t0.elapsed().as_millis() as u64;
        out.extend(self.evaluate_hypotheses(primary_hyp, verifier_hyp, is_final, elapsed_ms));
    }

    fn record_session_bigrams(&mut self, text: &str) {
        let words: Vec<&str> = text
            .split_whitespace()
            .map(|w| w.trim_matches(|c: char| matches!(c, '।' | ',' | '?' | '!' | '.')))
            .filter(|w| !w.is_empty())
            .collect();
        for pair in words.windows(2) {
            if self.bigrams.len() < 4_096 {
                let count = self
                    .bigrams
                    .entry((pair[0].to_owned(), pair[1].to_owned()))
                    .or_insert(0);
                *count = count.saturating_add(1);
            }
        }
        if self.smart_cache_enabled
            && let Some(cache) = self.smart_cache.as_mut()
        {
            let now = current_unix_secs();
            let mut prev2 = None;
            let mut prev1 = None;
            for &word in &words {
                cache.record_word(prev2, prev1, word, 1.0, now);
                prev2 = prev1;
                prev1 = Some(word);
            }
            cache.maybe_flush(now);
        }
    }
}

impl Drop for VoicePipeline {
    fn drop(&mut self) {
        if self.smart_cache_enabled
            && let Some(cache) = self.smart_cache.as_mut()
        {
            let _ = cache.flush();
        }
    }
}

fn slice_uncommitted_words(text: &str, committed_prefix_words: usize) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    if committed_prefix_words >= words.len() {
        String::new()
    } else {
        words[committed_prefix_words..].join(" ")
    }
}

fn is_potential_spoken_command_word(word: &str) -> bool {
    let w = word.trim_matches(|c: char| matches!(c, '।' | ',' | '?' | '!' | '.'));
    matches!(
        w,
        "দাঁড়ি"
            | "দাড়ি"
            | "পূর্ণচ্ছেদ"
            | "কমা"
            | "প্রশ্নবোধক"
            | "বিস্ময়সূচক"
            | "কোলন"
            | "সেমিকোলন"
            | "নতুন"
            | "লাইন"
            | "প্যারাগ্রাফ"
            | "মুছো"
            | "মুছে"
            | "আন্ডু"
            | "বাতিল"
            | "থামো"
            | "মাইক"
    )
}

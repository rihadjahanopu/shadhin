#![deny(unsafe_code)]

//! Offline-first, zero-hallucination Bengali Speech-to-Text engine (`bangla-voice`).
//!
//! Integrates RNNoise denoising (`nnnoiseless`), FFT resampling (`rubato`),
//! Silero VAD v5 hysteresis gating, Kaldi/Whisper Mel front-ends, pure-Rust Zipformer/Whisper
//! ONNX decoding (`pure_nn`), pure-Rust audio/model fetching, anti-hallucination abstention,
//! and `bangla-core` FST rescoring.

pub mod asr_ctc;
pub mod asr_whisper;
pub mod audio;
pub mod commands;
pub mod config;
pub mod denoise;
pub mod error;
pub mod eval;
pub mod features;
pub mod hallucination_guard;
pub mod models;
pub mod pipeline;
pub mod postprocess;
#[cfg(all(unix, not(target_os = "macos")))]
pub mod pulse_wire;
pub mod pure_fetch;
pub mod pure_nn;
pub mod updater;
pub mod vad;

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use crate::asr_ctc::TokenVocab;
    use crate::audio::{HighPassBiquad, RingBufferF32, VoiceResampler};
    use crate::commands::{VoiceCommand, apply_spoken_commands};
    use crate::config::VoiceEngineConfig;
    use crate::denoise::{SpeechDenoiser, compute_rms};
    use crate::error::VoiceError;
    use crate::eval::{builtin_eval_suite, run_eval_fixtures};
    use crate::features::{KaldiFbank, WhisperMelExtractor};
    use crate::hallucination_guard::{
        AbstainReason, DecoderSource, GuardVerdict, HallucinationGuard, RawHypothesis,
        has_repetitive_ngram_loop, zlib_compression_ratio,
    };
    use crate::pipeline::{VoicePipeline, VoicePipelineEvent};
    use crate::vad::{VadEvent, VoiceActivityDetector};

    #[test]
    fn high_pass_and_resampler_and_vad_reject_silence_and_clicks() {
        let mut hpf_low = HighPassBiquad::new(16_000.0, 80.0);
        let mut low_sine: Vec<f32> = (0..16_000)
            .map(|i| 0.5 * (2.0 * PI * 30.0 * i as f32 / 16_000.0).sin())
            .collect();
        hpf_low.process_in_place(&mut low_sine);
        assert!(compute_rms(&low_sine[4_000..]) < 0.08);

        let mut hpf_mid = HighPassBiquad::new(16_000.0, 80.0);
        let mut mid_sine: Vec<f32> = (0..16_000)
            .map(|i| 0.5 * (2.0 * PI * 400.0 * i as f32 / 16_000.0).sin())
            .collect();
        hpf_mid.process_in_place(&mut mid_sine);
        assert!(compute_rms(&mid_sine[4_000..]) > 0.30);

        let mut ring = RingBufferF32::with_capacity(4);
        ring.push_slice(&[1.0, 2.0, 3.0, 4.0, 5.0]);
        assert_eq!(ring.snapshot(), vec![2.0, 3.0, 4.0, 5.0]);

        let mut resampler = VoiceResampler::new(48_000, 16_000).expect("resampler");
        let clip_48k: Vec<f32> = (0..24_000)
            .map(|i| 0.25 * (2.0 * PI * 250.0 * i as f32 / 48_000.0).sin())
            .collect();
        let clip_16k = resampler.resample_clip(&clip_48k).expect("resample");
        assert!((7_600..=8_400).contains(&clip_16k.len()));

        let mut denoiser = SpeechDenoiser::new(true, 48_000);
        let batch = denoiser.process_chunk(&clip_48k[..4_800]);
        assert_eq!(batch.samples_48k.len(), 4_800);
        assert!(batch.samples_48k.iter().all(|x| x.is_finite()));

        let cfg = VoiceEngineConfig::default();
        let mut vad = VoiceActivityDetector::new(&cfg, None);
        let micro_blip: Vec<f32> = (0..1_024)
            .map(|i| 0.35 * (2.0 * PI * 220.0 * i as f32 / 16_000.0).sin())
            .collect();
        let mut events = vad.push_16k(&micro_blip, Some(0.90));
        events.extend(vad.push_16k(&vec![0.0f32; 2_048], Some(0.02)));
        assert!(
            events
                .iter()
                .any(|e| matches!(e, VadEvent::ShortNoiseDropped { .. }))
        );
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, VadEvent::UtteranceComplete(_)))
        );

        let speech_tone: Vec<f32> = (0..8_192)
            .map(|i| 0.35 * (2.0 * PI * 220.0 * i as f32 / 16_000.0).sin())
            .collect();
        let mut all_ev = vad.push_16k(&speech_tone, Some(0.95));
        all_ev.extend(vad.push_16k(&vec![0.0f32; 13_312], Some(0.02)));
        assert!(
            all_ev
                .iter()
                .any(|e| matches!(e, VadEvent::UtteranceComplete(_)))
        );
    }

    #[test]
    fn kaldi_and_whisper_mel_extractors_produce_expected_shapes_and_finite_values() {
        let samples: Vec<f32> = (0..16_000)
            .map(|i| 0.2 * (2.0 * PI * 320.0 * i as f32 / 16_000.0).sin())
            .collect();

        let kaldi = KaldiFbank::default().extract(&samples, true);
        assert_eq!(kaldi.ncols(), 80);
        assert_eq!(kaldi.nrows(), 98);
        assert!(kaldi.iter().all(|v| v.is_finite()));

        let whisper = WhisperMelExtractor::default().extract(&samples);
        assert_eq!(whisper.shape(), &[1, 80, 3_000]);
        assert!(whisper.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn hallucination_guard_and_dual_agreement_and_commands_work() {
        let cfg = VoiceEngineConfig::default();
        let guard = HallucinationGuard::new(&cfg);

        // Repetition loop triggers abstention cleanly.
        assert!(has_repetitive_ngram_loop("কথা কথা কথা কথা"));
        assert!(zlib_compression_ratio("বাংলা বাংলা বাংলা বাংলা বাংলা বাংলা বাংলা বাংলা".as_bytes()) > 2.0);

        let loop_hyp = RawHypothesis {
            text: "কথা কথা কথা কথা".to_owned(),
            mean_token_prob: 0.95,
            avg_logprob: -0.1,
            no_speech_prob: 0.02,
            blank_dominance_ratio: 0.5,
            source: DecoderSource::WhisperBn,
        };
        assert!(matches!(
            guard.evaluate(&loop_hyp, None, 1.0, 4),
            GuardVerdict::Abstained {
                reason: AbstainReason::RepetitiveNGramLoop,
                ..
            }
        ));

        // Dual-engine strong consensus promotes confidence above Strict99 threshold (0.85).
        let strict_cfg = VoiceEngineConfig::from_core_options(&bangla_core::VoiceOptions {
            strictness: bangla_core::VoiceStrictness::Strict99,
            abstain_threshold_pct: 85,
            ..bangla_core::VoiceOptions::default()
        });
        let strict_guard = HallucinationGuard::new(&strict_cfg);
        let ctc = RawHypothesis {
            text: "বাংলাদেশ সুন্দর".to_owned(),
            mean_token_prob: 0.90,
            avg_logprob: -0.15,
            no_speech_prob: 0.03,
            blank_dominance_ratio: 0.55,
            source: DecoderSource::ZipformerCtc,
        };
        let whisper = RawHypothesis {
            text: "বাংলাদেশ সুন্দর".to_owned(),
            mean_token_prob: 0.93,
            avg_logprob: -0.12,
            no_speech_prob: 0.01,
            blank_dominance_ratio: 0.0,
            source: DecoderSource::WhisperBn,
        };
        assert!(matches!(
            strict_guard.evaluate(&ctc, Some(&whisper), 1.0, 2),
            GuardVerdict::Accepted { .. }
        ));

        // Spoken commands attach punctuation and emit tail UndoLastUtterance cleanly,
        // while mid-sentence mentions stay literal and never wipe text.
        let parsed = apply_spoken_commands("সে আসবে কমা আমিও যাব দাঁড়ি মুছে ফেলো", true);
        assert_eq!(parsed.text, "সে আসবে, আমিও যাব।");
        assert_eq!(parsed.commands, vec![VoiceCommand::UndoLastUtterance]);
        let mid_mention = apply_spoken_commands("সে মুছে ফেলো বলেছিল", true);
        assert_eq!(mid_mention.text, "সে মুছে ফেলো বলেছিল");
        assert!(mid_mention.commands.is_empty());
        assert!(crate::commands::is_potential_command_word("ভয়েস"));
        assert!(crate::commands::is_potential_command_word("পূর্বের"));
        assert!(crate::commands::is_potential_command_word("আগের"));
        assert!(crate::commands::is_potential_command_word("পুরো"));
        assert_eq!(
            crate::commands::normalize_spoken_bengali_numerals("পাঁচশো টাকা আর দশ মিনিট"),
            "৫০০ টাকা আর ১০ মিনিট"
        );

        // CTC token ID collapse test.
        let tmp = std::env::temp_dir().join("bangla_voice_tok_test.txt");
        std::fs::write(&tmp, "<blk> 0\n\u{2581}বাংলা 1\nদেশ 2\n").expect("write tokens");
        let vocab = TokenVocab::from_tokens_txt(&tmp).expect("parse tokens");
        let _ = std::fs::remove_file(&tmp);
        let (decoded, prob, _) =
            vocab.decode_ctc_ids(&[0, 1, 1, 0, 2, 0], &[0.9, 0.95, 0.95, 0.9, 0.92, 0.9]);
        assert_eq!(decoded, "বাংলাদেশ");
        assert!(prob > 0.90);
    }

    #[test]
    fn builtin_eval_suite_achieves_100_percent_clean_and_zero_hallucinations() {
        let cfg = VoiceEngineConfig::default();
        let rep = run_eval_fixtures(&cfg, &builtin_eval_suite()).expect("eval");
        assert_eq!(rep.silence_hallucinations, 0);
        assert_eq!(rep.clean_exact_matches, rep.clean_total);
        assert_eq!(rep.clean_pass_rate_pct, 100.0);
        assert_eq!(rep.zero_hallucination_rate_pct, 100.0);
    }

    #[test]
    fn streaming_kaldi_fbank_matches_batch_extraction() {
        let samples: Vec<f32> = (0..16_000)
            .map(|i| 0.25 * (2.0 * PI * 310.0 * i as f32 / 16_000.0).sin())
            .collect();
        let batch = KaldiFbank::default().extract_with_options(&samples, false, false);
        let mut stream = crate::features::StreamingKaldiFbank::default();
        let mut flat = Vec::new();
        for chunk in samples.chunks(512) {
            flat.extend_from_slice(&stream.push_samples(chunk));
        }
        flat.extend_from_slice(&stream.flush(0));
        assert_eq!(flat.len(), batch.len());
        let max_diff = flat
            .iter()
            .zip(batch.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f32, f32::max);
        assert!(max_diff < 1e-4, "max_diff={max_diff}");
    }

    #[test]
    fn single_word_emits_partial_before_endpoint_silence() {
        let cfg = VoiceEngineConfig::default();
        let mut vad = VoiceActivityDetector::new(&cfg, None);
        // ~352 ms voiced tone (11 frames * 512 samples) + brief silence entering TrailingSilence.
        let word: Vec<f32> = (0..5_632)
            .map(|i| 0.35 * (2.0 * PI * 240.0 * i as f32 / 16_000.0).sin())
            .collect();
        let mut events = vad.push_16k(&word, Some(0.95));
        events.extend(vad.push_16k(&vec![0.0_f32; 1_024], Some(0.02)));
        assert!(
            events.iter().any(|e| matches!(e, VadEvent::Partial(_))),
            "expected immediate Partial for single word on TrailingSilence"
        );
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, VadEvent::UtteranceComplete(_))),
            "endpoint silence should not have finished yet"
        );
    }

    #[test]
    fn non_destructive_balanced_mode_commits_borderline_speech_instead_of_wiping() {
        struct BorderlineStub;
        impl crate::asr_ctc::AsrDecoderBackend for BorderlineStub {
            fn decode_segment(&mut self, _: &[f32]) -> Result<RawHypothesis, VoiceError> {
                Ok(RawHypothesis {
                    text: "আমি বাংলা লিখছি".to_owned(),
                    mean_token_prob: 0.65,
                    avg_logprob: -0.40,
                    no_speech_prob: 0.04,
                    blank_dominance_ratio: 0.60,
                    source: DecoderSource::ZipformerCtc,
                })
            }
        }
        let cfg = VoiceEngineConfig::default();
        assert_eq!(cfg.strictness, bangla_core::VoiceStrictness::Balanced);
        let dict = std::sync::Arc::new(bangla_core::Dict::embedded().clone());
        let mut pipe =
            VoicePipeline::with_backends(cfg, dict, Box::new(BorderlineStub), None).expect("pipe");
        let hyp = RawHypothesis {
            text: "আমি বাংলা লিখছি".to_owned(),
            mean_token_prob: 0.65,
            avg_logprob: -0.40,
            no_speech_prob: 0.04,
            blank_dominance_ratio: 0.60,
            source: DecoderSource::ZipformerCtc,
        };
        let pre = pipe.evaluate_hypotheses(hyp.clone(), None, false, 10);
        assert!(
            pre.iter()
                .any(|e| matches!(e, VoicePipelineEvent::Preedit { .. }))
        );
        let fin = pipe.evaluate_hypotheses(hyp, None, true, 12);
        assert!(
            fin.iter().any(
                |e| matches!(e, VoicePipelineEvent::Commit { text, .. } if text.contains("বাংলা"))
            ),
            "borderline speech in Balanced mode must commit, not wipe: {fin:?}"
        );
        assert!(
            !fin.iter()
                .any(|e| matches!(e, VoicePipelineEvent::Abstained { .. })),
            "must not emit Abstained/ClearPreedit on clean borderline Bengali speech"
        );
    }

    #[test]
    fn provisional_guard_shows_live_partial_while_keeping_strict_final_abstain() {
        let cfg = VoiceEngineConfig::from_core_options(&bangla_core::VoiceOptions {
            strictness: bangla_core::VoiceStrictness::Strict99,
            abstain_threshold_pct: 85,
            ..bangla_core::VoiceOptions::default()
        });
        let guard = HallucinationGuard::new(&cfg);
        let mid_conf = RawHypothesis {
            text: "বাংলাদেশ".to_owned(),
            mean_token_prob: 0.62,
            avg_logprob: -0.45,
            no_speech_prob: 0.05,
            blank_dominance_ratio: 0.65,
            source: DecoderSource::ZipformerCtc,
        };
        assert!(matches!(
            guard.evaluate_provisional(&mid_conf, cfg.provisional_threshold),
            GuardVerdict::Accepted { .. }
        ));
        assert!(matches!(
            guard.evaluate(&mid_conf, None, 1.0, 1),
            GuardVerdict::Abstained {
                reason: AbstainReason::LowAcousticConfidence,
                ..
            }
        ));
        let loop_hyp = RawHypothesis {
            text: "কথা কথা কথা কথা".to_owned(),
            mean_token_prob: 0.95,
            avg_logprob: -0.1,
            no_speech_prob: 0.02,
            blank_dominance_ratio: 0.5,
            source: DecoderSource::ZipformerCtc,
        };
        assert!(matches!(
            guard.evaluate_provisional(&loop_hyp, cfg.provisional_threshold),
            GuardVerdict::Abstained { .. }
        ));
    }

    #[test]
    fn local_agreement_commits_stable_prefix_once_without_duplication() {
        struct StubBackend;
        impl crate::asr_ctc::AsrDecoderBackend for StubBackend {
            fn decode_segment(&mut self, _: &[f32]) -> Result<RawHypothesis, VoiceError> {
                Ok(RawHypothesis {
                    text: "আমি বাংলা লিখছি এখন".to_owned(),
                    mean_token_prob: 0.95,
                    avg_logprob: -0.1,
                    no_speech_prob: 0.01,
                    blank_dominance_ratio: 0.4,
                    source: DecoderSource::SyntheticTest,
                })
            }
        }

        let cfg = VoiceEngineConfig::default();
        let dict = std::sync::Arc::new(bangla_core::Dict::embedded().clone());
        let mut pipe =
            VoicePipeline::with_backends(cfg, dict, Box::new(StubBackend), None).expect("pipeline");

        let mk = |t: &str| RawHypothesis {
            text: t.to_owned(),
            mean_token_prob: 0.92,
            avg_logprob: -0.1,
            no_speech_prob: 0.01,
            blank_dominance_ratio: 0.4,
            source: DecoderSource::SyntheticTest,
        };
        let e1 = pipe.evaluate_hypotheses(mk("আমি বাংলা লিখছি"), None, false, 10);
        assert!(
            matches!(e1.as_slice(), [VoicePipelineEvent::Preedit { text, .. }] if text == "আমি বাংলা লিখছি")
        );

        let e2 = pipe.evaluate_hypotheses(mk("আমি বাংলা লিখছি এখন"), None, false, 12);
        assert_eq!(e2.len(), 2);
        assert!(matches!(&e2[0], VoicePipelineEvent::Commit { text, .. } if text == "আমি "));
        assert!(
            matches!(&e2[1], VoicePipelineEvent::Preedit { text, .. } if text == "বাংলা লিখছি এখন")
        );

        let e3 = pipe.evaluate_hypotheses(mk("আমি বাংলা লিখছি এখন দ্রুত"), None, false, 14);
        assert_eq!(e3.len(), 2);
        assert!(matches!(&e3[0], VoicePipelineEvent::Commit { text, .. } if text == "বাংলা "));
        assert!(
            matches!(&e3[1], VoicePipelineEvent::Preedit { text, .. } if text == "লিখছি এখন দ্রুত")
        );

        let e4 = pipe.evaluate_hypotheses(mk("আমি বাংলা লিখছি এখন দ্রুত"), None, true, 15);
        assert!(
            matches!(e4.as_slice(), [VoicePipelineEvent::Commit { text, .. }] if text == "লিখছি এখন দ্রুত।")
        );
    }

    #[test]
    fn incremental_backend_streams_partials_past_3500ms() {
        struct StreamStub {
            chunks: usize,
        }
        impl crate::asr_ctc::AsrDecoderBackend for StreamStub {
            fn supports_incremental(&self) -> bool {
                true
            }
            fn push_stream_audio(
                &mut self,
                _: &[f32],
                allow_partial_peek: bool,
            ) -> Result<Option<RawHypothesis>, VoiceError> {
                self.chunks += 1;
                if allow_partial_peek {
                    Ok(Some(RawHypothesis {
                        text: "আমি বাংলা".to_owned(),
                        mean_token_prob: 0.90,
                        avg_logprob: -0.2,
                        no_speech_prob: 0.02,
                        blank_dominance_ratio: 0.5,
                        source: DecoderSource::SyntheticTest,
                    }))
                } else {
                    Ok(None)
                }
            }
            fn decode_segment(&mut self, _: &[f32]) -> Result<RawHypothesis, VoiceError> {
                Ok(RawHypothesis {
                    text: "আমি বাংলা".to_owned(),
                    mean_token_prob: 0.90,
                    avg_logprob: -0.2,
                    no_speech_prob: 0.02,
                    blank_dominance_ratio: 0.5,
                    source: DecoderSource::SyntheticTest,
                })
            }
        }

        let cfg = VoiceEngineConfig::default();
        let dict = std::sync::Arc::new(bangla_core::Dict::embedded().clone());
        let mut pipe =
            VoicePipeline::with_backends(cfg, dict, Box::new(StreamStub { chunks: 0 }), None)
                .expect("pipeline");

        // Feed 4.5 s of continuous speech (well past the old 3.5 s partial cutoff).
        let speech: Vec<f32> = (0..72_000)
            .map(|i| 0.35 * (2.0 * PI * 240.0 * i as f32 / 16_000.0).sin())
            .collect();
        let mut preedits = 0usize;
        for chunk in speech.chunks(4_000) {
            for ev in pipe.push_16k_audio(chunk) {
                if matches!(ev, VoicePipelineEvent::Preedit { .. }) {
                    preedits += 1;
                }
            }
        }
        assert!(
            preedits >= 3,
            "expected streaming preedits past 3.5s, got {preedits}"
        );
    }
}

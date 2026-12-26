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
    use crate::eval::{builtin_eval_suite, run_eval_fixtures};
    use crate::features::{KaldiFbank, WhisperMelExtractor};
    use crate::hallucination_guard::{
        AbstainReason, DecoderSource, GuardVerdict, HallucinationGuard, RawHypothesis,
        has_repetitive_ngram_loop, zlib_compression_ratio,
    };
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
            guard.evaluate(&ctc, Some(&whisper), 1.0, 2),
            GuardVerdict::Accepted { .. }
        ));

        // Spoken commands attach punctuation and emit UndoLastUtterance cleanly.
        let parsed = apply_spoken_commands("সে আসবে কমা আমিও যাব দাঁড়ি মুছে ফেলো", true);
        assert_eq!(parsed.text, "সে আসবে, আমিও যাব।");
        assert_eq!(parsed.commands, vec![VoiceCommand::UndoLastUtterance]);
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
}

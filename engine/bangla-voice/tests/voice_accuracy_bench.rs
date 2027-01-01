//! Offline accuracy, latency, streaming-parity, and stability benchmark harness for `bangla-voice`.
//!
//! Runs deterministically in CI (synthetic tests always execute; live ONNX model checks run
//! automatically whenever `zipformer-bn-int8` is installed in the user's local models cache).

use std::f32::consts::PI;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use bangla_core::Dict;
use bangla_voice::asr_ctc::ZipformerCtcEngine;
use bangla_voice::audio::{VoiceResampler, load_wav_mono_f32};
use bangla_voice::config::{VoiceEngineConfig, default_models_dir};
use bangla_voice::features::{KaldiFbank, StreamingKaldiFbank};
use bangla_voice::pipeline::{VoicePipeline, VoicePipelineEvent};

/// Reference normalized transcripts for the bundled `vosk-model-small-streaming-bn` test clips.
/// Note: `0.wav` proper-noun spelling varies in public mirrors; `1.wav` is the standard Bengali
/// rendering of JFK's inaugural quote.
const WAV1_REFERENCE: &str =
    "দেশ তোমার জন্য কি করতে পারে তা জিজ্ঞেস করো না বরং তুমি তোমার দেশের জন্য কি করতে পারো তা জিজ্ঞেস করো";

fn char_error_rate(reference: &str, hypothesis: &str) -> f32 {
    let r: Vec<char> = reference
        .chars()
        .filter(|c| !matches!(c, '।' | ',' | '?' | '!' | '.'))
        .collect();
    let h: Vec<char> = hypothesis
        .chars()
        .filter(|c| !matches!(c, '।' | ',' | '?' | '!' | '.'))
        .collect();
    if r.is_empty() {
        return 0.0;
    }
    let mut prev: Vec<usize> = (0..=h.len()).collect();
    let mut curr = vec![0usize; h.len() + 1];
    for (i, &rc) in r.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &hc) in h.iter().enumerate() {
            let cost = usize::from(rc != hc);
            curr[j + 1] = (curr[j] + 1).min(prev[j + 1] + 1).min(prev[j] + cost);
        }
        prev.copy_from_slice(&curr);
    }
    prev[h.len()] as f32 / r.len() as f32
}

fn word_error_rate(reference: &str, hypothesis: &str) -> f32 {
    let r: Vec<&str> = reference
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| matches!(c, '।' | ',' | '?' | '!' | '.')))
        .filter(|w| !w.is_empty())
        .collect();
    let h: Vec<&str> = hypothesis
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| matches!(c, '।' | ',' | '?' | '!' | '.')))
        .filter(|w| !w.is_empty())
        .collect();
    if r.is_empty() {
        return 0.0;
    }
    let mut prev: Vec<usize> = (0..=h.len()).collect();
    let mut curr = vec![0usize; h.len() + 1];
    for (i, &rw) in r.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &hw) in h.iter().enumerate() {
            let cost = usize::from(rw != hw);
            curr[j + 1] = (curr[j] + 1).min(prev[j + 1] + 1).min(prev[j] + cost);
        }
        prev.copy_from_slice(&curr);
    }
    prev[h.len()] as f32 / r.len() as f32
}

fn find_installed_zipformer_test_wavs() -> Option<(PathBuf, PathBuf, PathBuf)> {
    let pack_dir = default_models_dir().join("zipformer-bn-int8");
    if !pack_dir.is_dir() {
        return None;
    }
    let mut stack = vec![pack_dir.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                if p.file_name().and_then(|n| n.to_str()) == Some("test_wavs") {
                    let w0 = p.join("0.wav");
                    let w1 = p.join("1.wav");
                    if w0.is_file() && w1.is_file() {
                        return Some((pack_dir, w0, w1));
                    }
                } else {
                    stack.push(p);
                }
            }
        }
    }
    None
}

fn load_16k_wav(path: &Path) -> Vec<f32> {
    let (samples, sr) = load_wav_mono_f32(path).expect("load wav");
    if sr == 16_000 {
        samples
    } else {
        let mut r = VoiceResampler::new(sr, 16_000).expect("resampler");
        r.resample_clip(&samples).expect("resample")
    }
}

#[test]
fn streaming_fbank_exact_parity_across_irregular_chunks() {
    let samples: Vec<f32> = (0..24_123)
        .map(|i| {
            let t = i as f32 / 16_000.0;
            0.2 * (2.0 * PI * 280.0 * t).sin() + 0.05 * (2.0 * PI * 1_450.0 * t).sin()
        })
        .collect();
    let batch = KaldiFbank::default().extract_with_options(&samples, false, false);
    let mut stream = StreamingKaldiFbank::default();
    let mut flat = Vec::new();
    let chunk_sizes = [1, 13, 160, 399, 512, 777, 2048];
    let mut pos = 0usize;
    let mut step_idx = 0usize;
    while pos < samples.len() {
        let sz = chunk_sizes[step_idx % chunk_sizes.len()].min(samples.len() - pos);
        flat.extend_from_slice(&stream.push_samples(&samples[pos..pos + sz]));
        pos += sz;
        step_idx += 1;
    }
    flat.extend_from_slice(&stream.flush(0));
    assert_eq!(flat.len(), batch.len());
    let max_diff = flat
        .iter()
        .zip(batch.iter())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_diff < 1e-4,
        "streaming vs batch fbank drift: max_diff={max_diff}"
    );
}

#[test]
fn installed_zipformer_benchmark_wav0_and_wav1() {
    let Some((pack_dir, w0, w1)) = find_installed_zipformer_test_wavs() else {
        eprintln!("[skip] zipformer-bn-int8 test_wavs not installed on this host");
        return;
    };

    for (label, path, ref_opt) in [("0.wav", &w0, None), ("1.wav", &w1, Some(WAV1_REFERENCE))] {
        let samples = load_16k_wav(path);
        let dur_s = samples.len() as f32 / 16_000.0;
        let engine = ZipformerCtcEngine::load(&pack_dir).expect("load zipformer");
        let cfg = VoiceEngineConfig::default();
        let dict = Arc::new(Dict::embedded().clone());
        let mut pipe =
            VoicePipeline::with_backends(cfg, dict, Box::new(engine), None).expect("pipeline");

        let t0 = Instant::now();
        let mut commits = Vec::new();
        let mut abstains = 0usize;
        let mut preedits = 0usize;
        for chunk in samples.chunks(3_200) {
            for ev in pipe.push_16k_audio(chunk) {
                match ev {
                    VoicePipelineEvent::Commit { text, .. } => commits.push(text),
                    VoicePipelineEvent::Abstained { .. } => abstains += 1,
                    VoicePipelineEvent::Preedit { .. } => preedits += 1,
                    _ => {}
                }
            }
        }
        for ev in pipe.flush().expect("flush") {
            match ev {
                VoicePipelineEvent::Commit { text, .. } => commits.push(text),
                VoicePipelineEvent::Abstained { .. } => abstains += 1,
                VoicePipelineEvent::Preedit { .. } => preedits += 1,
                _ => {}
            }
        }
        let elapsed_s = t0.elapsed().as_secs_f32();
        let rtf = elapsed_s / dur_s.max(0.001);
        let joined = commits
            .join("")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        eprintln!(
            "[bench:{label}] dur={dur_s:.2}s elapsed={elapsed_s:.2}s rtf={rtf:.2} preedits={preedits} commits={} abstains={abstains} text=\"{joined}\"",
            commits.len()
        );
        if let Some(reference) = ref_opt {
            let cer = char_error_rate(reference, &joined);
            let wer = word_error_rate(reference, &joined);
            eprintln!(
                "[bench:{label}] CER={:.2}% WER={:.2}%",
                cer * 100.0,
                wer * 100.0
            );
            assert!(
                !joined.is_empty(),
                "{label} produced empty committed text (abstains={abstains})"
            );
        }
    }
}

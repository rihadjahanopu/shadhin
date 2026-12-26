use nnnoiseless::DenoiseState;

use crate::audio::HighPassBiquad;

/// Result emitted by `SpeechDenoiser` after conditioning an incoming 48 kHz mono chunk.
#[derive(Debug, Clone)]
pub struct DenoiseFrameBatch {
    pub samples_48k: Vec<f32>,
    pub rnnoise_speech_prob: f32,
    pub rms_level: f32,
}

/// Real-time speech denoiser combining an 80 Hz Butterworth HPF with pure-Rust RNNoise (`nnnoiseless`).
pub struct SpeechDenoiser {
    enabled: bool,
    rnnoise_supported: bool,
    hpf: HighPassBiquad,
    state: Box<DenoiseState<'static>>,
    pending_48k: Vec<f32>,
}

impl SpeechDenoiser {
    pub fn new(enabled: bool, capture_rate_hz: usize) -> Self {
        Self {
            enabled,
            rnnoise_supported: capture_rate_hz == 48_000,
            hpf: HighPassBiquad::new(capture_rate_hz as f32, 80.0),
            state: DenoiseState::new(),
            pending_48k: Vec::with_capacity(DenoiseState::FRAME_SIZE * 2),
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    pub fn reset(&mut self) {
        self.hpf.reset();
        self.state = DenoiseState::new();
        self.pending_48k.clear();
    }

    /// Processes a chunk of normalized `[-1.0, 1.0]` samples cleanly into denoised 48 kHz output.
    pub fn process_chunk(&mut self, samples: &[f32]) -> DenoiseFrameBatch {
        if samples.is_empty() {
            return DenoiseFrameBatch {
                samples_48k: Vec::new(),
                rnnoise_speech_prob: 0.0,
                rms_level: 0.0,
            };
        }

        let mut conditioned = samples.to_vec();
        self.hpf.process_in_place(&mut conditioned);

        if !self.enabled || !self.rnnoise_supported {
            let rms = compute_rms(&conditioned);
            return DenoiseFrameBatch {
                samples_48k: conditioned,
                rnnoise_speech_prob: if rms > 0.015 { 0.85 } else { 0.05 },
                rms_level: rms,
            };
        }

        self.pending_48k.extend_from_slice(&conditioned);
        let mut out = Vec::with_capacity(self.pending_48k.len());
        let mut prob_sum = 0.0f32;
        let mut frame_count = 0usize;
        let mut in_frame = [0.0f32; DenoiseState::FRAME_SIZE];
        let mut out_frame = [0.0f32; DenoiseState::FRAME_SIZE];

        while self.pending_48k.len() >= DenoiseState::FRAME_SIZE {
            for (dst, src) in in_frame
                .iter_mut()
                .zip(self.pending_48k.drain(..DenoiseState::FRAME_SIZE))
            {
                *dst = (src * 32768.0).clamp(-32768.0, 32767.0);
            }
            let prob = self.state.process_frame(&mut out_frame, &in_frame);
            prob_sum += prob;
            frame_count += 1;
            for &y in &out_frame {
                out.push((y / 32768.0).clamp(-1.0, 1.0));
            }
        }

        let avg_prob = if frame_count == 0 {
            0.0
        } else {
            (prob_sum / frame_count as f32).clamp(0.0, 1.0)
        };
        let rms = compute_rms(&out);

        DenoiseFrameBatch {
            samples_48k: out,
            rnnoise_speech_prob: avg_prob,
            rms_level: rms,
        }
    }

    /// Flushes any partial trailing samples with zero padding at end-of-clip.
    pub fn flush(&mut self) -> DenoiseFrameBatch {
        if self.pending_48k.is_empty() {
            return DenoiseFrameBatch {
                samples_48k: Vec::new(),
                rnnoise_speech_prob: 0.0,
                rms_level: 0.0,
            };
        }
        let valid = self.pending_48k.len();
        self.pending_48k.resize(DenoiseState::FRAME_SIZE, 0.0);
        let mut batch = self.process_chunk(&[]);
        if batch.samples_48k.len() > valid {
            batch.samples_48k.truncate(valid);
        }
        batch.rms_level = compute_rms(&batch.samples_48k);
        batch
    }
}

/// Computes normalized root-mean-square energy (`0.0..=1.0`).
pub fn compute_rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = samples.iter().map(|&s| s * s).sum();
    (sum_sq / samples.len() as f32).sqrt().clamp(0.0, 1.0)
}

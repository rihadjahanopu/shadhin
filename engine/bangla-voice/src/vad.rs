use std::path::Path;

use ndarray::{Array1, Array2, Array3, arr0};

use crate::audio::RingBufferF32;
use crate::config::VoiceEngineConfig;
use crate::denoise::compute_rms;
use crate::error::VoiceError;
use crate::pure_nn::{NnTensor, PureSession};

const VAD_WINDOW_16K: usize = 512;
const SILERO_CONTEXT_16K: usize = 64;

/// Discrete speech segment yielded by the hysteresis Voice Activity Detector.
#[derive(Debug, Clone)]
pub struct SpeechSegment {
    pub samples_16k: Vec<f32>,
    pub duration_ms: usize,
    pub mean_vad_prob: f32,
    pub is_final: bool,
}

/// Events produced incrementally while streaming audio into `VoiceActivityDetector`.
#[derive(Debug, Clone)]
pub enum VadEvent {
    SpeechStarted { pre_roll_and_onset_16k: Vec<f32> },
    StreamChunk(Vec<f32>),
    Partial(SpeechSegment),
    UtteranceComplete(SpeechSegment),
    ShortNoiseDropped { duration_ms: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VadPhase {
    Silence,
    PendingSpeech,
    ActiveSpeech,
    TrailingSilence,
}

/// Optional neural Silero VAD v5 session powered cleanly by pure-Rust `PureSession`.
pub struct SileroVadOnnx {
    session: PureSession,
    state: Array3<f32>,
    context: [f32; SILERO_CONTEXT_16K],
}

impl SileroVadOnnx {
    pub fn load(onnx_path: &Path) -> Result<Self, VoiceError> {
        let session = PureSession::from_file(onnx_path)?;
        Ok(Self {
            session,
            state: Array3::<f32>::zeros((2, 1, 128)),
            context: [0.0; SILERO_CONTEXT_16K],
        })
    }

    pub fn reset(&mut self) {
        self.state.fill(0.0);
        self.context.fill(0.0);
    }

    /// Evaluates one 512-sample 16 kHz audio frame and returns speech probability `0.0..=1.0`.
    pub fn infer_frame(&mut self, frame_512: &[f32]) -> Result<f32, VoiceError> {
        if frame_512.len() != VAD_WINDOW_16K {
            return Err(VoiceError::Audio(format!(
                "Silero VAD expects 512 samples, got {}",
                frame_512.len()
            )));
        }

        let mut stitched = Vec::with_capacity(SILERO_CONTEXT_16K + VAD_WINDOW_16K);
        stitched.extend_from_slice(&self.context);
        stitched.extend_from_slice(frame_512);
        self.context
            .copy_from_slice(&frame_512[VAD_WINDOW_16K - SILERO_CONTEXT_16K..]);

        let input = Array2::from_shape_vec((1, stitched.len()), stitched)
            .map_err(|e| VoiceError::Inference(e.to_string()))?;
        let sr_is_scalar = self
            .session
            .inputs()
            .get(2)
            .is_some_and(|i| i.shape.is_empty());

        let in_name = self
            .session
            .inputs()
            .first()
            .map(|i| i.name.clone())
            .unwrap_or_else(|| "input".to_owned());
        let st_name = self
            .session
            .inputs()
            .get(1)
            .map(|i| i.name.clone())
            .unwrap_or_else(|| "state".to_owned());
        let sr_name = self
            .session
            .inputs()
            .get(2)
            .map(|i| i.name.clone())
            .unwrap_or_else(|| "sr".to_owned());

        let sr_tensor = if sr_is_scalar {
            NnTensor::I64(arr0(16_000_i64).into_dyn())
        } else {
            NnTensor::I64(Array1::from_vec(vec![16_000_i64]).into_dyn())
        };

        let outputs = self.session.run(vec![
            (in_name, NnTensor::F32(input.into_dyn())),
            (st_name, NnTensor::F32(self.state.clone().into_dyn())),
            (sr_name, sr_tensor),
        ])?;

        let first_out = outputs
            .first()
            .ok_or_else(|| VoiceError::Inference("Silero VAD returned zero outputs".to_owned()))?;
        let prob_arr = first_out.1.as_f32()?;
        let prob = prob_arr
            .iter()
            .copied()
            .next()
            .unwrap_or(0.0)
            .clamp(0.0, 1.0);

        if outputs.len() > 1
            && let Ok(next_state) = outputs[1].1.as_f32()
            && next_state.len() == self.state.len()
        {
            for (dst, &src) in self.state.iter_mut().zip(next_state.iter()) {
                *dst = src;
            }
        }
        Ok(prob)
    }
}

/// Dual-threshold hysteresis Voice Activity Detector combining acoustic energy/ZCR cues
/// with Silero VAD v5 (when present) and strict minimum speech gating to block phantom triggers.
pub struct VoiceActivityDetector {
    sample_rate: usize,
    onset_prob: f32,
    hangover_prob: f32,
    min_speech_samples: usize,
    endpoint_silence_samples: usize,
    max_utterance_samples: usize,
    partial_emit_interval_samples: usize,
    pre_roll: RingBufferF32,
    phase: VadPhase,
    pending_buf: Vec<f32>,
    active_buf: Vec<f32>,
    trailing_silence_samples: usize,
    since_partial_samples: usize,
    prob_sum: f32,
    prob_frames: usize,
    noise_floor_rms: f32,
    frame_scratch: Vec<f32>,
    silero: Option<SileroVadOnnx>,
}

impl VoiceActivityDetector {
    pub fn new(cfg: &VoiceEngineConfig, silero: Option<SileroVadOnnx>) -> Self {
        let sr = cfg.target_sample_rate.max(8_000);
        let pre_roll_samples = (sr * cfg.pre_roll_ms) / 1_000;
        Self {
            sample_rate: sr,
            onset_prob: cfg.vad_onset_prob.clamp(0.25, 0.95),
            hangover_prob: cfg.vad_hangover_prob.clamp(0.15, 0.90),
            min_speech_samples: (sr * cfg.min_speech_ms.max(80)) / 1_000,
            endpoint_silence_samples: (sr * cfg.endpoint_silence_ms.max(200)) / 1_000,
            max_utterance_samples: (sr * cfg.max_utterance_ms.max(2_000)) / 1_000,
            partial_emit_interval_samples: (sr * cfg.partial_emit_ms.clamp(120, 1_000)) / 1_000,
            pre_roll: RingBufferF32::with_capacity(pre_roll_samples.max(VAD_WINDOW_16K)),
            phase: VadPhase::Silence,
            pending_buf: Vec::new(),
            active_buf: Vec::new(),
            trailing_silence_samples: 0,
            since_partial_samples: 0,
            prob_sum: 0.0,
            prob_frames: 0,
            noise_floor_rms: 0.0025,
            frame_scratch: Vec::with_capacity(VAD_WINDOW_16K * 2),
            silero,
        }
    }

    pub fn is_in_speech(&self) -> bool {
        matches!(
            self.phase,
            VadPhase::ActiveSpeech | VadPhase::TrailingSilence
        )
    }

    pub fn has_silero(&self) -> bool {
        self.silero.is_some()
    }

    pub fn reset(&mut self) {
        self.phase = VadPhase::Silence;
        self.pending_buf.clear();
        self.active_buf.clear();
        self.pre_roll.clear();
        self.frame_scratch.clear();
        self.trailing_silence_samples = 0;
        self.since_partial_samples = 0;
        self.prob_sum = 0.0;
        self.prob_frames = 0;
        if let Some(s) = self.silero.as_mut() {
            s.reset();
        }
    }

    /// Feeds 16 kHz mono samples + optional RNNoise hint and returns completed/partial utterances.
    pub fn push_16k(&mut self, samples_16k: &[f32], rnnoise_hint: Option<f32>) -> Vec<VadEvent> {
        self.frame_scratch.extend_from_slice(samples_16k);
        let mut events = Vec::new();

        while self.frame_scratch.len() >= VAD_WINDOW_16K {
            let frame: Vec<f32> = self.frame_scratch.drain(..VAD_WINDOW_16K).collect();
            self.process_window(&frame, rnnoise_hint, &mut events);
        }

        events
    }

    /// Flushes any active buffered utterance when capture pauses or an offline clip finishes.
    pub fn flush(&mut self) -> Vec<VadEvent> {
        let mut events = Vec::new();
        if !self.frame_scratch.is_empty() {
            let mut pad = std::mem::take(&mut self.frame_scratch);
            let valid = pad.len();
            pad.resize(VAD_WINDOW_16K, 0.0);
            self.process_window(&pad[..VAD_WINDOW_16K], None, &mut events);
            let _ = valid;
        }
        match self.phase {
            VadPhase::PendingSpeech => {
                let dur = self.samples_to_ms(self.pending_buf.len());
                self.pending_buf.clear();
                self.phase = VadPhase::Silence;
                if dur > 0 {
                    events.push(VadEvent::ShortNoiseDropped { duration_ms: dur });
                }
            }
            VadPhase::ActiveSpeech | VadPhase::TrailingSilence => {
                let seg = self.finish_utterance();
                events.push(VadEvent::UtteranceComplete(seg));
            }
            VadPhase::Silence => {}
        }
        events
    }

    fn process_window(
        &mut self,
        frame: &[f32],
        rnnoise_hint: Option<f32>,
        out: &mut Vec<VadEvent>,
    ) {
        let rms = compute_rms(frame);
        let zcr = zero_crossing_rate(frame);
        let neural_prob = self.silero.as_mut().and_then(|s| s.infer_frame(frame).ok());

        let prob = self.score_speech_prob(rms, zcr, rnnoise_hint, neural_prob);

        match self.phase {
            VadPhase::Silence => {
                if prob < self.onset_prob {
                    self.noise_floor_rms =
                        (self.noise_floor_rms * 0.96 + rms * 0.04).clamp(0.0005, 0.04);
                    self.pre_roll.push_slice(frame);
                } else {
                    self.pending_buf.clear();
                    self.pending_buf.extend_from_slice(frame);
                    self.prob_sum = prob;
                    self.prob_frames = 1;
                    self.phase = VadPhase::PendingSpeech;
                }
            }
            VadPhase::PendingSpeech => {
                self.pending_buf.extend_from_slice(frame);
                self.prob_sum += prob;
                self.prob_frames += 1;

                if prob < self.hangover_prob {
                    let dur = self.samples_to_ms(self.pending_buf.len());
                    self.pre_roll.push_slice(&self.pending_buf);
                    self.pending_buf.clear();
                    self.prob_sum = 0.0;
                    self.prob_frames = 0;
                    self.phase = VadPhase::Silence;
                    out.push(VadEvent::ShortNoiseDropped { duration_ms: dur });
                } else if self.pending_buf.len() >= self.min_speech_samples {
                    self.active_buf = self.pre_roll.snapshot();
                    self.pre_roll.clear();
                    self.active_buf.extend_from_slice(&self.pending_buf);
                    self.pending_buf.clear();
                    self.trailing_silence_samples = 0;
                    self.since_partial_samples = 0;
                    self.phase = VadPhase::ActiveSpeech;
                    out.push(VadEvent::SpeechStarted {
                        pre_roll_and_onset_16k: self.active_buf.clone(),
                    });
                }
            }
            VadPhase::ActiveSpeech => {
                self.active_buf.extend_from_slice(frame);
                self.prob_sum += prob;
                self.prob_frames += 1;
                self.since_partial_samples += frame.len();
                out.push(VadEvent::StreamChunk(frame.to_vec()));

                if prob < self.hangover_prob {
                    self.trailing_silence_samples = frame.len();
                    self.phase = VadPhase::TrailingSilence;
                    // Flush an immediate partial on word end so even a single short word
                    // ("হ্যালো", "বাংলাদেশ") appears at the cursor before endpoint silence finishes.
                    if self.active_buf.len() >= self.min_speech_samples
                        && self.since_partial_samples > 0
                    {
                        self.since_partial_samples = 0;
                        out.push(VadEvent::Partial(SpeechSegment {
                            samples_16k: self.active_buf.clone(),
                            duration_ms: self.samples_to_ms(self.active_buf.len()),
                            mean_vad_prob: self.mean_prob(),
                            is_final: false,
                        }));
                    }
                } else if self.since_partial_samples >= self.partial_emit_interval_samples {
                    self.since_partial_samples = 0;
                    out.push(VadEvent::Partial(SpeechSegment {
                        samples_16k: self.active_buf.clone(),
                        duration_ms: self.samples_to_ms(self.active_buf.len()),
                        mean_vad_prob: self.mean_prob(),
                        is_final: false,
                    }));
                }

                if self.active_buf.len() >= self.max_utterance_samples {
                    let seg = self.finish_utterance();
                    out.push(VadEvent::UtteranceComplete(seg));
                }
            }
            VadPhase::TrailingSilence => {
                self.active_buf.extend_from_slice(frame);
                out.push(VadEvent::StreamChunk(frame.to_vec()));
                let resume_prob = (self.onset_prob + self.hangover_prob) * 0.5;
                if prob >= resume_prob {
                    self.trailing_silence_samples = 0;
                    self.phase = VadPhase::ActiveSpeech;
                } else {
                    self.trailing_silence_samples += frame.len();
                    if self.trailing_silence_samples >= self.endpoint_silence_samples
                        || self.active_buf.len() >= self.max_utterance_samples
                    {
                        let seg = self.finish_utterance();
                        out.push(VadEvent::UtteranceComplete(seg));
                    }
                }
            }
        }
    }

    fn finish_utterance(&mut self) -> SpeechSegment {
        let keep_tail = (self.sample_rate * 180) / 1_000;
        if self.trailing_silence_samples > keep_tail && self.active_buf.len() > keep_tail {
            let trim = self.trailing_silence_samples - keep_tail;
            let new_len = self
                .active_buf
                .len()
                .saturating_sub(trim)
                .max(self.min_speech_samples);
            self.active_buf.truncate(new_len);
        }
        let samples = std::mem::take(&mut self.active_buf);
        let duration_ms = self.samples_to_ms(samples.len());
        let mean_vad_prob = self.mean_prob();
        self.trailing_silence_samples = 0;
        self.since_partial_samples = 0;
        self.prob_sum = 0.0;
        self.prob_frames = 0;
        self.phase = VadPhase::Silence;
        SpeechSegment {
            samples_16k: samples,
            duration_ms,
            mean_vad_prob,
            is_final: true,
        }
    }

    fn mean_prob(&self) -> f32 {
        if self.prob_frames == 0 {
            0.0
        } else {
            (self.prob_sum / self.prob_frames as f32).clamp(0.0, 1.0)
        }
    }

    fn samples_to_ms(&self, n: usize) -> usize {
        (n * 1_000) / self.sample_rate
    }

    fn score_speech_prob(
        &self,
        rms: f32,
        zcr: f32,
        rnnoise_hint: Option<f32>,
        neural_prob: Option<f32>,
    ) -> f32 {
        if let Some(p) = neural_prob {
            // Gate neural VAD with hard ultra-quiet noise floor sanity check.
            if rms < 0.0012 {
                return p.min(0.20);
            }
            return p;
        }
        // Deterministic acoustic VAD combining relative SNR ratio, voiced ZCR band, and RNNoise probability.
        let snr = rms / self.noise_floor_rms.max(0.001);
        let snr_score = ((snr - 1.8) / 4.2).clamp(0.0, 1.0);
        let energy_ok = if rms > 0.0045 { snr_score } else { 0.0 };
        let zcr_voiced = if (0.015..=0.45).contains(&zcr) {
            1.0
        } else {
            0.35
        };
        let acoustic = (energy_ok * zcr_voiced).clamp(0.0, 1.0);
        match rnnoise_hint {
            Some(rnn) if rms > 0.004 => (acoustic * 0.65 + rnn * 0.35).clamp(0.0, 1.0),
            _ => acoustic,
        }
    }
}

fn zero_crossing_rate(frame: &[f32]) -> f32 {
    if frame.len() < 2 {
        return 0.0;
    }
    let crossings = frame
        .windows(2)
        .filter(|w| (w[0] >= 0.0) != (w[1] >= 0.0))
        .count();
    crossings as f32 / (frame.len() - 1) as f32
}

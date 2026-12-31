use std::f32::consts::PI;

use ndarray::{Array2, Array3};
use rustfft::FftPlanner;
use rustfft::num_complex::Complex32;

/// Kaldi-compatible 80-bin Log-Mel Filterbank extractor used by Zipformer / Conformer ONNX ASR.
pub struct KaldiFbank {
    sample_rate: f32,
    n_mels: usize,
    fft_size: usize,
    win_len: usize,
    hop_len: usize,
    pre_emphasis: f32,
    window: Vec<f32>,
    mel_filters: Vec<Vec<f32>>,
}

impl Default for KaldiFbank {
    fn default() -> Self {
        Self::new(16_000.0, 80)
    }
}

impl KaldiFbank {
    pub fn new(sample_rate: f32, n_mels: usize) -> Self {
        let fft_size = 512usize;
        let win_len = 400usize; // 25 ms @ 16 kHz
        let hop_len = 160usize; // 10 ms @ 16 kHz
        // Povey window: 0.5 - 0.5*cos(...) raised to 0.85 power.
        let window: Vec<f32> = (0..win_len)
            .map(|i| {
                let hann = 0.5 * (1.0 - (2.0 * PI * i as f32 / (win_len - 1) as f32).cos());
                hann.powf(0.85)
            })
            .collect();
        let mel_filters = build_mel_filterbank(sample_rate, fft_size, n_mels, 20.0, 7_600.0, false);

        Self {
            sample_rate,
            n_mels,
            fft_size,
            win_len,
            hop_len,
            pre_emphasis: 0.97,
            window,
            mel_filters,
        }
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Computes `[frames, n_mels]` log-Mel spectrogram with optional per-utterance CMVN normalization.
    pub fn extract(&self, samples_16k: &[f32], apply_cmvn: bool) -> Array2<f32> {
        self.extract_with_options(samples_16k, apply_cmvn, true)
    }

    /// Computes `[frames, n_mels]` Kaldi log-Mel features supporting `snip_edges = false`
    /// (matching `kaldi-native-fbank` / `sherpa-onnx` Zipformer encoders cleanly).
    pub fn extract_with_options(
        &self,
        samples_16k: &[f32],
        apply_cmvn: bool,
        snip_edges: bool,
    ) -> Array2<f32> {
        if samples_16k.is_empty() || (snip_edges && samples_16k.len() < self.win_len) {
            return Array2::<f32>::zeros((0, self.n_mels));
        }

        let n_frames = if snip_edges {
            1 + (samples_16k.len() - self.win_len) / self.hop_len
        } else {
            samples_16k.len().div_ceil(self.hop_len)
        };
        let n_bins = self.fft_size / 2 + 1;
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(self.fft_size);
        let mut fft_buf = vec![Complex32::new(0.0, 0.0); self.fft_size];
        let mut mag_sq = vec![0.0f32; n_bins];
        let mut data = Vec::with_capacity(n_frames * self.n_mels);
        let mut raw_frame = vec![0.0f32; self.win_len];

        for frame_idx in 0..n_frames {
            if snip_edges {
                let start = frame_idx * self.hop_len;
                raw_frame.copy_from_slice(&samples_16k[start..start + self.win_len]);
            } else {
                // `snip_edges=false`: frame centered around `frame_idx * hop_len + hop_len / 2` with reflect clamp.
                let start_signed = (frame_idx * self.hop_len + self.hop_len / 2) as isize
                    - (self.win_len / 2) as isize;
                let max_idx = (samples_16k.len() - 1) as isize;
                for (i, slot) in raw_frame.iter_mut().enumerate() {
                    let mut p = start_signed + i as isize;
                    if p < 0 {
                        p = (-p - 1).min(max_idx);
                    } else if p > max_idx {
                        let rev = 2 * max_idx + 1 - p;
                        p = rev.clamp(0, max_idx);
                    }
                    *slot = samples_16k[p as usize];
                }
            }

            let frame_mean: f32 = raw_frame.iter().copied().sum::<f32>() / self.win_len as f32;

            fft_buf.fill(Complex32::new(0.0, 0.0));
            for i in 0..self.win_len {
                let cur = raw_frame[i] - frame_mean;
                let prev = if i == 0 {
                    cur
                } else {
                    raw_frame[i - 1] - frame_mean
                };
                let emph = cur - self.pre_emphasis * prev;
                fft_buf[i] = Complex32::new(emph * self.window[i], 0.0);
            }
            fft.process(&mut fft_buf);

            for (k, bin) in mag_sq.iter_mut().enumerate() {
                *bin = fft_buf[k].norm_sqr();
            }

            for filter in &self.mel_filters {
                let energy: f32 = filter.iter().zip(&mag_sq).map(|(&w, &p)| w * p).sum();
                data.push(energy.max(1e-10).ln());
            }
        }

        let mut arr = Array2::from_shape_vec((n_frames, self.n_mels), data)
            .unwrap_or_else(|_| Array2::zeros((n_frames, self.n_mels)));

        if apply_cmvn && n_frames > 1 {
            for mel in 0..self.n_mels {
                let mut sum = 0.0f32;
                for t in 0..n_frames {
                    sum += arr[[t, mel]];
                }
                let mean = sum / n_frames as f32;
                let mut var = 0.0f32;
                for t in 0..n_frames {
                    let d = arr[[t, mel]] - mean;
                    var += d * d;
                }
                let std = (var / n_frames as f32).sqrt().max(1e-5);
                for t in 0..n_frames {
                    arr[[t, mel]] = (arr[[t, mel]] - mean) / std;
                }
            }
        }
        arr
    }

    fn compute_frame(
        &self,
        raw_frame: &[f32],
        fft: &dyn rustfft::Fft<f32>,
        fft_buf: &mut [Complex32],
        mag_sq: &mut [f32],
        out: &mut Vec<f32>,
    ) {
        let frame_mean: f32 = raw_frame.iter().copied().sum::<f32>() / self.win_len as f32;
        fft_buf.fill(Complex32::new(0.0, 0.0));
        for i in 0..self.win_len {
            let cur = raw_frame[i] - frame_mean;
            let prev = if i == 0 {
                cur
            } else {
                raw_frame[i - 1] - frame_mean
            };
            let emph = cur - self.pre_emphasis * prev;
            fft_buf[i] = Complex32::new(emph * self.window[i], 0.0);
        }
        fft.process(fft_buf);
        for (k, bin) in mag_sq.iter_mut().enumerate() {
            *bin = fft_buf[k].norm_sqr();
        }
        for filter in &self.mel_filters {
            let energy: f32 = filter.iter().zip(mag_sq.iter()).map(|(&w, &p)| w * p).sum();
            out.push(energy.max(1e-10).ln());
        }
    }
}

/// Incremental `snip_edges = false`, un-normalized Kaldi log-Mel extractor matching
/// `KaldiFbank::extract_with_options(samples, false, false)` in `O(new_samples)` per chunk.
pub struct StreamingKaldiFbank {
    fbank: KaldiFbank,
    fft: std::sync::Arc<dyn rustfft::Fft<f32>>,
    buf: Vec<f32>,
    buf_start_sample: usize,
    next_frame: usize,
    fft_buf: Vec<Complex32>,
    mag_sq: Vec<f32>,
    raw_frame: Vec<f32>,
}

impl Default for StreamingKaldiFbank {
    fn default() -> Self {
        Self::new(KaldiFbank::default())
    }
}

impl StreamingKaldiFbank {
    pub fn new(fbank: KaldiFbank) -> Self {
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(fbank.fft_size);
        let n_bins = fbank.fft_size / 2 + 1;
        let win_len = fbank.win_len;
        let fft_size = fbank.fft_size;
        Self {
            fbank,
            fft,
            buf: Vec::with_capacity(16_000),
            buf_start_sample: 0,
            next_frame: 0,
            fft_buf: vec![Complex32::new(0.0, 0.0); fft_size],
            mag_sq: vec![0.0f32; n_bins],
            raw_frame: vec![0.0f32; win_len],
        }
    }

    pub fn reset(&mut self) {
        self.buf.clear();
        self.buf_start_sample = 0;
        self.next_frame = 0;
    }

    /// Feeds newly arrived 16 kHz samples and returns only newly completed `[F, n_mels]` frames.
    pub fn push_samples(&mut self, samples_16k: &[f32]) -> Vec<f32> {
        if samples_16k.is_empty() {
            return Vec::new();
        }
        self.buf.extend_from_slice(samples_16k);
        self.emit_available(false)
    }

    /// Appends `pad_silence_samples` zeros and flushes all remaining frames for utterance end.
    pub fn flush(&mut self, pad_silence_samples: usize) -> Vec<f32> {
        if pad_silence_samples > 0 {
            self.buf.resize(self.buf.len() + pad_silence_samples, 0.0);
        }
        let out = self.emit_available(true);
        self.reset();
        out
    }

    pub fn n_mels(&self) -> usize {
        self.fbank.n_mels
    }

    fn emit_available(&mut self, flush_all: bool) -> Vec<f32> {
        let total_samples = self.buf_start_sample + self.buf.len();
        if total_samples == 0 {
            return Vec::new();
        }
        let hop = self.fbank.hop_len;
        let win = self.fbank.win_len;
        let half_win = (win / 2) as isize;
        let half_hop = (hop / 2) as isize;
        let max_sample = (total_samples - 1) as isize;
        let target_frames = if flush_all {
            total_samples.div_ceil(hop)
        } else {
            // Only emit frames whose full `[start_signed, start_signed + win)` window has arrived.
            let mut n = self.next_frame;
            while (n * hop) as isize + half_hop - half_win + win as isize <= total_samples as isize
            {
                n += 1;
            }
            n
        };

        if target_frames <= self.next_frame {
            return Vec::new();
        }
        let mut out = Vec::with_capacity((target_frames - self.next_frame) * self.fbank.n_mels);
        for frame_idx in self.next_frame..target_frames {
            let start_signed = (frame_idx * hop) as isize + half_hop - half_win;
            for (i, slot) in self.raw_frame.iter_mut().enumerate() {
                let mut p = start_signed + i as isize;
                if p < 0 {
                    p = (-p - 1).min(max_sample);
                } else if p > max_sample {
                    let rev = 2 * max_sample + 1 - p;
                    p = rev.clamp(0, max_sample);
                }
                let local = (p as usize).saturating_sub(self.buf_start_sample);
                *slot = self.buf.get(local).copied().unwrap_or(0.0);
            }
            self.fbank.compute_frame(
                &self.raw_frame,
                self.fft.as_ref(),
                &mut self.fft_buf,
                &mut self.mag_sq,
                &mut out,
            );
        }
        self.next_frame = target_frames;

        if !flush_all {
            let min_needed =
                ((self.next_frame * hop) as isize + half_hop - half_win).max(0) as usize;
            if min_needed > self.buf_start_sample {
                let drop_n = (min_needed - self.buf_start_sample).min(self.buf.len());
                self.buf.drain(..drop_n);
                self.buf_start_sample += drop_n;
            }
        }
        out
    }
}

/// Whisper-compatible Log-Mel extractor (`n_fft = 400`, `hop = 160`, padded to 3000 frames).
pub struct WhisperMelExtractor {
    n_mels: usize,
    n_fft: usize,
    hop_len: usize,
    max_frames: usize,
    window: Vec<f32>,
    mel_filters: Vec<Vec<f32>>,
}

impl Default for WhisperMelExtractor {
    fn default() -> Self {
        Self::new(80)
    }
}

impl WhisperMelExtractor {
    pub fn new(n_mels: usize) -> Self {
        let n_fft = 400usize;
        let hop_len = 160usize;
        let window: Vec<f32> = (0..n_fft)
            .map(|i| 0.5 * (1.0 - (2.0 * PI * i as f32 / n_fft as f32).cos()))
            .collect();
        let mel_filters = build_mel_filterbank(16_000.0, n_fft, n_mels, 0.0, 8_000.0, true);
        Self {
            n_mels,
            n_fft,
            hop_len,
            max_frames: 3_000,
            window,
            mel_filters,
        }
    }

    /// Produces `[1, n_mels, 3000]` tensor padded/cropped identically to Whisper encoders.
    pub fn extract(&self, samples_16k: &[f32]) -> Array3<f32> {
        let mut padded = Vec::with_capacity(samples_16k.len() + self.n_fft);
        let pad_half = self.n_fft / 2;
        padded.resize(pad_half, 0.0);
        padded.extend_from_slice(samples_16k);
        padded.resize(padded.len() + pad_half, 0.0);

        let total_frames =
            ((padded.len().saturating_sub(self.n_fft)) / self.hop_len).min(self.max_frames);
        let n_bins = self.n_fft / 2 + 1;
        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(self.n_fft);
        let mut buf = vec![Complex32::new(0.0, 0.0); self.n_fft];
        let mut power = vec![0.0f32; n_bins];
        let mut out = Array3::<f32>::zeros((1, self.n_mels, self.max_frames));
        let mut global_max = f32::NEG_INFINITY;

        for t in 0..total_frames {
            let off = t * self.hop_len;
            for i in 0..self.n_fft {
                buf[i] = Complex32::new(padded[off + i] * self.window[i], 0.0);
            }
            fft.process(&mut buf);
            for (k, bin) in power.iter_mut().enumerate() {
                *bin = buf[k].norm_sqr();
            }
            for (mel_idx, filt) in self.mel_filters.iter().enumerate() {
                let energy: f32 = filt.iter().zip(&power).map(|(&w, &p)| w * p).sum();
                let log_val = energy.max(1e-10).log10();
                if log_val > global_max {
                    global_max = log_val;
                }
                out[[0, mel_idx, t]] = log_val;
            }
        }

        if total_frames > 0 && global_max.is_finite() {
            let floor = global_max - 8.0;
            for mel in 0..self.n_mels {
                for t in 0..self.max_frames {
                    let v = out[[0, mel, t]].max(floor);
                    out[[0, mel, t]] = (v + 4.0) / 4.0;
                }
            }
        }
        out
    }
}

fn hz_to_mel(hz: f32, slaney: bool) -> f32 {
    if slaney {
        let f_sp = 200.0 / 3.0;
        let min_log_hz = 1_000.0;
        let min_log_mel = min_log_hz / f_sp;
        let logstep = (6.4f32).ln() / 27.0;
        if hz >= min_log_hz {
            min_log_mel + (hz / min_log_hz).ln() / logstep
        } else {
            hz / f_sp
        }
    } else {
        1_127.0 * (1.0 + hz / 700.0).ln()
    }
}

fn mel_to_hz(mel: f32, slaney: bool) -> f32 {
    if slaney {
        let f_sp = 200.0 / 3.0;
        let min_log_hz = 1_000.0;
        let min_log_mel = min_log_hz / f_sp;
        let logstep = (6.4f32).ln() / 27.0;
        if mel >= min_log_mel {
            min_log_hz * (logstep * (mel - min_log_mel)).exp()
        } else {
            f_sp * mel
        }
    } else {
        700.0 * ((mel / 1_127.0).exp() - 1.0)
    }
}

fn build_mel_filterbank(
    sample_rate: f32,
    fft_size: usize,
    n_mels: usize,
    low_hz: f32,
    high_hz: f32,
    slaney_norm: bool,
) -> Vec<Vec<f32>> {
    let n_bins = fft_size / 2 + 1;
    let mel_low = hz_to_mel(low_hz, slaney_norm);
    let mel_high = hz_to_mel(high_hz.min(sample_rate * 0.5), slaney_norm);

    let mel_points: Vec<f32> = (0..=(n_mels + 1))
        .map(|i| mel_low + (mel_high - mel_low) * (i as f32 / (n_mels + 1) as f32))
        .collect();
    let hz_points: Vec<f32> = mel_points
        .iter()
        .map(|&m| mel_to_hz(m, slaney_norm))
        .collect();
    let bin_freqs: Vec<f32> = (0..n_bins)
        .map(|k| (k as f32) * sample_rate / fft_size as f32)
        .collect();

    let mut bank = Vec::with_capacity(n_mels);
    for m in 0..n_mels {
        let left = hz_points[m];
        let center = hz_points[m + 1];
        let right = hz_points[m + 2];
        let norm = if slaney_norm && right > left {
            2.0 / (right - left)
        } else {
            1.0
        };
        let mut weights = vec![0.0f32; n_bins];
        for (k, &f) in bin_freqs.iter().enumerate() {
            if f > left && f < center && center > left {
                weights[k] = ((f - left) / (center - left)) * norm;
            } else if f >= center && f < right && right > center {
                weights[k] = ((right - f) / (right - center)) * norm;
            }
        }
        bank.push(weights);
    }
    bank
}

use std::f32::consts::PI;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;

use rubato::audioadapter::Adapter;
use rubato::audioadapter_buffers::owned::InterleavedOwned;
use rubato::{Fft, FixedSync, Resampler};

use crate::error::VoiceError;

/// Second-order Butterworth high-pass biquad filter removing DC bias, desk thumps, and <80 Hz hum.
#[derive(Debug, Clone)]
pub struct HighPassBiquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl HighPassBiquad {
    pub fn new(sample_rate_hz: f32, cutoff_hz: f32) -> Self {
        let fs = sample_rate_hz.max(8_000.0);
        let fc = cutoff_hz.clamp(20.0, fs * 0.45);
        let omega = 2.0 * PI * fc / fs;
        let cos_w = omega.cos();
        let sin_w = omega.sin();
        let alpha = sin_w / (2.0_f32).sqrt();
        let a0 = 1.0 + alpha;

        Self {
            b0: ((1.0 + cos_w) * 0.5) / a0,
            b1: (-(1.0 + cos_w)) / a0,
            b2: ((1.0 + cos_w) * 0.5) / a0,
            a1: (-2.0 * cos_w) / a0,
            a2: (1.0 - alpha) / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    pub fn process_in_place(&mut self, samples: &mut [f32]) {
        for s in samples {
            let x = if s.is_finite() { *s } else { 0.0 };
            let y = self.b0 * x + self.z1;
            self.z1 = self.b1 * x - self.a1 * y + self.z2;
            self.z2 = self.b2 * x - self.a2 * y;
            *s = y.clamp(-1.0, 1.0);
        }
    }

    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

/// Fixed-capacity circular sample buffer preserving utterance onsets before VAD confirms speech.
#[derive(Debug, Clone)]
pub struct RingBufferF32 {
    buf: Vec<f32>,
    write_pos: usize,
    filled: usize,
}

impl RingBufferF32 {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            buf: vec![0.0; capacity.max(1)],
            write_pos: 0,
            filled: 0,
        }
    }

    pub fn push_slice(&mut self, samples: &[f32]) {
        let cap = self.buf.len();
        for &s in samples {
            self.buf[self.write_pos] = s;
            self.write_pos = (self.write_pos + 1) % cap;
            if self.filled < cap {
                self.filled += 1;
            }
        }
    }

    /// Reads oldest-to-newest samples into an owned vector without changing internal capacity.
    pub fn snapshot(&self) -> Vec<f32> {
        let cap = self.buf.len();
        let mut out = Vec::with_capacity(self.filled);
        let start = if self.filled < cap { 0 } else { self.write_pos };
        for idx in 0..self.filled {
            out.push(self.buf[(start + idx) % cap]);
        }
        out
    }

    pub fn clear(&mut self) {
        self.buf.fill(0.0);
        self.write_pos = 0;
        self.filled = 0;
    }
}

/// High-precision FFT anti-aliased resampler converting capture rate (e.g. 48 kHz) -> 16 kHz.
pub struct VoiceResampler {
    in_rate: usize,
    out_rate: usize,
    resampler: Option<Fft<f32>>,
    pending_in: Vec<f32>,
}

impl VoiceResampler {
    pub fn new(in_rate: usize, out_rate: usize) -> Result<Self, VoiceError> {
        if in_rate == 0 || out_rate == 0 {
            return Err(VoiceError::Config(
                "Sample rates must be positive".to_owned(),
            ));
        }
        if in_rate == out_rate {
            return Ok(Self {
                in_rate,
                out_rate,
                resampler: None,
                pending_in: Vec::new(),
            });
        }
        let chunk = (in_rate / 60).max(256);
        let resampler = Fft::<f32>::new(in_rate, out_rate, chunk, 1, FixedSync::Input)
            .map_err(|e| VoiceError::Audio(format!("Resampler init failed: {e}")))?;
        Ok(Self {
            in_rate,
            out_rate,
            resampler: Some(resampler),
            pending_in: Vec::with_capacity(chunk * 2),
        })
    }

    /// Resamples streaming mono chunks incrementally.
    pub fn push_and_resample(&mut self, samples: &[f32]) -> Result<Vec<f32>, VoiceError> {
        if self.in_rate == self.out_rate {
            return Ok(samples.to_vec());
        }
        let Some(resampler) = self.resampler.as_mut() else {
            return Ok(samples.to_vec());
        };
        self.pending_in.extend_from_slice(samples);
        let mut out = Vec::new();
        loop {
            let needed = resampler.input_frames_next();
            if self.pending_in.len() < needed {
                break;
            }
            let block: Vec<f32> = self.pending_in.drain(..needed).collect();
            let input = InterleavedOwned::new_from(block, 1, needed)
                .map_err(|e| VoiceError::Audio(format!("Adapter error: {e}")))?;
            let resampled = resampler
                .process(&input, None)
                .map_err(|e| VoiceError::Audio(format!("Resample error: {e}")))?;
            let frames = resampled.frames();
            let raw = resampled.take_data();
            out.extend_from_slice(&raw[..frames.min(raw.len())]);
        }
        Ok(out)
    }

    /// Resamples an offline finite clip from start to finish cleanly.
    pub fn resample_clip(&mut self, samples: &[f32]) -> Result<Vec<f32>, VoiceError> {
        if self.in_rate == self.out_rate || samples.is_empty() {
            return Ok(samples.to_vec());
        }
        let mut out = self.push_and_resample(samples)?;
        if !self.pending_in.is_empty()
            && let Some(resampler) = self.resampler.as_mut()
        {
            let needed = resampler.input_frames_next();
            let tail_len = self.pending_in.len();
            let mut padded = std::mem::take(&mut self.pending_in);
            padded.resize(needed, 0.0);
            let input = InterleavedOwned::new_from(padded, 1, needed)
                .map_err(|e| VoiceError::Audio(format!("Adapter tail error: {e}")))?;
            let resampled = resampler
                .process(&input, None)
                .map_err(|e| VoiceError::Audio(format!("Resample tail error: {e}")))?;
            let keep = (tail_len * self.out_rate).div_ceil(self.in_rate);
            let raw = resampled.take_data();
            out.extend_from_slice(&raw[..keep.min(raw.len())]);
        }
        Ok(out)
    }
}

/// Maximum decoded interleaved WAV samples (~30 minutes @ 48 kHz) to block OOM bombs.
const MAX_WAV_SAMPLES: usize = 96_000_000;

/// Loads any WAV file (`16/24/32-bit PCM` or `float32`, mono or multi-channel),
/// downmixes cleanly to mono `f32`, and returns `(samples, sample_rate_hz)`.
pub fn load_wav_mono_f32(path: &Path) -> Result<(Vec<f32>, usize), VoiceError> {
    let mut reader = hound::WavReader::open(path)
        .map_err(|e| VoiceError::Audio(format!("Failed opening WAV {}: {e}", path.display())))?;
    let spec = reader.spec();
    let _ch = spec.channels.max(1) as usize;
    let est_samples = reader.len() as usize;
    if est_samples > MAX_WAV_SAMPLES {
        return Err(VoiceError::Audio(format!(
            "WAV file {} exceeds 30-minute safety cap",
            path.display()
        )));
    }
    let ch = spec.channels.max(1) as usize;
    let interleaved: Vec<f32> = match (spec.sample_format, spec.bits_per_sample) {
        (hound::SampleFormat::Float, _) => reader
            .samples::<f32>()
            .take(MAX_WAV_SAMPLES)
            .map(|r| {
                let v = r.unwrap_or(0.0);
                if v.is_finite() {
                    v.clamp(-1.0, 1.0)
                } else {
                    0.0
                }
            })
            .collect(),
        (hound::SampleFormat::Int, 16) => reader
            .samples::<i16>()
            .take(MAX_WAV_SAMPLES)
            .map(|r| f32::from(r.unwrap_or(0)) / 32768.0)
            .collect(),
        (hound::SampleFormat::Int, bits) => {
            let max_val = (1_i64 << (bits.saturating_sub(1).clamp(1, 31))) as f32;
            reader
                .samples::<i32>()
                .take(MAX_WAV_SAMPLES)
                .map(|r| (r.unwrap_or(0) as f32 / max_val).clamp(-1.0, 1.0))
                .collect()
        }
    };

    if ch == 1 {
        return Ok((interleaved, spec.sample_rate as usize));
    }
    let mut mono = Vec::with_capacity(interleaved.len() / ch + 1);
    for frame in interleaved.chunks(ch) {
        let sum: f32 = frame.iter().copied().sum();
        mono.push((sum / frame.len() as f32).clamp(-1.0, 1.0));
    }
    Ok((mono, spec.sample_rate as usize))
}

/// Lists available microphone device labels using non-invasive OS queries.
pub fn list_input_devices() -> Vec<String> {
    #[cfg(any(feature = "native-audio", target_os = "windows", target_os = "macos"))]
    {
        use cpal::traits::{DeviceTrait, HostTrait};
        let host = cpal::default_host();
        if let Ok(devs) = host.input_devices() {
            let names: Vec<String> = devs
                .filter_map(|d| d.description().ok().map(|desc| desc.name().to_owned()))
                .collect();
            if !names.is_empty() {
                return names;
            }
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let sources = crate::pulse_wire::list_sources();
        if !sources.is_empty() {
            return sources;
        }
    }

    vec!["System Default Microphone".to_owned()]
}

/// Returns `true` for transient/recoverable stream errors (like WASAPI buffer xruns or route
/// changes) that must NOT permanently terminate live microphone capture.
#[cfg(any(feature = "native-audio", target_os = "windows", target_os = "macos"))]
pub(crate) fn is_recoverable_stream_error(kind: cpal::ErrorKind) -> bool {
    matches!(
        kind,
        cpal::ErrorKind::Xrun | cpal::ErrorKind::DeviceChanged | cpal::ErrorKind::RealtimeDenied
    )
}

#[cfg(any(feature = "native-audio", target_os = "windows", target_os = "macos"))]
fn push_mono_samples<T, F>(
    data: &[T],
    channels: usize,
    stop_cb: &AtomicBool,
    tx: &mpsc::SyncSender<Vec<f32>>,
    to_f32: F,
) where
    F: Fn(T) -> f32,
    T: Copy,
{
    if stop_cb.load(Ordering::Acquire) {
        return;
    }
    let ch = channels.max(1);
    let mut mono = Vec::with_capacity(data.len() / ch + 1);
    for frame in data.chunks(ch) {
        let sum: f32 = frame
            .iter()
            .copied()
            .map(|sample| {
                let s = to_f32(sample);
                if s.is_finite() { s } else { 0.0 }
            })
            .sum();
        mono.push((sum / frame.len() as f32).clamp(-1.0, 1.0));
    }
    if !mono.is_empty() {
        let _ = tx.try_send(mono);
    }
}

/// Live microphone capture handle yielding mono `f32` frames at [`Self::sample_rate`] Hz cleanly.
pub struct AudioCaptureHandle {
    stop_flag: Arc<AtomicBool>,
    last_error: Arc<Mutex<Option<String>>>,
    xrun_count: Arc<AtomicU64>,
    rx: mpsc::Receiver<Vec<f32>>,
    sample_rate: usize,
    worker: Option<JoinHandle<()>>,
    #[cfg(any(feature = "native-audio", target_os = "windows", target_os = "macos"))]
    _cpal_stream: Option<cpal::Stream>,
}

impl AudioCaptureHandle {
    /// Starts microphone capture via pure-Rust PipeWire/Pulse UNIX socket on Linux
    /// or native OS audio (`WASAPI` / `CoreAudio`) on Windows and macOS (`0` subprocesses).
    pub fn start(device_hint: &str) -> Result<Self, VoiceError> {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let last_error = Arc::new(Mutex::new(None));
        let xrun_count = Arc::new(AtomicU64::new(0));

        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            Self::start_cpal(device_hint, stop_flag, last_error, xrun_count)
        }

        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            #[cfg(feature = "native-audio")]
            if let Ok(handle) = Self::start_cpal(
                device_hint,
                stop_flag.clone(),
                last_error.clone(),
                xrun_count.clone(),
            ) {
                return Ok(handle);
            }

            let (tx, rx) = mpsc::sync_channel::<Vec<f32>>(256);
            let worker =
                crate::pulse_wire::spawn_pulse_capture(device_hint, stop_flag.clone(), tx)?;
            Ok(Self {
                stop_flag,
                last_error,
                xrun_count,
                rx,
                sample_rate: 48_000,
                worker: Some(worker),
                #[cfg(feature = "native-audio")]
                _cpal_stream: None,
            })
        }
    }

    pub fn sample_rate(&self) -> usize {
        self.sample_rate
    }

    /// Returns `true` if capture was stopped explicitly or terminated by a fatal stream error.
    pub fn is_stopped(&self) -> bool {
        self.stop_flag.load(Ordering::Acquire)
    }

    /// Returns the fatal stream error message, if capture stopped unexpectedly.
    pub fn last_error(&self) -> Option<String> {
        self.last_error.lock().ok().and_then(|g| g.clone())
    }

    /// Returns the number of recoverable buffer underruns/overruns tolerated during this session.
    pub fn xrun_count(&self) -> u64 {
        self.xrun_count.load(Ordering::Relaxed)
    }

    /// Drains all currently queued PCM chunks without blocking.
    pub fn poll_chunks(&self) -> Vec<Vec<f32>> {
        let mut chunks = Vec::new();
        while let Ok(chunk) = self.rx.try_recv() {
            chunks.push(chunk);
        }
        chunks
    }

    /// Takes ownership of the underlying PCM receiver so a dedicated worker thread can
    /// block-wait directly on incoming microphone audio with zero UI-loop bounce latency.
    pub fn take_receiver(&mut self) -> Option<mpsc::Receiver<Vec<f32>>> {
        // Swap with a disconnected dummy receiver without changing struct layout for CLI callers.
        let (_dummy_tx, dummy_rx) = mpsc::channel();
        Some(std::mem::replace(&mut self.rx, dummy_rx))
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        #[cfg(any(feature = "native-audio", target_os = "windows", target_os = "macos"))]
        {
            self._cpal_stream = None;
        }
    }

    #[cfg(any(feature = "native-audio", target_os = "windows", target_os = "macos"))]
    fn start_cpal(
        device_hint: &str,
        stop_flag: Arc<AtomicBool>,
        last_error: Arc<Mutex<Option<String>>>,
        xrun_count: Arc<AtomicU64>,
    ) -> Result<Self, VoiceError> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let (tx, rx) = mpsc::sync_channel::<Vec<f32>>(256);
        let host = cpal::default_host();
        let device = if !device_hint.is_empty() && device_hint != "System Default Microphone" {
            host.input_devices()
                .ok()
                .and_then(|mut it| {
                    it.find(|d| {
                        d.description()
                            .ok()
                            .is_some_and(|desc| desc.name() == device_hint)
                    })
                })
                .or_else(|| host.default_input_device())
        } else {
            host.default_input_device()
        }
        .ok_or_else(|| VoiceError::Audio("No input audio device available".to_owned()))?;

        let supported = device
            .default_input_config()
            .map_err(|e| VoiceError::Audio(e.to_string()))?;
        let sample_format = supported.sample_format();
        let channels = supported.channels() as usize;
        let sample_rate = supported.sample_rate() as usize;
        let config: cpal::StreamConfig = supported.into();

        let err_stop = stop_flag.clone();
        let err_slot = last_error.clone();
        let err_xruns = xrun_count.clone();
        let on_error = move |err: cpal::Error| {
            if is_recoverable_stream_error(err.kind()) {
                let n = err_xruns.fetch_add(1, Ordering::Relaxed) + 1;
                if n == 1 || n.is_multiple_of(100) {
                    eprintln!(
                        "[bangla-voice] Recoverable audio glitch #{n} ({:?}): {err} (continuing capture)",
                        err.kind()
                    );
                }
                return;
            }
            eprintln!(
                "[bangla-voice] Fatal audio capture stream error ({:?}): {err}",
                err.kind()
            );
            if let Ok(mut guard) = err_slot.lock() {
                *guard = Some(err.to_string());
            }
            err_stop.store(true, Ordering::Release);
        };

        let stop_cb = stop_flag.clone();
        let stream = match sample_format {
            cpal::SampleFormat::F32 => device.build_input_stream(
                config,
                move |data: &[f32], _| {
                    push_mono_samples(data, channels, &stop_cb, &tx, |s| s);
                },
                on_error,
                None,
            ),
            cpal::SampleFormat::I16 => device.build_input_stream(
                config,
                move |data: &[i16], _| {
                    push_mono_samples(data, channels, &stop_cb, &tx, |s| f32::from(s) / 32_768.0);
                },
                on_error,
                None,
            ),
            cpal::SampleFormat::U16 => device.build_input_stream(
                config,
                move |data: &[u16], _| {
                    push_mono_samples(data, channels, &stop_cb, &tx, |s| {
                        (f32::from(s) - 32_768.0) / 32_768.0
                    });
                },
                on_error,
                None,
            ),
            other => {
                return Err(VoiceError::Audio(format!(
                    "Unsupported microphone sample format: {other:?}"
                )));
            }
        }
        .map_err(|e| VoiceError::Audio(e.to_string()))?;
        stream
            .play()
            .map_err(|e| VoiceError::Audio(e.to_string()))?;

        Ok(Self {
            stop_flag,
            last_error,
            xrun_count,
            rx,
            sample_rate,
            worker: None,
            _cpal_stream: Some(stream),
        })
    }
}

impl Drop for AudioCaptureHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(all(
    test,
    any(feature = "native-audio", target_os = "windows", target_os = "macos")
))]
mod tests {
    use super::is_recoverable_stream_error;
    use cpal::ErrorKind;

    #[test]
    fn stream_xruns_and_route_changes_do_not_kill_capture() {
        assert!(is_recoverable_stream_error(ErrorKind::Xrun));
        assert!(is_recoverable_stream_error(ErrorKind::DeviceChanged));
        assert!(is_recoverable_stream_error(ErrorKind::RealtimeDenied));
        assert!(!is_recoverable_stream_error(ErrorKind::DeviceNotAvailable));
        assert!(!is_recoverable_stream_error(ErrorKind::PermissionDenied));
        assert!(!is_recoverable_stream_error(ErrorKind::StreamInvalidated));
    }
}

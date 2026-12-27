# `engine/` — Offline-First Bengali Voice-to-Text Engine (`bangla-voice`)

Zero-hallucination, strictly offline Bengali Speech-to-Text engine engineered to avoid phantom typing (`0%` silence hallucination) and preserve canonical Bengali orthography (`bangla-core` `99,535`-word FST lexicon).

## Pipeline Stages

1. **Acoustic Conditioning (`audio.rs`, `denoise.rs`)**:
   - DC blocker + 80 Hz high-pass filter removing rumble/wind/hum.
   - Pure-Rust RNNoise neural speech denoising (`nnnoiseless`) at 48 kHz.
   - High-precision sinc/FFT resampling (`rubato`, 48 kHz → 16 kHz).
   - Recoverable Windows WASAPI / Intel SST buffer glitch (`Xrun`, `DeviceChanged`, `RealtimeDenied`) tolerance without silencing capture.
2. **Hysteresis Voice Activity Detection (`vad.rs`)**:
   - Dual-signal acoustic energy/flatness gate + **Silero VAD v5 ONNX**.
   - 250 ms pre-roll capture, 220 ms minimum utterance length, 650 ms trailing silence endpoint.
3. **Pure-Rust Neural Engine (`pure_nn/`, `asr_ctc.rs`, `asr_whisper.rs`, `features.rs`)**:
   - Self-contained pure-Rust ONNX protobuf parser, tensor VM, and SIMD GEMM (`matrixmultiply`) with zero `ort` / `libonnxruntime` dependencies.
   - Fast streaming CTC/Zipformer Transducer (zero silence hallucination by `<blank>` topology).
   - Optional second-pass Whisper-Turbo-BN verifier for complex sentences.
   - Dedicated background `shadhin-voice-worker` thread inside the desktop companion so decoding never blocks the UI thread.
4. **Pure-Rust Audio, HTTPS Fetcher & Shared Update Verifier (`pulse_wire.rs`, `audio.rs`, `pure_fetch.rs`, `updater.rs`)**:
   - Linux captures directly over PipeWire/PulseAudio native UNIX socket (`pulse_wire.rs`); Windows/macOS use `cpal` (`WASAPI`/`CoreAudio`) — zero `pw-record`/`parecord`/`pactl`/`arecord`.
   - Model downloader and the GUI in-app self-updater share `ureq` + `rustls` + OS CA roots + fail-closed SHA-256/magic verification (`bzip2-rs`/`tar` with path-traversal guards) — zero `curl`/`tar`/`python3`/`unzip`.
5. **Anti-Hallucination & Lexicon Verification (`hallucination_guard.rs`, `postprocess.rs`, `commands.rs`)**:
   - Enforces `no_speech_prob`, zlib compression-ratio loop checks, mean log-prob / confidence abstention (`Strict99 >= 0.85`), phantom subtitle blocklist, and `bangla-core` FST confusion-pair repair (`র/ড়/ঢ়`, `ন/ণ`, `শ/ষ/স`, missing `হসন্ত`).
   - Spoken Bengali punctuation & editing commands (`দাঁড়ি`, `কমা`, `প্রশ্নবোধক`, `নতুন লাইন`, `মুছে ফেলো`).

## End-User Quick Start

```bash
# 1. One-click offline setup (Pure-Rust TLS fetch of Silero VAD v5.1.2 + Zipformer Bengali ~86 MB):
make setup-voice

# 2. Verify diagnostics & anti-hallucination evaluation suite:
cargo run --release -p bangla-voice --bin bangla_voice_cli -- doctor
cargo run --release -p bangla-voice --bin bangla_voice_cli -- eval
make voice-bench

# 3. Full Linux user install & live dictation (+ IBus/Wayland IME IPC):
./scripts/setup-voice-linux.sh
make run-voice-listen
```

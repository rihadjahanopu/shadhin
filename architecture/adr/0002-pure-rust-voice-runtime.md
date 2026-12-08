# ADR-0002: Pure-Rust `pure_nn` Offline Voice Engine (Zero External Binaries)

## Context

Desktop IME dictation on Windows, macOS, and diverse Linux distros breaks easily when shipping large native C++ `libonnxruntime` shared libraries or spawning external CLI subprocesses (`ffmpeg`, `sherpa-onnx`, `curl`).

## Decision

1. Audio pre-processing (`HighPassBiquad`, `nnnoiseless` RNNoise, `rubato` 48kHz -> 16kHz FFT resampling), Silero VAD v5, Kaldi/Whisper Mel extraction, Zipformer CTC / Whisper ONNX inference (`engine/bangla-voice/src/pure_nn/`), anti-hallucination abstention (`HallucinationGuard`), and model downloading (`pure_fetch` using `ureq` v3 + `rustls` + `sha2`) are implemented 100% in safe Rust (`#![deny(unsafe_code)]`).
2. Tensor loading and shape/math operators enforce `MAX_ONNX_FILE_BYTES`, `MAX_PROTO_SUBGRAPH_DEPTH`, and `MAX_TENSOR_ELEMENTS` before allocation, plus pure-Rust `Int8`/`Uint8` quantization (`DynamicQuantizeLinear`, `DequantizeLinear`, `MatMulInteger`, `ConvInteger`, `LayerNormalization`, `Gelu`, `Erf`).
3. Model archive extraction and self-update staging enforce path-traversal guards and fail-closed SHA-256 verification.

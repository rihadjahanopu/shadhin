# Third-Party Notices & License Boundaries

All core workspace crates (`bangla-core`, `bangla-dict-builder`, `bangla-ffi`), the offline voice engine (`bangla-voice`), pure-Rust Linux adapters (`bangla-ibus`, `bangla-wayland`), Windows TSF DLL (`bangla-windows-tsf`), and macOS IMK bundle (`platforms/macos-imk`) are authored under permissive licensing (`MIT OR Apache-2.0`) with clean-room phonetic rules and a permissive seed Bengali wordlist.

## Audited Dependencies

| Component / Crate | License | Scope | Boundary / Notes |
| :--- | :--- | :--- | :--- |
| `fst` (`levenshtein` feature) | `MIT OR Unlicense` | Core dictionary FST + bounded DFA | Permissive; dual-licensed |
| `memmap2` | `MIT OR Apache-2.0` | Core dictionary read-only `mmap` | Permissive |
| `unicode-normalization` | `(MIT OR Apache-2.0) AND Unicode-3.0` | Core NFC normalization | Permissive; Unicode-3.0 data notice applies |
| `thiserror` | `MIT OR Apache-2.0` | Error definitions | Permissive |
| `bitflags` | `MIT OR Apache-2.0` | Modifier bitmasks | Permissive |
| `libc` | `MIT OR Apache-2.0` | C-ABI types in `bangla-ffi` | Permissive |
| `nnnoiseless` (`default-features = false`) | `BSD-3-Clause` | `engine/bangla-voice` RNNoise denoiser | Pure-Rust clean-room RNNoise implementation |
| `matrixmultiply` | `MIT OR Apache-2.0` | `engine/bangla-voice` `pure_nn` neural matrix kernels | In-process pure-Rust SIMD matrix multiply (zero `libonnxruntime`) |
| `ureq` (`rustls-no-provider`), `rustls`, `ring`, `rustls-native-certs` | `(MIT OR Apache-2.0) AND ISC` | `engine/bangla-voice` `pure_fetch` HTTPS downloader | Pure-Rust TLS + OS CA roots (zero `curl`) |
| `bzip2-rs`, `tar` | `MIT OR Apache-2.0` | `engine/bangla-voice` `pure_fetch` archive extractor | Pure-Rust `.tar.bz2` extraction with traversal guards (zero `tar`/`unzip`) |
| `rubato` (`fft_resampler`), `rustfft`, `realfft` | `MIT OR Apache-2.0` | `engine/bangla-voice` 48kHz -> 16kHz FFT resampling & Mel DSP | Pure-Rust FFT/resampling |
| `hound`, `flate2`, `ndarray`, `serde`, `serde_json`, `sha2` | `MIT OR Apache-2.0` | `engine/bangla-voice` WAV/CLI, zlib repetition ratio, manifests, SHA-256 | Pure-Rust permissive utilities |
| `cpal` (`WASAPI` / `CoreAudio`, optional `native-audio`) | `Apache-2.0` | `engine/bangla-voice` native audio capture | Enabled on Windows/macOS; Linux uses pure-Rust `pulse_wire` UNIX socket directly |
| `zbus` (default `async-io`) | `MIT` | `platforms/linux-ibus` D-Bus client/server | Permissive; communicates with IBus daemon over D-Bus IPC |
| `wayland-client`, `wayland-protocols`, `wayland-protocols-misc`, `wayland-protocols-wlr` | `MIT` | `platforms/linux-wayland` | Permissive |
| `windows` (`windows-rs`) | `MIT OR Apache-2.0` | `platforms/windows-tsf` | Permissive Microsoft Windows API bindings |
| `cbindgen` | `MPL-2.0` | Build-time only header tooling (`xgpui-apple` / optional FFI codegen) | Build-time tool only; not linked into runtime binaries |
| `xgpui`, `xgpui-platform`, `xgpui-wgpu`, `xgpui-shader` | `Apache-2.0` | `platforms/bangla-gui` UI & WGSL shader layer | Standalone Settings/Tray companion binary only (never linked into core/IME adapters) |
| `wgpu` (`30.0.2`), `cosmic-text`, `harfrust`, `tray-icon`, `muda` | `MIT OR Apache-2.0` | `platforms/bangla-gui` GPU renderer, text shaping & system tray | Permissive; `tray-icon` uses `ksni` (`Unlicense`) on Linux |
| `zed-font-kit` -> `dwrote` (Win32) / `option-ext` | `MPL-2.0` (isolated) | `platforms/bangla-gui` only (transitive font/dir helpers) | Isolated to standalone GUI binary; zero `MPL-2.0` runtime deps in `core/` or IME adapters |
| `proptest`, `criterion` | `MIT OR Apache-2.0` | `dev-dependencies` only | Test/benchmark only; excluded from release binaries |
| `Fcitx5` C++ addon headers/ABI | `LGPL-2.1-or-later` | `platforms/linux-fcitx5` only | Isolated Linux-only plugin linking permissive `libbangla_ffi.a` |

## Datasets & Algorithmic Acknowledgements

- **IndicCorp V2 Bengali Word Frequency Counts (`data/bn_words.tsv` -> `data/bn_seed.fst`)**:
  - Derived from `ai4bharat/IndicCorpV2` (Doddapaneni et al., ACL 2023) via frequency counts prepared in `upodesh` (`MIT`).
  - **License**: **CC0-1.0** (Creative Commons Public Domain Dedication).
- **Syloti Nagri Lexicon (`data/syloti_words.tsv` -> `data/syloti_seed.fst`)**:
  - Converted deterministically from `data/bn_words.tsv` (`CC0-1.0`) via `bangla-dict-builder --convert-bn-to-syloti` and enriched with clean-room `data/syloti_core_words.tsv` (`MIT OR Apache-2.0`).
- **Google `Noto Sans Bengali` Font Assets (`data/fonts/NotoSansBengali-Regular.ttf`, `data/fonts/NotoSansBengali-Bold.ttf`)**:
  - Standalone static hinted TTF assets packaged strictly in OS installers and optional per-user GUI repair (**never** linked/embedded inside Rust crates or DLLs). Full license text at `data/fonts/OFL-NotoSansBengali.txt`.
  - Source: `notofonts/noto-fonts` (`hinted/ttf/NotoSansBengali/`):
    - `NotoSansBengali-Regular.ttf` (`200,048 B`, `SHA-256: 6300c5370cd688b0641343de4c786de6d412bb6c578d129dae75e93a0322dcab`).
    - `NotoSansBengali-Bold.ttf` (`209,084 B`, `SHA-256: 7ad632c41ae1ac0931bfffb703470df0fd03e76bcb78f1fcd023d35fbed5ea8e`).
  - **License**: **SIL Open Font License, Version 1.1**.
- **`Kalpurush` Bengali Font Asset (`data/fonts/Kalpurush.ttf`)**:
  - Unmodified classic Bengali serif font by Md. Tanbin Islam Siyam / OmicronLab, packaged strictly in OS installers and optional per-user GUI repair (**never** linked/embedded inside Rust crates or DLLs). License text at `data/fonts/OFL-Kalpurush.txt` (**Reserved Font Name: `Kalpurush`**).
  - Source: `https://www.omicronlab.com/download/fonts/kalpurush.ttf` (`314,592 B`, `Version 0.258`, `SHA-256: 83613a03e53aad8337f2be9fb974409a23c1d99b3b4b494567ba9d156c492b01`; byte-identical across independent mirrors).
  - **License**: **SIL Open Font License** (`nameID 13` in TTF metadata states `Version 1.0`; upstream `potasiyam/Kalpurush` `LICENSE` states `Version 1.1`).
- **Google `Noto Sans Syloti Nagri` Font Asset (`data/fonts/NotoSansSylotiNagri-Regular.ttf`)**:
  - Standalone font asset packaged strictly in OS installers and optional per-user GUI repair (**never** linked/embedded inside Rust crates or DLLs). Full license text at `data/fonts/OFL-NotoSansSylotiNagri.txt`.
  - Source: Google Fonts / `notofonts/syloti-nagri` (`67,252 B`, `SHA-256: 86125713777b45f80ea7f08abe9cc02e2e25cf9a475f8c7e15d29180ab980571`).
  - **License**: **SIL Open Font License, Version 1.1**.
- **Clean-Room Offline Unicode 15.1 Emoji Catalog (`core/bangla-core/src/emoji/data.rs`)**:
  - Clean-room curated offline Unicode 15.1 codepoints with English, Bengali, and Banglish search keywords and UTS #51 Fitzpatrick skin-tone rules.
  - **License**: Clean-room MIT/Apache-2.0 workspace source with **Unicode-3.0** standard codepoint compatibility (zero GPL-3.0 datasets).
- **Phonetic / Linguistic Design Acknowledgements**:
  - Canonical NFC nukta composition-exclusion folding (`ড়`/`ঢ়`/`য়`) and legacy Khanda Ta normalization (`ত্‍` -> `ৎ`) informed by `krom` (`MIT`).
  - Phonetic confusion equivalences informed by public IPA phoneme alignments (`ipa.bangla.gov.bd`) and `upodesh` (`MIT`).
- **Offline Bengali Voice Model Catalog (Pure-Rust In-Process Inference via `pure_nn`; Downloaded Only on Explicit User Click)**:
  - `silero-vad-v5` (`MIT`): Silero VAD `v5.1.2` ONNX Voice Activity Detection model.
  - `zipformer-bn-int8` (`Apache-2.0`): `sherpa-onnx` streaming Bengali Zipformer2 transducer (`vosk-model-small-streaming-bn`).
  - `whisper-turbo-bn-q5` (`Apache-2.0`): `onnx-community/whisper-large-v3-turbo` Q4 ONNX multi-file verifier.

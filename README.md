# Shadhin — Offline-First Cross-Platform Bengali IME & Voice Engine

`bangla` is an offline-first, memory-safe, zero-bloat Bengali Input Method Engine (IME) and Voice-to-Text engine written in Rust (`core/`, `engine/`) with thin native OS adapters (`platforms/`) and zero OS-wide keyboard hooks.

## Architecture

```text
core/
  bangla-core          Pure-Rust phonetic parser (Avro-compatible), Probhat & Jatiya
                       tables, Hasanta conjunct composer, NFC normalizer, bounded FST
                       dictionary + voice confusion rescorer (`#![deny(unsafe_code)]`)
  bangla-dict-builder  TSV -> offline `.fst` binary dictionary compiler
  bangla-ffi           Flat `#[repr(C)]` C ABI (`staticlib` + `cdylib`) with mandatory
                       `catch_unwind` panic guards and zero per-keystroke allocations

engine/
  bangla-voice         Pure-Rust offline Bengali Speech-to-Text engine with zero
                       external runtime binaries (`#![deny(unsafe_code)]`):
                       - `pure_nn`: Self-built ONNX protobuf + tensor VM + `matrixmultiply`
                       - `pulse_wire`: Pure-Rust PipeWire/Pulse UNIX-socket mic capture (Linux)
                       - `cpal`: Native `WASAPI` (Windows) & `CoreAudio` (macOS) capture
                       - `pure_fetch`: In-process `ureq` + `rustls` + `bzip2-rs` + `tar`
                       - RNNoise denoising (`nnnoiseless`), Silero VAD v5, Zipformer2 BN,
                         Strict99 anti-hallucination guard & FST lexicon repair

platforms/
  linux-ibus           Pure-Rust `zbus` IBus D-Bus engine (GNOME Wayland, X11, XWayland)
  linux-wayland        Pure-Rust `wayland-client` `zwp_input_method_v2` client (Sway/KWin)
  linux-fcitx5         Isolated LGPL-2.1-or-later C++20 addon linking `libbangla_ffi.a`
  windows-tsf          Rust `windows-rs` TSF COM DLL (Win32 & UWP AppContainer S-1-16-4096)
  macos-imk            Universal Binary `@MainActor` InputMethodKit `.app` bundle
  bangla-gui-support   Non-windowing `wgpu`/WGSL shaders, Avro themes, `tray-icon`,
                       autostart manifests & Bijoy/Unicode ANSI converter
  bangla-gui           Cross-platform `xgpui` + `wgpu` Settings UI, Floating Top Bar &
                       Interactive Layout Viewer
```

## Quick Start

### Zero-Setup Install & Instant `F12` Typing

After installing on any OS, Bangla IME starts in **English pass-through** and registers its official OS keyboard service automatically (no manual Control Panel / System Settings configuration required):

- Press **`F12`** in any app to switch **English ↔ বাংলা** (flushes any active preedit cleanly when returning to English)
- Press **`Ctrl+Shift+L`** to cycle **Phonetic → Probhat → Jatiya** live
- Press **`F7`** (or **`Ctrl+Alt+V`**) to toggle offline **Voice Dictation**

| Platform                                | Zero-Setup Installer / Command                                                                                                      | Notes                                                                                |
| --------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------ |
| **Debian / Ubuntu / Mint / Deepin**     | `make deb && sudo apt install ./target/dist/shadhin_*.deb`                                                                          | Installs Fcitx5 + IBus + Wayland + tray & auto-configures session                    |
| **Fedora / RHEL / openSUSE / Mageia**   | `make rpm && sudo dnf install ./target/dist/shadhin-*.rpm` (or `zypper install`)                                                    | RPM with distro-aware libxcb/libxkbcommon/Fcitx5/IBus integration                    |
| **Arch / Manjaro / EndeavourOS**        | `make arch-pkg && (cd target/dist/arch-pkg && makepkg -si)`                                                                         | Native `PKGBUILD` + `shadhin.install` hooks                                          |
| **Universal Linux (AppImage / Tarball)**| `make appimage` or `make dist` (unpack & run `./install.sh`)                                                                        | Works across NixOS, Void, Alpine, immutable Fedora Silverblue/Bazzite, SteamOS, etc. |
| **Linux (Non-root From Source)**        | `./scripts/install-linux.sh`                                                                                                        | Rootless `~/.local` install + auto Fcitx5/IBus/Wayland setup                         |
| **Windows 10/11 (x64)**                 | `Shadhin-Setup-Windows-x64.exe` (`platforms/windows-tsf/installer/Shadhin.iss`) or `./platforms/windows-tsf/scripts/install-tsf.ps1` | Registers TSF COM DLL, sets AppContainer ACLs & activates `bn-BD` via `input.dll`    |
| **macOS (Universal)**                   | `Shadhin-macOS-Universal.pkg` (`./platforms/macos-imk/scripts/package-macos-pkg.sh`)                                                | Installs to `/Library/Input Methods/Shadhin.app` & registers via Carbon HIToolbox    |

### Developer Commands

```bash
# Run full workspace CI (Clippy, safety audit, FFI smoke test, tests, license audit)
make ci

# Check local toolchain, distro dependencies & packaging tools
make doctor

# Build all available Linux distro packages (.tar.gz, AppDir, PKGBUILD, .deb, .rpm, .AppImage)
make packages
```

### Offline Voice Dictation Setup (~86 MB permissive weights, zero external binaries)

```bash
# Downloads Silero VAD v5.1.2 (MIT, ~2 MB) & Bengali Zipformer (Apache-2.0, ~84 MB)
cargo run --release -p bangla-voice --bin bangla_voice_cli -- setup

# Inspect runtime & microphones, then start live dictation (+ IME IPC)
cargo run --release -p bangla-voice --bin bangla_voice_cli -- doctor
cargo run --release -p bangla-voice --bin bangla_voice_cli -- listen
```

On Linux, you can also run `./scripts/setup-voice-linux.sh` for user-local installation into `~/.local/bin` and `~/.local/share` (no root required).

### Manual Build & Verification Commands

```bash
# Core engine, FST dictionary builder, and C-ABI FFI tests
cargo test -p bangla-core -p bangla-dict-builder -p bangla-ffi --all-targets

# Offline Voice unit tests & 99% anti-hallucination evaluation
cargo test -p bangla-voice --all-targets
cargo run --release -p bangla-voice --bin bangla_voice_cli -- eval

# Build offline dictionary & C ABI smoke binary
cargo run -p bangla-dict-builder -- --input data/bn_words.tsv --output target/bn_seed.fst
cargo build -p bangla-ffi
cc -Wall -Wextra -Werror -Icore/bangla-ffi/include tests/ffi_smoke.c target/debug/libbangla_ffi.a -lpthread -ldl -lm -o /tmp/ffi_smoke && /tmp/ffi_smoke

# Linux Wayland / IBus adapters & GUI
cargo test -p bangla-ibus -p bangla-wayland --all-targets
cargo test -p bangla-gui-support --all-targets
cargo check -p bangla-gui
# Linking `bangla-gui` binary on Linux requires: libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev

# Dependency license audit & core safety invariants
make safety-audit
make license-audit
```

## Contributing & License Boundaries

Contributions are welcome! See [CONTRIBUTING.md](CONTRIBUTING.md) before sending pull requests.

All core crates (`bangla-core`, `bangla-dict-builder`, `bangla-ffi`), the offline voice engine (`bangla-voice`), Linux pure-Rust adapters (`bangla-ibus`, `bangla-wayland`), `windows-tsf`, `macos-imk`, `bangla-gui-support`, and `bangla-gui` are dual-licensed under **`MIT OR Apache-2.0`** ([LICENSE-MIT](LICENSE-MIT) / [LICENSE-APACHE](LICENSE-APACHE)).

The optional C++ Fcitx5 adapter in `platforms/linux-fcitx5` is strictly isolated under **`LGPL-2.1-or-later`**. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for all audited third-party dependencies, corpora, and user-downloaded speech model notices.

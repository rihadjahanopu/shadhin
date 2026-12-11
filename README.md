# Shadhin

<p align="center">
  <img src="data/icons/shadhin.svg" alt="Shadhin logo" width="128">
</p>

<p align="center">
  <strong>Offline-first Bengali typing and voice dictation for every major desktop platform.</strong>
</p>

<p align="center">
  <a href="https://github.com/rihadjahanopu/shadhin/actions/workflows/ci.yml"><img src="https://github.com/rihadjahanopu/shadhin/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/rihadjahanopu/shadhin/releases"><img src="https://img.shields.io/github/v/release/rihadjahanopu/shadhin?color=brightgreen" alt="Release"></a>
  <a href="LICENSE-MIT"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue" alt="License"></a>
</p>

Shadhin is a native, privacy-focused Bengali Input Method Engine and voice-to-text application built around a pure Rust core. It supports Avro-style phonetic typing, Probhat, Jatiya, conjunct composition, Unicode normalization, and offline speech recognition without OS-wide keyboard hooks or always-on external daemons.

> **Status:** cross-platform development and packaging; suitable for testing and daily-use feedback.

---

## Contents

- [Highlights](#highlights)
- [Supported Platforms](#supported-platforms)
- [Quick Start](#quick-start)
- [Offline Voice Dictation](#offline-voice-dictation)
- [Architecture](#architecture)
- [Build and Verification](#build-and-verification)
- [Troubleshooting](#troubleshooting)
- [Project Guarantees](#project-guarantees)
- [Contributing](#contributing)
- [License](#license)

---

## Highlights

- **Offline Bengali typing** — no cloud service required for IME processing.
- **Multiple input layouts** — Avro-compatible phonetic, Probhat, and Jatiya.
- **Natural Bengali composition** — conjunct/Hasanta handling and NFC normalization.
- **Offline voice dictation** — local speech recognition with microphone capture and anti-hallucination checks.
- **Native desktop integrations** — IBus, Wayland, Fcitx5, Windows TSF, and macOS Input Method Kit.
- **Compact and fast** — bounded Rust core, in-process FFI, and no global keyboard interception.
- **Cross-platform settings** — Bangla/English mode, layouts, theme, live configuration, and top-bar controls.
- **Permissive core licensing** — `MIT OR Apache-2.0`, with an isolated LGPL Fcitx5 adapter.
- **No application-cloud dependency** — typing and dictionary processing execute locally.
- **Native text-service boundaries** — no universal input-hook libraries or low-level `/dev/input` sniffing.
- **Bengali-first Unicode handling** — NFC normalization and bounded conjunct composition in the shared Rust core.

### Feature Scope

Shadhin separates the shared language engine from OS integration:

- `bangla-core` owns phonetic parsing, layout mapping, conjunct formation, NFC normalization, dictionary lookup, and ranking.
- Native adapters translate OS key events and only apply preedit, commit, candidate, cursor, and host-command updates.
- Candidate selection and composition state stay in the active native text session.
- The settings GUI does not replace or bypass the native input framework.

---

## Supported Platforms

| Platform | Native integration | Distribution |
| --- | --- | --- |
| Debian / Ubuntu / Mint / Deepin | IBus, Fcitx5, and Wayland | `.deb` |
| Fedora / RHEL / openSUSE / Mageia | IBus, Fcitx5, and Wayland | `.rpm` |
| Arch / Manjaro / EndeavourOS | IBus, Fcitx5, and Wayland | `PKGBUILD` |
| Universal Linux | IBus/Fcitx5/Wayland plus GUI tools | `.AppImage`, tarball |
| Windows 10/11 | Text Services Framework COM text service | Inno Setup installer |
| macOS 13+ | Universal Binary Input Method Kit application | `.pkg` |

Platform support also depends on the installed desktop environment and input-framework services.

---

## Quick Start

### Prerequisites

| Environment | Required tools |
| --- | --- |
| Linux source build | Rust/Cargo, a C/C++ toolchain, `pkg-config`, CMake, and desktop development libraries |
| Debian/Ubuntu/Fedora/Arch | One of IBus or Fcitx5; Wayland support requires the appropriate desktop compositor session |
| Windows | Windows 10/11, MSVC or supported GNU cross-toolchain, PowerShell, and administrator rights for registration |
| macOS | macOS 13 or newer, Xcode Command Line Tools, Swift 5.10 or newer, and package signing tools for signed artifacts |
| Voice setup | A working microphone and enough local storage for approximately 86 MB of model/runtime data |

Run `make doctor` on Linux or macOS-compatible Unix hosts to inspect available compilers, targets, and input-framework services.

### Typing Hotkeys

After installing Shadhin and enabling it as an OS input method:

| Hotkey | Action |
| --- | --- |
| `F12` | Toggle between English and Bangla |
| `Ctrl+Shift+L` | Cycle Phonetic, Probhat, and Jatiya layouts |
| `F7` | Toggle offline voice listening |
| `Ctrl+Alt+V` | Toggle offline voice listening |

### Linux Packages

```bash
# Debian / Ubuntu
make deb
sudo apt install ./target/dist/shadhin_*.deb

# Fedora / RHEL
make rpm
sudo dnf install ./target/dist/shadhin-*.rpm

# Arch Linux
make arch-pkg
cd target/dist/arch-pkg
makepkg -si
```

For a portable or source install:

```bash
# Universal packaging
make appimage
make dist

# Non-root user-local Linux install
./scripts/install-linux.sh
```

After installation, enable **Shadhin** in the desktop input settings or Fcitx5/IBus configuration and select the preferred layout.

### Windows

Use the generated `Shadhin-Setup-Windows-x64.exe` installer, or run:

```powershell
.\platforms\windows-tsf\scripts\install-tsf.ps1
```

The installer registers the TSF text service and configures the Bengali input profile. A 64-bit Windows environment is required.

### macOS

Build and package the Universal Binary:

```bash
./platforms/macos-imk/scripts/build-macos-universal.sh
./platforms/macos-imk/scripts/package-macos-pkg.sh
swift test --package-path platforms/macos-imk
```

The package installs `Shadhin.app` under `/Library/Input Methods`. Enable it in **System Settings → Keyboard → Text Input → Edit** or **System Preferences → Keyboard → Input Sources**.

### Build from Source

```bash
git clone https://github.com/rihadjahanopu/shadhin.git
cd shadhin

# Inspect the local environment
make doctor

# Build workspace artifacts
cargo check --workspace
cargo build --workspace

# Build and launch the desktop GUI
make run-gui
```

For a non-root user installation on Linux:

```bash
./scripts/install-linux.sh --yes
./scripts/install-linux.sh --doctor
```

To remove a user-local Linux installation:

```bash
make uninstall-user
```

For a system-prefix install or staged package layout, use `make install` or `make dist`; consult `make help` for all supported targets and environment overrides.

### Versioning and Releases

1. Change `[workspace.package].version` in `Cargo.toml`.
2. Regenerate and verify the lockfile with `cargo check --workspace`.
3. Add release notes under the matching version in [CHANGELOG.md](CHANGELOG.md).
4. Commit and push. CI validates the workspace version, and the release workflow uses that version for native installers and package metadata.

---

## Offline Voice Dictation

Shadhin's voice engine uses bundled, pure-Rust components and locally stored permissive model weights. It does not require a cloud API.

```bash
# Download the voice runtime models
cargo run --release -p bangla-voice --bin bangla_voice_cli -- setup

# Inspect runtime and microphone availability
cargo run --release -p bangla-voice --bin bangla_voice_cli -- doctor

# Start live dictation
cargo run --release -p bangla-voice --bin bangla_voice_cli -- listen

# Run the anti-hallucination evaluation
cargo run --release -p bangla-voice --bin bangla_voice_cli -- eval
```

The Linux setup helper can install the voice tools under `~/.local` without root privileges:

```bash
./scripts/setup-voice-linux.sh
```

Model files and runtime data are documented in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). Voice model licenses must remain separate from GPL-only or incompatible datasets.

---

## Architecture

```text
User application
       │
       ├── Linux IBus / Wayland / Fcitx5
       ├── Windows TSF
       └── macOS Input Method Kit
                         │
                         ▼
              bangla-ffi C ABI
                         │
                         ▼
       ┌─────────────────┬─────────────────┐
       │ bangla-core     │ bangla-voice    │
       │ parsing/layout  │ offline ASR     │
       │ dictionary      │ microphone I/O  │
       └─────────────────┴─────────────────┘
                         │
                         ▼
              Immutable offline data
```

### Workspace Map

| Path | Responsibility |
| --- | --- |
| [`core/bangla-core`](core/bangla-core) | Bengali parsing, layouts, conjunct composition, normalization, dictionary, ranking |
| [`core/bangla-ffi`](core/bangla-ffi) | Stable `#[repr(C)]` ABI for native adapters |
| [`core/bangla-dict-builder`](core/bangla-dict-builder) | TSV-to-FST dictionary compiler |
| [`engine/bangla-voice`](engine/bangla-voice) | Offline ASR runtime and voice dictation |
| [`platforms/linux-ibus`](platforms/linux-ibus) | Rust IBus D-Bus adapter |
| [`platforms/linux-wayland`](platforms/linux-wayland) | Rust `zwp_input_method_v2` adapter |
| [`platforms/linux-fcitx5`](platforms/linux-fcitx5) | Isolated C++20 Fcitx5 addon |
| [`platforms/windows-tsf`](platforms/windows-tsf) | Windows TSF COM text service |
| [`platforms/macos-imk`](platforms/macos-imk) | macOS Input Method Kit application |
| [`platforms/bangla-gui`](platforms/bangla-gui) | Cross-platform settings and layout viewer |

Core invariants and platform boundaries are documented in [AGENTS.md](AGENTS.md), [CONTRIBUTING.md](CONTRIBUTING.md), and [`architecture/adr`](architecture/adr).

---

## Build and Verification

Prerequisites vary by platform. At minimum, Rust toolchains, Cargo, and platform-native build dependencies are required.

The canonical product version is `[workspace.package].version` in `Cargo.toml`. Packaging scripts resolve it through `scripts/project_version.py`; do not duplicate or manually edit product-version values in platform metadata.

```bash
# Workspace build
cargo check --workspace

# Core and FFI tests
cargo test -p bangla-core -p bangla-dict-builder -p bangla-ffi --all-targets

# Voice tests
cargo test -p bangla-voice --all-targets

# Linux adapter checks
cargo test -p bangla-ibus -p bangla-wayland --all-targets

# FFI header parity
make ffi-header-check

# Full project validation
make ci
make test-full
```

Useful diagnostics:

```bash
make doctor
make safety-audit
make license-audit
make packages
```

Targeted development commands:

```bash
# Format and lint
make fmt
make lint

# Build or test one subsystem
make test-core
make test-voice
make test-adapters
make build-gui

# Build release artifacts
make build-release
make dist

# Inspect the complete command catalog
make help
make info
```

---

## Troubleshooting

### IBus or Fcitx5 does not show Shadhin

1. Sign out and back in after installation.
2. Run `./scripts/shadhin-enable-input.sh --force` on Linux.
3. Enable Shadhin from IBus or Fcitx5 input-source settings.
4. Confirm the desktop session exports `~/.local/share` or system package input-component paths correctly.
5. Run `make doctor` and `make desktop-validate`.

### F12 does not switch modes

- Confirm Shadhin is the active input method for the focused application.
- Check whether the application has reserved `F12`.
- Re-run the selected backend's activation command.
- On Linux, verify IBus or Fcitx5 is running before pressing `F12`.

### Voice dictation is unavailable

- Run `bangla-voice-cli doctor` or `cargo run -p bangla-voice --bin bangla_voice_cli -- doctor`.
- Install or select an available system microphone.
- Run `make setup-voice` or `bangla-voice-cli setup`.
- Confirm the model files completed downloading and passed checksum validation.

### macOS build or package warnings

- Use the build script from an actual macOS host; Linux cannot compile the macOS IMK bundle.
- Keep Xcode Command Line Tools and Swift toolchains current.
- Run `swift test --package-path platforms/macos-imk`.
- For a signed installer, provide the correct Developer ID signing identity and notarization configuration.

### Windows TSF registration fails

- Run the PowerShell installer from an elevated terminal.
- Confirm the DLL architecture matches the system architecture.
- Register the DLL through the repository's supported installer script rather than copying files manually.
- Reopen applications or sign out and back in after registration.

For security-sensitive crashes or unexpected text behavior, review [SECURITY.md](SECURITY.md) and report privately instead of opening a public issue.

---

## Project Guarantees

- No OS-wide global keyboard hooks.
- No background engine daemon over sockets or pipes.
- Native adapters use in-process Rust or FFI calls.
- The Bengali core avoids unsafe Rust; the voice runtime follows the same memory-safety policy.
- FST and ASR workloads use bounded query and state limits.
- FFI entry points guard against cross-language panic leaks.
- Third-party dependencies and model artifacts receive license review.

See [SECURITY.md](SECURITY.md) for vulnerability reporting.

---

## Contributing

Contributions are welcome. Before opening a pull request:

1. Read [CONTRIBUTING.md](CONTRIBUTING.md) and [AGENTS.md](AGENTS.md).
2. Keep engine logic in `core/bangla-core`.
3. Keep native adapters thin.
4. Add focused tests for behavior changes.
5. Run the smallest relevant test suite, then `make ci` where possible.
6. Update [CHANGELOG.md](CHANGELOG.md) for user-visible changes.

---

## License

Shadhin's Rust, Swift, and native OS integration code is dual-licensed under **MIT OR Apache-2.0**:

- [MIT License](LICENSE-MIT)
- [Apache License 2.0](LICENSE-APACHE)

The optional C++ Fcitx5 adapter is isolated under **LGPL-2.1-or-later**. Third-party dependency and dataset notices are listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

---

<p align="center">
  Built for Bengali first, privacy by default, and a native desktop experience.
</p>

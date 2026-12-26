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
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/Rust-1.95%2B-orange?logo=rust" alt="Rust 1.95 or newer"></a>
  <a href="LICENSE-MIT"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue" alt="License"></a>
</p>

Shadhin is a native Bengali Input Method Engine (IME) and offline voice-dictation application built around a shared Rust language core. It supports Avro-style phonetic typing, Probhat and Jatiya layouts, Bengali conjunct composition, Unicode normalization, and local speech recognition.

> **Project status:** actively developed. Packages and behavior vary by operating system, desktop environment, and input framework; see [Supported Platforms](#supported-platforms) and [Troubleshooting](#troubleshooting).

---

## Downloads

Choose the recommended installer for your operating system. Linux users should select the package for their distribution and CPU architecture.

### 🪟 Windows 10/11 · x64

<p align="center">
  <a href="https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-windows-x64-setup.exe"><img src="https://img.shields.io/badge/Download-Windows%20Installer-1677ff?style=for-the-badge&logo=windows" alt="Download Shadhin for Windows 10/11 x64"></a>
</p>

Recommended for Windows 10/11 x64. Administrator permission is required to register the Shadhin input method.

**Other formats:** [MSI installer](https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-windows-x64-setup.msi) · [Portable ZIP](https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-windows-x64-portable.zip) (when published).

### 🍎 macOS 13+ · Apple Silicon and Intel

<p align="center">
  <a href="https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-macos-universal.pkg"><img src="https://img.shields.io/badge/Download-Universal%20Package-333333?style=for-the-badge&logo=apple" alt="Download Shadhin Universal package for macOS 13+"></a>
</p>

Recommended for macOS 13+. One package supports both Apple Silicon and Intel.

**Other formats:** [DMG disk image](https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-macos-universal.dmg) · [Portable ZIP](https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-macos-universal-portable.zip) (when published).

### 🐧 Linux

Choose the package that matches your distribution and CPU architecture (`x86_64` or `aarch64`).

<p align="center">
  <a href="https://github.com/rihadjahanopu/shadhin/releases/latest"><img src="https://img.shields.io/badge/Browse-Linux%20Packages-e95420?style=for-the-badge&logo=linux" alt="Browse Shadhin Linux packages"></a>
</p>

- Debian, Ubuntu, Mint, or Deepin: [DEB (`x86_64`)](https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-x86_64.deb) · [DEB (`aarch64`)](https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-aarch64.deb)
- Fedora, RHEL, or openSUSE: [RPM (`x86_64`)](https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-x86_64.rpm) · [RPM (`aarch64`)](https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-aarch64.rpm)
- Arch or Manjaro: [Arch package (`x86_64`)](https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-x86_64.pkg.tar.zst) · [PKGBUILD](https://github.com/rihadjahanopu/shadhin/releases/latest/download/PKGBUILD-x86_64)
- Other distributions: [AppImage (`x86_64`)](https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-x86_64.AppImage) · [AppImage (`aarch64`)](https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-aarch64.AppImage) · [Portable tarball (`x86_64`)](https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-x86_64.tar.gz) · [Portable tarball (`aarch64`)](https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-aarch64.tar.gz)

[Browse all latest downloads, checksums, and release notes](https://github.com/rihadjahanopu/shadhin/releases/latest).

---

## Contents

- [Downloads](#downloads)
- [Highlights](#highlights)
- [Supported Platforms](#supported-platforms)
- [Quick Start](#quick-start)
- [Privacy and Data](#privacy-and-data)
- [Offline Voice Dictation](#offline-voice-dictation)
- [Architecture](#architecture)
- [Build and Verification](#build-and-verification)
- [Troubleshooting](#troubleshooting)
- [Project Roadmap and Community](#project-roadmap-and-community)
- [Project Guarantees](#project-guarantees)
- [Contributing](#contributing)
- [License](#license)

---

## Highlights

- **Local Bengali typing** — transliteration, layouts, dictionary lookup, and ranking run on-device.
- **Multiple input layouts** — Avro-compatible phonetic, Probhat, and Jatiya.
- **Natural Bengali composition** — bounded conjunct/Hasanta handling and NFC normalization.
- **Offline voice dictation** — local speech recognition after model setup, with microphone capture and hallucination safeguards.
- **Native desktop integrations** — IBus, Wayland, Fcitx5, Windows TSF, and macOS Input Method Kit.
- **Shared language engine** — one Rust core keeps Bengali behavior consistent across adapters.
- **Bounded, in-process design** — bounded core workloads and native integration without global keyboard interception.
- **Cross-platform settings** — Bangla/English mode, layouts, theme, live configuration, and top-bar controls.
- **Privacy by design** — no OS-wide keyboard hooks, raw `/dev/input` sniffing, or application-cloud dependency for typing.
- **Permissive core licensing** — `MIT OR Apache-2.0`; the optional LGPL Fcitx5 adapter is isolated.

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
For example, GNOME Wayland uses IBus; external `zwp_input_method_v2` clients are not supported by GNOME Mutter. See the [IBus adapter notes](platforms/linux-ibus/README.md) and [Wayland adapter notes](platforms/linux-wayland/README.md).

---

## Quick Start

### Download a release

Use the recommended download for your operating system above. Windows and macOS buttons download their installers directly. Linux packages are listed on the [latest release page](https://github.com/rihadjahanopu/shadhin/releases/latest); choose the package matching your distribution and CPU architecture. Optional MSI, DMG, portable archives, checksums, and release notes are also available there when published.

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

On a fresh/default configuration, Shadhin starts in English pass-through mode. Press `F12` to switch to Bangla; the Shadhin input method must be selected for the focused application.

### Linux Packages

```bash
# Debian / Ubuntu
make deb
sudo apt install ./target/dist/shadhin-linux-x86_64.deb

# Fedora / RHEL
make rpm
sudo dnf install ./target/dist/shadhin-linux-x86_64.rpm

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
On Linux, `./packaging/activation/linux-activate.sh --doctor` checks activation prerequisites; `./scripts/shadhin-enable-input.sh --force` reapplies the input-method setup when needed.

### Windows

Use the generated `shadhin-windows-x64-setup.exe` installer, or run:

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

## Privacy and Data

- IME key processing, Bengali composition, and dictionary lookup run locally; Shadhin does not send typed text to an application cloud service.
- Voice recognition runs locally after the voice models have been installed. Model setup downloads files, verifies their checksums, and stores them locally; model downloads require network access unless the files are provisioned separately.
- Optional learned-word, cache, and preference data may be stored in the user's local configuration area, depending on enabled features.
- Shadhin receives keystrokes through the focused native input-method framework. It does not install OS-wide keyboard hooks or read raw keyboard device events.

See [SECURITY.md](SECURITY.md) for security guarantees and private vulnerability reporting, and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for dependency, dataset, and model notices.

---

## Offline Voice Dictation

Shadhin's voice engine uses a pure-Rust runtime and locally stored model weights. Speech recognition does not require a cloud API; downloading models requires a network connection unless they are provisioned separately.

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
Focused application
  └── Native IME adapter
      ├── Rust: IBus / Wayland / Windows TSF ──direct──> bangla-core
      └── C++ Fcitx5 / Swift macOS IMK ──> bangla-ffi ──> bangla-core

Shadhin GUI ──> bangla-core + bangla-voice
bangla-voice ──ASR text rescoring──> bangla-core

bangla-core + bangla-voice ──> local dictionaries, configuration, and models
```

Adapters translate native events and apply engine results; Bengali language rules stay in `bangla-core`. Rust adapters call the core directly, while C++ and Swift integrations use the panic-guarded C ABI.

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

## Project Roadmap and Community

- [ROADMAP.md](ROADMAP.md) — current project priorities and future directions; no fixed delivery dates.
- [SUPPORT.md](SUPPORT.md) — where to ask for help, report bugs, or suggest improvements.
- [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) — expectations for respectful participation.
- [architecture/adr/](architecture/adr/) — accepted architecture decisions.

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

1. Read [CONTRIBUTING.md](CONTRIBUTING.md), [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md), and [AGENTS.md](AGENTS.md).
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

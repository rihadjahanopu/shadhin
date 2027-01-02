<div align="center">

<p>
  <strong>English</strong> · <a href="README.bn.md">বাংলা</a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="data/assets/hero-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="data/assets/hero-light.svg">
  <img src="data/assets/hero-dark.svg" alt="Shadhin — Offline-first Bengali typing and pure-Rust voice dictation" width="100%">
</picture>

# Shadhin

**Offline-first, memory-safe Bengali typing and neural voice dictation for Linux, Windows, and macOS.**

<p>
  <a href="https://github.com/rihadjahanopu/shadhin/actions/workflows/ci.yml"><img src="https://github.com/rihadjahanopu/shadhin/actions/workflows/ci.yml/badge.svg" alt="CI Status"></a>
  <a href="https://github.com/rihadjahanopu/shadhin/actions/workflows/codeql.yml"><img src="https://github.com/rihadjahanopu/shadhin/actions/workflows/codeql.yml/badge.svg" alt="CodeQL Security"></a>
  <a href="https://github.com/rihadjahanopu/shadhin/releases/latest"><img src="https://img.shields.io/github/v/release/rihadjahanopu/shadhin?color=10b981&label=Release" alt="Latest Release"></a>
  <a href="https://github.com/rihadjahanopu/shadhin/releases"><img src="https://img.shields.io/github/downloads/rihadjahanopu/shadhin/total?color=0ea5e9&label=Downloads" alt="Total Downloads"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/Rust-1.95%2B-f97316?logo=rust&logoColor=white" alt="Rust 1.95+"></a>
  <a href="LICENSE-MIT"><img src="https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-2563eb" alt="MIT OR Apache-2.0"></a>
</p>
<p>
  <a href="https://github.com/rihadjahanopu/shadhin/stargazers"><img src="https://img.shields.io/github/stars/rihadjahanopu/shadhin?color=eab308&label=Stars" alt="GitHub Stars"></a>
  <a href="https://github.com/rihadjahanopu/shadhin/commits/main"><img src="https://img.shields.io/github/last-commit/rihadjahanopu/shadhin?color=6366f1&label=Last%20Commit" alt="Last Commit"></a>
  <img src="https://img.shields.io/badge/Offline--First-100%25%20Local-0f766e" alt="Offline-First">
  <img src="https://img.shields.io/badge/Global%20Hooks-Zero-111827" alt="Zero Global Hooks">
  <a href="https://github.com/sponsors/rihadjahanopu"><img src="https://img.shields.io/badge/Sponsor-%E2%9D%A4-db2777?logo=githubsponsors&logoColor=white" alt="Sponsor Shadhin"></a>
</p>

<p>
  <a href="#downloads"><strong>Downloads</strong></a> ·
  <a href="#quick-start"><strong>Quick Start</strong></a> ·
  <a href="#avro-phonetic-typing-guide"><strong>Learn Avro Phonetic</strong></a> ·
  <a href="#offline-voice-dictation"><strong>Voice Dictation</strong></a> ·
  <a href="#architecture"><strong>Architecture</strong></a> ·
  <a href="#build-and-verification"><strong>Build</strong></a> ·
  <a href="#troubleshooting"><strong>Troubleshooting</strong></a>
</p>

<!-- AUTO:STATS:START -->
| Seed Lexicon | Unicode Layouts | Conjunct Catalog | Searchable Emojis | Global Hooks | Cloud Typing Calls |
| :---: | :---: | :---: | :---: | :---: | :---: |
| **`99,535`** words | **`8`** layouts | **`238`** entries | **`204`** glyphs | **`0`** | **`0`** |
<!-- AUTO:STATS:END -->

</div>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="data/assets/divider-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="data/assets/divider-light.svg">
    <img src="data/assets/divider-dark.svg" alt="" width="100%">
  </picture>
</p>

Shadhin is a native Bengali Input Method Engine (IME) and offline voice-dictation companion built around a single safe-Rust language core (`bangla-core`). Whether you type in **Avro Phonetic**, **Sylheti Phonetic (Syloti Nagri)**, **Probhat**, **National (Jatiya)**, **UniJoy**, **InScript**, **Munir Optima**, or **Bornona**, every keystroke is processed locally, normalized to Unicode NFC, and delivered through native OS text-service APIs—without background daemons or OS-wide keyboard hooks.

> [!NOTE]
> **Actively developed.** Package availability and desktop integration depend on your operating system, compositor, and input framework. See [Supported Platforms](#supported-platforms) and [Troubleshooting](#troubleshooting) for platform notes.

---

## Why Shadhin?

<table>
  <tr>
    <td width="50%" valign="top">
      <strong>🧠 Smart, Non-Forcing Typing</strong><br>
      99,535-word offline FST dictionary, FST-guided phonetic beam search, context verb agreement, 58 productive Bengali suffixes, and bounded typo recovery—while keeping what you literally typed at <code>#1</code> so suggestions help without hijacking your words.
    </td>
    <td width="50%" valign="top">
      <strong>🎙️ Pure-Rust Offline Voice (<code>pure_nn</code>)</strong><br>
      Local speech recognition with 80 Hz HPF + RNNoise denoising, Silero VAD v5, streaming Zipformer CTC (plus optional Whisper verifier), anti-hallucination abstention, and 12+ spoken Bengali punctuation and editing commands.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <strong>🛡️ Privacy &amp; Memory Safety by Design</strong><br>
      <code>#![deny(unsafe_code)]</code> across core and voice crates, bounded Levenshtein DFAs (<code>&le; 32</code> bytes, <code>&le; 10,000</code> states), panic-guarded C ABI, zero global keyboard hooks, and zero telemetry for typed text.
    </td>
    <td width="50%" valign="top">
      <strong>✨ Modern Native Desktop Companion</strong><br>
      Compact <code>382&times;44</code> floating Top Bar with crisp vector <code>১২</code>/<code>12</code> toggle, click-through mode toast, 5 themes (including Custom Hex builder), full-color Direct2D emojis on Windows, Smart Tools tab, and VS Code-style in-app self-update.
    </td>
  </tr>
</table>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="data/assets/typing-demo-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="data/assets/typing-demo-light.svg">
    <img src="data/assets/typing-demo-dark.svg" alt="Animated preview of Shadhin phonetic typing, non-forcing suggestions, and F12 mode switching" width="100%">
  </picture>
</p>

<!-- AUTO:SCREENSHOTS:START -->
### Screenshots

Real captures of Shadhin's GPUI / `wgpu` desktop companion and live Bengali & Syloti Nagri typing.

<table>
  <tr>
    <td width="50%" align="center" valign="top"><img src="data/screenshots/settings-general.png" alt="Settings — General (v0.6.0)" width="100%"><br><strong>Settings — General (v0.6.0)</strong><br><sub>One-click starter presets, bilingual UI, live auto-apply & grouped navigation.</sub></td>
    <td width="50%" align="center" valign="top"><img src="data/screenshots/settings-themes.png" alt="Appearance & Theme Builder" width="100%"><br><strong>Appearance & Theme Builder</strong><br><sub>Live miniature previews plus Nord, Dracula, Catppuccin, Solarized & AMOLED presets.</sub></td>
  </tr>
  <tr>
    <td width="50%" align="center" valign="top"><img src="data/screenshots/layout-viewer-ansi60.png" alt="Interactive ANSI 60% Layout Viewer" width="100%"><br><strong>Interactive ANSI 60% Layout Viewer</strong><br><sub>3D PBT keycaps, live LEDs, Practice mode, finger zones & multi-key cheat chips.</sub></td>
    <td width="50%" align="center" valign="top"><img src="data/screenshots/typing-bangla-notepad.png" alt="Live Bengali Typing (Windows 11 Notepad)" width="100%"><br><strong>Live Bengali Typing (Windows 11 Notepad)</strong><br><sub>Smart NFC output with ranked offline FST dictionary suggestions & English hints.</sub></td>
  </tr>
  <tr>
    <td width="50%" align="center" valign="top"><img src="data/screenshots/typing-sylheti-notepad.png" alt="Syloti Nagri Script Support (ꠍꠤꠟꠐꠤ ꠘꠣꠉꠞꠤ)" width="100%"><br><strong>Syloti Nagri Script Support (ꠍꠤꠟꠐꠤ ꠘꠣꠉꠞꠤ)</strong><br><sub>Avro-aligned Sylheti Phonetic typing with dedicated 95k Syloti Nagri suggestions.</sub></td>
    <td width="50%" align="center" valign="top"><img src="data/screenshots/top-bar-floating.png" alt="Floating Translucent Top Bar (382×44)" width="100%"><br><strong>Floating Translucent Top Bar (382×44)</strong><br><sub>Always-accessible compact dock with mode, layout, numeral, voice & context pill.</sub></td>
  </tr>
</table>
<!-- AUTO:SCREENSHOTS:END -->

### Shadhin vs. Traditional Desktop IMEs

| Capability | Shadhin | Legacy Desktop IMEs |
| --- | :---: | :---: |
| Single shared language engine across Linux, Windows & macOS | ✅ | ❌ |
| Zero global keyboard hooks (`WH_KEYBOARD_LL` / `CGEventTap` / `XGrabKey`) | ✅ | Rarely |
| Pure-Rust offline Bengali voice dictation (zero cloud / external binaries) | ✅ | ❌ |
| Non-forcing `#1` literal protection with smart `#2+` suggestions | ✅ | Limited |
| Exact-key `(Banglish → বাংলা)` habit learning with privacy filter | ✅ | Rare |
| Full-color `COLR`/`CPAL` emoji candidates (Direct2D/DirectWrite on Windows) | ✅ | Monochrome / None |
| 7 Unicode NFC layouts + built-in Smart Tools & Crore/Lakh converter | ✅ | Partial |
| In-app SHA-256 verified self-update & restart | ✅ | Manual downloads |
| Permissive core license (`MIT OR Apache-2.0`; isolated LGPL Fcitx5 plugin) | ✅ | Mixed |

---

## Downloads

<p align="center">
  <em>Permanent direct links to the <strong>latest published release</strong> — pick your platform below.</em>
</p>

<table>
  <tr>
    <th width="33%" align="center">🪟 Windows 10/11 · x64</th>
    <th width="33%" align="center">🍎 macOS 13+ · Universal</th>
    <th width="33%" align="center">🐧 Linux · x86_64 &amp; ARM64</th>
  </tr>
  <tr>
    <td align="center" valign="top">
      <br>
      <a href="https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-windows-x64-setup.exe"><img src="https://img.shields.io/badge/Download-.exe%20Setup-1677ff?style=for-the-badge&logo=windows&logoColor=white" alt="Download Windows Setup EXE"></a>
      <br><br>
      <sub><strong>Recommended for most users</strong><br>Win32 &amp; UWP/AppContainer TSF</sub>
      <br><br>
      <a href="https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-windows-x64-setup.msi"><code>MSI Installer</code></a> ·
      <a href="https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-windows-x64-portable.zip"><code>Portable ZIP</code></a>
      <br>
      <sub>Requires Admin to register IME</sub>
      <br><br>
    </td>
    <td align="center" valign="top">
      <br>
      <a href="https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-macos-universal.pkg"><img src="https://img.shields.io/badge/Download-.pkg%20Universal-111827?style=for-the-badge&logo=apple&logoColor=white" alt="Download macOS Universal PKG"></a>
      <br><br>
      <sub><strong>Apple Silicon &amp; Intel</strong><br>Input Method Kit bundle</sub>
      <br><br>
      <a href="https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-macos-universal.dmg"><code>DMG Image</code></a> ·
      <a href="https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-macos-universal-portable.zip"><code>Portable ZIP</code></a>
      <br>
      <sub>Installs to <code>/Library/Input Methods</code></sub>
      <br><br>
    </td>
    <td align="center" valign="top">
      <br>
      <a href="https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-x86_64.AppImage"><img src="https://img.shields.io/badge/Download-.AppImage%20x64-e95420?style=for-the-badge&logo=linux&logoColor=white" alt="Download Linux AppImage"></a>
      <br><br>
      <sub><strong>IBus · Fcitx5 · Wayland</strong><br>GNOME, KDE, Sway, Hyprland</sub>
      <br><br>
      <a href="https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-x86_64.deb"><code>.deb</code></a> ·
      <a href="https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-x86_64.rpm"><code>.rpm</code></a> ·
      <a href="https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-x86_64.pkg.tar.zst"><code>Arch</code></a> ·
      <a href="https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-x86_64.tar.gz"><code>.tar.gz</code></a>
      <br>
      <sub>Full x86_64 &amp; aarch64 matrix below</sub>
      <br><br>
    </td>
  </tr>
</table>

<details>
<summary><strong>All Linux Distributions &amp; Architectures (x86_64 &amp; aarch64)</strong> (click to expand)</summary>

| Distribution | `x86_64` | `aarch64` (ARM64) |
| --- | --- | --- |
| **Debian / Ubuntu / Mint / Deepin** | [`.deb`](https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-x86_64.deb) | [`.deb`](https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-aarch64.deb) |
| **Fedora / RHEL / openSUSE** | [`.rpm`](https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-x86_64.rpm) | [`.rpm`](https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-aarch64.rpm) |
| **Arch / Manjaro / EndeavourOS** | [`.pkg.tar.zst`](https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-x86_64.pkg.tar.zst) · [`PKGBUILD`](https://github.com/rihadjahanopu/shadhin/releases/latest/download/PKGBUILD-x86_64) | — |
| **Universal AppImage** | [`.AppImage`](https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-x86_64.AppImage) | [`.AppImage`](https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-aarch64.AppImage) |
| **Portable Tarball** | [`.tar.gz`](https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-x86_64.tar.gz) | [`.tar.gz`](https://github.com/rihadjahanopu/shadhin/releases/latest/download/shadhin-linux-aarch64.tar.gz) |

</details>

> [!TIP]
> **Verify integrity (SHA-256):** Every release ships `SHA256SUMS.txt` and per-file `.sha256` checksums on the [latest release page](https://github.com/rihadjahanopu/shadhin/releases/latest).
>
> - **Linux / macOS:** `sha256sum -c SHA256SUMS.txt --ignore-missing`
> - **Windows PowerShell:** `Get-FileHash .\shadhin-windows-x64-setup.exe -Algorithm SHA256`

<details>
<summary><strong>Package Manager Distribution Status (Direct Downloads vs. Repo Templates)</strong> (click to expand)</summary>

| Channel | Platform | Status | Source / Location |
| --- | --- | --- | --- |
| **GitHub Releases (Direct)** | Windows, macOS, Linux | ✅ Live Now | Permanent `/releases/latest/download/*` links above |
| **Arch `PKGBUILD` / `.pkg.tar.zst`** | Arch / Manjaro | ✅ Release Asset | Staged alongside each release |
| **WinGet** | Windows | 🟡 Template Ready | [`packaging/winget/`](packaging/winget/) |
| **Scoop** | Windows | 🟡 Template Ready | [`packaging/scoop/`](packaging/scoop/) |
| **Homebrew Cask** | macOS | 🟡 Template Ready | [`packaging/homebrew/`](packaging/homebrew/) |
| **Flatpak** | Linux | 🟡 Template Ready | [`packaging/flatpak/`](packaging/flatpak/) |
| **Snap** | Linux | 🟡 Template Ready | [`packaging/snap/`](packaging/snap/) |

<sub>Only live, published channels are advertised as direct installs above. Templates under <code>packaging/</code> are prepared for future store submissions.</sub>

</details>

<p align="right"><sub><a href="#shadhin">↑ Back to top</a></sub></p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="data/assets/divider-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="data/assets/divider-light.svg">
    <img src="data/assets/divider-dark.svg" alt="" width="100%">
  </picture>
</p>

## Contents

- [Why Shadhin?](#why-shadhin)
- [Downloads](#downloads)
- [Supported Platforms](#supported-platforms)
- [Quick Start](#quick-start)
- [Avro Phonetic Typing Guide](#avro-phonetic-typing-guide)
- [Fixed Layout Guides: Probhat & Jatiya](#fixed-layout-guides-probhat--jatiya)
- [Sylheti Phonetic (Syloti Nagri)](#sylheti-phonetic-syloti-nagri)
- [Offline Voice Dictation](#offline-voice-dictation)
- [Desktop Companion & Smart Tools](#desktop-companion--smart-tools)
- [Architecture](#architecture)
- [Build and Verification](#build-and-verification)
- [Privacy, Security & Guarantees](#privacy-security--guarantees)
- [Troubleshooting](#troubleshooting)
- [Roadmap, Community & Contributing](#roadmap-community--contributing)
- [License](#license)

---

## Supported Platforms

| Platform | Native Integration | Packages / Artifacts |
| --- | --- | --- |
| Debian / Ubuntu / Mint / Deepin | IBus, Fcitx5, Wayland | `.deb` |
| Fedora / RHEL / openSUSE / Mageia | IBus, Fcitx5, Wayland | `.rpm` |
| Arch / Manjaro / EndeavourOS | IBus, Fcitx5, Wayland | `.pkg.tar.zst`, `PKGBUILD` |
| Universal Linux | IBus, Fcitx5, Wayland + GUI | `.AppImage`, `.tar.gz` |
| Windows 10/11 | Unified TSF COM service (Win32 + UWP/AppContainer) | `.exe`, `.msi`, portable `.zip` |
| macOS 13+ | Universal Binary Input Method Kit (`@MainActor NSPanel`) | `.pkg`, `.dmg`, portable `.zip` |

> [!IMPORTANT]
> **GNOME Wayland note:** GNOME Mutter does not expose `zwp_input_method_v2` to external clients. On GNOME Wayland, X11, and XWayland, use [`platforms/linux-ibus`](platforms/linux-ibus/README.md) (or [`platforms/linux-fcitx5`](platforms/linux-fcitx5/README.md)). See [`platforms/linux-wayland`](platforms/linux-wayland/README.md) for wlroots/Sway/Hyprland/KWin.

---

## Quick Start

### Your First 60 Seconds

1. **Install** the package for your OS from [Downloads](#downloads).
2. **Select Shadhin** as your active input method (automatic on Windows install; enable in **System Settings → Keyboard → Input Sources** on macOS, or IBus/Fcitx5 on Linux).
3. **Press <kbd>F12</kbd>** — a subtle click-through toast confirms switching between **`EN` English Mode** and **`বা` বাংলা মোড**.
4. **Type** `amar sOnar bangla.` → `আমার সোনার বাংলা।`
5. **Press <kbd>F12</kbd>** again anytime to return cleanly to English pass-through.

> On a fresh configuration, Shadhin starts in **English pass-through mode** so shortcuts and logins work seamlessly right after boot.

### Keyboard Shortcuts

#### Global IME & Companion Controls

| Shortcut | Action |
| --- | --- |
| <kbd>F12</kbd> | Toggle between **English** and **বাংলা** mode (shows transient toast) |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>L</kbd> | Cycle enabled input layouts (`Phonetic` → `Probhat` → `Jatiya` → …) |
| <kbd>F7</kbd> / <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>V</kbd> | Start / stop offline voice dictation |
| <kbd>F8</kbd> | Show / hide the compact floating Top Bar |
| <kbd>F9</kbd> | Open the interactive Keyboard Layout Viewer |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>E</kbd> | Open the searchable Emoji Picker |

#### While Composing a Word

| Shortcut | Action |
| --- | --- |
| <kbd>Tab</kbd> / <kbd>Shift</kbd>+<kbd>Tab</kbd> | Cycle suggestions forward / backward |
| <kbd>↓</kbd> / <kbd>↑</kbd> | Highlight next / previous candidate |
| <kbd>Alt</kbd>+<kbd>1</kbd>–<kbd>9</kbd> | Commit candidate `#1`–`#9` immediately |
| <kbd>Space</kbd> / <kbd>Enter</kbd> | Commit highlighted word (`Space` also floats next-word suggestions) |
| <kbd>Esc</kbd> | Cancel active composition / dismiss standby popup |
| <kbd>Ctrl</kbd>+<kbd>Backspace</kbd> | Clear the entire raw word buffer in one stroke |
| `:` + letters | Open inline emoji search (e.g. `:smile`, `:bd`, `:heart`) |

### Coming from Avro, Bijoy, or Ridmik?

| Familiar Workflow | How Shadhin Handles It |
| --- | --- |
| **Avro Keyboard** | Full Avro Phonetic rules (`o`/`O`, `r`/`R`, `Z`, `,,`, `` ` ``, <code>t&#96;&#96;</code>, `38` shortcuts, `238` conjuncts) + interactive **Avro Guide** Learning Studio inside Settings |
| **Bijoy / ANSI** | Use **UniJoy** layout for familiar finger positions + built-in **Unicode NFC ↔ Legacy Bijoy ANSI** converter under **Settings → Tools** |
| **Ridmik Keyboard** | One-click **`১২`/`12`** numeral toggle right on the compact floating Top Bar + inline emoji hints without hijacking `#1` |
| **Custom Typing Feel** | Non-forcing `#1` literal protection by default; toggle typo auto-replace or literal-first mode in **Settings → Phonetic** |
| **Fast Switching** | Press <kbd>F12</kbd> for `EN ↔ বা` (click-through toast) and <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>L</kbd> to cycle layouts |

### All 7 Supported Unicode NFC Layouts

| Layout | Type | Best For |
| --- | --- | --- |
| **Avro Phonetic** *(default)* | Phonetic | English-to-Bangla typists & learners (`amar` → `আমার`) |
| **Probhat** | Fixed Unicode | Classic cross-platform touch typing |
| **National (Jatiya)** | Fixed Unicode | Bangladesh Computer Council (BCC) standard keyboards |
| **UniJoy (Unicode)** | Fixed Unicode | Users transitioning from Bijoy-style finger positions |
| **InScript (BIS)** | Fixed Unicode | Standard Indian / BIS layout users |
| **Munir Optima** | Fixed Unicode | Legacy typewriter-inspired layout users |
| **Bornona** | Fixed Unicode | Alphabetical beginner-friendly Bengali layout |

### Platform Install Commands

<details>
<summary><strong>Linux Package &amp; User-Local Install Commands</strong> (click to expand)</summary>

```bash
# Debian / Ubuntu
make deb
sudo apt install ./target/dist/shadhin-linux-x86_64.deb

# Fedora / RHEL
make rpm
sudo dnf install ./target/dist/shadhin-linux-x86_64.rpm

# Arch Linux
make arch-pkg
cd target/dist/arch-pkg && makepkg -si

# Universal AppImage & staged tarball
make appimage
make dist

# Non-root user-local Linux install & diagnostics
./scripts/install-linux.sh --yes
./scripts/install-linux.sh --doctor
./packaging/activation/linux-activate.sh --doctor
./scripts/shadhin-enable-input.sh --force   # re-apply IM registration if needed
make uninstall-user                         # remove user-local install
```

</details>

<details>
<summary><strong>Windows &amp; macOS Local Setup Commands</strong> (click to expand)</summary>

```powershell
# Windows (run from an elevated PowerShell prompt)
.\platforms\windows-tsf\scripts\install-tsf.ps1
# Portable ZIP activation / health check / uninstall:
powershell -ExecutionPolicy Bypass -File .\windows-activate.ps1 -Install
powershell -ExecutionPolicy Bypass -File .\windows-activate.ps1 -Doctor
powershell -ExecutionPolicy Bypass -File .\windows-activate.ps1 -Uninstall
```

```bash
# macOS 13+ Universal Binary (must run on a macOS host with Xcode Command Line Tools)
./platforms/macos-imk/scripts/build-macos-universal.sh
./platforms/macos-imk/scripts/package-macos-pkg.sh
swift test --package-path platforms/macos-imk
```

Enable **Shadhin** in **System Settings → Keyboard → Text Input → Edit** (macOS) to activate it under `/Library/Input Methods`.

</details>

---

## Avro Phonetic Typing Guide

Shadhin's default phonetic engine follows the **Avro Phonetic** specification (official reference manual included in this repo: [`Bangla Typing with Avro Phonetic.pdf`](Bangla%20Typing%20with%20Avro%20Phonetic.pdf)). Every rule below matches `core/bangla-core` directly—practice interactively inside **Settings → Avro Guide** (universal search, Live Try-It Bar, drills, and full 238-conjunct browser).

> [!IMPORTANT]
> **Case sensitivity matters on specific key pairs!**
> Remember these contrasts: `o`/`O`, `i`/`I`, `u`/`U`, `t`/`T`, `d`/`D`, `n`/`N`, `s`/`S`/`Sh`, `r`/`R`/`Rh`, `y`/`Y`, `j`/`J`, `Z`, and `Ng`/`NG`. All other uppercase letters normalize automatically to lowercase.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="data/assets/avro-keymap-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="data/assets/avro-keymap-light.svg">
    <img src="data/assets/avro-keymap-dark.svg" alt="Case-sensitive Avro Phonetic key contrast chart" width="100%">
  </picture>
</p>

### Step 1 — Your First 5 Words

| Type | Output | What You Just Learned |
| --- | :---: | --- |
| `ami` | `আমি` | Word-start `a` → `আ`, consonant + `i` → `ি` |
| `bangla` | `বাংলা` | Contextual `ng` becomes `ং` (`অনুস্বার`) |
| `amar sOnar bangla.` | `আমার সোনার বাংলা।` | Capital `O` gives `ো`; `.` gives Bengali `।` |
| `dhonnobad` | `ধন্যবাদ` | Smart dictionary normalizes casual Banglish cleanly |
| `bhalobasha` | `ভালোবাসা` | `bh` → `ভ`, `sh` → `শ`, plus inline `❤️` hint! |

### Step 2 — Vowels & Dependent Kars (`স্বরবর্ণ ও কার`)

At the start of a word or right after another vowel, a vowel emits its **independent letter** (`আ`, `ই`, …). Right after a consonant, it attaches as a **dependent kar** (`া`, `ি`, …). Add a backtick (`` ` ``) to **force the kar form anywhere** (or `` o` `` to suppress inherent `অ`/`ও`).

| Key(s) | Independent | Kar | Force Kar | Verified Example |
| --- | :---: | :---: | :---: | --- |
| `o` | `অ` | *(inherent)* | `` o` `` *(suppress)* | `omor` → `অমর` |
| `O` | `ও` | `ো` | `` O` `` | `Omor` → `ওমর`, `glOb` → `গ্লোব` |
| `a` | `আ` | `া` | `` a` `` | `amar` → `আমার` |
| `i` | `ই` | `ি` | `` i` `` | `din` → `দিন` |
| `I` / `ee` | `ঈ` | `ী` | `` I` `` / `` ee` `` | `nodi` / `nodI` → `নদী` |
| `u` / `oo` | `উ` | `ু` | `` u` `` / `` oo` `` | `suru` → `শুরু` |
| `U` | `ঊ` | `ূ` | `` U` `` | `dUr` → `দূর` |
| `rri` | `ঋ` | `ৃ` | `` rri` `` | `rri` → `ঋ`, `grriho` → `গৃহ`, `hrri` → `হৃ` |
| `e` | `এ` | `ে` | `` e` `` | `desh` → `দেশ` |
| `OI` | `ঐ` | `ৈ` | `` OI` `` | `bOIshakh` → `বৈশাখ` |
| `OU` | `ঔ` | `ৌ` | `` OU` `` | `nOUka` → `নৌকা` |

### Step 3 — Complete Consonant Grid (`ব্যঞ্জনবর্ণ`)

| Group | Mappings (`Key` → `Bangla`) |
| --- | --- |
| **Velar (`ক-বর্গ`)** | `k` / `q` → `ক` · `kh` → `খ` · `g` → `গ` · `gh` → `ঘ` · `Ng` → `ঙ` |
| **Palatal (`চ-বর্গ`)** | `c` → `চ` · `ch` / `chh` → `ছ` · `j` → `জ` · `jh` → `ঝ` · `NG` → `ঞ` |
| **Retroflex (`ট-বর্গ`)** | `T` → `ট` · `Th` → `ঠ` · `D` → `ড` · `Dh` → `ঢ` · `N` → `ণ` |
| **Dental (`ত-বর্গ`)** | `t` → `ত` · `th` → `থ` · `d` → `দ` · `dh` → `ধ` · `n` → `ন` |
| **Labial (`প-বর্গ`)** | `p` → `প` · `f` / `ph` → `ফ` · `b` → `ব` · `v` / `bh` → `ভ` · `m` → `ম` |
| **Approximants & Liquids** | `z` → `য` · `r` → `র` · `l` → `ল` · `y` → `য়` / `য` / `ইয়` *(contextual)* · `Y` → `য়` *(always unjoined)* · `w` → `ও` / `ওয়` / `ব` *(contextual)* |
| **Sibilants & Glottal** | `S` / `sh` → `শ` · `Sh` → `ষ` · `s` → `স` · `h` → `হ` |
| **Nukta & Special** | `R` → `ড়` · `Rh` → `ঢ়` · `J` → `জ়` *(toggleable in Settings → Phonetic)* · `Z` → `্য` *(forced জ-ফলা)* · `x` → `ক্স` |

### Step 4 — Special Signs, Digits & Punctuation

| Key(s) | Output | Purpose & Example |
| --- | :---: | --- |
| `` ` `` | *(join breaker)* | Stops auto-conjunct or kar merge: `` am`ra `` → `আমরা`, `` ek`Ta `` → `একটা`, `` sof`t`OyZar `` → `সফটওয়্যার` |
| `,,` | `্` | Explicit Hasanta (`হসন্ত`): `k,,S` → `ক্ষ`, `l,,f` → `ল্ফ`, `deb,,jani` → `দেব্জানি` |
| <code>t&#96;&#96;</code> | `ৎ` | Khanda-Ta (`খণ্ড ত`): <code>t&#96;&#96;</code> → `ৎ` *(single quote `t'` commits literal `ত'`)* |
| `^` | `ঁ` | Chandrabindu (`চন্দ্রবিন্দু`): `ca^d` → `চাঁদ` |
| `:` | `ঃ` | Visarga (`বিসর্গ`): `du:kh` → `দুঃখ` |
| `` :` `` | `:` | Literal ASCII colon |
| `.` | `।` | Bengali Dari (`দাঁড়ি`) |
| `..` or `` .` `` | `.` | Literal ASCII period |
| `...` | `…` | Ellipsis |
| `\|` | `.` | Period shortcut *(when `pipe_to_dot` is enabled)* |
| `$` | `৳` | Bangladeshi Taka symbol |
| `0`–`9` | `০`–`৯` / `0`–`9` | Instant one-click switch from the Top Bar **`১২`/`12`** SVG button |

### Step 5 — The 6 Golden Contextual Rules

| Pattern | How It Works | Verified Examples |
| --- | --- | --- |
| **`ng` vs `Ng` vs `NG`** | Contextual `ng` becomes `ং` (`অনুস্বার`) or nasal conjuncts (`ঙ্গ`/`ঙ্ক`/`ঙ্ঘ`); `Ng` is always `ঙ`; `NG` is always `ঞ`. | `bangla` → `বাংলা`, `rongin` → `রঙিন`, `bongo` → `বঙ্গ`, `jNG` → `জ্ঞ` |
| **`rr` (Reph) vs `r` (r-phala)** | `rr` places **Reph** (`র্`) before the consonant; single `r` after a consonant attaches **r-phala** (`্র`). | `orrko` → `অর্ক`, `arrtonad` → `আর্তনাদ`, `prithibi` → `পৃথিবী`, `krisok` → `কৃষক` |
| **`y` (contextual)** | Word-start `y` → `ইয়`; post-vowel `y` → `য়`; after a consonant → জ-ফলা (`্য`); after r-phala → `্র্য`. | `yahoo` → `ইয়াহু`, `somoy` → `সময়`, `priyo` → `প্রিয়`, `daridryo` → `দারিদ্র্য` |
| **`Z` (forced জ-ফলা)** | Forces `্য` anywhere. After standalone `র`, inserts **ZWJ (`U+200D`)** so shapers render `র‍্যা` instead of Reph; after r-phala (`ব্র্য`/`ট্র্য`), omits ZWJ. | `rZ` → `র‍্য`, `raZ` → `র‍্যা` (`র‍্যাব`), `brZanD` → `ব্র্যান্ড`, `prZakTis` → `প্র্যাকটিস` |
| **`aZ` (`অ্যা`)** | Word-start / post-break `aZ` → `অ্যা`; after `C + a` → reorders cleanly to `C + ্যা`. | `aZDmin` → `অ্যাডমিন`, `aZromeTik` → `অ্যারোমেটিক`, `bZa` → `ব্যা` |
| **`w` (contextual)** | Word-start `w` → `ও`; between vowels → `ওয়`; after a consonant → ব-ফলা (`্ব`). | `wajib` → `ওয়াজিব`, `khawa` → `খাওয়া`, `howa` → `হওয়া`, `bishwo` → `বিশ্ব` |

### Step 6 — Common Mistake vs. Pro Trick

| Goal | Common Trap | Pro Trick | Result |
| --- | --- | --- | :---: |
| Write `ওমর` instead of `অমর` | `omor` → `অমর` | Capital **`O`**: `Omor` | `ওমর` |
| Keep `আমরা` unjoined | `amra` can auto-join `ম্র` | Insert backtick: `` am`ra `` | `আমরা` |
| Write `র‍্যাব` (not Reph `র্য`) | `ryab` | Use forced **`Z`**: `raZb` | `র‍্যাব` |
| Keep `দেব্জানি` literal (not `দেবযানী`) | `debjani` (dict match) | Explicit hasanta: `deb,,jani` | `দেব্জানি` |
| Type `ৎ` (not `ত'`) | `t'` flushes `ত'` | Double backtick: <code>t&#96;&#96;</code> | `ৎ` |
| Keep `সন্নি` (not `সনি`) | Worrying typo auto-fix hijacks `#1` | Just press <kbd>Space</kbd>! Shadhin never forces typos over `#1` | `সন্নি` |

### Step 7 — Smart Non-Forcing Suggestions & Dynamic Snippets

Shadhin's ranking engine follows a strict **"Suggest, Never Force"** rule:

- **Literal `#1` protection:** When you type a word with no exact dictionary match—like `sonni`, `munni`, `rabbi`, `bappa`, `bnagla`, or `kemonn`—your literal phonetic output stays at **`#1`** and in the preedit (`1. সন্নি  2. সনি  3. শনি  4. সন্নিবেশিত`). Pressing <kbd>Space</kbd> commits **`সন্নি`**, while <kbd>2</kbd> or <kbd>Tab</kbd> picks a suggestion effortlessly.
- **No cross-word hijack:** Picking `সনি` while typing `soni` **never** bleeds into `sonni`; habit learning is keyed strictly to the exact `(Banglish → বাংলা)` pair in your local privacy-filtered cache (`learned_cache.bin`, `BNWC0003`).
- **Two clear typing modes** (in **Settings → Phonetic**):
  - **Literal-First / Suggest Only** *(default)*: Keeps 100% raw transliteration at `#1` (e.g. `সন্নি`, `ব্রিস্তি`, `মাসে`) with all dictionary and typo suggestions shown safely at `#2+` — pick with <kbd>Tab</kbd> or <kbd>2</kbd>–<kbd>9</kbd>.
  - **Smart Non-Forcing Dictionary Mode**: Optional mode that normalizes unknown phonetic spellings (`bristi` → `বৃষ্টি`, `debjani` → `দেবযানী`, `dhonnobad` → `ধন্যবাদ`) while keeping valid dictionary words, typos, and prefixes safe.
  - Optional opt-in toggle: **`Auto-replace literal typing with typo corrections (#1)`** (default **OFF**).
- **Dynamic AutoCorrect snippet placeholders:** Add these placeholders inside **Settings → AutoCorrect** templates (or click the 5 built-in one-click presets below, then press **Apply** / **OK**), then type the short Roman trigger (e.g. `tm` + <kbd>Space</kbd>) in Bangla mode — never type `{time}` directly. Local OS timezone is synced automatically across Windows, Linux, and macOS, and `{date_bn}` / `{time_bn}` preserve Bengali digits even under ASCII numeral mode:

| One-Click Preset | Template | Example Output |
| --- | --- | --- |
| `dt` | `{date}` | `2026-12-27` |
| `today` | `আজ {date_bn}` | `আজ ২৭ ডিসেম্বর ২০২৬` |
| `tm` | `{time}` | `15:50` *(Local Time)* |
| `tmbn` | `{time_bn}` | `১৫:৫০` *(Local Time)* |
| `yr` | `{year}` | `2026` |

### Step 8 — Productive Inflectional Suffix Synthesis (`58` Suffixes)

Even if a compound word is absent from the base lexicon, Shadhin recognizes **58 productive Bengali suffixes** and attaches them cleanly to dictionary or personal custom words (e.g. `user_words`):

| Category | Suffix Examples | Sample Input → Output |
| --- | --- | --- |
| **Plural & Case** | `-gulo`, `-guloteo`, `-guloke`, `-guli`, `-gula`, `-der`, `-derke` | `somossagulo` → `সমস্যাগুলো`, `bondhuderke` → `বন্ধুদেরকে` |
| **Classifiers** | `-ta`, `-ti`, `-take`, `-tike`, `-tar`, `-tir`, `-khana`, `-khani`, `-tuku`, `-jon` | `manushtake` → `মানুষটাকে`, `kothagulo` → `কথাগুলো` |
| **Case & Emphatics** | `-er`, `-eri`, `-ero`, `-ke`, `-keo`, `-te`, `-teo`, `-tei`, `-ra`, `-eo`, `-oi` | `desher` → `দেশের`, `bhashar` → `ভাষার` |
| **Derivational** | `-mulok`, `-jonok`, `-purno`, `-joggo`, `-shil`, `-badi`, `-heen`, `-bhabe` | `porikkhamulok` → `পরীক্ষামূলক` |

### Step 9 — Inline Emoji Shortcodes & Smart Suggestions (`204` Emojis)

- **Shortcode search:** Type `:` followed by English, Bengali, or Banglish keywords (e.g. `:smile`, `:bd`, `:heart`).
- **Context hints:** Relevant emojis surface gently at the end of the candidate bar (e.g. `ভালোবাসা` → `❤️`) without stealing `#1`.
- **Full picker:** Press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>E</kbd> (or click the Top Bar smile icon) for categorized search, recency ranking, and UTS-51 skin-tone selection.
- Toggle any emoji behavior independently under **Settings → Emoji & Suggest**.

---

### Complete Phonetic References & Practice Drills

<details>
<summary><strong>Complete 38 Built-In Irregular Shortcuts</strong> (click to expand)</summary>

These everyday spellings resolve automatically in **Smart Non-Forcing Dictionary Mode** (`core/bangla-core/src/phonetic/shortcuts.rs`):

<!-- AUTO:SHORTCUTS:START -->
| Roman Input | Bengali Output | Roman Input | Bengali Output | Roman Input | Bengali Output |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `accha` | `আচ্ছা` | `ashirbad` | `আশীর্বাদ` | `azrometik` | `অ্যারোমেটিক` |
| `bhalo` | `ভালো` / `ভাল` | `biggan` | `বিজ্ঞান` | `biggyan` | `বিজ্ঞান` |
| `byabohar` | `ব্যবহার` | `byakaran` | `ব্যাকরণ` | `byakoron` | `ব্যাকরণ` |
| `byakti` | `ব্যক্তি` | `byapar` | `ব্যাপার` | `chhara` | `ছাড়া` |
| `coudhuri` | `চৌধুরী` | `dukkho` | `দুঃখ` | `ekhon` | `এখন` |
| `gyan` | `জ্ঞান` | `gyani` | `জ্ঞানী` | `hoyto` | `হয়তো` |
| `kintu` | `কিন্তু` | `kono` | `কোনো` / `কোন` | `kotha` | `কথা` |
| `kothay` | `কোথায়` | `lokkhmi` | `লক্ষ্মী` | `mrittu` | `মৃত্যু` |
| `oboshshoi` | `অবশ্যই` | `obosshoi` | `অবশ্যই` | `onno` | `অন্য` |
| `porikkha` | `পরীক্ষা` | `rishi` | `ঋষি` | `rritu` | `ঋতু` |
| `sathe` | `সাথে` | `shathe` | `সাথে` | `shikkha` | `শিক্ষা` |
| `shongbidhan` | `সংবিধান` | `sir` | `স্যার` | `uddog` | `উদ্যোগ` |
| `udyog` | `উদ্যোগ` | `upodesh` | `উপদেশ` | — | — |
<!-- AUTO:SHORTCUTS:END -->

</details>

<details>
<summary><strong>Complete 238-Conjunct (যুক্তবর্ণ) Reference Table</strong> (click to expand)</summary>

Generated directly from `core/bangla-core/src/conjuncts.rs` covering the full Avro Phonetic reference manual (pp. 14–17):

<!-- AUTO:CONJUNCTS:START -->
| Conjunct | Breakdown | Phonetic Input | Examples |
| :---: | --- | --- | --- |
| `ক্ষ` | ক + ষ | `kkh` / `kSh` / `kx` | শিক্ষা, পরীক্ষা |
| `ক্ষ্ণ` | ক + ষ + ণ | `kkhN` / `kShN` | তীক্ষ্ণ |
| `ক্ষ্ম` | ক + ষ + ম | `kkhm` / `kShm` | লক্ষ্মী, সূক্ষ্ম |
| `জ্ঞ` | জ + ঞ | `gg` / `jNG` | বিজ্ঞান, জ্ঞান |
| `ঞ্জ` | ঞ + জ | `nj` / `NGj` | অঞ্জলি, গঞ্জ |
| `ঞ্চ` | ঞ + চ | `nc` / `NGc` | মঞ্চ, অঞ্চল |
| `ঞ্ছ` | ঞ + ছ | `nch` / `nchh` | বাঞ্ছা, লাঞ্ছনা |
| `ঞ্ঝ` | ঞ + ঝ | `njh` / `NGjh` | ঝঞ্ঝা |
| `ঙ্ক` | ঙ + ক | `nk` / `Ngk` | অঙ্ক, সংখ্যা |
| `ঙ্খ` | ঙ + খ | `ngkh` / `Ngkh` | শঙ্খ, সংখ্যা |
| `ঙ্গ` | ঙ + গ | `ngg` / `Ngg` | বঙ্গ, সঙ্গে |
| `ঙ্ঘ` | ঙ + ঘ | `nggh` / `Nggh` | সংঘ, লঙ্ঘন |
| `হ্ম` | হ + ম | `hm` | ব্রহ্ম, ব্রাহ্মণ |
| `হ্ণ` | হ + ণ | `hN` | অপরাহ্ণ |
| `হ্ন` | হ + ন | `hn` | চিহ্ন, মধ্যাহ্ন |
| `হৃ` | হ + ৃ | `hri` / `hrri` | হৃদয় |
| `হ্ল` | হ + ল | `hl` | আহ্লাদ |
| `হ্ব` | হ + ব | `hw` / `hb` | আহ্বান |
| `ক্ত` | ক + ত | `kt` | রক্ত, শক্ত |
| `ক্ট` | ক + ট | `kT` | ডক্টর, অক্টোবর |
| `ক্র` | ক + র-ফলা | `kr` | ক্রিকেট, চক্র |
| `ক্ল` | ক + ল | `kl` | ক্লাস, ক্লান্ত |
| `ক্ব` | ক + ব | `kw` / `kb` | পক্ব |
| `ক্ক` | ক + ক | `kk` | ধাক্কা, মক্কা |
| `ক্য` | ক + য-ফলা | `kZ` / `ky` | বাক্য, ঐক্য |
| `খ্র` | খ + র-ফলা | `khr` | খ্রিষ্টাব্দ |
| `খ্য` | খ + য-ফলা | `khZ` / `khy` | সংখ্যা, ব্যাখ্যা |
| `গ্র` | গ + র-ফলা | `gr` | গ্রাম, আগ্রহ |
| `গ্ল` | গ + ল | `gl` | গ্লাস, গ্লানি |
| `গ্ধ` | গ + ধ | `gdh` | মুগ্ধ, দগ্ধ |
| `গ্ন` | গ + ন | `gn` | অগ্নি, মগ্ন |
| `গ্ব` | গ + ব | `gw` / `gb` | দিগ্বিজয় |
| `ঘ্র` | ঘ + র-ফলা | `ghr` | শীঘ্র, ঘ্রাণ |
| `ঘ্ন` | ঘ + ন | `ghn` | বিঘ্ন |
| `চ্চ` | চ + চ | `cc` | উচ্চ, বাচ্চা |
| `চ্ছ` | চ + ছ | `cch` / `chchh` | আচ্ছা, ইচ্ছা |
| `চ্ছ্ব` | চ + ছ + ব | `cchw` | উচ্ছ্বাস |
| `জ্জ` | জ + জ | `jj` | লজ্জা, সজ্জা |
| `জ্ঝ` | জ + ঝ | `jjh` / `jhh` | কুজ্ঝটিকা |
| `জ্ব` | জ + ব | `jw` / `jb` | জ্বর, উজ্জ্বল |
| `জ্র` | জ + র-ফলা | `jr` | বজ্র |
| `ট্ট` | ট + ট | `TT` | চট্টগ্রাম |
| `ট্র` | ট + র-ফলা | `Tr` | ট্রেন, ট্রাক |
| `ড্ড` | ড + ড | `DD` | আড্ডা |
| `ড্র` | ড + র-ফলা | `Dr` | ড্রাইভ |
| `ণ্ট` | ণ + ট | `NT` | ঘণ্টা, বণ্টন |
| `ণ্ঠ` | ণ + ঠ | `NTh` | কণ্ঠ |
| `ণ্ড` | ণ + ড | `ND` | ঠান্ডা, কাণ্ড |
| `ণ্ণ` | ণ + ণ | `NN` / `Nn` | বিষয়ণ্ণ, বিপন্ন |
| `ত্ত` | ত + ত | `tt` | উত্তর, সত্তর |
| `ত্ত্ব` | ত + ত + ব | `ttw` / `ttb` | তত্ত্ব, গুরুত্ব |
| `ত্থ` | ত + থ | `tth` | উত্থান |
| `ত্ন` | ত + ন | `tn` | যত্ন, রত্ন |
| `ত্ম` | ত + ম | `tm` | আত্মা |
| `ত্র` | ত + র-ফলা | `tr` | পত্র, মাত্র |
| `ত্ব` | ত + ব | `tw` / `tb` | নেতৃত্ব, অস্তিত্ব |
| `ত্য` | ত + য-ফলা | `tZ` / `ty` | সত্য, নিত্য |
| `দ্দ` | দ + দ | `dd` | উদ্দেশ্য |
| `দ্ধ` | দ + ধ | `ddh` | যুদ্ধ, বুদ্ধি |
| `দ্ব` | দ + ব | `dw` / `db` | দ্বীপ, দ্বার |
| `দ্য` | দ + য-ফলা | `dZ` / `dy` | বিদ্যালয়, উদ্যোগ |
| `দ্র` | দ + র-ফলা | `dr` | দ্রুত, ভদ্র |
| `ধ্ন` | ধ + ন | `dhn` | বধ্ন |
| `ধ্য` | ধ + য-ফলা | `dhZ` / `dhy` | মধ্য, ধ্যান |
| `ধ্র` | ধ + র-ফলা | `dhr` | ধ্রুব |
| `ধ্ব` | ধ + ব | `dhw` / `dhb` | ধ্বনি, ধ্বংস |
| `ন্ত` | ন + ত | `nt` | কিন্তু, অন্ত |
| `ন্ত্র` | ন + ত + র-ফলা | `ntr` | মন্ত্র, যন্ত্র |
| `ন্থ` | ন + থ | `nth` | গ্রন্থ, পন্থা |
| `ন্দ` | ন + দ | `nd` | সুন্দর, আনন্দ |
| `ন্দ্র` | ন + দ + র-ফলা | `ndr` | চন্দ্র, কেন্দ্র |
| `ন্ধ` | ন + ধ | `ndh` | বন্ধু, অন্ধকার |
| `ন্ন` | ন + ন | `nn` | অন্ন, ভিন্ন |
| `ন্য` | ন + য-ফলা | `nZ` / `ny` | ধন্যবাদ, অন্য |
| `প্ট` | প + ট | `pT` | ক্যাপ্টেন |
| `প্ত` | প + ত | `pt` | সপ্তাহ, প্রাপ্ত |
| `প্ন` | প + ন | `pn` | স্বপ্ন |
| `প্প` | প + প | `pp` | থাপ্পড় |
| `প্র` | প + র-ফলা | `pr` | প্রথম, প্রকাশ |
| `প্ল` | প + ল | `pl` | প্লাস্টিক, বিপ্লব |
| `ফ্ল` | ফ + ল | `fl` / `phl` | ফ্ল্যাট |
| `ফ্র` | ফ + র-ফলা | `fr` / `phr` | ফ্রেন্ড, ফ্রি |
| `ব্জ` | ব + জ | `bj` | সবজি, কব্জি |
| `ব্দ` | ব + দ | `bd` | শব্দ, জব্দ |
| `ব্ধ` | ব + ধ | `bdh` | লব্ধ, স্তব্ধ |
| `ব্ব` | ব + ব | `bb` | নব্বই |
| `ব্র` | ব + র-ফলা | `br` | ব্রিটিশ, ব্রত |
| `ব্ল` | ব + ল | `bl` | ব্লগ, ব্লাউজ |
| `ব্য` | ব + য-ফলা | `bZ` / `by` | ব্যবহার, ব্যক্তি |
| `ভ্র` | ভ + র-ফলা | `bhr` / `vr` | ভ্রমণ, শুভ্র |
| `ম্প` | ম + প | `mp` | সম্পর্ক, কম্পিউটার |
| `ম্ফ` | ম + ফ | `mf` / `mph` | লম্ফ |
| `ম্ব` | ম + ব | `mb` | লম্বা, নম্বর |
| `ম্ভ` | ম + ভ | `mbh` / `mv` | সম্ভব, গম্ভীর |
| `ম্ম` | ম + ম | `mm` | সম্মান |
| `ম্র` | ম + র-ফলা | `mr` | নম্র, আম্র |
| `ম্ল` | ম + ল | `ml` | ম্লান, অম্ল |
| `ম্য` | ম + য-ফলা | `mZ` / `my` | ম্যাচ, রম্য |
| `র‍্য` | র + ZWJ + য-ফলা | `rZ` | র‍্যাব, র‍্যাঙ্ক |
| `র্` | রেফ (র + ্) | `rr` | কর্ম, বর্ণ, দুর্নীতি |
| `ল্ক` | ল + ক | `lk` | শুল্ক, কল্কা |
| `ল্প` | ল + প | `lp` | গল্প, অল্প |
| `ল্ল` | ল + ল | `ll` | আল্লাহ, উল্লাস |
| `শ্চ` | শ + চ | `shc` | নিশ্চয়, পশ্চিম |
| `শ্ছ` | শ + ছ | `shch` / `shchh` | শিরশ্ছেদ |
| `শ্ন` | শ + ন | `shn` | প্রশ্ন |
| `শ্ব` | শ + ব | `shw` / `sw` | বিশ্বাস, বিশ্ববিদ্যালয় |
| `শ্র` | শ + র-ফলা | `shr` | শ্রম, শ্রদ্ধা |
| `শ্ল` | শ + ল | `shl` | শ্লোক, অশ্লীল |
| `শ্য` | শ + য-ফলা | `shZ` / `shy` | অবশ্যই, দৃশ্য |
| `ষ্ক` | ষ + ক | `Shk` | আবিষ্কার, পরিষ্কার |
| `ষ্ট` | ষ + ট | `ShT` | বৃষ্টি, কষ্ট, মিষ্টি |
| `ষ্ঠ` | ষ + ঠ | `ShTh` | শ্রেষ্ঠ, অনুষ্ঠান |
| `ষ্ণ` | ষ + ণ | `ShN` | উষ্ণ, তৃষ্ণা, কৃষ্ণ |
| `ষ্প` | ষ + প | `Shp` | পুষ্প, বাষ্প |
| `ষ্ম` | ষ + ম | `Shm` | গ্রীষ্ম, উষ্ম |
| `স্ক` | স + ক | `sk` | স্কুল, পুরস্কার |
| `স্ট` | স + ট | `sT` | স্টেশন, পোস্ট |
| `স্ত` | স + ত | `st` | ব্যস্ত, প্রস্তাব |
| `স্ত্র` | স + ত + র-ফলা | `str` | অস্ত্র, স্ত্রী |
| `স্থ` | স + থ | `sth` | অবস্থা, স্বাস্থ্য |
| `স্ন` | স + ন | `sn` | স্নান, স্নেহ |
| `স্প` | স + প | `sp` | স্পষ্ট, স্পর্শ |
| `স্ফ` | স + ফ | `sf` / `sph` | বিস্ফোরণ |
| `স্ব` | স + ব | `sw` / `sb` | স্বাধীন, স্বপ্ন |
| `স্ম` | স + ম | `sm` | স্মৃতি, স্মরণ |
| `স্র` | স + র-ফলা | `sr` | স্রোত, সহস্র |
| `স্ল` | স + ল | `sl` | স্লোগান, ইসলাম |
| `স্য` | স + য-ফলা | `sZ` / `sy` | সমস্যা, স্যার |
| `ক্ত্র` | ক + ত + র-ফলা | `ktr` | বক্ত্র |
| `ক্ম` | ক + ম | `km` | রুক্মিণী |
| `ক্ষ্ব` | ক + ষ + ব | `kkhw` / `kxw` | ক্ষ্ব |
| `ক্ষ্য` | ক + ষ + য-ফলা | `kkhy` / `kxy` / `kkhZ` / `kxZ` | লক্ষ্য, সমীক্ষ্য |
| `ক্স` | ক + স | `ks` | বক্স, ট্যাক্স |
| `গ্ণ` | গ + ণ | `gN` | গ্ণ |
| `গ্ন্য` | গ + ন + য-ফলা | `gny` / `gnZ` | অগ্ন্যুৎপাত |
| `গ্ম` | গ + ম | `gm` | যুগ্ম, বাগ্মী |
| `গ্য` | গ + য-ফলা | `gy` / `gZ` | ভাগ্য, যোগ্য |
| `ঘ্য` | ঘ + য-ফলা | `ghy` / `ghZ` | শ্লাঘ্য |
| `ঙ্ক্য` | ঙ + ক + য-ফলা | `nky` / `Ngky` / `nkZ` / `NgkZ` | ঙ্ক্য |
| `ঙ্ক্ষ` | ঙ + ক + ষ | `Ngkkh` / `Ngkx` | আকাঙ্ক্ষা |
| `ঙ্গ্য` | ঙ + গ + য-ফলা | `Nggy` / `NggZ` | ব্যঙ্গ্য |
| `ঙ্ঘ্য` | ঙ + ঘ + য-ফলা | `Ngghy` / `NgghZ` | অলঙ্ঘ্য |
| `ঙ্ঘ্র` | ঙ + ঘ + র-ফলা | `Ngghr` | অঙ্ঘ্রি |
| `ঙ্ম` | ঙ + ম | `Ngm` | বাঙ্ময় |
| `চ্ছ্র` | চ + ছ + র-ফলা | `cchr` | উচ্ছ্রিত |
| `চ্ঞ` | চ + ঞ | `cNG` | যাচ্ঞা |
| `চ্য` | চ + য-ফলা | `cy` / `cZ` | প্রাচ্য, বাচ্য |
| `জ্জ্ব` | জ + জ + ব | `jjw` | উজ্জ্বল |
| `জ্য` | জ + য-ফলা | `jy` / `jZ` | রাজ্য, জ্যোতি |
| `ট্ব` | ট + ব | `Tw` | খট্বা |
| `ট্ম` | ট + ম | `Tm` | কুট্মল |
| `ট্য` | ট + য-ফলা | `Ty` / `TZ` | নাট্য, পাঠ্য |
| `ড্য` | ড + য-ফলা | `Dy` / `DZ` | জাড্য |
| `ঢ্য` | ঢ + য-ফলা | `Dhy` / `DhZ` | আঢ্য |
| `ঢ্র` | ঢ + র-ফলা | `Dhr` | ঢ্র |
| `ণ্ড্য` | ণ + ড + য-ফলা | `NDy` / `NDZ` | পাণ্ডিত্য |
| `ণ্ড্র` | ণ + ড + র-ফলা | `NDr` | পুণ্ড্র |
| `ণ্ঢ` | ণ + ঢ | `NDh` | ষণ্ঢ |
| `ণ্ব` | ণ + ব | `Nw` | স্থাবণ্ব |
| `ণ্ম` | ণ + ম | `Nm` | চিন্ময় |
| `ণ্য` | ণ + য-ফলা | `Ny` / `NZ` | পুণ্য, পণ্য |
| `ত্ম্য` | ত + ম + য-ফলা | `tmy` / `tmZ` | দৌরাত্ম্য |
| `থ্ব` | থ + ব | `thw` | পৃথ্বী |
| `থ্য` | থ + য-ফলা | `thy` / `thZ` | তথ্য, মিথ্যা |
| `থ্র` | থ + র-ফলা | `thr` | থ্রিলার |
| `দ্গ` | দ + গ | `dg` | উদ্গার, উদ্গীরণ |
| `দ্ঘ` | দ + ঘ | `dgh` | উদ্ঘাটন |
| `দ্দ্ব` | দ + দ + ব | `ddw` | তদ্দ্বারা |
| `দ্ভ` | দ + ভ | `dv` / `dbh` | অদ্ভুত, উদ্ভিদ |
| `দ্ম` | দ + ম | `dm` | পদ্মা, ছদ্ম |
| `ধ্ম` | ধ + ম | `dhm` | আধ্মাত |
| `ন্ট` | ন + ট | `nT` | পয়েন্ট, কমেন্ট |
| `ন্ঠ` | ন + ঠ | `nTh` | লন্ঠন |
| `ন্ড` | ন + ড | `nD` | বন্ধু, লন্ডন, অ্যান্ড |
| `ন্ত্ব` | ন + ত + ব | `ntw` | সান্ত্বনা |
| `ন্ত্য` | ন + ত + য-ফলা | `nty` / `ntZ` | অন্ত্য |
| `ন্দ্ব` | ন + দ + ব | `ndw` | দ্বন্দ্ব |
| `ন্দ্য` | ন + দ + য-ফলা | `ndy` / `ndZ` | অনিন্দ্য |
| `ন্ধ্য` | ন + ধ + য-ফলা | `ndhy` / `ndhZ` | সন্ধ্যা, বন্ধ্যা |
| `ন্ধ্র` | ন + ধ + র-ফলা | `ndhr` | রন্ধ্র |
| `ন্ব` | ন + ব | `nw` | অন্বয়, সমন্বয় |
| `ন্ম` | ন + ম | `nm` | জন্ম, উন্মাদ |
| `ন্স` | ন + স | `ns` | পেন্সিল, সাইন্স |
| `প্য` | প + য-ফলা | `py` / `pZ` | প্রাপ্য, রৌপ্য |
| `প্স` | প + স | `ps` | লিপ্সা, অপ্সরা |
| `ভ্য` | ভ + য-ফলা | `vy` / `vZ` / `bhy` / `bhZ` | সভ্য, অভ্যাস |
| `ভ্ল` | ভ + ল | `vl` / `bhl` | ভ্লগ |
| `ম্থ` | ম + থ | `mth` | ম্থ |
| `ম্ন` | ম + ন | `mn` | নিম্ন |
| `ম্প্র` | ম + প + র-ফলা | `mpr` | সম্প্রদায়, সম্প্রতি |
| `ম্ভ্র` | ম + ভ + র-ফলা | `mvr` / `mbhr` | সম্ভ্রান্ত |
| `য্য` | য + য-ফলা | `zy` / `zZ` | ন্যায্য, প্রযোজ্য |
| `র্ক` | রেফ + ক | `rrk` | তর্ক, অর্ক |
| `র্ক্য` | রেফ + ক + য-ফলা | `rrky` / `rrkZ` | তর্ক্য |
| `র্খ` | রেফ + খ | `rrkh` | মূর্খ |
| `র্খ্য` | রেফ + খ + য-ফলা | `rrkhy` / `rrkhZ` | র্খ্য |
| `র্গ` | রেফ + গ | `rrg` | বর্গ, দুর্গ, স্বর্গ |
| `ল্গ` | ল + গ | `lg` | ফাল্গুন, বল্গা |
| `ল্ট` | ল + ট | `lT` | উল্টো, বল্টু |
| `ল্ড` | ল + ড | `lD` | গোল্ড, হোল্ড |
| `ল্ধ` | ল + ধ | `ldh` | ল্ধ |
| `ল্ব` | ল + ব | `lb` / `lw` | বাল্ব, বিল্ব |
| `ল্ভ` | ল + ভ | `lv` / `lbh` | প্রগল্ভ |
| `ল্ম` | ল + ম | `lm` | গুল্ম, বাল্মীকি |
| `ল্য` | ল + য-ফলা | `ly` / `lZ` | মূল্য, তুল্য, কল্যাণ |
| `শ্ত` | শ + ত | `sht` / `St` | বশ্ত |
| `শ্ম` | শ + ম | `shm` / `Sm` | রশ্মি, কাশ্মীর |
| `ষ্ক্র` | ষ + ক + র-ফলা | `Shkr` | নিষ্ক্রিয়, দুষ্ক্রিয়া |
| `ষ্ট্য` | ষ + ট + য-ফলা | `ShTy` / `ShTZ` | বৈশিষ্ট্য |
| `ষ্ট্র` | ষ + ট + র-ফলা | `ShTr` | রাষ্ট্র, উষ্ট্র |
| `ষ্ঠ্য` | ষ + ঠ + য-ফলা | `ShThy` / `ShThZ` | ওষ্ঠ্য |
| `ষ্প্র` | ষ + প + র-ফলা | `Shpr` | নিষ্প্রভ, দুষ্প্রাপ্য |
| `ষ্ফ` | ষ + ফ | `Shph` / `Shf` | নিষ্ফল |
| `ষ্ব` | ষ + ব | `Shw` | ষ্ব |
| `স্ক্র` | স + ক + র-ফলা | `skr` | স্ক্রিন, স্ক্রিপ্ট |
| `স্ক্ল` | স + ক + ল | `skl` | স্ক্লেরা |
| `স্খ` | স + খ | `skh` | স্খলন |
| `স্ট্র` | স + ট + র-ফলা | `sTr` | স্ট্রোক, অস্ট্রেলিয়া |
| `স্ত্ব` | স + ত + ব | `stw` | স্ত্ব |
| `স্ত্য` | স + ত + য-ফলা | `sty` / `stZ` | অগস্ত্য |
| `স্থ্য` | স + থ + য-ফলা | `sthy` / `sthZ` | স্বাস্থ্য |
| `হ্য` | হ + য-ফলা | `hy` / `hZ` | সহ্য, ঐতিহ্য |
| `হ্র` | হ + র-ফলা | `hr` | হ্রদ, হ্রাস |
| `ব্র্য` | ব + র-ফলা + য-ফলা | `bry` / `brZ` | ব্র্যান্ড, ব্র্যাক |
| `ট্র্য` | ট + র-ফলা + য-ফলা | `Try` / `TrZ` | ট্র্যাক, ট্র্যাফিক |
| `গ্র্য` | গ + র-ফলা + য-ফলা | `gry` / `grZ` | গ্র্যান্ড, গ্র্যাজুয়েট |
| `দ্র্য` | দ + র-ফলা + য-ফলা | `dry` / `drZ` | দারিদ্র্য |
| `ত্র্য` | ত + র-ফলা + য-ফলা | `try` / `trZ` | বৈচিত্র্য |
| `ক্র্য` | ক + র-ফলা + য-ফলা | `kry` / `krZ` | ক্র্যাব, ডেমোক্র্যাটিক |
| `প্র্য` | প + র-ফলা + য-ফলা | `pry` / `prZ` | প্র্যাকটিস |
| `ছ্য` | ছ + য-ফলা | `chy` / `chZ` | ছ্যা, ছ্যাঁক |
| `চ্ছ্য` | চ + ছ + য-ফলা | `cchy` / `cchZ` | উচ্ছ্য |
| `ল্ফ` | ল + ফ | `l,,f` / `l,,ph` | উল্ফ, শেল্ফ |
| `জ্ঞ্য` | জ + ঞ + য-ফলা | `ggy` / `jNGy` | জ্ঞ্য |
| `জ্ঞ্ব` | জ + ঞ + ব | `ggw` / `jNGw` | জ্ঞ্ব |
| `চ্ঞ্য` | চ + ঞ + য-ফলা | `cNGy` / `cNGZ` | চ্ঞ্য |
| `ষ্ঠ্র` | ষ + ঠ + র-ফলা | `ShThr` | ষ্ঠ্র |
<!-- AUTO:CONJUNCTS:END -->

</details>

<details>
<summary><strong>Practice Drills: Beginner to Conjunct Master</strong> (click to expand)</summary>

Try typing these inside **Settings → Avro Guide** (Live Try-It Bar with green `✅ Matched!` badges) or any app with Shadhin active:

| Level | Roman Input | Expected Bengali | Skill Tested |
| :---: | --- | --- | --- |
| Beginner | `amar desh bangladesh.` | `আমার দেশ বাংলাদেশ।` | Basic vowels, `ng`, `sh`, dari |
| Beginner | `amar sOnar bangla.` | `আমার সোনার বাংলা।` | Capital `O` kar |
| Beginner | `tumi kemon acho?` | `তুমি কেমন আছো?` | Context verb agreement |
| Beginner | `apni kemon achen?` | `আপনি কেমন আছেন?` | Honorific agreement |
| Intermediate | `kaj ki suru korte pari.` | `কাজ কি শুরু করতে পারি।` | Dictionary normalization (`suru` → `শুরু`) |
| Intermediate | `amra protidin bangla likhi.` | `আমরা প্রতিদিন বাংলা লিখি।` | Multi-word typing & conjuncts |
| Intermediate | `bOIshakh dine nOUka calai.` | `বৈশাখ দিনে নৌকা চালাই।` | Diphthongs `OI` / `OU` |
| Advanced | `swadhinota O bishwobiddaloy shongskriti.` | `স্বাধীনতা ও বিশ্ববিদ্যালয় সংস্কৃতি।` | `O`, `w`, `shw`, multi-conjuncts |
| Advanced | `brZanD ebong prZakTis dorkar.` | `ব্র্যান্ড এবং প্র্যাকটিস দরকার।` | r-phala + `Z` (without ZWJ) |
| Master | `lokkhmi, byakti, debjani O deb,,jani.` | `লক্ষ্মী, ব্যক্তি, দেবযানী ও দেব্জানি।` | Triple conjunct, shortcuts, `O`, explicit `,,` |

</details>

<p align="right"><sub><a href="#shadhin">↑ Back to top</a></sub></p>

---

## Fixed Layout Guides: Probhat & Jatiya

Prefer fixed touch-typing positions instead of phonetic spelling? Shadhin ships **6 fixed Unicode NFC layouts** directly inside `core/bangla-core/src/layout/mod.rs`—every keystroke outputs clean Unicode NFC (`ড়`/`ঢ়`/`য়`, never legacy ANSI). Press <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>L</kbd> to cycle enabled layouts anytime, or open the interactive **Layout Viewer** from the Floating Top Bar / system tray to preview every Normal & Shift keycap live.

### Probhat vs. National (Jatiya) at a Glance

| Feature | Probhat | National (Jatiya) |
| --- | --- | --- |
| **Best for** | Cross-platform touch typing with direct vowel keys | Bangladesh Computer Council (BCC) standard keyboards |
| **Link / Hasanta (`্`)** | `/` | `g` |
| **Reph (`র্`) & Phalas (`্র` / `্য`)** | Composed via `r`+`/` or `/`+`r`/`Z` | Built-in single keys: `A` (`র্`), `z` (`্র`), `Z` (`্য`) |
| **Independent Vowels** | Dedicated keys (`A`, `v`, `I`, `E`, `U`, `W`, `V`, `y`, `Y`, `o`, `O`) | `F` (`অ`) + kars *(see tip below)* |
| **Dari (`।`) / Double Dari (`॥`)** | `.` (`।`) · `<code>&#124;</code>` (`॥`) | Shift `G` (`।`) |
| **ZWJ / ZWNJ / Taka (`৳`)** | `<code>&#96;</code>` (`ZWJ`) · `<code>&#92;</code>` (`ZWNJ`) · `$` (`৳`) | Digits `0`–`9` → `০`–`৯` |

> [!TIP]
> **Fixed Layout Settings (`Settings → Fixed Layouts`):**
>
> - **`modern_kar_reorder`** *(default `true`)*: Type consonants before kars in logical Unicode order (`k`+`i` → `কি`). Turn **`false`** for classic visual pre-base kar typing (`ি`, `ে`, `ৈ` typed immediately before a consonant swap into canonical NFC automatically).
> - **`fix_chandrabindu`** *(default `true`)*: When `modern_kar_reorder` is `false`, keeps `ঁ` properly ordered after a reordered pre-base kar.
> - **`bengali_numpad`** *(default `true`)*: Outputs Bengali digits `০`–`৯` while `NumeralMode::Bengali` is active (toggle anytime via the Top Bar **`১২`/`12`** button).
> - `fixed.auto_vowel_forming` and `fixed.old_style_reph` are persisted in `config.ini` for forward compatibility and are not yet applied to fixed-layout keystrokes in `engine/mod.rs`.

---

### Probhat Layout Guide

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="data/assets/probhat-keymap-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="data/assets/probhat-keymap-light.svg">
    <img src="data/assets/probhat-keymap-dark.svg" alt="Full 4-row Probhat Bengali keyboard layout diagram" width="100%">
  </picture>
</p>

#### Step 1 — Your First 5 Words (Probhat)

| Keys | Output | What You Just Learned |
| --- | :---: | --- |
| `vmi` | `আমি` | `v` → `আ`, `m` → `ম`, `i` → `ি` |
| `baLla` | `বাংলা` | Shift `L` emits `ং` (`অনুস্বার`) |
| `q[x` | `দেশ` | `q` → `দ`, `[` → `ে`, `x` → `শ` |
| `Bal]basa` | `ভালোবাসা` | Shift `B` → `ভ`, `]` → `ো` |
| `hTa*` | `হঠাৎ` | Shift `T` → `ঠ`, Shift `*` → `ৎ` |

#### Step 2 — Conjuncts (`যুক্তাক্ষর`), ZWJ/ZWNJ & Special Signs (Probhat)

| Goal | Keys | Output | Explanation |
| --- | --- | :---: | --- |
| Standard conjunct (`স্ব`) | `s/b` | `স্ব` | `/` inserts Hasanta (`্`) between consonants |
| Complex conjunct (`জ্ঞ`) | `j/&` | `জ্ঞ` | Shift `&` emits `ঞ` |
| Reph (`অর্ক`) | `Ar/k` | `অর্ক` | `r` + `/` + `k` renders Reph cleanly in Unicode |
| Explicit `র‍্যাব` (not Reph) | <code>r&#96;/Zab</code> | `র‍্যাব` | Backtick inserts `ZWJ` (`U+200D`) before `/`+`Z` |
| Prevent ligature join | <code>&#92;</code> | `ZWNJ` | Backslash inserts `ZWNJ` (`U+200C`) |
| Ri-kar (`ৃ`) / Chandrabindu (`ঁ`) | `<` / `>` | `ৃ` / `ঁ` | `k<S` → `কৃষ` · `ca>q` → `চাঁদ` |
| Visarga (`ঃ`) / Khanda-Ta (`ৎ`) | `H` / `*` | `ঃ` / `ৎ` | `quHK` → `দুঃখ` · `hTa*` → `হঠাৎ` |
| Dari (`।`) / Double Dari (`॥`) / Taka (`৳`) | `.` / <code>&#124;</code> / `$` | `।` / `॥` / `৳` | `$500` → `৳৫০০` |

<details>
<summary>Complete Probhat Key Reference (Auto-Generated from layout/mod.rs)</summary>

<!-- AUTO:PROBHAT_KEYMAP:START -->
| Row | Key | Normal | Shift Key | Shift | Notes |
| :--- | :---: | :---: | :---: | :---: | :--- |
| Row 0 (Numbers) | <code>&#96;</code> | `ZWJ` *(U+200D)* | — | — | Joiner (e.g. র‍্যাব) |
| Row 0 (Numbers) | `1` | `১` | — | — | Bengali digit |
| Row 0 (Numbers) | `2` | `২` | — | — | Bengali digit |
| Row 0 (Numbers) | `3` | `৩` | — | — | Bengali digit |
| Row 0 (Numbers) | `4` | `৪` | `$` | `৳` | Taka symbol, Bengali digit |
| Row 0 (Numbers) | `5` | `৫` | — | — | Bengali digit |
| Row 0 (Numbers) | `6` | `৬` | — | — | Bengali digit |
| Row 0 (Numbers) | `7` | `৭` | `&` | `ঞ` | Bengali digit |
| Row 0 (Numbers) | `8` | `৮` | `*` | `ৎ` | Bengali digit |
| Row 0 (Numbers) | `9` | `৯` | — | — | Bengali digit |
| Row 0 (Numbers) | `0` | `০` | — | — | Bengali digit |
| Row 1 (Top) | `q` | `দ` | `Q` | `ধ` | — |
| Row 1 (Top) | `w` | `ূ` | `W` | `ঊ` | — |
| Row 1 (Top) | `e` | `ী` | `E` | `ঈ` | — |
| Row 1 (Top) | `r` | `র` | `R` | `ড়` | — |
| Row 1 (Top) | `t` | `ট` | `T` | `ঠ` | — |
| Row 1 (Top) | `y` | `এ` | `Y` | `ঐ` | — |
| Row 1 (Top) | `u` | `ু` | `U` | `উ` | — |
| Row 1 (Top) | `i` | `ি` | `I` | `ই` | — |
| Row 1 (Top) | `o` | `ও` | `O` | `ঔ` | — |
| Row 1 (Top) | `p` | `প` | `P` | `ফ` | — |
| Row 1 (Top) | `[` | `ে` | `{` | `ৈ` | — |
| Row 1 (Top) | `]` | `ো` | `}` | `ৌ` | — |
| Row 1 (Top) | <code>&#92;</code> | `ZWNJ` *(U+200C)* | <code>&#124;</code> | `॥` | Non-joiner, Double Dari |
| Row 2 (Home) | `a` | `া` | `A` | `অ` | — |
| Row 2 (Home) | `s` | `স` | `S` | `ষ` | — |
| Row 2 (Home) | `d` | `ড` | `D` | `ঢ` | — |
| Row 2 (Home) | `f` | `ত` | `F` | `থ` | — |
| Row 2 (Home) | `g` | `গ` | `G` | `ঘ` | — |
| Row 2 (Home) | `h` | `হ` | `H` | `ঃ` | — |
| Row 2 (Home) | `j` | `জ` | `J` | `ঝ` | — |
| Row 2 (Home) | `k` | `ক` | `K` | `খ` | — |
| Row 2 (Home) | `l` | `ল` | `L` | `ং` | — |
| Row 3 (Bottom) | `z` | `য়` | `Z` | `য` | — |
| Row 3 (Bottom) | `x` | `শ` | `X` | `ঢ়` | — |
| Row 3 (Bottom) | `c` | `চ` | `C` | `ছ` | — |
| Row 3 (Bottom) | `v` | `আ` | `V` | `ঋ` | — |
| Row 3 (Bottom) | `b` | `ব` | `B` | `ভ` | — |
| Row 3 (Bottom) | `n` | `ন` | `N` | `ণ` | — |
| Row 3 (Bottom) | `m` | `ম` | `M` | `ঙ` | — |
| Row 3 (Bottom) | `,` | — | `<` | `ৃ` | — |
| Row 3 (Bottom) | `.` | `।` | `>` | `ঁ` | Bengali Dari |
| Row 3 (Bottom) | `/` | `্` *(Hasanta / Link)* | — | — | Conjunct linker |
<!-- AUTO:PROBHAT_KEYMAP:END -->

</details>

<details>
<summary>Probhat Practice Drills — Beginner to Master (Auto-Verified)</summary>

<!-- AUTO:PROBHAT_DRILLS:START -->
| Level | Exact Key Sequence | Expected Output | Skill Practiced |
| :---: | --- | :---: | --- |
| Beginner | `vmi` | `আমি` | Independent `v` (`আ`) + `m` + `i` (`ি`) |
| Beginner | `baLlaq[x` | `বাংলাদেশ` | `L` (`ং`), `[` (`ে`), `x` (`শ`) |
| Beginner | `vmar s]nar baLla.` | `আমার সোনার বাংলা।` | `]` (`ো`) + `.` (`।`) |
| Intermediate | `Bal]basa` | `ভালোবাসা` | Shift `B` (`ভ`) + `]` (`ো`) |
| Intermediate | `s/baQenfa` | `স্বাধীনতা` | Conjunct `s/b` (`স্ব`), `Q` (`ধ`), `e` (`ী`) |
| Intermediate | `ca>q quHK hTa*` | `চাঁদ দুঃখ হঠাৎ` | `>` (`ঁ`), `H` (`ঃ`), `*` (`ৎ`) |
| Advanced | `bij/&an` | `বিজ্ঞান` | Conjunct `j/&` (`জ্ঞ`) using Shift `&` (`ঞ`) |
| Advanced | `bix/bbiq/Zalz` | `বিশ্ববিদ্যালয়` | Multiple conjuncts + `Z` (`য`) vs `z` (`য়`) |
| Master | <code>r&#96;/Zab $500</code> | `র‍্যাব ৳৫০০` | ZWJ (<code>&#96;</code>) for `র‍্য` + Taka `$` + digits |
<!-- AUTO:PROBHAT_DRILLS:END -->

</details>

---

### National (Jatiya) Layout Guide

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="data/assets/jatiya-keymap-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="data/assets/jatiya-keymap-light.svg">
    <img src="data/assets/jatiya-keymap-dark.svg" alt="Full 4-row National Jatiya Bengali keyboard layout diagram" width="100%">
  </picture>
</p>

#### Step 1 — Your First 5 Words (Jatiya)

| Keys | Output | What You Just Learned |
| --- | :---: | --- |
| `hfqVf` | `বাংলা` | `h` → `ব`, `f` → `া`, `q` → `ং`, `V` → `ল` |
| `lcM` | `দেশ` | `l` → `দ`, `c` → `ে`, `M` → `শ` |
| `nxbfv` | `সোনার` | `n` → `স`, `x` → `ো`, `b` → `ন`, `v` → `র` |
| `HfVxhfnf` | `ভালোবাসা` | Shift `H` → `ভ`, `V` → `ল`, `x` → `ো` |
| `hfqVflcMG` | `বাংলাদেশ।` | Shift `G` emits Bengali Dari (`।`) |

#### Step 2 — Link Key (`g`), Built-in Phalas (`z`/`Z`/`A`) & Kar Cluster (Jatiya)

| Category | Key(s) | Output | Quick Example |
| --- | :---: | :---: | --- |
| **Hasanta / Link** | `g` | `্` | `ngh` → `স্ব` · `hdugIfb` → `বিজ্ঞান` |
| **Built-in Reph** | `A` | `র্` | `jAm` → `কর্ম` *(logical order before consonant)* |
| **Built-in r-phala** | `z` | `্র` | `rzZ` → `প্র্য` (`rzZfjtdn` → `প্র্যাকটিস`) |
| **Built-in y-phala** | `Z` | `্য` | `hZf` → `ব্যা` |
| **Kars (`কার`)** | `f` `d` `D` `s` `S` `a` `c` `C` `x` `X` | `া` `ি` `ী` `ু` `ূ` `ৃ` `ে` `ৈ` `ো` `ৌ` | `raKdhD` → `পৃথিবী` |
| **Independent `অ` & Dari** | `F` / `G` | `অ` / `।` | `FQgj` → `অঙ্ক` |

> [!NOTE]
> **Vowel & UniJoy Tip:** In `jatiya_map`, `F` maps to `অ` and `f/d/D/s/S/a/c/C/x/X` map to dependent kars directly (so typing `Ff` outputs `অা`, two codepoints, while `fixed.auto_vowel_forming` is not yet active for fixed layouts). For single-key independent vowels (`আ`, `ই`, `ঈ`, `উ`, `ঊ`, `এ`, `ও`), try **Probhat** or **Avro Phonetic**. Coming from **Bijoy**? Try Shadhin's **UniJoy (Unicode)** layout—it shares the exact same letter/kar positions as Jatiya and adds `&` (`ঁ`), `:` (`ঃ`), <code>&#124;</code> (`ৎ`), and `$` (`৳`).

<details>
<summary>Complete National (Jatiya) Key Reference (Auto-Generated from layout/mod.rs)</summary>

<!-- AUTO:JATIYA_KEYMAP:START -->
| Row | Key | Normal | Shift Key | Shift | Notes |
| :--- | :---: | :---: | :---: | :---: | :--- |
| Row 0 (Numbers) | `1` | `১` | — | — | Bengali digit |
| Row 0 (Numbers) | `2` | `২` | — | — | Bengali digit |
| Row 0 (Numbers) | `3` | `৩` | — | — | Bengali digit |
| Row 0 (Numbers) | `4` | `৪` | — | — | Bengali digit |
| Row 0 (Numbers) | `5` | `৫` | — | — | Bengali digit |
| Row 0 (Numbers) | `6` | `৬` | — | — | Bengali digit |
| Row 0 (Numbers) | `7` | `৭` | — | — | Bengali digit |
| Row 0 (Numbers) | `8` | `৮` | — | — | Bengali digit |
| Row 0 (Numbers) | `9` | `৯` | — | — | Bengali digit |
| Row 0 (Numbers) | `0` | `০` | — | — | Bengali digit |
| Row 1 (Top) | `q` | `ং` | `Q` | `ঙ` | — |
| Row 1 (Top) | `w` | `য` | `W` | `য়` | — |
| Row 1 (Top) | `e` | `ড` | `E` | `ঢ` | — |
| Row 1 (Top) | `r` | `প` | `R` | `ফ` | — |
| Row 1 (Top) | `t` | `ট` | `T` | `ঠ` | — |
| Row 1 (Top) | `y` | `চ` | `Y` | `ছ` | — |
| Row 1 (Top) | `u` | `জ` | `U` | `ঝ` | — |
| Row 1 (Top) | `i` | `হ` | `I` | `ঞ` | — |
| Row 1 (Top) | `o` | `গ` | `O` | `ঘ` | — |
| Row 1 (Top) | `p` | `ড়` | `P` | `ঢ়` | — |
| Row 2 (Home) | `a` | `ৃ` | `A` | `র্` *(Reph)* | Built-in Reph |
| Row 2 (Home) | `s` | `ু` | `S` | `ূ` | — |
| Row 2 (Home) | `d` | `ি` | `D` | `ী` | — |
| Row 2 (Home) | `f` | `া` | `F` | `অ` | — |
| Row 2 (Home) | `g` | `্` *(Hasanta / Link)* | `G` | `।` | Conjunct linker, Bengali Dari |
| Row 2 (Home) | `h` | `ব` | `H` | `ভ` | — |
| Row 2 (Home) | `j` | `ক` | `J` | `খ` | — |
| Row 2 (Home) | `k` | `ত` | `K` | `থ` | — |
| Row 2 (Home) | `l` | `দ` | `L` | `ধ` | — |
| Row 3 (Bottom) | `z` | `্র` *(r-phala)* | `Z` | `্য` *(y-phala)* | Built-in r-phala, Built-in y-phala |
| Row 3 (Bottom) | `x` | `ো` | `X` | `ৌ` | — |
| Row 3 (Bottom) | `c` | `ে` | `C` | `ৈ` | — |
| Row 3 (Bottom) | `v` | `র` | `V` | `ল` | — |
| Row 3 (Bottom) | `b` | `ন` | `B` | `ণ` | — |
| Row 3 (Bottom) | `n` | `স` | `N` | `ষ` | — |
| Row 3 (Bottom) | `m` | `ম` | `M` | `শ` | — |
<!-- AUTO:JATIYA_KEYMAP:END -->

</details>

<details>
<summary>National (Jatiya) Practice Drills — Beginner to Master (Auto-Verified)</summary>

<!-- AUTO:JATIYA_DRILLS:START -->
| Level | Exact Key Sequence | Expected Output | Skill Practiced |
| :---: | --- | :---: | --- |
| Beginner | `hfqVf` | `বাংলা` | `h` (`ব`), `f` (`া`), `q` (`ং`), `V` (`ল`) |
| Beginner | `lcM` | `দেশ` | `l` (`দ`), `c` (`ে`), `M` (`শ`) |
| Beginner | `nxbfv` | `সোনার` | `n` (`স`), `x` (`ো`), `b` (`ন`), `v` (`র`) |
| Intermediate | `HfVxhfnf` | `ভালোবাসা` | Shift `H` (`ভ`), `V` (`ল`), `x` (`ো`) |
| Intermediate | `hfqVflcMG` | `বাংলাদেশ।` | Shift `G` emits Bengali Dari (`।`) |
| Intermediate | `nghfLDbkf` | `স্বাধীনতা` | Link key `g` (`্`) builds `স্ব`, Shift `D` (`ী`) |
| Advanced | `hdugIfb` | `বিজ্ঞান` | Link `g` + Shift `I` (`ঞ`) builds `জ্ঞ` |
| Advanced | `rzZfjtdn` | `প্র্যাকটিস` | Built-in `z` (`্র`) + `Z` (`্য`) phalas |
| Master | `raKdhD FQgj jAm` | `পৃথিবী অঙ্ক কর্ম` | `a` (`ৃ`), `Q` (`ঙ`), and built-in `A` (`র্` Reph) |
<!-- AUTO:JATIYA_DRILLS:END -->

</details>

<p align="right"><sub><a href="#shadhin">↑ Back to top</a></sub></p>

---

## Sylheti Phonetic (Syloti Nagri)

Shadhin includes an Avro-aligned **Sylheti Phonetic** (`ꠍꠤꠟꠐꠤ ꠘꠣꠉꠞꠤ`, Unicode `U+A800..=U+A82C`) layout backed by a converted **95,355-entry** offline `SYFST001` dictionary (`data/syloti_seed.fst`, built from `data/bn_words.tsv` + clean-room `data/syloti_core_words.tsv`). If you already know **Avro Phonetic**, you can start writing Syloti Nagri in under two minutes—enable **Sylheti Phonetic** in **Settings → General**, switch directly from the Top Bar / System Tray, or cycle with <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>L</kbd>.

> [!IMPORTANT]
> **Key differences from Avro Phonetic to learn first:**
>
> - **Lowercase `o` is silent/inherent after a consonant** (`chiloTi` → `ꠌꠤꠟꠐꠤ`); use **capital `O`** to write explicit `ꠧ` (`chilOTi` → `ꠌꠤꠟꠧꠐꠤ`, `sOnar` → `ꠡꠧꠘꠣꠞ`).
> - **`s` / `sh` / `S` default to `ꠡ`**, with authentic **`ꠍ`** offered at `#2+` when in the dictionary (`siloTi` → `1. ꠡꠤꠟꠐꠤ`, `2. ꠍꠤꠟꠐꠤ`). Type **`C`** or **`chh`** to emit `ꠍ` directly (`CiloTi` → `ꠍꠤꠟꠐꠤ`).
> - **Backtick (<code>&#96;</code>) after a consonant inserts pure killer `꠬` (`U+A82C`)** instead of Avro's invisible break (<code>k&#96;</code> → `ꠇ꠬`, <code>t&#96;&#96;</code> → `ꠔ꠬`).
> - **Case sensitivity matters** on `o`/`O`, `k`/`K`, `q`/`Q`, `g`/`G`, `c`/`C`, `j`/`J`, `z`/`Z`, `t`/`T`, `d`/`D`, `p`/`P`, `b`/`B`, and `r`/`R`. All other uppercase letters behave identically to lowercase.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="data/assets/sylheti-keymap-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="data/assets/sylheti-keymap-light.svg">
    <img src="data/assets/sylheti-keymap-dark.svg" alt="Full 4-row Sylheti Phonetic (Syloti Nagri) QWERTY key guide diagram" width="100%">
  </picture>
</p>

### Sylheti Phonetic vs. Avro Phonetic at a Glance

| Feature | Avro Phonetic (Bengali) | Sylheti Phonetic (Syloti Nagri) |
| --- | --- | --- |
| **Unicode block** | `U+0980..=U+09FF` | `U+A800..=U+A82C` *(plus `০–৯` / `0–9` & `U+A830..=U+A839`)* |
| **Offline dictionary** | `99,535` words (`bn_seed.fst`) | `95,355` words (`syloti_seed.fst` + core Sylheti terms) |
| **Joining Hasanta** | `,,` → `্` (`U+09CD`) | Auto between consonants or `,,` → `꠆` (`U+A806`) |
| **Pure vowel killer / break** | <code>&#96;</code> (invisible break) · <code>t&#96;&#96;</code> → `ৎ` | <code>&#96;</code> → `꠬` (`U+A82C`) · <code>t&#96;&#96;</code> → `ꠔ꠬` |
| **Sibilants (`s` / `sh` / `S`)** | `s` → `স`, `S`/`sh` → `শ`, `Sh` → `ষ` | `s`/`sh`/`S`/`Sh`/`shh` → `ꠡ` *(with `ꠍ` `#2+` alternates)* |
| **Diphthongs (`OI` / `OU`)** | `ঐ`/`ৈ` and `ঔ`/`ৌ` | `oi`/`OI` → `ꠂ` (`U+A802`) · `ou`/`OU` → `ꠧꠃ` |
| **Digits & historic marks** | `০`–`৯` / `0`–`9` | `০`–`৯` / `0`–`9` + `#2+` fraction hints (`1/2` → `꠱`) |
| **Layout Viewer (`F9`)** | 238 Bengali conjuncts & cheatsheet | **63** Syloti conjuncts + 14 Indic/Poetry mark buttons |

### Step 1 — Your First 6 Syloti Words

| Type | Output | What You Just Learned |
| --- | :---: | --- |
| `ami` | `ꠀꠝꠤ` | Word-start `a` → `ꠀ`, consonant + `i` → `ꠤ` |
| `bangla` | `ꠛꠣꠋꠟꠣ` | Contextual `ng` becomes `ꠋ` (`U+A80B` Anusvara) |
| `chiloTi` | `ꠌꠤꠟꠐꠤ` | Lowercase `o` is inherent (no `ꠧ` emitted) |
| `chilOTi` | `ꠌꠤꠟꠧꠐꠤ` | Capital **`O`** forces explicit `ꠧ` (`U+A827`) |
| `CiloTi` | `ꠍꠤꠟꠐꠤ` | Capital **`C`** (or `chh`) emits authentic `ꠍ` directly |
| `amar sOnar bangla.` | `ꠀꠝꠣꠞ ꠡꠧꠘꠣꠞ ꠛꠣꠋꠟꠣ।` | `O` → `ꠧ` and `.` → Dari (`।`) |

### Step 2 — Vowels, Matras & Diphthongs

At the start of a word or right after another vowel, a vowel key produces its **independent letter** (`ꠀ`, `ꠁ`, `ꠃ`, `ꠄ`, `ꠅ`). Immediately after a consonant, it attaches as a **dependent matra** (`ꠣ`, `ꠤ`, `ꠥ`, `ꠦ`, `ꠧ`).

| Key(s) | Independent | After Consonant | Verified Example |
| --- | :---: | :---: | --- |
| `a` / `A` / `aa` | `ꠀ` | `ꠣ` (`U+A823`) | `amar` → `ꠀꠝꠣꠞ` |
| `i` / `I` / `ee` / `ii` | `ꠁ` | `ꠤ` (`U+A824`) | `din` → `ꠖꠤꠘ`, `nodi` → `ꠘꠖꠤ` |
| `u` / `U` / `oo` / `uu` | `ꠃ` | `ꠥ` (`U+A825`) | `kintu` → `ꠇꠤꠘ꠆ꠔꠥ` |
| `e` / `E` | `ꠄ` | `ꠦ` (`U+A826`) | `desh` → `ꠖꠦꠡ` |
| `o` | `ꠅ` | *(inherent — omitted)* | `koto` → `ꠇꠔ`, `chiloTi` → `ꠌꠤꠟꠐꠤ` |
| `O` | `ꠅ` | `ꠧ` (`U+A827`) | `sOnar` → `ꠡꠧꠘꠣꠞ`, `chilOTi` → `ꠌꠤꠟꠧꠐꠤ` |
| `oi` / `OI` | `ꠅꠁ` | `ꠂ` (`U+A802` Dvisvara) | `kOI` → `ꠇꠂ`, `bOIshakh` → `ꠛꠂꠡꠣꠈ` |
| `ou` / `OU` | `ꠅꠃ` | `ꠧꠃ` | `nOUka` → `ꠘꠧꠃꠇꠣ`, `OU` → `ꠅꠃ` |
| `rri` | `ꠞꠤ` | `꠆ꠞꠤ` | `krri` → `ꠇ꠆ꠞꠤ` |

### Step 3 — Complete Consonant Grid & Contextual Keys

Syloti Nagri merges aspirated/sibilant/nasal distinctions from Bengali into a compact alphabet while keeping familiar Avro keystrokes:

| Group | Mappings (`Key` → `Syloti Nagri`) |
| --- | --- |
| **Velar** | `k` / `q` → `ꠇ` · `K` / `Q` / `kh` → `ꠈ` · `g` → `ꠉ` · `G` / `gh` → `ꠊ` · `ng` / `Ng` / `NG` → `ꠋ` |
| **Palatal** | `c` / `ch` → `ꠌ` · `C` / `chh` / `Chh` → `ꠍ` · `j` / `z` → `ꠎ` · `J` / `jh` → `ꠏ` |
| **Retroflex** | `T` → `ꠐ` · `Th` / `TTh` → `ꠑ` · `D` → `ꠒ` · `Dh` / `DDh` → `ꠓ` · `N` → `ꠘ` |
| **Dental** | `t` → `ꠔ` · `th` / `tth` → `ꠕ` · `d` → `ꠖ` · `dh` → `ꠗ` · `n` → `ꠘ` |
| **Labial** | `p` → `ꠙ` · `P` / `f` / `F` / `ph` → `ꠚ` · `b` → `ꠛ` · `B` / `v` / `V` / `bh` → `ꠜ` · `m` / `M` → `ꠝ` |
| **Liquids & Sibilants** | `r` → `ꠞ` · `l` / `L` → `ꠟ` · `R` / `Rh` → `ꠠ` · `s` / `S` / `sh` / `Sh` / `shh` → `ꠡ` · `h` / `H` → `ꠢ` |
| **Contextual `w` / `y` / `Z`** | `w`/`W`: start → `ꠅ`, after consonant → `꠆ꠛ`, else → `ꠛ` · `y`/`Y`: start → `ꠎ`, after consonant → `꠆ꠎ`, else → `ꠄ` · `Z`: forced jophola (`꠆ꠎ`) |
| **Digraph Clusters** | `kkh` → `ꠇ꠆ꠇ` · `x`/`X` → `ꠇ꠆ꠡ` · `jNG` → `ꠉ꠆ꠉ` · `chch` → `ꠌ꠆ꠌ` · `chchh` → `ꠌ꠆ꠍ` · `ddh` → `ꠖ꠆ꠗ` · `ngg` → `ꠋꠉ` · `ngk` → `ꠋꠇ` |

> [!TIP]
> **How `s` ↔ `ꠍ` alternates work:** Typing `siloTi` always shows raw **`ꠡꠤꠟꠐꠤ`** at `#1` in the default **Literal-First** mode, while the core Sylheti dictionary supplies authentic **`ꠍꠤꠟꠐꠤ`** right at `#2+` (press <kbd>Tab</kbd> or <kbd>2</kbd> to pick it). Prefer `ꠍꠤꠟꠐꠤ` automatically at `#1`? Switch to **Smart Dictionary** mode in **Settings → Phonetic**, or type `CiloTi` / `chhiloTi`.

### Step 4 — Conjuncts (`Juktakhor`), Joining `꠆` & Pure Killer `꠬`

Syloti Nagri has **two distinct virama marks**, and Shadhin handles both cleanly:

| Mechanism | Key(s) | Unicode | Behavior & Verified Example |
| --- | :---: | :---: | --- |
| **Auto-conjunct** | Adjacent consonants | `꠆` (`U+A806`) | Joins automatically: `kto` → `ꠇ꠆ꠔ`, `rlo` → `ꠞ꠆ꠟ` *(historic `rl`)*, `swadhin` → `ꠡ꠆ꠛꠣꠗꠤꠘ` |
| **Separate syllables** | Lowercase `o` | *(none)* | Suppresses conjunct without emitting `ꠧ`: `koto` → `ꠇꠔ`, `koro` → `ꠇꠞ` |
| **Manual joining Hasanta** | `,,` | `꠆` (`U+A806`) | Forces joining virama explicitly: `k,,t` → `ꠇ꠆ꠔ` |
| **Pure vowel killer** | <code>&#96;</code> | `꠬` (`U+A82C`) | Non-joining killer after a consonant: <code>k&#96;</code> → `ꠇ꠬` · <code>t&#96;&#96;</code> → `ꠔ꠬` *(like `ৎ`)* |
| **Reph (`rr`)** | `rr` *(before consonant)* | `ꠞ꠆` | Explicit Reph: `arrko` → `ꠀꠞ꠆ꠇ`, `barta` → `ꠛꠣꠞ꠆ꠔꠣ` *(before a vowel, `rr` stays `r`+`r`)* |

Browse and click all **63 verified conjuncts** anytime inside **Layout Viewer (<kbd>F9</kbd>)**, or expand the auto-verified table below.

### Step 5 — Numerals, Indic Number Forms, Poetry Marks & Punctuation

- **Digits (`০–৯` / `0–9`):** Unicode 16/17 has **not** yet encoded native Syloti Nagri digits (draft proposals are still unallocated). Rather than emitting fake Private Use Area characters that break copy-paste, `0–9` emit Bengali digits **`০–৯` (`U+09E6..=U+09EF`)** in Bengali Numeral Mode or ASCII **`0–9`** when toggled via the Top Bar **`১২`/`12`** button.

#### Punctuation & Currency

| Key(s) | Output | Notes |
| --- | :---: | --- |
| `.` | `।` | Bengali Dari *(used in modern Syloti Nagri prose)* |
| <code>.&#96;</code> | `.` | Literal ASCII period |
| `...` | `…` | Ellipsis |
| <code>&#124;</code> | `.` *(default)* / `꠨` | Emits ASCII `.` when `pipe_to_dot = true` *(default)*; turn `pipe_to_dot` **off** for Poetry Mark 1 (`꠨`, `U+A828`) |
| <code>&#124;&#124;</code> | `꠩` | Poetry Mark 2 (`U+A829`) — works even while `pipe_to_dot = true` |
| `$` | `৳` | Bangladeshi Taka symbol (`$2026` → `৳২০২৬`) |

- **Common Indic Number Forms (`U+A830..=U+A839`) & Poetry Marks (`U+A828..=U+A82B`):**
  - Type **`1/4`**, **`1/2`**, **`3/4`**, **`1/16`**, **`1/8`**, or **`3/16`** to receive **`꠰`**, **`꠱`**, **`꠲`**, **`꠳`**, **`꠴`**, or **`꠵`** safely at **`#2+`** (never hijacking normal math at `#1`).
  - All 10 Indic Number Forms (`꠰ ¼`, `꠱ ½`, `꠲ ¾`, `꠳ ¹⁄₁₆`, `꠴ ⅛`, `꠵ ³⁄₁₆`, `꠶ qtr`, `꠷ ph`, `꠸ ₹`, `꠹ qty`) and all 4 Poetry Marks (`꠨`, `꠩`, `꠪`, `꠫`) are also available as one-click buttons in **Layout Viewer (<kbd>F9</kbd>)**.

> [!NOTE]
> **Font rendering note:** `Noto Sans Syloti Nagri` (`67 KB`, `SIL OFL 1.1`) covers every assigned Syloti Nagri letter, matra, virama, and poetry mark in `U+A800..=U+A82C`. Historic Common Indic Number Forms (`U+A830..=U+A839`) rely on OS fallback fonts if installed on your system.

### Step 6 — Common Trap vs. Pro Trick

| Goal | Common Trap | Pro Trick | Result |
| --- | --- | --- | :---: |
| Write `ꠌꠤꠟꠧꠐꠤ` (with `ꠧ`) | `chiloTi` → `ꠌꠤꠟꠐꠤ` *(inherent `o`)* | Use capital **`O`**: `chilOTi` | `ꠌꠤꠟꠧꠐꠤ` |
| Type authentic `ꠍꠤꠟꠐꠤ` directly | `siloTi` puts `ꠡꠤꠟꠐꠤ` at `#1` | Pick `#2` with <kbd>Tab</kbd>, or type `CiloTi` / `chhiloTi` | `ꠍꠤꠟꠐꠤ` |
| Keep two consonants unjoined | `kto` auto-joins `ꠇ꠆ꠔ` | Put lowercase **`o`** between them: `koto` | `ꠇꠔ` |
| Type pure killer `꠬` (not joining `꠆`) | `k,,t` joins (`ꠇ꠆ꠔ`) | Use backtick <code>&#96;</code>: <code>t&#96;&#96;</code> or <code>k&#96;</code> | `ꠔ꠬` / `ꠇ꠬` |
| Insert Poetry Mark `꠨` (`U+A828`) | With `pipe_to_dot = true`, single <code>&#124;</code> gives `.` | Use <strong><code>&#124;&#124;</code></strong> → `꠩`, click `꠨` in `F9` Layout Viewer, or turn `pipe_to_dot` off | `꠨` / `꠩` |
| Type URLs & emails mid-sentence | Worrying `google.com` turns into Nagri | Keep typing! Live codemix pass-through preserves URLs, emails & acronyms | `google.com` |

### Step 7 — Live Pass-Through, Converter & Font Setup

- **Literal-First vs. Smart Dictionary:** Controlled by the same **Settings → Phonetic** toggle as Avro Phonetic. Default **Literal-First** keeps your exact transliteration at `#1`; **Smart Dictionary** promotes high-frequency `syloti_seed.fst` matches (such as `ꠍꠤꠟꠐꠤ` for `siloTi`) to `#1`.
- **Live English / URL pass-through:** Domains (`google.com`), emails, and acronyms stay intact automatically even while typing in Sylheti Phonetic.
- **Live Bengali → Syloti Nagri converter:** Paste Bengali text into the Spell Checker box in **Settings → Tools** to preview **Bengali -> Syloti Nagri Converter (Live)** output normalized to Unicode NFC. *(Bengali-only inline emoji hints and Bengali-only next-word standby predictions are paused automatically while Sylheti Phonetic is active.)*
- **Zero-tofu font setup:** Shadhin installers bundle and register **Google `Noto Sans Syloti Nagri`** (`SIL OFL 1.1`, `67 KB`) per-user automatically. Portable / Flatpak users can click **Install Font (One Click)** inside **Settings → Interface & Skins**, **Settings → General**, or **Layout Viewer (<kbd>F9</kbd>)** *(offline-first with SHA-256-verified HTTPS fallback only when clicked)*.

<details>
<summary>Complete Sylheti Phonetic Key Reference (Auto-Generated from layout/mod.rs)</summary>

<!-- AUTO:SYLOTI_KEYMAP:START -->
| Row | Key | Normal | Shift Key | Shift | Notes |
| :--- | :---: | :---: | :---: | :---: | :--- |
| Row 0 (Numbers) | <code>&#96;</code> | `꠬` | — | — | Pure vowel killer (U+A82C) |
| Row 0 (Numbers) | `1` | `১` | — | — | Bengali digit (or 0–9 in ASCII mode) |
| Row 0 (Numbers) | `2` | `২` | — | — | Bengali digit (or 0–9 in ASCII mode) |
| Row 0 (Numbers) | `3` | `৩` | — | — | Bengali digit (or 0–9 in ASCII mode) |
| Row 0 (Numbers) | `4` | `৪` | `$` | `৳` | Bangladeshi Taka symbol |
| Row 0 (Numbers) | `5` | `৫` | — | — | Bengali digit (or 0–9 in ASCII mode) |
| Row 0 (Numbers) | `6` | `৬` | — | — | Bengali digit (or 0–9 in ASCII mode) |
| Row 0 (Numbers) | `7` | `৭` | — | — | Bengali digit (or 0–9 in ASCII mode) |
| Row 0 (Numbers) | `8` | `৮` | — | — | Bengali digit (or 0–9 in ASCII mode) |
| Row 0 (Numbers) | `9` | `৯` | — | — | Bengali digit (or 0–9 in ASCII mode) |
| Row 0 (Numbers) | `0` | `০` | — | — | Bengali digit (or 0–9 in ASCII mode) |
| Row 1 (Top) | `q` | `ꠇ` | `Q` | `ꠈ` | Shift K/Q: ꠈ (same as kh) |
| Row 1 (Top) | `w` | `ꠅ/ꠛ` | `W` | `ꠅ/ꠛ` | Start: ꠅ, after C: ꠆ꠛ, else: ꠛ |
| Row 1 (Top) | `e` | `ꠄ/ꠦ` | `E` | `ꠄ/ꠦ` | Case-insensitive |
| Row 1 (Top) | `r` | `ꠞ` | `R` | `ꠠ` | Shift R: ꠠ; rr before C: Reph (ꠞ꠆) |
| Row 1 (Top) | `t` | `ꠔ` | `T` | `ꠐ` | — |
| Row 1 (Top) | `y` | `ꠄ/ꠎ` | `Y` | `ꠄ/ꠎ` | Start: ꠎ, after C: ꠆ꠎ, else: ꠄ |
| Row 1 (Top) | `u` | `ꠃ/ꠥ` | `U` | `ꠃ/ꠥ` | Case-insensitive |
| Row 1 (Top) | `i` | `ꠁ/ꠤ` | `I` | `ꠁ/ꠤ` | Case-insensitive |
| Row 1 (Top) | `o` | `ꠅ` | `O` | `ꠅ/ꠧ` | Inherent after C; Shift O forces ꠧ |
| Row 1 (Top) | `p` | `ꠙ` | `P` | `ꠚ` | — |
| Row 1 (Top) | <code>&#92;</code> | — | <code>&#124;</code> | `꠨` | Dot when pipe_to_dot=true; ꠨ when false; <code>&#124;&#124;</code> → ꠩ |
| Row 2 (Home) | `a` | `ꠀ/ꠣ` | `A` | `ꠀ/ꠣ` | Case-insensitive |
| Row 2 (Home) | `s` | `ꠡ` | `S` | `ꠡ` | ꠡ #1; authentic ꠍ offered at #2+ |
| Row 2 (Home) | `d` | `ꠖ` | `D` | `ꠒ` | — |
| Row 2 (Home) | `f` | `ꠚ` | `F` | `ꠚ` | Case-insensitive |
| Row 2 (Home) | `g` | `ꠉ` | `G` | `ꠊ` | — |
| Row 2 (Home) | `h` | `ꠢ` | `H` | `ꠢ` | Case-insensitive |
| Row 2 (Home) | `j` | `ꠎ` | `J` | `ꠏ` | Shift J: ꠏ (same as jh) |
| Row 2 (Home) | `k` | `ꠇ` | `K` | `ꠈ` | Shift K/Q: ꠈ (same as kh) |
| Row 2 (Home) | `l` | `ꠟ` | `L` | `ꠟ` | Case-insensitive |
| Row 3 (Bottom) | `z` | `ꠎ` | `Z` | `꠆ꠎ` | Shift Z forces jophola (꠆ꠎ) |
| Row 3 (Bottom) | `x` | `ꠇ꠆ꠡ` | `X` | `ꠇ꠆ꠡ` | Conjunct ꠇ꠆ꠡ (k + ꠆ + s) |
| Row 3 (Bottom) | `c` | `ꠌ` | `C` | `ꠍ` | Shift C emits ꠍ (same as chh) |
| Row 3 (Bottom) | `v` | `ꠜ` | `V` | `ꠜ` | Case-insensitive |
| Row 3 (Bottom) | `b` | `ꠛ` | `B` | `ꠜ` | — |
| Row 3 (Bottom) | `n` | `ꠘ` | `N` | `ꠘ` | Case-insensitive |
| Row 3 (Bottom) | `m` | `ꠝ` | `M` | `ꠝ` | Case-insensitive |
| Row 3 (Bottom) | `,` | `꠆ (,,)` | — | — | Type ,, for manual Hasanta (U+A806) |
| Row 3 (Bottom) | `.` | `।` | — | — | Dari; type .` for literal ASCII dot |
<!-- AUTO:SYLOTI_KEYMAP:END -->

</details>

<details>
<summary>Complete 63 Syloti Nagri Conjuncts (Auto-Verified Against SYLOTI_RULES)</summary>

<!-- AUTO:SYLOTI_CONJUNCTS:START -->
| Conjunct | Roman Key | Components | Category | Example | Meaning |
| :---: | :---: | :---: | :---: | :---: | --- |
| `ꠇ꠆ꠇ` | `kkh` | ꠇ + ꠆ + ꠇ | Special | `ꠡꠤꠇ꠆ꠇꠣ` | Shikkha (education) |
| `ꠉ꠆ꠉ` | `jNG` | ꠉ + ꠆ + ꠉ | Special | `ꠛꠤꠉ꠆ꠉꠣꠘ` | Biggan (science) |
| `ꠛ꠆ꠎ` | `bZ` | ꠛ + ꠆ + ꠎ | Special | `ꠛ꠆ꠎꠣꠛꠢꠣꠞ` | Byabohar (use) |
| `ꠞ꠆ꠔ` | `rrt` | ꠞ + ꠆ + ꠔ | Special | `ꠛꠣꠞ꠆ꠔꠣ` | Barta (message) |
| `ꠘ꠆ꠔ` | `nt` | ꠘ + ꠆ + ꠔ | Nasal | `ꠇꠤꠘ꠆ꠔꠥ` | Kintu (but) |
| `ꠘ꠆ꠕ` | `nth` | ꠘ + ꠆ + ꠕ | Nasal | `ꠙꠘ꠆ꠕꠣ` | Pontha (way) |
| `ꠘ꠆ꠖ` | `nd` | ꠘ + ꠆ + ꠖ | Nasal | `ꠡꠥꠘ꠆ꠖꠞ` | Shundor (beautiful) |
| `ꠘ꠆ꠗ` | `ndh` | ꠘ + ꠆ + ꠗ | Nasal | `ꠛꠘ꠆ꠗꠥ` | Bondhu (friend) |
| `ꠘ꠆ꠐ` | `nT` | ꠘ + ꠆ + ꠐ | Nasal | `ꠊꠘ꠆ꠐꠣ` | Ghonta (hour) |
| `ꠘ꠆ꠑ` | `nTh` | ꠘ + ꠆ + ꠑ | Nasal | `ꠇꠘ꠆ꠑ` | Kontho (voice) |
| `ꠘ꠆ꠒ` | `nD` | ꠘ + ꠆ + ꠒ | Nasal | `ꠑꠣꠘ꠆ꠒꠣ` | Thanda (cold) |
| `ꠘ꠆ꠘ` | `nn` | ꠘ + ꠆ + ꠘ | Nasal | `ꠀꠘ꠆ꠘ` | Anno (other) |
| `ꠘ꠆ꠝ` | `nm` | ꠘ + ꠆ + ꠝ | Nasal | `ꠎꠘ꠆ꠝ` | Jonmo (birth) |
| `ꠝ꠆ꠙ` | `mp` | ꠝ + ꠆ + ꠙ | Nasal | `ꠡꠝ꠆ꠙꠖ` | Shompod (wealth) |
| `ꠝ꠆ꠚ` | `mf` | ꠝ + ꠆ + ꠚ | Nasal | `ꠟꠝ꠆ꠚ` | Lomfo (jump) |
| `ꠝ꠆ꠛ` | `mb` | ꠝ + ꠆ + ꠛ | Nasal | `ꠟꠝ꠆ꠛꠣ` | Lomba (long) |
| `ꠝ꠆ꠜ` | `mv` | ꠝ + ꠆ + ꠜ | Nasal | `ꠡꠝ꠆ꠜꠛ` | Shombhob (possible) |
| `ꠝ꠆ꠝ` | `mm` | ꠝ + ꠆ + ꠝ | Nasal | `ꠡꠝ꠆ꠝꠣꠘ` | Shomman (respect) |
| `ꠋꠉ` | `ngg` | ꠋ + ꠉ | Nasal | `ꠡꠋꠉ` | Shonggo (company) |
| `ꠋꠇ` | `ngk` | ꠋ + ꠇ | Nasal | `ꠅꠋꠇ` | Ongko (math) |
| `ꠇ꠆ꠇ` | `kk` | ꠇ + ꠆ + ꠇ | Double | `ꠝꠇ꠆ꠇꠣ` | Mokka |
| `ꠉ꠆ꠉ` | `gg` | ꠉ + ꠆ + ꠉ | Double | `ꠀꠉ꠆ꠉꠣ` | Agga (order) |
| `ꠌ꠆ꠌ` | `cc` | ꠌ + ꠆ + ꠌ | Double | `ꠛꠣꠌ꠆ꠌꠣ` | Baccha (child) |
| `ꠌ꠆ꠍ` | `cC` | ꠌ + ꠆ + ꠍ | Double | `ꠀꠌ꠆ꠍꠣ` | Accha (okay) |
| `ꠎ꠆ꠎ` | `jj` | ꠎ + ꠆ + ꠎ | Double | `ꠟꠎ꠆ꠎꠣ` | Lojja (shyness) |
| `ꠐ꠆ꠐ` | `TT` | ꠐ + ꠆ + ꠐ | Double | `ꠌꠐ꠆ꠐꠉ꠆ꠞꠣꠝ` | Chottogram |
| `ꠒ꠆ꠒ` | `DD` | ꠒ + ꠆ + ꠒ | Double | `ꠀꠒ꠆ꠒꠣ` | Adda (chat) |
| `ꠔ꠆ꠔ` | `tt` | ꠔ + ꠆ + ꠔ | Double | `ꠃꠔ꠆ꠔꠞ` | Uttor (north/answer) |
| `ꠖ꠆ꠖ` | `dd` | ꠖ + ꠆ + ꠖ | Double | `ꠃꠖ꠆ꠖꠦꠡ` | Uddesh (aim) |
| `ꠙ꠆ꠙ` | `pp` | ꠙ + ꠆ + ꠙ | Double | `ꠉꠙ꠆ꠙ` | Goppo (story) |
| `ꠛ꠆ꠛ` | `bb` | ꠛ + ꠆ + ꠛ | Double | `ꠀꠛ꠆ꠛꠣ` | Abba (father) |
| `ꠟ꠆ꠟ` | `ll` | ꠟ + ꠆ + ꠟ | Double | `ꠝꠢꠟ꠆ꠟꠣ` | Moholla (area) |
| `ꠡ꠆ꠇ` | `sk` | ꠡ + ꠆ + ꠇ | Sibilant | `ꠡ꠆ꠇꠥꠟ` | School |
| `ꠡ꠆ꠐ` | `sT` | ꠡ + ꠆ + ꠐ | Sibilant | `ꠇꠡ꠆ꠐ` | Kosto (pain) |
| `ꠡ꠆ꠑ` | `sTh` | ꠡ + ꠆ + ꠑ | Sibilant | `ꠡ꠆ꠑꠣꠘ` | Sthan |
| `ꠡ꠆ꠔ` | `st` | ꠡ + ꠆ + ꠔ | Sibilant | `ꠞꠣꠡ꠆ꠔꠣ` | Rasta (road) |
| `ꠡ꠆ꠕ` | `sth` | ꠡ + ꠆ + ꠕ | Sibilant | `ꠅꠛꠡ꠆ꠕꠣ` | Obostha (state) |
| `ꠡ꠆ꠙ` | `sp` | ꠡ + ꠆ + ꠙ | Sibilant | `ꠡ꠆ꠙꠡ꠆ꠐ` | Sposto (clear) |
| `ꠡ꠆ꠚ` | `sf` | ꠡ + ꠆ + ꠚ | Sibilant | `ꠡ꠆ꠚꠥꠞ꠆ꠔꠤ` | Sfurti (joy) |
| `ꠡ꠆ꠝ` | `sm` | ꠡ + ꠆ + ꠝ | Sibilant | `ꠡ꠆ꠝꠞꠘ` | Smoron (memory) |
| `ꠡ꠆ꠟ` | `sl` | ꠡ + ꠆ + ꠟ | Sibilant | `ꠁꠡ꠆ꠟꠣꠝ` | Islam |
| `ꠡ꠆ꠛ` | `sw` | ꠡ + ꠆ + ꠛ | Sibilant | `ꠡ꠆ꠛꠣꠗꠤꠘ` | Swadhin (free) |
| `ꠇ꠆ꠞ` | `kr` | ꠇ + ꠆ + ꠞ | R/L Cluster | `ꠇ꠆ꠞꠝ` | Krom (order) |
| `ꠉ꠆ꠞ` | `gr` | ꠉ + ꠆ + ꠞ | R/L Cluster | `ꠉ꠆ꠞꠣꠝ` | Gram (village) |
| `ꠔ꠆ꠞ` | `tr` | ꠔ + ꠆ + ꠞ | R/L Cluster | `ꠝꠣꠔ꠆ꠞ` | Matro (only) |
| `ꠖ꠆ꠞ` | `dr` | ꠖ + ꠆ + ꠞ | R/L Cluster | `ꠖ꠆ꠞꠥꠔ` | Druto (fast) |
| `ꠙ꠆ꠞ` | `pr` | ꠙ + ꠆ + ꠞ | R/L Cluster | `ꠙ꠆ꠞꠔꠤꠖꠤꠘ` | Protidin (daily) |
| `ꠛ꠆ꠞ` | `br` | ꠛ + ꠆ + ꠞ | R/L Cluster | `ꠛ꠆ꠞꠤꠡ꠆ꠐꠤ` | Bristi (rain) |
| `ꠜ꠆ꠞ` | `vr` | ꠜ + ꠆ + ꠞ | R/L Cluster | `ꠜ꠆ꠞꠝꠘ` | Bhromon (travel) |
| `ꠡ꠆ꠞ` | `sr` | ꠡ + ꠆ + ꠞ | R/L Cluster | `ꠡ꠆ꠞꠝ` | Shrom (labor) |
| `ꠇ꠆ꠟ` | `kl` | ꠇ + ꠆ + ꠟ | R/L Cluster | `ꠇ꠆ꠟꠣꠘ꠆ꠔ` | Klanto (tired) |
| `ꠉ꠆ꠟ` | `gl` | ꠉ + ꠆ + ꠟ | R/L Cluster | `ꠉ꠆ꠟꠣꠡ` | Glass |
| `ꠙ꠆ꠟ` | `pl` | ꠙ + ꠆ + ꠟ | R/L Cluster | `ꠙ꠆ꠟꠣꠛꠘ` | Plabon (flood) |
| `ꠞ꠆ꠟ` | `rl` | ꠞ + ꠆ + ꠟ | R/L Cluster | `ꠞ꠆ꠟ` | Historic Syloti cluster |
| `ꠟ꠆ꠇ` | `lk` | ꠟ + ꠆ + ꠇ | R/L Cluster | `ꠢꠣꠟ꠆ꠇꠣ` | Halka (light) |
| `ꠟ꠆ꠙ` | `lp` | ꠟ + ꠆ + ꠙ | R/L Cluster | `ꠉꠟ꠆ꠙ` | Golpo (story) |
| `ꠇ꠆ꠔ` | `kt` | ꠇ + ꠆ + ꠔ | Stop / H | `ꠞꠇ꠆ꠔ` | Rokto (blood) |
| `ꠉ꠆ꠗ` | `gdh` | ꠉ + ꠆ + ꠗ | Stop / H | `ꠝꠥꠉ꠆ꠗ` | Mugdho (charmed) |
| `ꠔ꠆ꠝ` | `tm` | ꠔ + ꠆ + ꠝ | Stop / H | `ꠀꠔ꠆ꠝꠣ` | Atma (soul) |
| `ꠖ꠆ꠗ` | `ddh` | ꠖ + ꠆ + ꠗ | Stop / H | `ꠛꠥꠖ꠆ꠗꠤ` | Buddhi (intellect) |
| `ꠙ꠆ꠔ` | `pt` | ꠙ + ꠆ + ꠔ | Stop / H | `ꠡꠙ꠆ꠔꠣꠢ` | Shoptaho (week) |
| `ꠛ꠆ꠖ` | `bd` | ꠛ + ꠆ + ꠖ | Stop / H | `ꠡꠛ꠆ꠖ` | Shobdo (word) |
| `ꠢ꠆ꠝ` | `hm` | ꠢ + ꠆ + ꠝ | Stop / H | `ꠛ꠆ꠞꠣꠢ꠆ꠝꠘ` | Brahmon |
<!-- AUTO:SYLOTI_CONJUNCTS:END -->

</details>

<details>
<summary>Sylheti Phonetic Practice Drills — Beginner to Master (Auto-Verified)</summary>

<!-- AUTO:SYLOTI_DRILLS:START -->
| Level | Exact Key Sequence | Expected Output | Skill Practiced |
| :---: | --- | :---: | --- |
| Beginner | `ami` | `ꠀꠝꠤ` | Word-start `a` (`ꠀ`) + `m` + `i` (`ꠤ`) |
| Beginner | `bangla` | `ꠛꠣꠋꠟꠣ` | Contextual `ng` emits `ꠋ` (`U+A80B`) |
| Beginner | `amar sOnar bangla.` | `ꠀꠝꠣꠞ ꠡꠧꠘꠣꠞ ꠛꠣꠋꠟꠣ।` | Capital `O` (`ꠧ`) + `.` (`।`) |
| Beginner | `chiloTi` | `ꠌꠤꠟꠐꠤ` | Lowercase `o` is inherent after consonants |
| Intermediate | `chilOTi` | `ꠌꠤꠟꠧꠐꠤ` | Uppercase `O` forces explicit `ꠧ` (`U+A827`) |
| Intermediate | `CiloTi` | `ꠍꠤꠟꠐꠤ` | Capital `C` (or `chh`) types authentic `ꠍ` directly |
| Intermediate | `bOIshakh nOUka` | `ꠛꠂꠡꠣꠈ ꠘꠧꠃꠇꠣ` | Diphthongs `OI` (`ꠂ`) and `OU` (`ꠧꠃ`) |
| Intermediate | `kOI o OU` | `ꠇꠂ ꠅ ꠅꠃ` | Post-consonant `OI` vs standalone `o` / `OU` |
| Advanced | `kto koto k,,t` | `ꠇ꠆ꠔ ꠇꠔ ꠇ꠆ꠔ` | Auto-virama vs inherent `o` vs manual `,,` |
| Advanced | `shikkha bijNGan rlo` | `ꠡꠤꠇ꠆ꠇꠣ ꠛꠤꠉ꠆ꠉꠣꠘ ꠞ꠆ꠟ` | `kkh`, `jNG` (`ꠉ꠆ꠉ`), and historic `rl` (`ꠞ꠆ꠟ`) |
| Advanced | `arrko barta swadhinOta` | `ꠀꠞ꠆ꠇ ꠛꠣꠞ꠆ꠔꠣ ꠡ꠆ꠛꠣꠗꠤꠘꠧꠔꠣ` | `rr` Reph, `r+t`, and `sw` (`ꠡ꠆ꠛ`) |
| Master | <code>hoThat&#96;&#96; $2026 ami... &#124;&#124;</code> | `ꠢꠑꠣꠔ꠬ ৳২০২৬ ꠀꠝꠤ… ꠩` | Pure killer <code>t&#96;&#96;</code> (`꠬`), Taka, digits, ellipsis, <code>&#124;&#124;</code> (`꠩`) |
<!-- AUTO:SYLOTI_DRILLS:END -->

</details>

<p align="right"><sub><a href="#shadhin">↑ Back to top</a></sub></p>

---

## Offline Voice Dictation

Shadhin's voice engine (`engine/bangla-voice`) runs **100% locally in safe Rust**—zero cloud APIs, zero external `ffmpeg` or `libonnxruntime` binaries. Model downloads happen only on explicit user trigger (`setup`) and verify integrity before installation.

```mermaid
flowchart LR
    M["Microphone (cpal / PipeWire)"] --> D["80 Hz HPF + RNNoise"]
    D --> R["48k → 16k FFT Resampler"]
    R --> V["Silero VAD v5 (ONNX)"]
    V --> A["Zipformer BN CTC (+ optional Whisper)"]
    A --> G["Hallucination Guard (99% safe abstain)"]
    G --> P["bangla-core FST Rescorer + Commands"]
    P --> I["Local Voice IPC (no global hooks)"]
    I --> T["Focused App (Preedit / Commit / Undo)"]
```

### Offline Model Packs

| Pack ID | Architecture | Size | License | Role |
| --- | --- | :---: | --- | --- |
| `silero-vad-v5` | Silero VAD v5.1.2 LSTM ONNX | ~2 MB | `MIT` | Neural speech / silence gate |
| `zipformer-bn-int8` | Zipformer2 Transducer ONNX | ~84 MB | `Apache-2.0` | Fast primary streaming Bengali ASR |
| `whisper-turbo-bn-q5` | Whisper-Large-v3-Turbo Q4 ONNX | ~760 MB | `Apache-2.0` | Optional second-pass accuracy verifier |

### Spoken Bengali Commands

Say any of these phrases naturally while dictating (`engine/bangla-voice/src/commands.rs`):

| Spoken Phrase | Action |
| --- | --- |
| `দাঁড়ি` / `পূর্ণচ্ছেদ` | Inserts `।` (no stray leading space) |
| `কমা` | Inserts `,` |
| `প্রশ্নবোধক` / `প্রশ্ন চিহ্ন` | Inserts `?` |
| `আশ্চর্যবোধক` / `বিস্ময় চিহ্ন` | Inserts `!` |
| `কোলন` / `সেমিকোলন` | Inserts `:` / `;` |
| `নতুন লাইন` / `নিউ লাইন` | Inserts newline (`\n`) |
| `নতুন প্যারাগ্রাফ` | Inserts paragraph break (`\n\n`) |
| `মুছে ফেলো` / `পূর্বের অংশ মুছো` | Undoes the last dictated utterance |
| `আগের শব্দ মুছো` | Undoes the previous chunk |
| `পুরো লাইন মুছো` | Undoes the active dictated line |
| `মাইক বন্ধ করো` / `ভয়েস বন্ধ` | Stops listening cleanly |

### Voice CLI Commands

```bash
# Download and verify offline voice models (Silero VAD + Zipformer BN)
cargo run --release -p bangla-voice --bin bangla_voice_cli -- setup

# Inspect runtime, installed models, and microphones
cargo run --release -p bangla-voice --bin bangla_voice_cli -- doctor

# Start live dictation (forwards directly to active Shadhin IME via local IPC)
cargo run --release -p bangla-voice --bin bangla_voice_cli -- listen

# Run the built-in anti-hallucination & zero-error evaluation suite
cargo run --release -p bangla-voice --bin bangla_voice_cli -- eval

# Non-root Linux helper
./scripts/setup-voice-linux.sh
```

> **Windows audio resilience:** Transient WASAPI / Intel SST buffer glitches (`Xrun`, `DeviceChanged`, `RealtimeDenied`) are tolerated automatically without silencing capture, and neural decoding runs on a dedicated background `shadhin-voice-worker` thread so the GUI never stalls.

<p align="right"><sub><a href="#shadhin">↑ Back to top</a></sub></p>

---

## Desktop Companion & Smart Tools

The cross-platform GPUI + `wgpu` companion (`shadhin`) stays lightweight in the system tray and enhances every native IME adapter:

- **Compact Floating Top Bar (`348×44 px`):** Drag-anywhere translucent pill with uniform `15×15` vector SVG icons—`EN`/`বা` mode toggle, layout cycle, **`১২`/`12` numeral toggle**, Voice mic, Layout Viewer, Virtual Keypad, Emoji Picker, Settings, and Hide-to-Tray/Exit.
- **Click-Through Switch Toast:** Non-activating translucent pill confirming live <kbd>F12</kbd> mode, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>L</kbd> layout, and numeral switches without stealing focus or appearing in Alt+Tab.
- **5 Themes + Custom Color Builder:** *Modern Graphite Dark*, *Avro Classic Blue*, *Emerald Bangla*, *Daylight Paper*, and *Custom Theme* (accent + surface hex swatches with automatic contrast handling).

<p align="center">
  <img src="data/assets/themes-strip.svg" alt="Color palette preview for all five Shadhin desktop themes" width="100%">
</p>

- **11 Settings Tabs:** `General`, `Interface`, `Hotkeys`, `Phonetic`, **`Avro Guide` (`LRN` interactive Learning Studio)**, `Emoji & Suggest`, `Fixed Layouts`, `AutoCorrect`, `Tools`, `Voice`, and `Global Output & About`.
- **Fast, Low-Idle-CPU Startup:** Registers the OS tray icon immediately with cached RGBA icons, lazy-loads offline voice ONNX models on demand, probes GPU/microphones off the UI thread, uses `O(1)` first-byte phonetic rule dispatch, and runs an adaptive `200 ms` idle / `30 ms` active tray loop.
- **Unified Smart Tools Tab:** Offline Bengali **Spell Checker**, interactive **Conjunct (`যুক্তাক্ষর`) Finder**, South Asian **Crore/Lakh Number-to-Words** converter (`কোটি`, `লক্ষ`, `হাজার`, `শত`), RAM-only **Clipboard History** with pinning, and **Unicode NFC ↔ Legacy Bijoy ANSI** converter.
- **Full-Color Windows Candidate Popup:** Direct2D + DirectWrite (`ENABLE_COLOR_FONT`) renders Windows `COLR`/`CPAL` emojis in full color alongside crisp Bengali conjuncts with automatic GDI fallback.
- **VS Code-Style In-App Self-Update:** Opt-in check (`check_for_updates = false` by default) using `rustls` + OS CA roots, fail-closed SHA-256 + binary magic verification, banner/tray dot notifications, and one-click update & restart.

---

## Architecture

Shadhin follows an **in-process, single-source-of-truth design**—all Bengali language rules live strictly inside `core/bangla-core/`, while native OS adapters remain thin protocol and UI shells.

```mermaid
flowchart TB
    App["Focused Application (Win32 / UWP / GTK / Qt / Electron / macOS)"]
    subgraph Adapters["Thin Native OS IME Adapters (No Global Hooks)"]
        IBUS["linux-ibus (Rust · zbus D-Bus)"]
        WL["linux-wayland (Rust · input-method-v2)"]
        TSF["windows-tsf (Rust · TSF COM + Direct2D)"]
        FCITX["linux-fcitx5 (Isolated LGPL-2.1 C++20)"]
        IMK["macos-imk (Swift · @MainActor NSPanel)"]
    end
    subgraph Core["Shared Permissive Core (MIT OR Apache-2.0)"]
        FFI["bangla-ffi (C ABI · catch_unwind)"]
        CORE["bangla-core (deny unsafe · FST · Ranking)"]
    end
    subgraph Companion["Desktop Companion & Offline Voice"]
        GUI["bangla-gui (GPUI + wgpu · Top Bar · Toast · Self-Update)"]
        SUP["bangla-gui-support (WGSL · Tray · Theme · ANSI)"]
        VOICE["bangla-voice (pure_nn · Silero · Zipformer · Whisper)"]
    end
    DATA[("Local Assets: bn_seed.fst · learned_cache.bin · Voice Models")]

    App <--> IBUS & WL & TSF & FCITX & IMK
    IBUS & WL & TSF --> CORE
    FCITX & IMK --> FFI --> CORE
    GUI --> SUP
    GUI --> CORE
    GUI --> VOICE
    VOICE -- "Local Voice IPC + FST Rescoring" --> CORE
    CORE & VOICE --> DATA
```

### Workspace Map

| Path | Responsibility |
| --- | --- |
| [`core/bangla-core`](core/bangla-core) | Phonetics, 7 Unicode layouts, 238 conjuncts, 58 suffixes, FST dict, ranking, `SmartCache` |
| [`core/bangla-ffi`](core/bangla-ffi) | Stable panic-guarded `#[repr(C)]` staticlib/cdylib ABI (`bangla_core.h`) |
| [`core/bangla-dict-builder`](core/bangla-dict-builder) | Offline TSV-to-FST dictionary compiler |
| [`engine/bangla-voice`](engine/bangla-voice) | Pure-Rust offline ASR (`pure_nn`), RNNoise, VAD, hallucination guard, updater |
| [`platforms/windows-tsf`](platforms/windows-tsf) | Windows 10/11 TSF COM service + Direct2D/DirectWrite color-emoji popup |
| [`platforms/macos-imk`](platforms/macos-imk) | Universal macOS Input Method Kit bundle + custom `@MainActor NSPanel` |
| [`platforms/linux-ibus`](platforms/linux-ibus) | Rust IBus D-Bus engine (GNOME Wayland, X11, XWayland) |
| [`platforms/linux-wayland`](platforms/linux-wayland) | Rust `zwp_input_method_v2` client (wlroots, Sway, Hyprland, KWin) |
| [`platforms/linux-fcitx5`](platforms/linux-fcitx5) | Isolated `LGPL-2.1-or-later` C++20 Fcitx5 addon linking `libbangla_ffi.a` |
| [`platforms/bangla-gui`](platforms/bangla-gui) | GPUI + `wgpu` Settings (11 tabs, incl. Avro Guide), Top Bar, Toast, Emoji Picker, Self-Update |
| [`platforms/bangla-gui-support`](platforms/bangla-gui-support) | Shared WGSL shaders, theme palettes, tray controller, autostart, Bijoy converter |

Core invariants and accepted decisions are documented in [AGENTS.md](AGENTS.md), [CONTRIBUTING.md](CONTRIBUTING.md), and [`architecture/adr`](architecture/adr).

<details>
<summary><strong>Full Project Structure Tree</strong> (click to expand)</summary>

```text
shadhin/
├── core/                              # Shared Rust language core (single source of truth)
│   ├── bangla-core/                   # Phonetics, fixed layouts, conjuncts, FST dict & ranking
│   │   ├── benches/                   # Criterion benchmarks (bench_ime.rs)
│   │   ├── src/
│   │   │   ├── dict/                  # FST loader, mmap.rs, bigram.rs
│   │   │   ├── emoji/                 # 204-emoji catalog, context lookup & prefs
│   │   │   ├── engine/                # Stateful IME Engine & host commands
│   │   │   ├── layout/                # 7 Unicode NFC layouts
│   │   │   ├── phonetic/              # beam, codemix, confusion, guide, shortcuts, suffix, typo
│   │   │   ├── config.rs              # Shared AppConfig & INI persistence
│   │   │   ├── conjuncts.rs           # 238-entry Avro conjunct catalog
│   │   │   ├── error.rs               # Core error types
│   │   │   ├── fs_util.rs             # Bounded safe file helpers
│   │   │   ├── lib.rs                 # Public crate exports
│   │   │   ├── numwords.rs            # Crore/Lakh number-to-words converter
│   │   │   ├── predict.rs             # Blended non-forcing candidate ranking
│   │   │   ├── smart_cache.rs         # BNWC0003 persistent frecency & habit cache
│   │   │   ├── snippets.rs            # Dynamic AutoCorrect placeholders ({date}, {time})
│   │   │   └── voice_ipc.rs           # Local Voice & live mode IPC bus
│   │   ├── tests/                     # Integration & intelligence evaluation suites
│   │   └── Cargo.toml
│   ├── bangla-dict-builder/           # Offline TSV-to-FST dictionary compiler
│   └── bangla-ffi/                    # Panic-guarded #[repr(C)] C-ABI facade
├── engine/
│   ├── bangla-voice/                  # Pure-Rust offline ASR & dictation pipeline
│   │   ├── benches/                   # Criterion benchmarks (bench_voice.rs)
│   │   ├── src/
│   │   │   ├── bin/                   # bangla_voice_cli entrypoint
│   │   │   ├── pure_nn/               # Pure-Rust ONNX session, proto, math & shape ops
│   │   │   ├── asr_ctc.rs             # Zipformer CTC decoder backend
│   │   │   ├── asr_whisper.rs         # Optional Whisper verifier backend
│   │   │   ├── audio.rs               # Resampler, HPF & recoverable cpal capture
│   │   │   ├── commands.rs            # Spoken Bengali editing commands
│   │   │   ├── config.rs              # Voice engine thresholds & paths
│   │   │   ├── denoise.rs             # 80 Hz HPF + RNNoise denoiser
│   │   │   ├── error.rs               # Unified voice error types
│   │   │   ├── eval.rs                # Built-in anti-hallucination eval suite
│   │   │   ├── features.rs            # Kaldi & Whisper Mel feature extraction
│   │   │   ├── hallucination_guard.rs # Confidence & silence abstention guard
│   │   │   ├── lib.rs                 # Public crate exports
│   │   │   ├── models.rs              # Offline model pack metadata & setup
│   │   │   ├── pipeline.rs            # End-to-end 4-stage voice orchestrator
│   │   │   ├── postprocess.rs         # FST lexicon rescoring & punctuation
│   │   │   ├── pulse_wire.rs          # Pure-Rust PipeWire/Pulse socket capture
│   │   │   ├── pure_fetch.rs          # rustls HTTPS downloader & safe extractor
│   │   │   ├── updater.rs             # Release version & SHA-256 verification
│   │   │   └── vad.rs                 # Silero VAD v5 + acoustic VAD fallback
│   │   └── Cargo.toml
│   └── README.md
├── platforms/                         # Thin native OS IME adapters & desktop companion
│   ├── windows-tsf/                   # Windows 10/11 TSF COM DLL (Win32 + AppContainer)
│   │   ├── installer/                 # Shadhin.iss (Inno Setup), Shadhin.wxs (WiX v5)
│   │   ├── res/                       # bangla_tsf.rc, bangla_windows_tsf.def, shadhin.ico
│   │   ├── scripts/                   # install-tsf.ps1, sign-tsf.ps1
│   │   ├── src/                       # com, edit_session, candidate_ui (D2D), keymap, register
│   │   ├── build.rs
│   │   ├── Cargo.toml
│   │   └── README.md
│   ├── macos-imk/                     # Universal macOS InputMethodKit .app bundle
│   │   ├── Resources/                 # Info.plist, BanglaIME.entitlements, Shadhin.png
│   │   ├── scripts/                   # build-macos-universal, package-macos-{pkg,dmg-zip}
│   │   ├── Sources/
│   │   │   ├── BanglaCBridge/         # IMKServerPruning.m & modulemap/headers
│   │   │   └── BanglaIME/             # AppMain, InputController, SessionPool, CandidatePanel
│   │   ├── Tests/BanglaIMETests/      # KeyTranslatorTests.swift
│   │   ├── Package.swift
│   │   └── README.md
│   ├── linux-ibus/                    # Rust IBus D-Bus engine (GNOME Wayland/X11/XWayland)
│   │   ├── data/                      # shadhin.xml
│   │   ├── src/                       # engine.rs, keymap.rs, main.rs
│   │   ├── Cargo.toml
│   │   └── README.md
│   ├── linux-wayland/                 # Rust zwp_input_method_v2 client (wlroots/KWin)
│   │   ├── src/                       # keymap.rs, lib.rs, main.rs
│   │   ├── Cargo.toml
│   │   └── README.md
│   ├── linux-fcitx5/                  # Isolated LGPL-2.1 C++20 Fcitx5 addon
│   │   ├── data/                      # shadhin.conf, shadhin-addon.conf.in
│   │   ├── src/                       # bangla_fcitx5.{cpp,h}, bangla_fcitx5_util.h
│   │   ├── tests/                     # fcitx5_addon_test.cpp
│   │   ├── CMakeLists.txt
│   │   └── README.md
│   ├── bangla-gui/                    # GPUI + wgpu Settings, Top Bar, Toast & Self-Update
│   │   ├── res/                       # shadhin.rc
│   │   ├── src/
│   │   │   ├── tabs/                  # general, phonetic, avro_guide, fixed, autocorrect, emoji, ...
│   │   │   ├── app_state.rs           # Shared app state & voice worker orchestration
│   │   │   ├── clipboard_mgr.rs       # Local RAM-only clipboard history
│   │   │   ├── emoji_picker.rs        # Searchable emoji picker window
│   │   │   ├── i18n.rs                # EN / বাংলা UI strings
│   │   │   ├── layout_viewer.rs       # Interactive keyboard layout viewer
│   │   │   ├── main.rs                # App entrypoint & background pump
│   │   │   ├── self_update.rs         # VS Code-style in-app update & restart flow
│   │   │   ├── settings_window.rs     # Tabbed Settings UI & update banner
│   │   │   ├── text_field.rs          # Bengali-aware text input widget
│   │   │   ├── toast.rs               # Non-activating mode/layout/numeral toast
│   │   │   ├── top_bar.rs             # Compact floating capsule dock with SVG icons
│   │   │   ├── ui_widgets.rs          # Shared UI components
│   │   │   └── utility_window.rs      # OS utility/click-through window hints
│   │   └── Cargo.toml
│   └── bangla-gui-support/            # Shared shaders, theme, tray, autostart & ANSI helper
│       ├── examples/                  # export_shadhin_icons.rs
│       ├── src/
│       │   ├── shaders/               # shadhin_backdrop.wgsl
│       │   └── lib.rs                 # ansi_converter, autostart, gpu_surface, logo, tray
│       ├── build.rs
│       └── Cargo.toml
├── packaging/                         # Installers, activation scripts & store manifests
│   ├── activation/                    # {linux,macos}-activate.sh, windows-activate.ps1
│   ├── flatpak/                       # dev.shadhin.Shadhin.yml
│   ├── homebrew/                      # shadhin.rb.tmpl
│   ├── linux/                         # AppRun, PKGBUILD, shadhin.{install,spec}, tarball-*
│   ├── scoop/                         # shadhin.json.tmpl
│   ├── snap/                          # snapcraft.yaml
│   └── winget/                        # Shadhin.Shadhin*.yaml.tmpl
├── scripts/                           # Build, version, license & release automation
│   ├── audit_licenses.py              # SPDX dependency & boundary audit
│   ├── generate-release-metadata.py   # Manifests, checksums & release install matrix
│   ├── install-linux.sh               # Non-root user-local Linux installer
│   ├── project_version.py             # Canonical Cargo.toml version resolver
│   ├── run_benchmarks.py              # Benchmark runner
│   ├── setup-voice-linux.sh           # User-local Linux voice setup helper
│   ├── shadhin-enable-input.sh        # Linux input-method activation helper
│   └── test_runner.{ps1,sh}           # Cross-platform test runners
├── data/                              # Bundled dictionaries, wordlists, banners & icons
│   ├── assets/                        # Dual-theme SVG banners, demo, keymap & swatches
│   ├── icons/                         # shadhin.svg & app icon assets
│   ├── bn_seed.fst                    # Built-in offline Bengali FST dictionary
│   └── bn_words.tsv                   # 99,535-word seed wordlist source
├── tests/
│   └── ffi_smoke.c                    # C-ABI smoke test for libbangla_ffi
├── architecture/adr/                  # Architecture Decision Records (0001–0004)
├── .github/                           # CI/CD workflows, issue/PR templates & Dependabot
│   ├── ISSUE_TEMPLATE/                # bug_report, feature_request, performance, config
│   ├── workflows/                     # ci, release, codeql, label, stale, scripts-lint, ...
│   ├── CODEOWNERS
│   ├── FUNDING.yml
│   ├── labeler.yml
│   ├── PULL_REQUEST_TEMPLATE.md
│   ├── release-drafter.yml
│   └── dependabot.yml
├── .agents/                           # Workspace agent rules & verification skills
│   ├── rules/                         # core-invariants, license-hygiene, platform-*
│   └── skills/                        # core-rust-verify, windows-tsf-build, ...
├── .cursor/rules/                     # Synced Cursor workspace rule files
├── .cargo/                            # config.toml & audit.toml
├── .devcontainer/                     # devcontainer.json
├── .editorconfig                      # Shared formatting & line-ending rules
├── .githooks/                         # pre-commit & pre-push hooks
├── .gitignore                         # Ignored build, cache & temp paths
├── .markdownlint.json                 # Markdown lint configuration
├── .vscode/                           # settings, tasks, launch & extensions
├── AGENTS.md                          # Workspace invariants for contributors & agents
├── Bangla Typing with Avro Phonetic.pdf
├── Cargo.toml                         # Workspace manifest & canonical version
├── CHANGELOG.md                       # Release history
├── cliff.toml                         # git-cliff changelog config
├── clippy.toml                        # Clippy lint thresholds & valid idents
├── CODE_OF_CONDUCT.md
├── CONTRIBUTING.md
├── deny.toml                          # cargo-deny license & advisory policy
├── LICENSE-APACHE
├── LICENSE-MIT
├── llms.txt                           # Concise repo index for LLM tooling
├── Makefile                           # Unified build, package, audit & test targets
├── README.md
├── README.bn.md                       # Concise Bengali companion README
├── ROADMAP.md
├── rust-toolchain.toml
├── rustfmt.toml
├── SECURITY.md
├── SUPPORT.md
└── THIRD_PARTY_NOTICES.md
```

</details>

<p align="right"><sub><a href="#shadhin">↑ Back to top</a></sub></p>

---

## Build and Verification

### Prerequisites

| Environment | Required Tools |
| --- | --- |
| Linux source build | Rust 1.95+/Cargo, C/C++ toolchain, `pkg-config`, CMake, desktop dev libraries |
| Windows | Windows 10/11, MSVC or supported GNU toolchain, PowerShell, admin rights for TSF registration |
| macOS | macOS 13+, Xcode Command Line Tools, Swift 5.10+ |
| Voice setup | Working microphone + ~86 MB local storage (`+ ~760 MB` for optional Whisper verifier) |

### Build & Test Commands

```bash
git clone https://github.com/rihadjahanopu/shadhin.git
cd shadhin

# Inspect environment & build
make doctor
cargo check --workspace
cargo build --workspace
make run-gui

# Targeted test suites
cargo test -p bangla-core -p bangla-dict-builder -p bangla-ffi --all-targets
cargo test -p bangla-voice --all-targets
cargo test -p bangla-ibus -p bangla-wayland --all-targets

# Audits, header parity & full CI
make ffi-header-check
make safety-audit
make license-audit
make ci
make test-full

# Browse every available target
make help
```

### Canonical Versioning & Releases

The single canonical version lives in `[workspace.package].version` inside [Cargo.toml](Cargo.toml); packaging scripts resolve it dynamically through `scripts/project_version.py`.

1. Update `[workspace.package].version` in `Cargo.toml`.
2. Refresh `Cargo.lock` (`cargo check --workspace` or `cargo update -w --offline`).
3. Add release notes under the matching version in [CHANGELOG.md](CHANGELOG.md).
4. Commit and push — CI validates the workspace and the release pipeline publishes versionless permanent assets alongside `SHA256SUMS.txt` and SLSA provenance attestations.

---

## Privacy, Security & Guarantees

| Guarantee | Verified Implementation |
| --- | --- |
| **Memory Safety** | `#![deny(unsafe_code)]` in `bangla-core` (`mmap` isolated in audited `dict/mmap.rs`) |
| **Bounded Fuzzy Search** | `Levenshtein::new_with_limit` (`≤ 32` UTF-8 bytes, `≤ 10,000` DFA states) with fallback |
| **FFI Panic Isolation** | `std::panic::catch_unwind` across every `extern "C"` entrypoint in `bangla-ffi` |
| **Zero Global Hooks** | Native OS IME APIs only (never `WH_KEYBOARD_LL`, `CGEventTapCreate`, or `XGrabKey`) |
| **Supply-Chain Integrity** | `SHA256SUMS.txt`, per-file `.sha256`, and SLSA provenance attestations on releases |
| **License Boundary** | Permissive `MIT OR Apache-2.0` core; `LGPL-2.1-or-later` isolated in `platforms/linux-fcitx5/` |

- **Zero global hooks:** Keystrokes arrive strictly through focused native OS IME sessions—never `WH_KEYBOARD_LL`, `CGEventTapCreate`, `XGrabKey`, `XRecord`, or `/dev/input/event*`.
- **Zero cloud typing:** Transliteration, layouts, dictionary lookup, ranking, and learned habit storage stay 100% on-device.
- **Explicit voice downloads:** Speech recognition runs fully offline after model setup; downloads verify integrity and never run silently.
- **Safe, bounded Rust core:** `#![deny(unsafe_code)]` (with read-only `mmap` isolated behind regular-file checks in `dict/mmap.rs`), bounded Levenshtein DFAs, and `std::panic::catch_unwind` across every `extern "C"` entrypoint.
- **No background engine daemon:** Native adapters link in-process directly to `bangla-core` or `bangla-ffi`.
- **Strict license hygiene:** Permissive `MIT OR Apache-2.0` across core, voice, GUI, Windows, and macOS; `LGPL-2.1-or-later` is strictly isolated inside `platforms/linux-fcitx5/`.

See [SECURITY.md](SECURITY.md) for private vulnerability reporting and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for full dependency, dataset, and model notices.

---

## Troubleshooting

<details>
<summary><strong>IBus or Fcitx5 does not show Shadhin</strong></summary>

1. Sign out and back in after installation.
2. Run `./scripts/shadhin-enable-input.sh --force` on Linux.
3. Enable **Shadhin** inside IBus or Fcitx5 input-source settings.
4. Confirm `~/.local/share` or system package component paths are exported in your session.
5. Run `make doctor` and `make desktop-validate`.

</details>

<details>
<summary><strong>F12 does not switch between English and Bangla</strong></summary>

- Confirm **Shadhin** is selected as the active input method for the focused window.
- Check whether the focused app overrides <kbd>F12</kbd> (e.g., browser DevTools).
- On Linux, verify IBus or Fcitx5 is running before pressing <kbd>F12</kbd>.
- On Windows, run `powershell -ExecutionPolicy Bypass -File .\windows-activate.ps1 -Doctor` to check registration.

</details>

<details>
<summary><strong>Voice dictation is unavailable or stops capturing</strong></summary>

- Run `bangla_voice_cli doctor` (or `cargo run -p bangla-voice --bin bangla_voice_cli -- doctor`).
- Confirm a working microphone is selected in OS privacy settings and Shadhin **Settings → Voice**.
- Run `make setup-voice` or `bangla_voice_cli setup` to verify downloaded models.
- Make sure you have the latest build installed—recoverable Windows WASAPI `Xrun` buffer glitches are handled automatically without muting capture.

</details>

<details>
<summary><strong>Broken Bengali conjuncts (e.g. রাব্বি) in Deepin Text Editor or Qt editors</strong></summary>

Shadhin ships a standalone **ready-to-use `SIL OFL` Font Pack** across Windows, macOS, and Linux installers (**0 B added** to `shadhin.exe` / DLLs / core libraries, never overwriting existing user fonts):

| Font | Role | License |
| :--- | :--- | :--- |
| `Noto Sans Bengali` (`Regular` + `Bold`) | Primary UI, `deepin-editor`, `monospace`/`sans-serif` `lang=bn` | `SIL OFL 1.1` |
| `Kalpurush` | Classic serif for Word/LibreOffice & `serif:lang=bn` fallback | `SIL OFL 1.0/1.1` |
| `Noto Sans Syloti Nagri` | Syloti Nagri script (`U+A800..=U+A82C`) | `SIL OFL 1.1` |

On Portable/Flatpak builds, open **Settings → Interface → Bengali & Syloti Fonts → Repair All** to install them offline per-user.

Shadhin always emits canonical Unicode NFC (`রাব্বি` = `U+09B0 U+09BE U+09AC U+09CD U+09AC U+09BF`, zero stray ZWJ/ZWNJ). If conjuncts such as `ব্ব` still split inside `deepin-editor`, Kate, or other Qt `QPlainTextEdit` editors:

1. Check which Bengali fallback font Fontconfig resolves for `monospace`:

   ```bash
   fc-match monospace:lang=bn
   fc-match sans-serif:lang=bn
   ```

2. Install OpenType-complete Bengali fonts and Qt Fcitx5 frontends (Debian / Deepin / Ubuntu):

   ```bash
   sudo apt update && sudo apt install -y fonts-noto-core fcitx5-frontend-qt5 fcitx5-frontend-qt6
   ```

3. Install [`packaging/linux/99-shadhin-bengali.conf`](packaging/linux/99-shadhin-bengali.conf) into `/etc/fonts/conf.d/` (or `~/.config/fontconfig/conf.d/`) to override broken GNU FreeFont (`FreeMono`/`FreeSans`) strictly for `lang=bn`, then refresh Fontconfig:

   ```bash
   fc-cache -f -v
   ```

4. Run `shadhin --doctor` and verify `freefont_conflict=false`. *(If `রাব্বি` fixes itself only after pressing <kbd>Space</kbd> while underlined in an older Qt/DTK editor, set `SHADHIN_FCITX5_EXTERNAL_PREEDIT=1` to use Fcitx5's floating preedit panel.)*

</details>

<details>
<summary><strong>Windows TSF registration or macOS packaging issues</strong></summary>

- **Windows:** Run `.\platforms\windows-tsf\scripts\install-tsf.ps1` from an elevated PowerShell prompt matching your OS architecture (`x64`), then reopen target apps or sign out and back in.
- **macOS:** Build universal binaries on an actual macOS host with Xcode Command Line Tools (`swift test --package-path platforms/macos-imk`), and provide Developer ID + notarization secrets for signed releases.

</details>

<p align="right"><sub><a href="#shadhin">↑ Back to top</a></sub></p>

---

## Roadmap, Community & Contributing

- [ROADMAP.md](ROADMAP.md) — current engineering priorities and future directions.
- [SUPPORT.md](SUPPORT.md) — where to ask questions, report bugs, or request features.
- [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) — community participation guidelines.
- [architecture/adr/](architecture/adr/) — accepted Architecture Decision Records.

Before opening a pull request:

1. Read [CONTRIBUTING.md](CONTRIBUTING.md) and [AGENTS.md](AGENTS.md).
2. Keep language rules inside `core/bangla-core/` and keep OS adapters thin.
3. Add focused unit/integration tests for behavior changes.
4. Run `make ci` (or the smallest relevant suite) and update [CHANGELOG.md](CHANGELOG.md) for user-visible changes.

---

## License

Shadhin's Rust, Swift, GUI, and native integration code is dual-licensed under **MIT OR Apache-2.0**:

- [MIT License](LICENSE-MIT)
- [Apache License 2.0](LICENSE-APACHE)

The optional C++20 Fcitx5 addon (`platforms/linux-fcitx5`) is isolated under **LGPL-2.1-or-later**. All third-party crates, datasets, and voice model notices are listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="data/assets/divider-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="data/assets/divider-light.svg">
    <img src="data/assets/divider-dark.svg" alt="" width="100%">
  </picture>
</p>

<div align="center">

<sub>Built Bengali-first · Offline by default · Zero global hooks · Made with Rust · <a href="#shadhin">↑ Back to top</a></sub>

</div>

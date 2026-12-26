# Changelog

All notable changes to Shadhin will be documented in this file.

## [0.1.7] - 2026-12-26

### Added

- **Bengali Intelligence Engine (`core/bangla-core`)**:
  - Added FST-guided phonetic beam candidate generation (`phonetic/beam.rs`) and bounded Roman-space typo recovery (`phonetic/typo.rs`) for transpositions, key-bounce deduplication, and dropped vowels.
  - Added zero-regex Banglish/English code-mix detection (`phonetic/codemix.rs`): URLs, emails, `snake_case`/`camelCase` identifiers, and all-caps acronyms take slot `#1`, while curated tech/everyday English words appear safely in slot `#2` without hijacking Bengali typing.
  - Added offline Bengali bigram/trigram contextual prediction (`dict/bigram.rs`, `predict.rs`) and enhanced persistent local adaptive caching (`smart_cache.rs`) across typing and voice dictation.
  - Added offline Bengali South Asian Crore/Lakh number-to-words conversion (`numwords.rs`: `কোটি`, `লক্ষ`, `হাজার`, `শত`).
  - Added dynamic AutoCorrect snippet placeholders (`snippets.rs`: `{date}`, `{date_bn}`, `{time}`, `{time_bn}`, `{year}`).
  - Added emoji skin-tone/recency preferences (`emoji/prefs.rs`) and expanded one-shot emoji picker insertion support via `voice_ipc.rs`.
  - Added spoken editing commands (`DeletePrevWord`, `DeleteLine`, `StopListening`) and optional numeral normalization support in `engine/bangla-voice`.
  - Added intelligence regression evaluation suite (`core/bangla-core/tests/intelligence_eval.rs`).
- **Unified Desktop Smart Tools Tab (`platforms/bangla-gui/src/tabs/tools.rs`)**:
  - Offline Bengali Spell Checker reusing `bangla-core` `Dict` and `rescore_asr_sentence`.
  - Interactive Conjunct (`যুক্তাক্ষর`) Finder across the expanded catalog.
  - Crore/Lakh Bengali Number-to-Words converter.
  - Local RAM-only Clipboard History Manager with pinning (`clipboard_mgr.rs`) and Unicode NFC <-> legacy Bijoy ANSI conversion (`ansi_converter.rs`).
- **Quick Numeral Toggle, Custom Themes & Native Candidate UI**:
  - Added one-click `১২৩` / `123` numeral mode toggle directly in the desktop Floating Top Bar and synchronized across tray/engine/IBus/Windows TSF.
  - Added Custom hex color theme builder alongside all built-in palettes and candidate scaling controls.
  - Upgraded the Windows TSF Per-Monitor DPI v2 candidate popup (`platforms/windows-tsf/src/candidate_ui.rs`) with all 5 theme palettes (including Custom hex), horizontal chip bar vs vertical stack layout, dynamic Bengali text measurement, rounded corners, subtle raw Roman buffer header, and mouse hover highlighting.
  - Propagated horizontal/vertical lookup table style and page size to Linux IBus (`platforms/linux-ibus/src/engine.rs`).
- **VS Code-Style In-App Self-Update & Restart (`platforms/bangla-gui/src/self_update.rs`)**:
  - Added opt-in startup and manual update checks in the GUI, in-app update banner, Settings controls, and tray integration.
  - Performs TLS-validated checks and downloads via `bangla-voice::{pure_fetch, updater}` (`rustls` + OS CA roots, zero external `curl`/`wget`), verifies SHA-256 checksums and binary magic headers, stages updates safely, and supports one-click update & restart for Windows Inno Setup, Windows Portable ZIP, Linux AppImage, system packages (`.deb`/`.rpm`/Arch), user tarballs, and macOS `.pkg`.

### Changed

- Standardized release asset filenames across `.github/workflows/release.yml`, `.github/workflows/ci.yml`, `Makefile`, `README.md`, packaging templates (Inno Setup, Homebrew, Winget, Scoop, macOS scripts), `scripts/generate-release-metadata.py`, and `engine/bangla-voice/src/updater.rs` to permanent versionless names for reliable `/releases/latest/download/<asset>` URLs while keeping semantic versions on Git tags.
- Updated `bangla-voice` updater logic to check `.sha256` checksums against local binaries before downloading or replacing artifacts.

### Fixed

- Completed Avro Phonetic conjunct formation rules (`AfterExplicitHasanta`, `r-phala + y/Z`, `raZ` ZWJ, collision-free pairs, and beam fallback rules) and expanded the conjunct catalog (`core/bangla-core/src/conjuncts.rs`) to 238 unique entries covering the full Avro reference set.
- Fixed silent microphone death on Windows Intel SST/WASAPI capture: recoverable `cpal::ErrorKind` events (`Xrun`, `DeviceChanged`, `RealtimeDenied`) no longer terminate live recording, fatal errors stop cleanly with a visible Bengali hint, `I16`/`U16` microphone sample formats are supported alongside `F32`, capture queue capacity increased (`64` -> `256`), and live microphone sample rate syncs into `VoicePipeline` (bypassing RNNoise cleanly on non-48 kHz devices).
- Offloaded `VoicePipeline::push_capture_audio()` onto a dedicated background `shadhin-voice-worker` thread inside `platforms/bangla-gui` so neural decoding never freezes the GUI or exacerbates audio buffer overruns.
- Fixed Windows TSF voice commit drops during transient focus gaps by resolving `ITfContext` before advancing `voice_sub.last_seq`.
- Fixed `bangla-ibus` compilation error (`E0424`) by passing lookup table style explicitly into `emit_commands`.

### Documentation

- Improved project onboarding and download links (`README.md`, `ROADMAP.md`, `SUPPORT.md`, `CODE_OF_CONDUCT.md`), refreshed GitHub issue templates, and added `.github/FUNDING.yml` for GitHub Sponsors.

## [0.1.6] - 2026-12-22

### Fixed

- Fix YAML block-scalar indentation (and replace em-dash with ASCII `-`) in the Windows portable archive step of `.github/workflows/release.yml`.
- Fix `PSScriptAnalyzer` warnings in `platforms/windows-tsf/scripts/install-tsf.ps1` (empty `catch` blocks and plural helper noun `Invoke-CheckedIcacls` -> `Invoke-IcaclsCommand`).
- Add `options=('!lto')` to `packaging/linux/PKGBUILD` so Arch Linux `makepkg` does not emit GCC `-flto=auto` bytecode inside `ring`'s staticlib when linking with `ld.lld`.
- Fix WiX v5 MSI packaging in `platforms/windows-tsf/installer/Shadhin.wxs` and `.github/workflows/release.yml`: declare `<StandardDirectory Id="System64Folder" />`, split Start Menu shortcuts into a dedicated `ShadhinShortcuts` component with `Target` and `HKCU` `KeyPath` (`ICE38`/`ICE43`/`ICE57`/`ICE64`), resolve `AppVersion` dynamically from `SHADHIN_VERSION`/`Cargo.toml` (no hardcoded version), use ASCII description and absolute `BuildRoot` paths, pin WiX Toolset to `5.0.2`, and check `$LASTEXITCODE`.

## [0.1.5] - 2026-12-22

### Fixed

- Always start fresh Shadhin desktop sessions from `start_bangla_mode` (default: English) instead of restoring a stale `ime_mode_state.tsv` left over from a previous OS boot.
- Fix Windows PowerShell 5.1 parse error in `install-tsf.ps1` caused by a non-ASCII em-dash in a UTF-8 file without BOM.
- Remove `--keepParent` from macOS portable ZIP packaging so `macos-activate.sh` extracts directly at archive root, and use explicit `[System64Folder]` paths in WiX custom actions.

### Added

- Add additive, non-blocking release artifacts and jobs in `.github/workflows/release.yml`: Arch `.pkg.tar.zst` + `.SRCINFO`, optional Flatpak/Snap template jobs, WiX Toolset `.msi` (with Authenticode signing reuse), Windows portable `.zip`, macOS `.dmg`/`.zip` + optional notarization/stapling, pre-upload smoke checks, optional CycloneDX SBOM, `release-manifest.json`, optional Cosign bundle, and an auto-appended Download & Install Matrix.
- Add unified activation/diagnostic scripts under `packaging/activation/`, store manifest templates (`packaging/homebrew/`, `packaging/winget/`, `packaging/scoop/`, `packaging/flatpak/`, `packaging/snap/`), and `scripts/generate-release-metadata.py`.
- Add best-effort IBus/Fcitx5 cache refresh and `.deb` `postrm` handling in Linux packaging scripts.

## [0.1.4] - 2026-12-21

### Fixed

- Achieve Avro Keyboard 5 phonetic parity across Reph-before-`y`/`w`/`Z` (`PrevState::AfterReph`), ZWJ `র‍্য` (`rZab`), non-greedy `ngk`/`ngg`/`nng` clusters (`সংখ্যা`, `অঙ্ক`/`অংক`, `বঙ্গ`), strict `t'` vs `` t`` `` (`ৎ`), safe `C+া+Z` reordering (`baZ` -> `ব্যা`), and `Stage-2` variant budget headroom (`bristi` -> `বৃষ্টি`).
- Fix Windows 11 Notepad (`RichEditD2DPT` / `NotepadTextBox`) live Bengali preedit shaping via composition-free inline range replacement while preserving native `ITfComposition` in other hosts.
- Move auto-conjunct unjoin expansion before variant capping so `debjani` surfaces `দেবযানী` while explicit `deb,,jani` locks `দেব্জানি`.
- Enable native dragging on the frameless Windows Top Bar and Emoji Picker via `ReleaseCapture` + `PostMessageW(WM_SYSCOMMAND, SC_MOVE | HTCAPTION)`.
- Hide the release GUI startup console window (attaching parent console for `--version`/`--doctor`), keep the tray icon alive after closing Settings, disable tray left-click menu, and avoid mtime-only Windows voice inbox polling.
- Add `ActivateShadhinProfile` export + module definition file (eliminating `LNK4104`), auto-discover Windows Kits `rc.exe` for PE icons, rename locked TSF DLLs during upgrade, and harden AppContainer ACLs and PE export checks in `install-tsf.ps1`.
- Support Ubuntu 22.04 Fcitx5 Utils headers and update `logo.rs` for `usvg` 0.51.

### Added

- Add `phonetic.jo_nukta_shift_j` option (`Shift+J` Jo+Nukta toggle) in config and Settings UI, plus clean-room `sir` -> `স্যার` shortcut.
- Add `make exe` target for Windows release packaging and installer SHA-256 generation.

### Changed

- Migrate `.github/release-drafter.yml` to the `release-drafter@v8` schema and update dependencies (`resvg`, `ureq`, `rubato`, `patch-and-minor-crates`, `release-drafter`).

## [0.1.3] - 2026-12-11

### Fixed

- Use the Fcitx5 Utils event API available in Ubuntu 22.04's 5.0.14 headers.

### Changed

- Centralize product version metadata on the Cargo workspace version for platform packages and installers.

## [0.1.2] - 2026-12-11

### Fixed

- Fixed Linux Fcitx5 addon builds by explicitly locating and linking the Fcitx5 Utils development headers and target.
- Rebuilt release artifacts for both x86_64 and aarch64 Linux.

## [0.1.1] - 2026-12-11

### Fixed

- Resolved the macOS Swift 6 build failure caused by the `BANGLA_CMD_NONE` `UInt32` to `Int32` mismatch.
- Improved macOS IMK controller actor isolation for Swift concurrency diagnostics.
- Updated macOS package and application version metadata to `0.1.1`.
- Expanded the README with feature scope, prerequisites, source install, troubleshooting, and targeted developer commands.

### Changed

- Updated release versions across workspace, Linux packaging, Windows installer, macOS bundle, and GUI metadata.
- Refreshed the project README with platform support, installation, architecture, and verification guidance.
- Fixed ARM Linux Fcitx5 builds by linking and locating the separate Fcitx5 Utils headers and target.

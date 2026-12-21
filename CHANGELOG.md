# Changelog

All notable changes to Shadhin will be documented in this file.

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

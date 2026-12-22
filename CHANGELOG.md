# Changelog

All notable changes to Shadhin will be documented in this file.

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

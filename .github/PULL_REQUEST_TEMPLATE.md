## Description

<!-- Summarize the fix, feature, or optimization concisely. -->

Closes #

## Type of Change

- [ ] Core Phonetic / FST Engine (`core/bangla-core/`, `core/bangla-ffi/`)
- [ ] Offline Voice Engine / `pure_nn` (`engine/bangla-voice/`)
- [ ] Platform Adapter (`linux-ibus`, `linux-wayland`, `linux-fcitx5`, `windows-tsf`, `macos-imk`)
- [ ] GUI Companion (`platforms/bangla-gui/`, `platforms/bangla-gui-support/`)
- [ ] Docs / SVG Assets / Packaging / CI / Scripts

## Architecture & Safety Checklist

- [ ] `make fmt-check` passes
- [ ] `make ci` passes cleanly with zero Clippy warnings (or targeted suite documented below)
- [ ] `make safety-audit` passes (`#![deny(unsafe_code)]`, bounded `Levenshtein::new_with_limit`, zero prod `.unwrap()`/panics, `catch_unwind` at C ABI, zero global keyboard hooks, zero external ORT/CLI binaries)
- [ ] `make ffi-header-check` passes (`bangla_core.h` synced between `core/bangla-ffi` and `platforms/macos-imk`)
- [ ] `make license-audit` + `THIRD_PARTY_NOTICES.md` updated if any dependency changed (no `GPL-3.0` in core/Windows/macOS; Fcitx5 LGPL boundary preserved)
- [ ] `make docs-sync` / `make docs-check` passes if catalogs, themes, SVGs, or docs changed
- [ ] `CHANGELOG.md` updated for user-visible changes

## Verification Evidence

<!-- Paste targeted `cargo test`, `shadhin --doctor`, `make test-full`, or benchmark output if relevant. -->

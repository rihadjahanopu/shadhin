# ADR-0004: Crate-Scoped Permissive Licensing & Isolated Fcitx5 Boundary

## Context

Windows TSF COM DLLs, macOS App Sandbox bundles, and shared Rust core/voice crates require permissive licensing (`MIT OR Apache-2.0`), while Linux `Fcitx5` plugin APIs use `LGPL-2.1-or-later`.

## Decision

1. `core/`, `engine/bangla-voice`, `platforms/linux-ibus`, `platforms/linux-wayland`, `platforms/windows-tsf`, and `platforms/macos-imk` accept strictly permissive dependencies verified by an SPDX boolean evaluator in `scripts/audit_licenses.py` and `cargo deny`.
2. `MPL-2.0` helpers (such as transitive desktop GUI dependencies in `bangla-gui`) stay strictly isolated to the standalone GUI companion binary (`bangla-gui`) or build-time tools (`cbindgen`), never linked into core/IME adapters.
3. The optional Linux Fcitx5 C++20 addon is strictly isolated inside `platforms/linux-fcitx5/`, linking against the permissive `libbangla_ffi.a` C ABI.

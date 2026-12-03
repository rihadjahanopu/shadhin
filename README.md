# Bangla — Offline-First Cross-Platform Bengali IME in Rust

`bangla` is an offline-first, memory-safe, zero-bloat Bengali Input Method Engine (IME) written in pure Rust (`core/`) with thin native OS adapters (`platforms/`) and zero global keyboard hooks.

## Architecture

```
core/
  bangla-core          Pure-Rust phonetic parser (Avro-compatible), Probhat & Jatiya
                       tables, Hasanta conjunct composer, NFC normalizer, bounded FST
                       dictionary + fuzzy ranker (`#![deny(unsafe_code)]`)
  bangla-dict-builder  TSV -> offline `.fst` binary dictionary compiler
  bangla-ffi           Flat `#[repr(C)]` C ABI (`staticlib` + `cdylib`) with mandatory
                       `catch_unwind` panic guards and zero per-keystroke allocations

platforms/
  linux-ibus           Pure-Rust `zbus` IBus D-Bus engine (GNOME Wayland, X11, XWayland)
  linux-wayland        Pure-Rust `wayland-client` `zwp_input_method_v2` client (Sway/KWin)
  linux-fcitx5         Isolated LGPL-2.1-or-later C++20 addon linking `libbangla_ffi.a`
  windows-tsf          Rust `windows-rs` TSF COM DLL (Win32 & UWP AppContainer S-1-16-4096)
  macos-imk            Universal Binary `@MainActor` InputMethodKit `.app` bundle
  bangla-gui-support   Non-windowing `wgpu`/WGSL shaders, Avro themes, `tray-icon` (`ksni`),
                       autostart manifests & Bijoy/Unicode ANSI converter
  bangla-gui           Cross-platform `xgpui` + `wgpu` Avro-parity Settings UI, Floating
                       Top Bar & Interactive Layout Viewer / Avro Mouse
```

## Build & Verification Commands

```bash
# Core engine, FST dictionary builder, and C-ABI FFI tests
cargo test -p bangla-core -p bangla-dict-builder -p bangla-ffi --all-targets

# Build offline dictionary & C ABI smoke binary
cargo run -p bangla-dict-builder -- --input data/bn_words.tsv --output target/bn_seed.fst
cargo build -p bangla-ffi
cc -Wall -Wextra -Werror -Icore/bangla-ffi/include tests/ffi_smoke.c target/debug/libbangla_ffi.a -lpthread -ldl -lm -o /tmp/ffi_smoke && /tmp/ffi_smoke

# Linux Wayland / IBus adapters
cargo test -p bangla-ibus -p bangla-wayland --all-targets

# Cross-check Windows TSF, macOS targets & GUI companion
cargo test -p bangla-windows-tsf --lib
cargo test -p bangla-gui-support --all-targets
cargo check -p bangla-gui
# Note: linking `bangla-gui` binary on Linux requires `libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev`
cargo check -p bangla-windows-tsf --target x86_64-pc-windows-gnu
cargo check -p bangla-ffi --target aarch64-apple-darwin
cargo check -p bangla-ffi --target x86_64-apple-darwin

# Workspace license audit
cargo metadata --format-version=1 | python3 scripts/audit_licenses.py
```

## License Boundaries

All core crates (`bangla-core`, `bangla-dict-builder`, `bangla-ffi`), Linux pure-Rust adapters (`bangla-ibus`, `bangla-wayland`), `windows-tsf`, and `macos-imk` are licensed under `MIT OR Apache-2.0`. The optional C++ Fcitx5 adapter in `platforms/linux-fcitx5` is isolated under `LGPL-2.1-or-later`. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

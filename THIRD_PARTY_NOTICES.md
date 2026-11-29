# Third-Party Notices & License Boundaries

All core workspace crates (`bangla-core`, `bangla-dict-builder`, `bangla-ffi`), pure-Rust Linux adapters (`bangla-ibus`, `bangla-wayland`), Windows TSF DLL (`bangla-windows-tsf`), and macOS IMK bundle (`platforms/macos-imk`) are authored under permissive licensing (`MIT OR Apache-2.0`) with clean-room phonetic rules and a permissive seed Bengali wordlist.

## Audited Dependencies

| Component / Crate | License | Scope | Boundary / Notes |
| :--- | :--- | :--- | :--- |
| `fst` (`levenshtein` feature) | `MIT OR Unlicense` | Core dictionary FST + bounded DFA | Permissive; dual-licensed |
| `memmap2` | `MIT OR Apache-2.0` | Core dictionary read-only `mmap` | Permissive |
| `unicode-normalization` | `(MIT OR Apache-2.0) AND Unicode-3.0` | Core NFC normalization | Permissive; Unicode-3.0 data notice applies |
| `thiserror` | `MIT OR Apache-2.0` | Error definitions | Permissive |
| `bitflags` | `MIT OR Apache-2.0` | Modifier bitmasks | Permissive |
| `libc` | `MIT OR Apache-2.0` | C-ABI types in `bangla-ffi` | Permissive |
| `zbus` (default `async-io`) | `MIT` | `platforms/linux-ibus` D-Bus client/server | Permissive; communicates with IBus daemon over D-Bus IPC |
| `wayland-client`, `wayland-protocols`, `wayland-protocols-misc`, `wayland-protocols-wlr` | `MIT` | `platforms/linux-wayland` | Permissive |
| `windows` (`windows-rs`) | `MIT OR Apache-2.0` | `platforms/windows-tsf` | Permissive Microsoft Windows API bindings |
| `cbindgen` | `MPL-2.0` | Build-time only header tooling (optional) | Build-time tool only; not linked into runtime binaries |
| `proptest`, `criterion` | `MIT OR Apache-2.0` | `dev-dependencies` only | Test/benchmark only; excluded from release binaries |
| `Fcitx5` C++ addon headers/ABI | `LGPL-2.1-or-later` | `platforms/linux-fcitx5` only | Isolated Linux-only plugin linking permissive `libbangla_ffi.a` |

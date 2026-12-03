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
| `cbindgen` | `MPL-2.0` | Build-time only header tooling (`xgpui-apple` / optional FFI codegen) | Build-time tool only; not linked into runtime binaries |
| `xgpui`, `xgpui-platform`, `xgpui-wgpu`, `xgpui-shader` | `Apache-2.0` | `platforms/bangla-gui` UI & WGSL shader layer | Standalone Settings/Tray companion binary only (never linked into core/IME adapters) |
| `wgpu` (`30.0.2`), `cosmic-text`, `harfrust`, `tray-icon`, `muda` | `MIT OR Apache-2.0` | `platforms/bangla-gui` GPU renderer, text shaping & system tray | Permissive; `tray-icon` uses `ksni` (`Unlicense`) on Linux |
| `zed-font-kit` -> `dwrote` (Win32) / `option-ext` | `MPL-2.0` (isolated) | `platforms/bangla-gui` only (transitive font/dir helpers) | Isolated to standalone GUI binary; zero `MPL-2.0` runtime deps in `core/` or IME adapters |
| `proptest`, `criterion` | `MIT OR Apache-2.0` | `dev-dependencies` only | Test/benchmark only; excluded from release binaries |
| `Fcitx5` C++ addon headers/ABI | `LGPL-2.1-or-later` | `platforms/linux-fcitx5` only | Isolated Linux-only plugin linking permissive `libbangla_ffi.a` |

## Datasets & Algorithmic Acknowledgements

- **IndicCorp V2 Bengali Word Frequency Counts (`data/bn_words.tsv` -> `data/bn_seed.fst`)**:
  - Derived from `ai4bharat/IndicCorpV2` (Doddapaneni et al., ACL 2023) via frequency counts prepared in `upodesh` (`MIT`).
  - **License**: **CC0-1.0** (Creative Commons Public Domain Dedication).
- **Algorithmic / Linguistic Design Acknowledgements**:
  - Canonical NFC nukta composition-exclusion folding (`ড়`/`ঢ়`/`য়`) and legacy Khanda Ta normalization (`ত্‍` -> `ৎ`) informed by `krom` (`MIT`).
  - Phonetic confusion equivalences informed by public IPA phoneme alignments (`ipa.bangla.gov.bd`) and `upodesh` (`MIT`).

# ADR-0001: Single Source of Truth in Safe Rust `bangla-core` + Panic-Guarded C ABI

## Context

Supporting Linux (`IBus`, `Wayland`, `Fcitx5`), Windows (`TSF`), and macOS (`InputMethodKit`) leads to subtle Bengali typing divergence, crashes, or duplicated phonetic tables if language rules live in per-OS code.

## Decision

1. All Avro Phonetic rules, fixed layouts (`Probhat`, `National/Jatiya`), conjunct (`Hasanta`) normalization, Unicode NFC folding, bounded `Levenshtein::new_with_limit` (`<= 32` UTF-8 bytes, `<= 10_000` DFA states), `SmartCache` frecency, and host command dispatch live exclusively in `core/bangla-core/`.
2. `core/bangla-core` enforces `#![deny(unsafe_code)]`, isolating read-only `Mmap` behind pre/post regular-file metadata checks in `core/bangla-core/src/dict/mmap.rs`.
3. `core/bangla-ffi/` wraps every `extern "C"` entrypoint in `std::panic::catch_unwind`, exports a byte-verified `bangla_core.h` shared with macOS Swift/ObjC and Linux C++20 Fcitx5, and keeps workspace `[profile.release]` on `panic = "unwind"`.
4. Hot keystroke paths use reusable `EngineScratch` buffers (`bangla-core`) and a flat `candidate_arena` byte buffer (`bangla-ffi`) to minimize per-key allocations.

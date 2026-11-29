---
trigger: always_on
---

# Core Rust & FFI Safety Invariants

- Keep all Bengali phonetic rules, fixed layout tables, conjunct composition, and candidate ranking inside `core/bangla-core/`.
- Keep `core/bangla-core` free of `unsafe` code (`#![deny(unsafe_code)]`); isolate `memmap2::Mmap::map` inside a single audited dictionary loader module with explicit `SAFETY:` invariant comments explaining immutable read-only `.fst` backing.
- Always construct `fst::automaton::Levenshtein` via `Levenshtein::new_with_limit` (never unbounded `Levenshtein::new`), enforce a query length cap (`<= 32` UTF-8 bytes) and edit distance cap (`<= 2`), and fall back to exact/prefix FST search if `LevenshteinError::TooManyStates` is returned.
- Never allow Rust panics to unwind across `extern "C"` or COM ABI boundaries: avoid `.unwrap()`/`.expect()` in production paths and wrap every `extern "C"` function in `core/bangla-ffi/` with `std::panic::catch_unwind`.
- Never pass or store OS UI/client pointers (`IMKInputController`, `IMKTextInput`, `NSEvent`, `NSPanel`, `ITfContext`, `HWND`) in Rust state.

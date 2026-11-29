---
name: core-rust-verify
description: Verifies the pure-Rust Bengali IME core, bounded FST dictionary builder, C-ABI FFI header parity, and workspace license hygiene. Use when modifying core/bangla-core, core/bangla-dict-builder, or core/bangla-ffi.
---

# Core Rust Verification Procedure

Run these checks after modifying any file under `core/` or `data/`:

1. Run all Rust unit, property, transliteration, conjunct, and bounded-Levenshtein tests:
   ```bash
   cargo test -p bangla-core -p bangla-dict-builder -p bangla-ffi --all-targets
   ```
2. Build the offline `.fst` dictionary artifact from the clean-room word frequency list:
   ```bash
   cargo run -p bangla-dict-builder -- --input data/bn_words.tsv --output target/bn.fst
   ```
3. Compile and run the C-ABI smoke test against `libbangla_ffi.a` and `core/bangla-ffi/include/bangla_core.h`:
   ```bash
   cargo build -p bangla-ffi
   cc -Wall -Wextra -Werror -Icore/bangla-ffi/include tests/ffi_smoke.c target/debug/libbangla_ffi.a -lpthread -ldl -lm -o /tmp/ffi_smoke && /tmp/ffi_smoke
   ```
4. Audit workspace crate licenses before committing dependency changes:
   ```bash
   cargo metadata --format-version=1 | python3 scripts/audit_licenses.py
   ```
5. Verify no `unsafe` crept into `core/bangla-core/src/phonetic` or `engine` and no `Levenshtein::new(` unbounded calls exist:
   ```bash
   rg -n "Levenshtein::new\(|unsafe " core/bangla-core/
   ```

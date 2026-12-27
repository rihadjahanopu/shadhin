# Contributing to Shadhin

Thank you for helping improve **Shadhin**. This project builds an offline-first, memory-safe Bengali Input Method Engine and zero-external-binary Voice-to-Text engine in Rust.

## Core Architecture & Engineering Rules

Please review [AGENTS.md](AGENTS.md) and `.agents/rules/` before opening a PR:

1. **Single Source of Truth**: Keep all Bengali phonetic parsing, Probhat/Jatiya layouts, conjunct composition, NFC folding, dictionary ranking, and ASR confusion rescoring in `core/bangla-core/`.
2. **Memory Safety**:
   - `core/bangla-core` and `engine/bangla-voice` enforce `#![deny(unsafe_code)]`.
   - Zero `.unwrap()` or `.expect()` in production paths under `core/` or `engine/`.
   - Every `extern "C"` entrypoint in `core/bangla-ffi` must stay wrapped in `std::panic::catch_unwind`.
   - Fuzzy FST queries must enforce `Levenshtein::new_with_limit` with length and DFA state caps.
3. **Zero External Binaries (`engine/bangla-voice`)**: Never introduce `Command::new(...)`, `ort::`, or external `libonnxruntime` dynamic loading inside `engine/bangla-voice/src/`.
4. **Zero Global Hooks**: Never install OS-wide keyboard listeners (`WH_KEYBOARD_LL`, `CGEventTapCreate`, `XGrabKey`, `XRecord`, `/dev/input/event*`) or use `IMKCandidates` on macOS.
5. **Strict License Hygiene**: Keep `core/`, `engine/`, and OS IME adapters strictly compatible with `MIT OR Apache-2.0` permissive crates (and keep the optional `LGPL-2.1-or-later` C++ plugin isolated to `platforms/linux-fcitx5/`). Update [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) whenever adding dependencies.

## Required Local Checks

Install local Git hooks once (optional):

```bash
make hooks
```

Run the full CI verification suite (or the visual 7-gate runner) before submitting a pull request:

```bash
make test-full
make ci
make audit
make bench
```

See [architecture/adr/README.md](architecture/adr/README.md) and [SECURITY.md](SECURITY.md) for core design invariants and vulnerability disclosure rules.

If you modify `core/bangla-ffi/include/bangla_core.h`, keep it byte-identical with `platforms/macos-imk/Sources/BanglaCBridge/include/bangla_core.h`:

```bash
make ffi-header-sync
```

If you modify `data/bn_words.tsv`, `core/bangla-core/src/conjuncts.rs`, `phonetic/shortcuts.rs`, `phonetic/suffix.rs`, `emoji/data.rs`, `layout/mod.rs`, or `platforms/bangla-gui-support/src/theme.rs`, regenerate and verify the README tables and SVG assets:

```bash
make docs-sync
make docs-check
```

## Licensing

By contributing to `core/`, `engine/`, or the Rust/Swift adapters under `platforms/` (excluding `platforms/linux-fcitx5/`), you agree that your contributions are dual-licensed under `MIT OR Apache-2.0` ([LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE)). Contributions inside `platforms/linux-fcitx5/` follow its isolated `LGPL-2.1-or-later` boundary.

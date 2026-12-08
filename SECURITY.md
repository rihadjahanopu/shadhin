# Security Policy — Shadhin (`bangla`)

Shadhin is an offline-first Bengali Input Method Engine (IME) and pure-Rust voice dictation engine. Because IMEs sit inside sensitive desktop text sessions, Shadhin enforces strict structural security and privacy invariants verified in CI (`make safety-audit`).

## Architectural Security Guarantees

1. **Zero Global Keyboard Hooks**: Shadhin never installs OS-wide keyboard listeners (`SetWindowsHookEx(WH_KEYBOARD_LL)`, `CGEventTapCreate`, `XGrabKey`, `XRecord`, or `/dev/input/event*`). Keystrokes enter only through native OS IME frameworks (`IBus`, Wayland `zwp_input_method_v2`, `Fcitx5`, Windows `TSF`, macOS `InputMethodKit`) when text focus is active.
2. **Offline-First & Zero Telemetry**: Phonetic transliteration, fixed layouts (`Probhat`/`Jatiya`), dictionary lookup, smart word cache (`SmartCache`), and voice decoding run locally without network telemetry. Privacy filtering in `SmartCache` excludes numeric tokens, URLs, and short noise.
3. **Memory & FFI Safety**:
   - `core/bangla-core` and `engine/bangla-voice` enforce `#![deny(unsafe_code)]`, isolating read-only FST memory mapping in `core/bangla-core/src/dict/mmap.rs` with regular-file verification before `Mmap::map`.
   - Fuzzy FST queries use `fst::automaton::Levenshtein::new_with_limit` with capped query byte length (`<= 32`) and capped DFA states (`<= 10_000`).
   - Every `extern "C"` FFI boundary in `core/bangla-ffi` wraps execution in `std::panic::catch_unwind`.
4. **Fail-Closed Archive & Binary Integrity**:
   - Voice model downloads (`pure_fetch.rs`) and self-updates verify TLS over pure-Rust `rustls` + OS CA roots, enforce archive path-traversal guards, verify `.sha256` digests fail-closed, and reject malformed/oversized inputs cleanly.

## Supported Versions

| Version | Supported |
| :--- | :--- |
| `0.1.x` (`main`) | Yes (Security & bug fixes) |

## Reporting a Vulnerability

Please do **not** open public GitHub Issues for security vulnerabilities (FFI UB, path traversal, privilege escalation in installers/TSF ACLs, or crafted model/dictionary crashers).

- Report privately via **GitHub Security Advisories** (`Security` -> `Report a vulnerability`).
- Please include exact OS/IME backend, minimal reproducer or crafted input metadata, and if relevant the sanitized output of diagnostic checks (`make safety-audit` or `shadhin --doctor`).

## Local Security Audit Commands

```bash
make safety-audit
make license-audit
make audit
```

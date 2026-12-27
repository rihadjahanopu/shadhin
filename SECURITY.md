# Security Policy — Shadhin

Shadhin is an offline-first Bengali Input Method Engine (IME) and pure-Rust voice dictation engine. Because IMEs operate inside sensitive desktop text sessions, Shadhin enforces strict structural security and privacy invariants verified continuously in CI (`make safety-audit`, `CodeQL`, `cargo-audit`, and `cargo-deny`).

## Architectural Security Guarantees

1. **Zero Global Keyboard Hooks**: Shadhin never installs OS-wide keyboard listeners (`SetWindowsHookEx(WH_KEYBOARD_LL)`, `CGEventTapCreate`, `XGrabKey`, `XRecord`, or `/dev/input/event*`). Keystrokes arrive strictly through native OS IME frameworks (`IBus`, Wayland `zwp_input_method_v2`, `Fcitx5`, Windows `TSF`, macOS `InputMethodKit`) when text focus is active.
2. **Offline-First & Zero Telemetry**: Phonetic transliteration, all 7 fixed/phonetic layouts, dictionary lookup, habit learning (`SmartCache`), and voice decoding run locally without telemetry. Privacy filtering in `SmartCache` excludes numeric tokens, URLs, and short noise.
3. **Memory & FFI Safety**:
   - `core/bangla-core` and `engine/bangla-voice` enforce `#![deny(unsafe_code)]`, isolating read-only FST memory mapping in `core/bangla-core/src/dict/mmap.rs` behind regular-file checks prior to `Mmap::map`.
   - Fuzzy FST queries use `fst::automaton::Levenshtein::new_with_limit` with capped query length (`<= 32` UTF-8 bytes) and capped DFA states (`<= 10_000`).
   - Every `extern "C"` FFI entrypoint in `core/bangla-ffi` wraps execution in `std::panic::catch_unwind`.
4. **Fail-Closed Downloads, Archive Extraction & Self-Update Integrity**:
   - Voice model downloads (`pure_fetch.rs`) and opt-in in-app self-updates (`self_update.rs` / `updater.rs`, `check_for_updates = false` by default) use pure-Rust `rustls` + OS CA roots, reject path traversal and oversized archives, and verify SHA-256 digests and binary magic headers fail-closed before executing or swapping files.
5. **Supply-Chain Verification**:
   - Published releases ship `SHA256SUMS.txt`, per-file `.sha256` checksums, and SLSA build provenance attestations (`actions/attest-build-provenance@v4`).
   - Windows release scripts include Authenticode signing hooks; macOS release scripts support Developer ID signing and notarization when secrets are configured.
   - CI runs `CodeQL` (`actions` + `cpp`), `cargo-audit`, `cargo-deny`, `scripts/audit_licenses.py`, and `docs-check.yml`.

## Supported Versions

| Version | Supported |
| :--- | :--- |
| Latest `0.1.x` (`main`) | Yes — security and bug fixes |
| Older `0.1.x` releases | Upgrade to latest release |

## Reporting a Vulnerability

Please do **not** open public GitHub Issues for security vulnerabilities (FFI UB, path traversal, privilege escalation in installers/TSF ACLs, update-verification bypasses, or crafted dictionary/model crashers).

- Report privately via **GitHub Security Advisories** (**Security → Report a vulnerability**).
- Include the Shadhin version, OS and IME backend, minimal reproduction steps or crafted-input metadata, and (when helpful) sanitized output from `make safety-audit` or `shadhin --doctor --json`.
- Maintainers aim to acknowledge valid private reports promptly and coordinate a fix before public disclosure.

## Local Security & Integrity Commands

```bash
make safety-audit
make ffi-header-check
make license-audit
make docs-check
make audit
```

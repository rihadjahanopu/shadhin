# Bangla IME Workspace Invariants

This repository implements an offline-first, zero-bloat cross-platform Bengali Input Method Engine (IME) in Rust (`core/`) with thin native OS adapters (`platforms/`).

## Core Architecture Rules

1. **Single Source of Truth in `core/`**:
   - Bengali phonetic parsing, fixed layout mapping (Probhat/Jatiya), conjunct (`Hasanta` / `যুক্তাক্ষর`) formation, NFC Unicode normalization, dictionary lookup, and candidate ranking belong exclusively in `core/bangla-core/`.
   - Platform adapters must remain thin protocol/UI shells that translate OS key events into `bangla-core` / `bangla-ffi` calls and apply returned preedit/commit/candidate updates.
2. **Option A In-Process Integration**:
   - Native adapters link directly to `bangla-core` (Rust adapters) or `bangla-ffi` (`#[repr(C)]` staticlib/cdylib for C++/Swift). Do not introduce background engine daemons over pipes/sockets unless explicitly approved.
3. **Memory Safety & Bounded Work**:
   - `core/bangla-core/` enforces `#![deny(unsafe_code)]` (read-only `memmap2` dictionary mapping is isolated in a dedicated audited module).
   - Fuzzy dictionary queries using `fst::automaton::Levenshtein` must enforce both a maximum query length (`<= 32` UTF-8 bytes) and an explicit DFA state limit (`Levenshtein::new_with_limit(..., STATE_LIMIT)` with `STATE_LIMIT <= 10_000`) with deterministic fallback to exact/prefix search on `TooManyStates`.
   - Never `.unwrap()`, `.expect()`, or panic across `extern "C"` or COM boundaries. Wrap every `extern "C"` entrypoint in `std::panic::catch_unwind`.

## Forbidden Patterns

- **NEVER** install OS-wide global keyboard hooks (`SetWindowsHookEx(WH_KEYBOARD_LL)`, `CGEventTapCreate`, `XGrabKey`, `XRecord`, or `/dev/input/event*` sniffing).
- **NEVER** pass or store native OS/UI/client pointers (`IMKInputController`, `IMKTextInput`, `NSEvent`, `NSPanel`, `ITfContext`, `HWND`) inside Rust core structs or FFI handles.
- **NEVER** use `IMKCandidates` on macOS; use a single shared `@MainActor` custom `NSPanel`.
- **NEVER** split `ITfTextInputProcessor` / `ITfTextInputProcessorEx` and `ITfKeyEventSink` across separate COM identities on Windows; they must share one `IUnknown` / `QueryInterface` implementation.
- **NEVER** embed GPL-3.0 code or non-permissive datasets inside `core/`, `windows-tsf/`, or `macos-imk/`.

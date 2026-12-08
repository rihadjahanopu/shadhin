# ADR-0003: Zero Global Keyboard Hooks & Native IME Integration

## Context

Installing OS-wide keyboard sniffers (`WH_KEYBOARD_LL`, `CGEventTapCreate`, `XGrabKey`, `XRecord`, `/dev/input/event*`) creates security/antivirus flags, Wayland incompatibilities, UWP/AppContainer failures, and macOS sandbox rejections.

## Decision

1. Shadhin strictly prohibits global keyboard hooks across all workspace crates, enforced in CI by `make safety-audit`.
2. Keystrokes enter solely via focused native OS IME sessions:
   - Linux: IBus D-Bus (`zbus`), Wayland `zwp_input_method_v2`, and Fcitx5 C++20 addon.
   - Windows: Unified `ITfTextInputProcessorEx` + `ITfKeyEventSink` COM server with UWP/AppContainer ACLs.
   - macOS: App-Sandbox-clean `IMKInputController` with custom `@MainActor NSPanel` candidate UI (never `IMKCandidates`).
3. Focused IME hotkeys (`F7`/`Ctrl+Alt+V`, `F8`, `F9`) dispatch through `Engine::match_host_command` into `VoiceIpc` without sniffing unfocused applications.

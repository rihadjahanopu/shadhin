---
trigger: model_decision
description: Apply when editing, reviewing, or packaging the macOS InputMethodKit bundle under platforms/macos-imk.
---

# macOS InputMethodKit & App Sandbox Rules

- **Concurrency & Pointer Isolation**: Keep all `IMKServer`, `IMKInputController`, `IMKTextInput`, and `NSPanel` calls strictly `@MainActor`. Never pass or store Objective-C/UI/client pointers in Rust.
- **IMKServer Controller-Leak Mitigation**: Maintain a `@MainActor` address-keyed session pool keyed by controller instance address (`ObjectIdentifier` / pointer integer) and perform per-event `adopt(client:)` verification against the active `IMKTextInput` client proxy; optionally prune dead `_controllers` entries via an isolated MRC helper.
- **Candidate UI**: Render candidates using a single reused custom `NSPanel` (`.nonactivatingPanel`, `.floating`). Never instantiate `IMKCandidates`.
- **Bundle & Sandbox Entitlements**:
  - `Info.plist`: `LSBackgroundOnly = 1`, `InputMethodConnectionName = $(PRODUCT_BUNDLE_IDENTIFIER)_Connection`, `InputMethodServerControllerClass`, `tsInputMethodCharacterRepertoireKey = ["Beng"]`.
  - Entitlements: `com.apple.security.app-sandbox`, `com.apple.security.temporary-exception.mach-register.global-name` (`$(PRODUCT_BUNDLE_IDENTIFIER)_Connection`), and `com.apple.security.shared-preference.read-write` (`$(PRODUCT_BUNDLE_IDENTIFIER)`).
- Never use `CGEventTapCreate` or global input monitoring.

# Shadhin macOS InputMethodKit Adapter (`platforms/macos-imk`)

Universal Binary (`arm64` + `x86_64`) `InputMethodKit` input method app bundle linking statically against `libbangla_ffi.a` (`MIT OR Apache-2.0`).

## Architectural Hardening

- **`@MainActor` Strict Concurrency & Pointer Isolation**: All `IMKServer`, `IMKInputController`, `IMKTextInput`, and `NSPanel` interactions remain strictly `@MainActor` in Swift. Rust owns only `BanglaEngine*` opaque handles and never receives or stores Objective-C or UI pointers.
- **`IMKServer` Leak Mitigation**: `BanglaSessionPool` keys sessions by controller memory address and performs per-event `adopt(controller:client:)` checks across Caps Lock / focus transitions, plus an isolated MRC (`-fno-objc-arc`) KVC cleanup shim (`IMKServerPruning.m`) with safe `@try/@catch` fallback.
- **Custom Reused `NSPanel`**: Single `@MainActor` non-activating floating panel anchored via `IMKTextInput.attributes(forCharacterIndex:lineHeightRectangle:)`. Zero `IMKCandidates` usage.
- **App Sandbox + `Info.plist`**: Declares `LSBackgroundOnly = true`, `InputMethodConnectionName = $(PRODUCT_BUNDLE_IDENTIFIER)_Connection`, `tsInputMethodCharacterRepertoireKey = ["Beng"]`, `com.apple.security.app-sandbox`, `mach-register.global-name`, and `shared-preference.read-write`.

## Build & Package Universal `.app` (macOS + Xcode Command Line Tools)

```bash
chmod +x platforms/macos-imk/scripts/*.sh
./platforms/macos-imk/scripts/build-macos-universal.sh
./platforms/macos-imk/scripts/package-macos-pkg.sh
./platforms/macos-imk/scripts/package-macos-dmg-zip.sh
swift test --package-path platforms/macos-imk
```

To install locally for your macOS user account:

```bash
rm -rf ~/Library/Input\ Methods/Shadhin.app
cp -R target/Shadhin.app ~/Library/Input\ Methods/Shadhin.app
./packaging/activation/macos-activate.sh --doctor
```

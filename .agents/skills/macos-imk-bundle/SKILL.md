---
name: macos-imk-bundle
description: Builds the Universal Binary macOS InputMethodKit bundle (Apple Silicon and Intel), verifies MainActor/App Sandbox compliance, and signs the .app bundle. Use when modifying platforms/macos-imk.
---

# macOS InputMethodKit Universal Bundle Procedure

1. From any host (cross-check FFI staticlib compilation):
   ```bash
   cargo check -p bangla-ffi --target aarch64-apple-darwin
   cargo check -p bangla-ffi --target x86_64-apple-darwin
   ```
2. On macOS (Xcode / Swift toolchain):
   - Run `platforms/macos-imk/scripts/build-macos-universal.sh` to compile `libbangla_ffi.a` for `aarch64-apple-darwin` and `x86_64-apple-darwin`, combine with `lipo -create`, compile `@MainActor` Swift + optional MRC pruning shim, embed `Info.plist` and `bn.fst`, and codesign with `BanglaIME.entitlements`.
3. Verify bundle metadata & entitlements:
   - Confirm `LSBackgroundOnly = 1`, `InputMethodConnectionName = $(PRODUCT_BUNDLE_IDENTIFIER)_Connection`, `InputMethodServerControllerClass = BanglaInputController`, and `tsInputMethodCharacterRepertoireKey = ["Beng"]`.
   - Confirm `codesign -d --entitlements :-` includes `com.apple.security.app-sandbox`, `com.apple.security.temporary-exception.mach-register.global-name`, and `com.apple.security.shared-preference.read-write`.
4. Verify zero `IMKCandidates` usage and zero leaked Rust pointers across focus/Caps Lock transitions.

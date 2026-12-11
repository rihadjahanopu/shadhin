#!/usr/bin/env bash
set -euo pipefail

# Builds a Universal Binary (`arm64` + `x86_64`) signed macOS InputMethodKit `.app` bundle.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
CARGO_VER="$(grep -m1 '^version' "$ROOT_DIR/Cargo.toml" | sed -E 's/.*"([^"]+)".*/\1/' | tr -d '[:space:]')"
PKG_VERSION="${PKG_VERSION:-${CARGO_VER:-0.1.1}}"
MACOS_DIR="$ROOT_DIR/platforms/macos-imk"
PRODUCT_BUNDLE_IDENTIFIER="${PRODUCT_BUNDLE_IDENTIFIER:-dev.shadhin.inputmethod.Shadhin}"
SIGN_IDENTITY="${MACOS_SIGN_IDENTITY:--}"
OUT_APP="${OUT_APP:-$ROOT_DIR/target/Shadhin.app}"

echo "[1/5] Syncing FFI header..."
cp "$ROOT_DIR/core/bangla-ffi/include/bangla_core.h" \
   "$MACOS_DIR/Sources/BanglaCBridge/include/bangla_core.h"

echo "[2/5] Building libbangla_ffi.a for aarch64-apple-darwin and x86_64-apple-darwin..."
cargo build --release --manifest-path "$ROOT_DIR/Cargo.toml" -p bangla-ffi --target aarch64-apple-darwin
cargo build --release --manifest-path "$ROOT_DIR/Cargo.toml" -p bangla-ffi --target x86_64-apple-darwin

UNIV_LIB_DIR="$ROOT_DIR/target/universal-apple-darwin"
mkdir -p "$UNIV_LIB_DIR"
lipo -create \
  "$ROOT_DIR/target/aarch64-apple-darwin/release/libbangla_ffi.a" \
  "$ROOT_DIR/target/x86_64-apple-darwin/release/libbangla_ffi.a" \
  -output "$UNIV_LIB_DIR/libbangla_ffi.a"

echo "[3/5] Compiling universal Objective-C MRC shim + @MainActor Swift IMK frontend..."
BUILD_TMP="$ROOT_DIR/target/macos-imk-build"
mkdir -p "$BUILD_TMP"

clang -c -arch arm64 -mmacosx-version-min=13.0 -fno-objc-arc \
  -I"$MACOS_DIR/Sources/BanglaCBridge/include" \
  "$MACOS_DIR/Sources/BanglaCBridge/IMKServerPruning.m" \
  -o "$BUILD_TMP/IMKServerPruning_arm64.o"

clang -c -arch x86_64 -mmacosx-version-min=13.0 -fno-objc-arc \
  -I"$MACOS_DIR/Sources/BanglaCBridge/include" \
  "$MACOS_DIR/Sources/BanglaCBridge/IMKServerPruning.m" \
  -o "$BUILD_TMP/IMKServerPruning_x86_64.o"

SDKROOT="$(xcrun --show-sdk-path)"
SWIFT_FILES=(
  "$MACOS_DIR/Sources/BanglaIME/AppMain.swift"
  "$MACOS_DIR/Sources/BanglaIME/KeyTranslator.swift"
  "$MACOS_DIR/Sources/BanglaIME/EngineBridge.swift"
  "$MACOS_DIR/Sources/BanglaIME/CandidatePanel.swift"
  "$MACOS_DIR/Sources/BanglaIME/BanglaSessionPool.swift"
  "$MACOS_DIR/Sources/BanglaIME/BanglaInputController.swift"
)

swiftc -target arm64-apple-macos13.0 -sdk "$SDKROOT" -O -parse-as-library \
  -strict-concurrency=complete \
  -import-objc-header "$MACOS_DIR/Sources/BanglaCBridge/include/BanglaCBridge.h" \
  -I"$MACOS_DIR/Sources/BanglaCBridge/include" \
  "${SWIFT_FILES[@]}" "$BUILD_TMP/IMKServerPruning_arm64.o" "$UNIV_LIB_DIR/libbangla_ffi.a" \
  -framework Cocoa -framework Carbon -framework InputMethodKit \
  -o "$BUILD_TMP/BanglaIME_arm64"

swiftc -target x86_64-apple-macos13.0 -sdk "$SDKROOT" -O -parse-as-library \
  -strict-concurrency=complete \
  -import-objc-header "$MACOS_DIR/Sources/BanglaCBridge/include/BanglaCBridge.h" \
  -I"$MACOS_DIR/Sources/BanglaCBridge/include" \
  "${SWIFT_FILES[@]}" "$BUILD_TMP/IMKServerPruning_x86_64.o" "$UNIV_LIB_DIR/libbangla_ffi.a" \
  -framework Cocoa -framework Carbon -framework InputMethodKit \
  -o "$BUILD_TMP/BanglaIME_x86_64"

echo "[4/5] Assembling $OUT_APP..."
rm -rf "$OUT_APP"
mkdir -p "$OUT_APP/Contents/MacOS" "$OUT_APP/Contents/Resources"
lipo -create "$BUILD_TMP/BanglaIME_arm64" "$BUILD_TMP/BanglaIME_x86_64" \
  -output "$OUT_APP/Contents/MacOS/Shadhin"

sed "s|\$(PRODUCT_BUNDLE_IDENTIFIER)|$PRODUCT_BUNDLE_IDENTIFIER|g" \
  "$MACOS_DIR/Resources/Info.plist" > "$OUT_APP/Contents/Info.plist"
if command -v plutil >/dev/null 2>&1; then
  plutil -replace CFBundleShortVersionString -string "$PKG_VERSION" "$OUT_APP/Contents/Info.plist" >/dev/null 2>&1 || true
fi

STAGED_ENTITLEMENTS="$BUILD_TMP/Shadhin.entitlements"
sed "s|\$(PRODUCT_BUNDLE_IDENTIFIER)|$PRODUCT_BUNDLE_IDENTIFIER|g" \
  "$MACOS_DIR/Resources/BanglaIME.entitlements" > "$STAGED_ENTITLEMENTS"

cp "$ROOT_DIR/data/bn_seed.fst" "$OUT_APP/Contents/Resources/bn_seed.fst"
cp "$ROOT_DIR/data/icons/shadhin.svg" "$OUT_APP/Contents/Resources/shadhin.svg"
if [[ -f "$MACOS_DIR/Resources/Shadhin.png" ]] && command -v sips >/dev/null 2>&1; then
  sips -s format tiff "$MACOS_DIR/Resources/Shadhin.png" --out "$OUT_APP/Contents/Resources/Shadhin.tiff" >/dev/null || true
fi

echo "[5/5] Codesigning with App Sandbox & Mach registration entitlements..."
codesign --force --options runtime --entitlements "$STAGED_ENTITLEMENTS" \
  --sign "$SIGN_IDENTITY" "$OUT_APP"

codesign -dv --entitlements :- "$OUT_APP"
lipo -info "$OUT_APP/Contents/MacOS/Shadhin"

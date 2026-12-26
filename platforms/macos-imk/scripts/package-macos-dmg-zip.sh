#!/usr/bin/env bash
set -euo pipefail

# Builds additive macOS distribution artifacts alongside shadhin-macos-universal.pkg:
# - target/dist/shadhin-macos-universal.dmg (drag-install image with symlinks, icon, activation helper)
# - target/dist/shadhin-macos-universal-portable.zip (portable universal archive)

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
PROJECT_VERSION="$(python3 "$ROOT_DIR/scripts/project_version.py")"
PKG_VERSION="${PKG_VERSION:-$PROJECT_VERSION}"
APP_PATH="${APP_PATH:-$ROOT_DIR/target/Shadhin.app}"
GUI_STAGE="$ROOT_DIR/target/macos-pkg-stage/Applications/Shadhin.app"
OUT_DIR="${OUT_DIR:-$ROOT_DIR/target/dist}"
DMG_STAGE="$ROOT_DIR/target/macos-dmg-stage"
ZIP_STAGE="$ROOT_DIR/target/macos-zip-stage"
OUT_DMG="$OUT_DIR/shadhin-macos-universal.dmg"
OUT_ZIP="$OUT_DIR/shadhin-macos-universal-portable.zip"

if [[ ! -d "$APP_PATH" ]]; then
  "$ROOT_DIR/platforms/macos-imk/scripts/build-macos-universal.sh"
fi

rm -rf "$DMG_STAGE" "$ZIP_STAGE"
mkdir -p "$DMG_STAGE/InputMethods" "$ZIP_STAGE/InputMethods" "$OUT_DIR"

cp -R "$APP_PATH" "$DMG_STAGE/InputMethods/Shadhin.app"
cp -R "$APP_PATH" "$ZIP_STAGE/InputMethods/Shadhin.app"
ln -s "/Library/Input Methods" "$DMG_STAGE/Input Methods"

if [[ -d "$GUI_STAGE" ]]; then
  cp -R "$GUI_STAGE" "$DMG_STAGE/Shadhin.app"
  cp -R "$GUI_STAGE" "$ZIP_STAGE/Shadhin.app"
  ln -s "/Applications" "$DMG_STAGE/Applications"
fi

install -m 755 "$ROOT_DIR/packaging/activation/macos-activate.sh" "$DMG_STAGE/macos-activate.sh"
install -m 755 "$ROOT_DIR/packaging/activation/macos-activate.sh" "$ZIP_STAGE/macos-activate.sh"

cat > "$DMG_STAGE/README-INSTALL.txt" <<EOF
Shadhin v${PKG_VERSION} — macOS Universal (Apple Silicon + Intel)

Recommended: Use shadhin-macos-universal.pkg for zero-setup installation.

Manual DMG installation:
1. Drag InputMethods/Shadhin.app into the "Input Methods" symlink (/Library/Input Methods/).
2. (Optional) Drag Shadhin.app into the "Applications" symlink (/Applications/).
3. Run: bash macos-activate.sh
   (Shadhin uses native InputMethodKit; Input Monitoring permission is NOT required.)
4. Press F12 anywhere to toggle English and বাংলা.
EOF
cp "$DMG_STAGE/README-INSTALL.txt" "$ZIP_STAGE/README-INSTALL.txt"

for lic in LICENSE-MIT LICENSE-APACHE THIRD_PARTY_NOTICES.md; do
  if [[ -f "$ROOT_DIR/$lic" ]]; then
    cp "$ROOT_DIR/$lic" "$DMG_STAGE/"
    cp "$ROOT_DIR/$lic" "$ZIP_STAGE/"
  fi
done

if command -v hdiutil >/dev/null 2>&1; then
  rm -f "$OUT_DMG"
  hdiutil create \
    -volname "Shadhin ${PKG_VERSION}" \
    -srcfolder "$DMG_STAGE" \
    -ov \
    -format UDZO \
    "$OUT_DMG"
  hdiutil verify "$OUT_DMG"
  echo "Built and verified macOS DMG: $OUT_DMG"
fi

rm -f "$OUT_ZIP"
if command -v ditto >/dev/null 2>&1; then
  ditto -c -k --sequesterRsrc "$ZIP_STAGE" "$OUT_ZIP"
else
  (cd "$ZIP_STAGE" && zip -qry "$OUT_ZIP" .)
fi
echo "Built macOS portable ZIP: $OUT_ZIP"

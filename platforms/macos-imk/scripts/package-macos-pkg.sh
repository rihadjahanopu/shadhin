#!/usr/bin/env bash
set -euo pipefail

# Packages Universal Binary Shadhin.app into a zero-setup macOS .pkg installer
# that installs into /Library/Input Methods/Shadhin.app, seeds default F12 config,
# and automatically registers + selects the Input Source via Carbon HIToolbox.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
APP_PATH="${APP_PATH:-$ROOT_DIR/target/Shadhin.app}"
PKG_STAGE="$ROOT_DIR/target/macos-pkg-stage"
PKG_SCRIPTS="$ROOT_DIR/target/macos-pkg-scripts"
OUT_DIR="${OUT_DIR:-$ROOT_DIR/target/dist}"
OUT_PKG="$OUT_DIR/Shadhin-macOS-Universal.pkg"
PKG_VERSION="${PKG_VERSION:-0.1.0}"

if [[ ! -d "$APP_PATH" ]]; then
  "$ROOT_DIR/platforms/macos-imk/scripts/build-macos-universal.sh"
fi

rm -rf "$PKG_STAGE" "$PKG_SCRIPTS"
mkdir -p "$PKG_STAGE/Library/Input Methods" "$PKG_SCRIPTS" "$OUT_DIR"
cp -R "$APP_PATH" "$PKG_STAGE/Library/Input Methods/Shadhin.app"

cat > "$PKG_SCRIPTS/postinstall" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail

rm -rf "/Library/Input Methods/BanglaIME.app" 2>/dev/null || true
APP_DEST="/Library/Input Methods/Shadhin.app"
chown -R root:wheel "$APP_DEST" || true
xattr -rd com.apple.quarantine "$APP_DEST" 2>/dev/null || true

CONSOLE_USER="$(stat -f%Su /dev/console 2>/dev/null || true)"
if [[ -n "$CONSOLE_USER" && "$CONSOLE_USER" != "root" && "$CONSOLE_USER" != "loginwindow" ]]; then
  CONSOLE_UID="$(id -u "$CONSOLE_USER")"
  CONSOLE_HOME="$(dscl . -read "/Users/$CONSOLE_USER" NFSHomeDirectory 2>/dev/null | awk '{print $2}' || echo "/Users/$CONSOLE_USER")"
  CONF_DIR="$CONSOLE_HOME/Library/Application Support/Shadhin"
  LEGACY_DIR="$CONSOLE_HOME/Library/Application Support/BanglaIME"
  mkdir -p "$CONF_DIR"
  if [[ -d "$LEGACY_DIR" ]]; then
    for f in settings.ini config.ini autocorrect.tsv user_words.tsv; do
      if [[ -f "$LEGACY_DIR/$f" && ! -f "$CONF_DIR/$f" ]]; then
        cp -a "$LEGACY_DIR/$f" "$CONF_DIR/$f" 2>/dev/null || true
      fi
    done
  fi
  CONF_FILE="$CONF_DIR/settings.ini"
  if [[ ! -f "$CONF_FILE" ]]; then
    cat > "$CONF_FILE" <<'CFG'
layout=phonetic
start_bangla_mode=false
enable_mode_hotkey=true
mode_hotkey=F12
cycle_layout_hotkey=Ctrl+Shift+L
enabled_phonetic=true
enabled_probhat=true
enabled_jatiya=true
run_at_startup=true
CFG
  fi
  chown -R "$CONSOLE_USER" "$CONF_DIR" || true

  if command -v launchctl >/dev/null 2>&1; then
    launchctl asuser "$CONSOLE_UID" "$APP_DEST/Contents/MacOS/Shadhin" --register-only || true
  fi
fi

exit 0
EOF

chmod 755 "$PKG_SCRIPTS/postinstall"

pkgbuild \
  --root "$PKG_STAGE" \
  --scripts "$PKG_SCRIPTS" \
  --identifier "dev.shadhin.inputmethod.Shadhin.pkg" \
  --version "$PKG_VERSION" \
  --install-location "/" \
  "$OUT_PKG"

echo "Built zero-setup macOS installer: $OUT_PKG"

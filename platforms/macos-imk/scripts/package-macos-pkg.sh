#!/usr/bin/env bash
set -euo pipefail

# Packages Universal Binary Shadhin.app into a zero-setup macOS .pkg installer
# that installs into /Library/Input Methods/Shadhin.app, seeds default F12 config,
# and automatically registers + selects the Input Source via Carbon HIToolbox.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
PROJECT_VERSION="$(python3 "$ROOT_DIR/scripts/project_version.py")"
APP_PATH="${APP_PATH:-$ROOT_DIR/target/Shadhin.app}"
PKG_STAGE="$ROOT_DIR/target/macos-pkg-stage"
PKG_SCRIPTS="$ROOT_DIR/target/macos-pkg-scripts"
OUT_DIR="${OUT_DIR:-$ROOT_DIR/target/dist}"
OUT_PKG="$OUT_DIR/shadhin-macos-universal.pkg"
PKG_VERSION="${PKG_VERSION:-$PROJECT_VERSION}"
SIGN_IDENTITY="${MACOS_SIGN_IDENTITY:--}"

if [[ ! -d "$APP_PATH" ]]; then
  "$ROOT_DIR/platforms/macos-imk/scripts/build-macos-universal.sh"
fi

rm -rf "$PKG_STAGE" "$PKG_SCRIPTS"
mkdir -p "$PKG_STAGE/Library/Input Methods" "$PKG_STAGE/Library/Fonts" "$PKG_SCRIPTS" "$OUT_DIR"
cp -R "$APP_PATH" "$PKG_STAGE/Library/Input Methods/Shadhin.app"
for font_file in \
  NotoSansBengali-Regular.ttf \
  NotoSansBengali-Bold.ttf \
  Kalpurush.ttf \
  NotoSansSylotiNagri-Regular.ttf; do
  if [[ -f "$ROOT_DIR/data/fonts/$font_file" ]]; then
    cp "$ROOT_DIR/data/fonts/$font_file" "$PKG_STAGE/Library/Fonts/$font_file"
    chmod 644 "$PKG_STAGE/Library/Fonts/$font_file"
  fi
done

pick_universal_or_native() {
  local bin_name="$1"
  local out_path="$2"
  local arm_bin="$ROOT_DIR/target/aarch64-apple-darwin/release/$bin_name"
  local x86_bin="$ROOT_DIR/target/x86_64-apple-darwin/release/$bin_name"
  local nat_bin="$ROOT_DIR/target/release/$bin_name"
  if [[ -x "$arm_bin" && -x "$x86_bin" ]] && command -v lipo >/dev/null 2>&1; then
    lipo -create "$arm_bin" "$x86_bin" -output "$out_path"
    chmod 755 "$out_path"
    return 0
  elif [[ -x "$nat_bin" ]]; then
    cp "$nat_bin" "$out_path"
    chmod 755 "$out_path"
    return 0
  fi
  return 1
}

GUI_STAGE="$PKG_STAGE/Applications/Shadhin.app"
mkdir -p "$GUI_STAGE/Contents/MacOS" "$GUI_STAGE/Contents/Resources"
if pick_universal_or_native "shadhin" "$GUI_STAGE/Contents/MacOS/Shadhin"; then
  pick_universal_or_native "bangla_voice_cli" "$GUI_STAGE/Contents/MacOS/bangla-voice-cli" || true
  if [[ -f "$ROOT_DIR/target/bn_seed.fst" ]]; then
    cp "$ROOT_DIR/target/bn_seed.fst" "$GUI_STAGE/Contents/Resources/bn_seed.fst"
  elif [[ -f "$ROOT_DIR/data/bn_seed.fst" ]]; then
    cp "$ROOT_DIR/data/bn_seed.fst" "$GUI_STAGE/Contents/Resources/bn_seed.fst"
  fi
  cp "$ROOT_DIR/data/icons/shadhin.svg" "$GUI_STAGE/Contents/Resources/shadhin.svg"
  mkdir -p "$GUI_STAGE/Contents/Resources/licenses"
  for ofl_file in OFL-NotoSansBengali.txt OFL-Kalpurush.txt OFL-NotoSansSylotiNagri.txt; do
    if [[ -f "$ROOT_DIR/data/fonts/$ofl_file" ]]; then
      cp "$ROOT_DIR/data/fonts/$ofl_file" "$GUI_STAGE/Contents/Resources/licenses/$ofl_file"
      chmod 644 "$GUI_STAGE/Contents/Resources/licenses/$ofl_file"
    fi
  done
  if [[ -f "$ROOT_DIR/platforms/macos-imk/Resources/Shadhin.png" ]] && command -v sips >/dev/null 2>&1; then
    sips -s format tiff "$ROOT_DIR/platforms/macos-imk/Resources/Shadhin.png" --out "$GUI_STAGE/Contents/Resources/Shadhin.tiff" >/dev/null || true
  fi
  cat > "$GUI_STAGE/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleDisplayName</key>
  <string>Shadhin</string>
  <key>CFBundleExecutable</key>
  <string>Shadhin</string>
  <key>CFBundleIconFile</key>
  <string>Shadhin.tiff</string>
  <key>CFBundleIdentifier</key>
  <string>dev.shadhin.inputmethod.gui</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>Shadhin</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${PKG_VERSION}</string>
  <key>CFBundleVersion</key>
  <string>1</string>
  <key>NSMicrophoneUsageDescription</key>
  <string>Shadhin uses microphone input locally for offline Bengali Voice Typing.</string>
</dict>
</plist>
EOF
  codesign --force --deep --options runtime --sign "$SIGN_IDENTITY" "$GUI_STAGE" || codesign --force --deep --sign "$SIGN_IDENTITY" "$GUI_STAGE" || true
else
  rm -rf "$PKG_STAGE/Applications"
fi

cat > "$PKG_SCRIPTS/postinstall" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail

rm -rf "/Library/Input Methods/BanglaIME.app" 2>/dev/null || true
APP_DEST="/Library/Input Methods/Shadhin.app"
GUI_APP="/Applications/Shadhin.app"
chown -R root:wheel "$APP_DEST" || true
xattr -rd com.apple.quarantine "$APP_DEST" 2>/dev/null || true
if [[ -d "$GUI_APP" ]]; then
  chown -R root:wheel "$GUI_APP" || true
  xattr -rd com.apple.quarantine "$GUI_APP" 2>/dev/null || true
fi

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
    AGENTS_DIR="$CONSOLE_HOME/Library/LaunchAgents"
    PLIST_PATH="$AGENTS_DIR/dev.shadhin.inputmethod.gui.plist"
    launchctl bootout "gui/$CONSOLE_UID" "$AGENTS_DIR/dev.bangla.inputmethod.gui.plist" 2>/dev/null || true
    launchctl bootout "gui/$CONSOLE_UID" "$PLIST_PATH" 2>/dev/null || true
    pkill -u "$CONSOLE_UID" -x BanglaIME 2>/dev/null || true
    pkill -u "$CONSOLE_UID" -x Shadhin 2>/dev/null || true
    pkill -u "$CONSOLE_UID" -x shadhin 2>/dev/null || true
    sleep 0.3

    LSREGISTER="/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"
    if [[ -x "$LSREGISTER" ]]; then
      "$LSREGISTER" -f -R "$APP_DEST" 2>/dev/null || true
      if [[ -d "$GUI_APP" ]]; then
        "$LSREGISTER" -f -R "$GUI_APP" 2>/dev/null || true
      fi
    fi

    launchctl asuser "$CONSOLE_UID" "$APP_DEST/Contents/MacOS/Shadhin" --register-only || true

    if [[ -x "$GUI_APP/Contents/MacOS/Shadhin" ]]; then
      if [[ -f "$CONF_FILE" ]] && grep -Eqi '^[[:space:]]*run_at_startup[[:space:]]*=[[:space:]]*(false|0|no|off)[[:space:]]*$' "$CONF_FILE"; then
        rm -f "$AGENTS_DIR/dev.bangla.inputmethod.gui.plist" "$PLIST_PATH" 2>/dev/null || true
      else
        mkdir -p "$AGENTS_DIR"
        rm -f "$AGENTS_DIR/dev.bangla.inputmethod.gui.plist" 2>/dev/null || true
        cat > "$PLIST_PATH" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>dev.shadhin.inputmethod.gui</string>
  <key>ProgramArguments</key>
  <array>
    <string>/Applications/Shadhin.app/Contents/MacOS/Shadhin</string>
    <string>--tray</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>ProcessType</key>
  <string>Interactive</string>
  <key>LimitLoadToSessionType</key>
  <string>Aqua</string>
  <key>AbandonProcessGroup</key>
  <true/>
</dict>
</plist>
PLIST
        chown "$CONSOLE_USER" "$AGENTS_DIR" "$PLIST_PATH" 2>/dev/null || true
        if ! launchctl bootstrap "gui/$CONSOLE_UID" "$PLIST_PATH" 2>/dev/null; then
          launchctl asuser "$CONSOLE_UID" "$GUI_APP/Contents/MacOS/Shadhin" --tray </dev/null >/dev/null 2>&1 &
        fi
      fi
    fi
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

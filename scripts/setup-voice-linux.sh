#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

XDG_BIN_HOME="${XDG_BIN_HOME:-$HOME/.local/bin}"
XDG_DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
XDG_CONFIG_HOME="${XDG_CONFIG_HOME:-$HOME/.config}"
SHADHIN_VERSION="$(python3 scripts/project_version.py)"

echo "==> [1/4] Building offline Shadhin & Voice engine (release)..."
cargo build --release -p bangla-dict-builder -p bangla-voice -p bangla-ibus -p bangla-wayland -p bangla-ffi

GUI_BUILT=0
if echo 'int main(void){return 0;}' | cc -x c - -lxcb -lxkbcommon -lxkbcommon-x11 -o /dev/null 2>/dev/null \
  || python3 -c 'import os, pathlib; dirs=[pathlib.Path(p) for v in ("LIBRARY_PATH","LD_LIBRARY_PATH") for p in os.environ.get(v,"").split(":") if p] + [pathlib.Path(p) for p in ["/usr/lib/x86_64-linux-gnu","/lib/x86_64-linux-gnu","/usr/lib/aarch64-linux-gnu","/lib/aarch64-linux-gnu","/usr/lib/x86_64-linux-musl","/usr/lib/aarch64-linux-musl","/usr/lib64","/lib64","/usr/lib","/lib","/usr/local/lib64","/usr/local/lib","/run/current-system/sw/lib"]]; has=lambda *ns: any((d/n).exists() for d in dirs for n in ns); raise SystemExit(0 if (has("libxcb.so.1","libxcb.so") and has("libxkbcommon.so.0","libxkbcommon.so") and has("libxkbcommon-x11.so.0","libxkbcommon-x11.so")) else 1)'; then
  echo "==> Building Shadhin GPUI control center..."
  cargo build --release -p bangla-gui
  GUI_BUILT=1
else
  echo "  [note] Optional XCB/XKB runtime libs absent -> skipping Shadhin GUI link (CLI + IBus/Wayland voice works natively)."
fi

echo "==> [2/4] Compiling offline Bengali FST dictionary..."
./target/release/bangla-dict-builder --input data/bn_words.tsv --output target/bn_seed.fst

echo "==> [3/4] Installing binaries & IBus/desktop manifests into ~/.local..."
install -d \
  "$XDG_BIN_HOME" \
  "$XDG_DATA_HOME/ibus/component" \
  "$XDG_DATA_HOME/applications" \
  "$XDG_DATA_HOME/icons/hicolor/scalable/apps" \
  "$XDG_DATA_HOME/icons/hicolor/scalable/status" \
  "$XDG_DATA_HOME/shadhin" \
  "$XDG_CONFIG_HOME/autostart"
install -m 755 target/release/bangla_voice_cli "$XDG_BIN_HOME/bangla-voice-cli"
install -m 755 target/release/bangla-ibus "$XDG_BIN_HOME/bangla-ibus"
install -m 755 target/release/bangla-wayland "$XDG_BIN_HOME/bangla-wayland"
install -m 755 scripts/shadhin-enable-input.sh "$XDG_BIN_HOME/shadhin-enable-input"
install -m 644 target/bn_seed.fst "$XDG_DATA_HOME/shadhin/bn_seed.fst"
install -m 644 data/icons/shadhin.svg "$XDG_DATA_HOME/icons/hicolor/scalable/apps/shadhin.svg"
install -m 644 data/icons/shadhin.svg "$XDG_DATA_HOME/icons/hicolor/scalable/status/shadhin.svg"
install -m 644 data/icons/shadhin.svg "$XDG_DATA_HOME/icons/hicolor/scalable/apps/fcitx-shadhin.svg"
sed -e "s|/usr/lib/shadhin/bangla-ibus|$XDG_BIN_HOME/bangla-ibus|g" \
  -e "s|@SHADHIN_VERSION@|$SHADHIN_VERSION|g" \
  platforms/linux-ibus/data/shadhin.xml > "$XDG_DATA_HOME/ibus/component/shadhin.xml"
rm -f "$XDG_DATA_HOME/applications/bangla-ime.desktop" "$XDG_CONFIG_HOME/autostart/bangla-ime.desktop"

cat > "$XDG_DATA_HOME/applications/shadhin-voice-dictation.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Shadhin Voice Dictation (99%)
Comment=Offline Bengali Speech-to-Text Engine for Shadhin
Exec=$XDG_BIN_HOME/bangla-voice-cli listen
Icon=shadhin
Terminal=true
Categories=Utility;AudioVideo;
EOF

if [ "$GUI_BUILT" = "1" ]; then
  install -m 755 target/release/shadhin "$XDG_BIN_HOME/shadhin"
  cat > "$XDG_DATA_HOME/applications/shadhin.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Shadhin
Comment=Offline-first Bengali Input Method Control Center
Exec=$XDG_BIN_HOME/shadhin
Icon=shadhin
Terminal=false
Categories=Utility;Settings;
StartupWMClass=shadhin
EOF
  sed "s|^Exec=.*|Exec=$XDG_BIN_HOME/shadhin --tray|" "$XDG_DATA_HOME/applications/shadhin.desktop" \
    > "$XDG_CONFIG_HOME/autostart/shadhin.desktop"
fi

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q "$XDG_DATA_HOME/applications" 2>/dev/null || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f "$XDG_DATA_HOME/icons/hicolor" 2>/dev/null || true
fi

echo "==> [4/4] Setting up Silero VAD v5.1.2 & Bengali Zipformer (Zero External Binaries)..."
"$XDG_BIN_HOME/bangla-voice-cli" setup
"$XDG_BIN_HOME/bangla-voice-cli" doctor
"$XDG_BIN_HOME/bangla-voice-cli" eval
export XDG_BIN_HOME XDG_DATA_HOME XDG_CONFIG_HOME
"$XDG_BIN_HOME/shadhin-enable-input" --no-gui || true

echo ""
echo "Shadhin Voice setup complete!"
echo "  1) Enable IBus engine (GNOME/X11): ibus restart"
echo "  2) Start live Bengali voice dictation: $XDG_BIN_HOME/bangla-voice-cli listen"
echo "     (Press F7 or Ctrl+Alt+V in any app while Shadhin is active to pause/resume mic)"

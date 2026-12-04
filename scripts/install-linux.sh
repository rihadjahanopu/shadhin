#!/usr/bin/env bash
set -euo pipefail

# Zero-Setup Linux Installer for Bangla IME (non-root ~/.local install)
# Builds & installs IME adapters, offline dictionary, optional GUI tray & voice,
# seeds F12 toggle config, auto-enables IBus/GNOME input sources, and starts tray.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

XDG_BIN_HOME="${XDG_BIN_HOME:-$HOME/.local/bin}"
XDG_DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
XDG_CONFIG_HOME="${XDG_CONFIG_HOME:-$HOME/.config}"

WITH_VOICE=0
for arg in "$@"; do
  case "$arg" in
    --with-voice) WITH_VOICE=1 ;;
  esac
done

echo "==> [1/4] Building Bangla IME adapters & offline dictionary (release)..."
cargo build --release -p bangla-dict-builder -p bangla-voice -p bangla-ibus -p bangla-wayland -p bangla-ffi

GUI_BUILT=0
if echo 'int main(void){return 0;}' | cc -x c - -lxcb -lxkbcommon -lxkbcommon-x11 -o /dev/null 2>/dev/null \
  || python3 -c 'import pathlib; dirs=[pathlib.Path(p) for p in ["/usr/lib/x86_64-linux-gnu","/lib/x86_64-linux-gnu","/usr/lib/aarch64-linux-gnu","/lib/aarch64-linux-gnu","/usr/lib64","/lib64","/usr/lib","/lib"]]; has=lambda *ns: any((d/n).exists() for d in dirs for n in ns); raise SystemExit(0 if (has("libxcb.so.1","libxcb.so") and has("libxkbcommon.so.0","libxkbcommon.so") and has("libxkbcommon-x11.so.0","libxkbcommon-x11.so")) else 1)'; then
  echo "==> Building GPUI control center & tray (bangla-gui)..."
  cargo build --release -p bangla-gui
  GUI_BUILT=1
else
  echo "  [note] Optional XCB/XKB -dev packages absent -> skipping bangla-gui binary."
  echo "         For floating top bar & tray: sudo apt-get install -y libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev"
fi

echo "==> [2/4] Compiling offline Bengali FST dictionary..."
./target/release/bangla-dict-builder --input data/bn_words.tsv --output target/bn_seed.fst

echo "==> [3/4] Installing binaries, IBus component & autostart into ~/.local..."
install -d \
  "$XDG_BIN_HOME" \
  "$XDG_DATA_HOME/ibus/component" \
  "$XDG_DATA_HOME/applications" \
  "$XDG_DATA_HOME/icons/hicolor/scalable/apps" \
  "$XDG_DATA_HOME/bangla-ime" \
  "$XDG_CONFIG_HOME/autostart"

install -m 755 target/release/bangla_voice_cli "$XDG_BIN_HOME/bangla-voice-cli"
install -m 755 target/release/bangla-ibus "$XDG_BIN_HOME/bangla-ibus"
install -m 755 target/release/bangla-wayland "$XDG_BIN_HOME/bangla-wayland"
install -m 755 scripts/bangla-enable-input.sh "$XDG_BIN_HOME/bangla-enable-input"
install -m 644 target/bn_seed.fst "$XDG_DATA_HOME/bangla-ime/bn_seed.fst"
install -m 644 data/icons/bangla-ime.svg "$XDG_DATA_HOME/icons/hicolor/scalable/apps/bangla-ime.svg"

sed "s|/usr/lib/bangla-ime/bangla-ibus|$XDG_BIN_HOME/bangla-ibus|g" \
  platforms/linux-ibus/data/bangla.xml > "$XDG_DATA_HOME/ibus/component/bangla.xml"

if [[ "$GUI_BUILT" -eq 1 ]]; then
  install -m 755 target/release/bangla-gui "$XDG_BIN_HOME/bangla-gui"
  cat > "$XDG_DATA_HOME/applications/bangla-ime.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Bangla IME Settings & Tray
Comment=Offline-first Bengali Input Method Control Center
Exec=$XDG_BIN_HOME/bangla-gui
Icon=bangla-ime
Terminal=false
Categories=Utility;Settings;
StartupWMClass=bangla-gui
EOF
  sed "s|^Exec=.*|Exec=$XDG_BIN_HOME/bangla-gui --tray|" "$XDG_DATA_HOME/applications/bangla-ime.desktop" \
    > "$XDG_CONFIG_HOME/autostart/bangla-ime.desktop"
fi

if [[ "$WITH_VOICE" -eq 1 ]]; then
  echo "==> Downloading offline voice models (~86 MB)..."
  "$XDG_BIN_HOME/bangla-voice-cli" setup || echo "  [warn] Offline voice download failed; typing IME works offline."
fi

echo "==> [4/4] Activating zero-setup F12 typing in your desktop session..."
XDG_BIN_HOME="$XDG_BIN_HOME" "$XDG_BIN_HOME/bangla-enable-input" --force

echo ""
echo "Zero-setup install complete!"
echo "  - Press F12 in any app to switch between English and বাংলা."
echo "  - Press Ctrl+Shift+L to cycle Phonetic -> Probhat -> Jatiya."

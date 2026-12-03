#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

XDG_BIN_HOME="${XDG_BIN_HOME:-$HOME/.local/bin}"
XDG_DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"

echo "==> [1/4] Building offline Bangla IME & Voice engine (release)..."
cargo build --release -p bangla-dict-builder -p bangla-voice -p bangla-ibus -p bangla-wayland

GUI_BUILT=0
if pkg-config --exists xcb xkbcommon xkbcommon-x11 2>/dev/null; then
  echo "==> Building GPUI control center (bangla-gui)..."
  cargo build --release -p bangla-gui
  GUI_BUILT=1
else
  echo "  [note] Optional XCB/XKB -dev packages absent -> skipping bangla-gui link (CLI + IBus/Wayland voice works natively)."
  echo "         To build bangla-gui too: sudo apt-get install -y libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev"
fi

echo "==> [2/4] Compiling offline Bengali FST dictionary..."
./target/release/bangla-dict-builder --input data/bn_words.tsv --output target/bn_seed.fst

echo "==> [3/4] Installing binaries & IBus/desktop manifests into ~/.local..."
install -d "$XDG_BIN_HOME" "$XDG_DATA_HOME/ibus/component" "$XDG_DATA_HOME/applications" "$XDG_DATA_HOME/bangla-ime"
install -m 755 target/release/bangla_voice_cli "$XDG_BIN_HOME/bangla-voice-cli"
install -m 755 target/release/bangla-ibus "$XDG_BIN_HOME/bangla-ibus"
install -m 755 target/release/bangla-wayland "$XDG_BIN_HOME/bangla-wayland"
install -m 644 target/bn_seed.fst "$XDG_DATA_HOME/bangla-ime/bn_seed.fst"
sed "s|/usr/lib/bangla-ime/bangla-ibus|$XDG_BIN_HOME/bangla-ibus|g" \
  platforms/linux-ibus/data/bangla.xml > "$XDG_DATA_HOME/ibus/component/bangla.xml"

cat > "$XDG_DATA_HOME/applications/bangla-voice-dictation.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Bangla Voice Dictation (99%)
Comment=Offline Bengali Speech-to-Text Engine for Bangla IME
Exec=$XDG_BIN_HOME/bangla-voice-cli listen
Icon=audio-input-microphone
Terminal=true
Categories=Utility;AudioVideo;
EOF

if [ "$GUI_BUILT" = "1" ]; then
  install -m 755 target/release/bangla-gui "$XDG_BIN_HOME/bangla-gui"
  cat > "$XDG_DATA_HOME/applications/bangla-ime.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Bangla IME Settings & Tray
Comment=Offline-first Bengali Input Method Control Center
Exec=$XDG_BIN_HOME/bangla-gui
Icon=input-keyboard
Terminal=false
Categories=Utility;Settings;
EOF
fi

echo "==> [4/4] Setting up Silero VAD v5.1.2 & Bengali Zipformer (Zero External Binaries)..."
"$XDG_BIN_HOME/bangla-voice-cli" setup
"$XDG_BIN_HOME/bangla-voice-cli" doctor
"$XDG_BIN_HOME/bangla-voice-cli" eval

echo ""
echo "Setup complete!"
echo "  1) Enable IBus engine (GNOME/X11): ibus restart"
echo "  2) Start live Bengali voice dictation: $XDG_BIN_HOME/bangla-voice-cli listen"
echo "     (Press F7 or Ctrl+Alt+V in any app while Bangla IME is active to pause/resume mic)"

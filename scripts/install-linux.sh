#!/usr/bin/env bash
set -euo pipefail

# Zero-Setup Linux Installer for Shadhin (non-root ~/.local install)
# Builds & installs IME adapters, offline dictionary, GUI tray & voice,
# seeds F12 toggle config, auto-enables Fcitx5/IBus input sources, and starts tray.

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

XDG_BIN_HOME="${XDG_BIN_HOME:-$HOME/.local/bin}"
XDG_DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
XDG_CONFIG_HOME="${XDG_CONFIG_HOME:-$HOME/.config}"
export XDG_BIN_HOME XDG_DATA_HOME XDG_CONFIG_HOME
SHADHIN_VERSION="$(python3 scripts/project_version.py)"

WITH_VOICE=0
AUTO_YES=0
RUN_DOCTOR=0
RUN_ROLLBACK=0

if [[ "${CI:-}" == "true" || "${NONINTERACTIVE:-0}" == "1" || "${SHADHIN_AUTO_YES:-0}" == "1" ]]; then
  AUTO_YES=1
fi

for arg in "$@"; do
  case "$arg" in
    --with-voice) WITH_VOICE=1 ;;
    -y|--yes|--unattended) AUTO_YES=1 ;;
    --doctor|--check) RUN_DOCTOR=1 ;;
    --rollback|--undo) RUN_ROLLBACK=1 ;;
  esac
done

if [[ "$RUN_DOCTOR" -eq 1 ]]; then
  if [[ -x "$XDG_BIN_HOME/shadhin" ]]; then
    "$XDG_BIN_HOME/shadhin" --doctor
  fi
  if [[ -x "$XDG_BIN_HOME/bangla-voice-cli" ]]; then
    "$XDG_BIN_HOME/bangla-voice-cli" doctor
  fi
  exit 0
fi

if [[ "$RUN_ROLLBACK" -eq 1 ]]; then
  for dir in "$HOME" "$XDG_CONFIG_HOME/shadhin" "$XDG_CONFIG_HOME/environment.d"; do
    [[ -d "$dir" ]] || continue
    while IFS= read -r -d '' bak; do
      orig="${bak%.shadhin_bak_*}"
      if [[ -f "$bak" ]]; then
        mv -f "$bak" "$orig"
        echo "Restored backup: $orig"
      fi
    done < <(find "$dir" -maxdepth 1 -name '*.shadhin_bak_*' -print0 2>/dev/null)
  done
  exit 0
fi

if [[ "$(uname -s)" == "Darwin" ]] && [[ "$(sysctl -n sysctl.proc_translated 2>/dev/null || echo 0)" == "1" ]]; then
  echo "  [note] Running under macOS Rosetta 2; recommend ./platforms/macos-imk/scripts/build-macos-universal.sh for native Universal arm64+x86_64."
fi

if [[ "$AUTO_YES" -eq 0 && ! -t 0 && -r /dev/tty ]]; then
  printf 'Install Shadhin IME into %s? [Y/n] ' "$XDG_BIN_HOME" > /dev/tty
  IFS= read -r reply < /dev/tty || reply="y"
  case "${reply:-y}" in
    n|N|no|NO)
      echo "Aborted by user."
      exit 1
      ;;
  esac
fi

echo "==> [1/4] Building Shadhin adapters & offline dictionary (release)..."
cargo build --release -p bangla-dict-builder -p bangla-voice -p bangla-ibus -p bangla-wayland -p bangla-ffi

GUI_BUILT=0
if echo 'int main(void){return 0;}' | cc -x c - -lxcb -lxkbcommon -lxkbcommon-x11 -o /dev/null 2>/dev/null \
  || python3 -c 'import os, pathlib; dirs=[pathlib.Path(p) for v in ("LIBRARY_PATH","LD_LIBRARY_PATH") for p in os.environ.get(v,"").split(":") if p] + [pathlib.Path(p) for p in ["/usr/lib/x86_64-linux-gnu","/lib/x86_64-linux-gnu","/usr/lib/aarch64-linux-gnu","/lib/aarch64-linux-gnu","/usr/lib/x86_64-linux-musl","/usr/lib/aarch64-linux-musl","/usr/lib64","/lib64","/usr/lib","/lib","/usr/local/lib64","/usr/local/lib","/run/current-system/sw/lib"]]; has=lambda *ns: any((d/n).exists() for d in dirs for n in ns); raise SystemExit(0 if (has("libxcb.so.1","libxcb.so") and has("libxkbcommon.so.0","libxkbcommon.so") and has("libxkbcommon-x11.so.0","libxkbcommon-x11.so")) else 1)'; then
  echo "==> Building Shadhin GPUI control center & tray..."
  cargo build --release -p bangla-gui
  GUI_BUILT=1
else
  echo "  [note] Optional XCB/XKB runtime libs absent -> skipping Shadhin GUI binary."
fi

echo "==> [2/4] Compiling offline Bengali FST dictionary..."
./target/release/bangla-dict-builder --input data/bn_words.tsv --output target/bn_seed.fst

echo "==> [3/4] Installing binaries, IBus component & autostart into ~/.local..."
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
install -m 644 packaging/linux/99-shadhin-bengali.conf "$XDG_DATA_HOME/shadhin/99-shadhin-bengali.conf"
install -m 644 data/icons/shadhin.svg "$XDG_DATA_HOME/icons/hicolor/scalable/apps/shadhin.svg"
install -m 644 data/icons/shadhin.svg "$XDG_DATA_HOME/icons/hicolor/scalable/status/shadhin.svg"
install -m 644 data/icons/shadhin.svg "$XDG_DATA_HOME/icons/hicolor/scalable/apps/fcitx-shadhin.svg"

# Install bundled SIL OFL static hinted Bengali/Syloti fonts if missing or updated.
fonts_updated=0
install -d "$XDG_DATA_HOME/fonts/shadhin"
for font_asset in \
  NotoSansBengali-Regular.ttf \
  NotoSansBengali-Bold.ttf \
  OFL-NotoSansBengali.txt \
  Kalpurush.ttf \
  OFL-Kalpurush.txt \
  NotoSansSylotiNagri-Regular.ttf \
  OFL-NotoSansSylotiNagri.txt; do
  src_font="data/fonts/$font_asset"
  dst_font="$XDG_DATA_HOME/fonts/shadhin/$font_asset"
  if [[ -f "$src_font" ]] && { [[ ! -f "$dst_font" ]] || ! cmp -s "$src_font" "$dst_font"; }; then
    install -m 644 "$src_font" "$dst_font"
    fonts_updated=1
  fi
done

sed -e "s|/usr/lib/shadhin/bangla-ibus|$XDG_BIN_HOME/bangla-ibus|g" \
  -e "s|@SHADHIN_VERSION@|$SHADHIN_VERSION|g" \
  platforms/linux-ibus/data/shadhin.xml > "$XDG_DATA_HOME/ibus/component/shadhin.xml"

rm -f "$XDG_DATA_HOME/applications/bangla-ime.desktop" "$XDG_CONFIG_HOME/autostart/bangla-ime.desktop"

if [[ "$GUI_BUILT" -eq 1 ]]; then
  install -m 755 target/release/shadhin "$XDG_BIN_HOME/shadhin"
  cat > "$XDG_DATA_HOME/applications/shadhin.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Shadhin
Comment=Offline Bengali Input Method & Voice
Exec=$XDG_BIN_HOME/shadhin
Icon=shadhin
Terminal=false
Categories=Utility;
StartupWMClass=shadhin
EOF
  sed "s|^Exec=.*|Exec=$XDG_BIN_HOME/shadhin --tray|" "$XDG_DATA_HOME/applications/shadhin.desktop" \
    > "$XDG_CONFIG_HOME/autostart/shadhin.desktop"
fi

if [[ "$WITH_VOICE" -eq 1 ]]; then
  echo "==> Downloading offline voice models (~86 MB)..."
  "$XDG_BIN_HOME/bangla-voice-cli" setup || echo "  [warn] Offline voice download failed; typing IME works offline."
fi

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q "$XDG_DATA_HOME/applications" 2>/dev/null || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f "$XDG_DATA_HOME/icons/hicolor" 2>/dev/null || true
fi

should_update_fontconfig() {
  local target="$1"
  if [[ ! -f "$target" ]]; then
    return 0
  fi
  if grep -q 'Shadhin Bengali OpenType shaping policy' "$target" 2>/dev/null \
    && ! grep -q 'shadhin-fontconfig-version=3' "$target" 2>/dev/null; then
    return 0
  fi
  return 1
}

need_bn_fontconfig=0
fc_dst="$XDG_CONFIG_HOME/fontconfig/conf.d/99-shadhin-bengali.conf"
if should_update_fontconfig "$fc_dst"; then
  need_bn_fontconfig=1
elif command -v fc-list >/dev/null 2>&1 && fc-list :charset=09ac family 2>/dev/null | grep -Eqi 'freesans|freemono|freeserif|unifont|droid sans fallback|code2000'; then
  need_bn_fontconfig=1
elif command -v fc-match >/dev/null 2>&1; then
  for pat in monospace:charset=09ac sans-serif:charset=09ac serif:charset=09ac monospace:lang=bn sans-serif:lang=bn serif:lang=bn; do
    matched="$(fc-match --format='%{family}' "$pat" 2>/dev/null | head -n1 | cut -d',' -f1 || true)"
    case "${matched,,}" in
      *freesans*|*freemono*|*freeserif*|*unifont*|*"droid sans fallback"*|*code2000*) need_bn_fontconfig=1 ;;
    esac
  done
fi
if [[ "$need_bn_fontconfig" -eq 1 ]] && should_update_fontconfig "$fc_dst"; then
  mkdir -p "$XDG_CONFIG_HOME/fontconfig/conf.d"
  install -m 644 packaging/linux/99-shadhin-bengali.conf "$fc_dst"
  fonts_updated=1
fi
if [[ "$fonts_updated" -eq 1 ]] && command -v fc-cache >/dev/null 2>&1; then
  fc-cache -f >/dev/null 2>&1 || true
fi

echo "==> [4/4] Activating zero-setup F12 typing in your desktop session..."
"$XDG_BIN_HOME/shadhin-enable-input" --force

echo ""
echo "Shadhin zero-setup install complete!"
echo "  - Press F12 in any app to switch between English and বাংলা."
echo "  - Press Ctrl+Shift+L to cycle Phonetic -> Probhat -> Jatiya."

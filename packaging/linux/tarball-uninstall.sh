#!/usr/bin/env bash
set -euo pipefail

MODE="user"
if [[ "${1:-}" == "--system" ]]; then
  MODE="system"
fi

if [[ "$MODE" == "system" ]]; then
  PREFIX="${PREFIX:-/usr/local}"
  BIN="$PREFIX/bin"
  LIB="$PREFIX/lib"
  SHARE="$PREFIX/share"
  if [[ -d /usr/lib64/fcitx5 && "$PREFIX" == "/usr" ]]; then
    LIB="$PREFIX/lib64"
  fi
  pkill -x shadhin >/dev/null 2>&1 || true
  pkill -x bangla-wayland >/dev/null 2>&1 || true
  SYSCONFDIR="${SYSCONFDIR:-/etc}"
  rm -f \
    "$SYSCONFDIR/xdg/autostart/shadhin.desktop" \
    "$SYSCONFDIR/xdg/autostart/shadhin-setup.desktop" \
    "$SYSCONFDIR/fonts/conf.d/99-shadhin-bengali.conf" \
    "$LIB/shadhin/bangla-ibus" "$BIN/bangla-wayland" "$BIN/bangla-voice-cli" \
    "$BIN/shadhin-enable-input" "$BIN/shadhin" "$SHARE/shadhin/bn_seed.fst" \
    "$SHARE/shadhin/99-shadhin-bengali.conf" \
    "$SHARE/ibus/component/shadhin.xml" "$SHARE/applications/shadhin.desktop" \
    "$SHARE/icons/hicolor/scalable/apps/shadhin.svg" "$SHARE/icons/hicolor/scalable/status/shadhin.svg" \
    "$SHARE/icons/hicolor/scalable/apps/fcitx-shadhin.svg" "$SHARE/pixmaps/shadhin.svg" \
    "$SHARE/fonts/shadhin/NotoSansBengali-Regular.ttf" "$SHARE/fonts/shadhin/NotoSansBengali-Bold.ttf" \
    "$SHARE/fonts/shadhin/OFL-NotoSansBengali.txt" \
    "$SHARE/fonts/shadhin/Kalpurush.ttf" "$SHARE/fonts/shadhin/OFL-Kalpurush.txt" \
    "$SHARE/fonts/shadhin/NotoSansSylotiNagri-Regular.ttf" "$SHARE/fonts/shadhin/OFL-NotoSansSylotiNagri.txt" \
    "$LIB/fcitx5/libshadhin.so" "$SHARE/fcitx5/addon/shadhin.conf" "$SHARE/fcitx5/inputmethod/shadhin.conf"
  rmdir "$LIB/shadhin" "$SHARE/shadhin" "$SHARE/fonts/shadhin" 2>/dev/null || true
else
  CURRENT_USER="${USER:-${LOGNAME:-$(id -un)}}"
  BIN="${XDG_BIN_HOME:-$HOME/.local/bin}"
  SHARE="${XDG_DATA_HOME:-$HOME/.local/share}"
  CFG="${XDG_CONFIG_HOME:-$HOME/.config}"
  pkill -u "$CURRENT_USER" -x shadhin >/dev/null 2>&1 || pkill -x shadhin >/dev/null 2>&1 || true
  pkill -u "$CURRENT_USER" -x bangla-wayland >/dev/null 2>&1 || pkill -x bangla-wayland >/dev/null 2>&1 || true
  rm -f \
    "$BIN/bangla-ibus" "$BIN/bangla-wayland" "$BIN/bangla-voice-cli" \
    "$BIN/shadhin-enable-input" "$BIN/shadhin" "$SHARE/shadhin/bn_seed.fst" \
    "$SHARE/shadhin/99-shadhin-bengali.conf" \
    "$CFG/fontconfig/conf.d/99-shadhin-bengali.conf" \
    "$SHARE/ibus/component/shadhin.xml" "$SHARE/applications/shadhin.desktop" \
    "$CFG/autostart/shadhin.desktop" \
    "$SHARE/icons/hicolor/scalable/apps/shadhin.svg" "$SHARE/icons/hicolor/scalable/status/shadhin.svg" \
    "$SHARE/icons/hicolor/scalable/apps/fcitx-shadhin.svg" \
    "$SHARE/fonts/shadhin/NotoSansBengali-Regular.ttf" "$SHARE/fonts/shadhin/NotoSansBengali-Bold.ttf" \
    "$SHARE/fonts/shadhin/OFL-NotoSansBengali.txt" \
    "$SHARE/fonts/shadhin/Kalpurush.ttf" "$SHARE/fonts/shadhin/OFL-Kalpurush.txt" \
    "$SHARE/fonts/shadhin/NotoSansSylotiNagri-Regular.ttf" "$SHARE/fonts/shadhin/OFL-NotoSansSylotiNagri.txt"
  rmdir "$SHARE/shadhin" "$SHARE/fonts/shadhin" 2>/dev/null || true
fi

echo "Shadhin removed ($MODE)."

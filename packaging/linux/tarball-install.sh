#!/usr/bin/env bash
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
MODE="user"
if [[ "${1:-}" == "--system" ]]; then
  MODE="system"
fi

should_update_fontconfig() {
  local target="$1"
  if [[ ! -f "$target" ]]; then
    return 0
  fi
  if grep -q 'Shadhin Bengali OpenType shaping policy' "$target" 2>/dev/null \
    && ! grep -q 'shadhin-fontconfig-version=4' "$target" 2>/dev/null; then
    return 0
  fi
  return 1
}

if [[ "$MODE" == "system" ]]; then
  PREFIX="${PREFIX:-/usr/local}"
  BIN="$PREFIX/bin"
  LIB="$PREFIX/lib"
  SHARE="$PREFIX/share"
  if [[ -d /usr/lib64/fcitx5 && "$PREFIX" == "/usr" ]]; then
    LIB="$PREFIX/lib64"
  fi

  install -d \
    "$BIN" "$LIB/shadhin" "$SHARE/shadhin" "$SHARE/fonts/shadhin" "$SHARE/ibus/component" \
    "$SHARE/applications" "$SHARE/icons/hicolor/scalable/apps" \
    "$SHARE/icons/hicolor/scalable/status" "$SHARE/pixmaps"

  install -m 755 "$HERE/bin/bangla-ibus" "$LIB/shadhin/bangla-ibus"
  install -m 755 "$HERE/bin/bangla-wayland" "$BIN/bangla-wayland"
  install -m 755 "$HERE/bin/bangla-voice-cli" "$BIN/bangla-voice-cli"
  install -m 755 "$HERE/bin/shadhin-enable-input" "$BIN/shadhin-enable-input"
  if [[ -x "$HERE/bin/shadhin" ]]; then
    install -m 755 "$HERE/bin/shadhin" "$BIN/shadhin"
  fi
  sed "s|/usr/lib/shadhin/bangla-ibus|$LIB/shadhin/bangla-ibus|g" \
    "$HERE/share/ibus/component/shadhin.xml" > "$SHARE/ibus/component/shadhin.xml"
  sed "s|^Exec=.*|Exec=$BIN/shadhin|" \
    "$HERE/share/applications/shadhin.desktop" > "$SHARE/applications/shadhin.desktop"
  chmod 644 "$SHARE/ibus/component/shadhin.xml" "$SHARE/applications/shadhin.desktop"

  install -m 644 "$HERE/share/shadhin/bn_seed.fst" "$SHARE/shadhin/bn_seed.fst"
  install -m 644 "$HERE/share/icons/hicolor/scalable/apps/shadhin.svg" "$SHARE/icons/hicolor/scalable/apps/shadhin.svg"
  install -m 644 "$HERE/share/icons/hicolor/scalable/status/shadhin.svg" "$SHARE/icons/hicolor/scalable/status/shadhin.svg"
  install -m 644 "$HERE/share/icons/hicolor/scalable/apps/fcitx-shadhin.svg" "$SHARE/icons/hicolor/scalable/apps/fcitx-shadhin.svg"
  fonts_updated=0
  for font_asset in \
    NotoSansBengali-Regular.ttf \
    NotoSansBengali-Bold.ttf \
    OFL-NotoSansBengali.txt \
    Kalpurush.ttf \
    OFL-Kalpurush.txt \
    NotoSansSylotiNagri-Regular.ttf \
    OFL-NotoSansSylotiNagri.txt; do
    if [[ -f "$HERE/share/fonts/shadhin/$font_asset" ]] && { [[ ! -f "$SHARE/fonts/shadhin/$font_asset" ]] || ! cmp -s "$HERE/share/fonts/shadhin/$font_asset" "$SHARE/fonts/shadhin/$font_asset"; }; then
      install -m 644 "$HERE/share/fonts/shadhin/$font_asset" "$SHARE/fonts/shadhin/$font_asset"
      fonts_updated=1
    fi
  done
  install -m 644 "$HERE/share/pixmaps/shadhin.svg" "$SHARE/pixmaps/shadhin.svg"
  if [[ -f "$HERE/share/shadhin/99-shadhin-bengali.conf" ]]; then
    install -m 644 "$HERE/share/shadhin/99-shadhin-bengali.conf" "$SHARE/shadhin/99-shadhin-bengali.conf"
    SYSCONFDIR="${SYSCONFDIR:-/etc}"
    if [[ -d "$SYSCONFDIR/fonts/conf.d" ]] && should_update_fontconfig "$SYSCONFDIR/fonts/conf.d/99-shadhin-bengali.conf"; then
      install -m 644 "$HERE/share/shadhin/99-shadhin-bengali.conf" "$SYSCONFDIR/fonts/conf.d/99-shadhin-bengali.conf"
      fonts_updated=1
    fi
  fi
  if [[ "$fonts_updated" -eq 1 ]] && command -v fc-cache >/dev/null 2>&1; then
    fc-cache -f >/dev/null 2>&1 || true
  fi

  if [[ -f "$HERE/lib/fcitx5/libshadhin.so" ]]; then
    fcitx_dir="$LIB/fcitx5"
    if command -v pkg-config >/dev/null 2>&1; then
      pc_dir="$(pkg-config --variable=addondir Fcitx5Core 2>/dev/null || true)"
      if [[ -n "$pc_dir" ]]; then
        fcitx_dir="$PREFIX${pc_dir#/usr}"
      fi
    fi
    install -d "$fcitx_dir" "$SHARE/fcitx5/addon" "$SHARE/fcitx5/inputmethod"
    install -m 755 "$HERE/lib/fcitx5/libshadhin.so" "$fcitx_dir/libshadhin.so"
    install -m 644 "$HERE/share/fcitx5/addon/shadhin.conf" "$SHARE/fcitx5/addon/shadhin.conf"
    install -m 644 "$HERE/share/fcitx5/inputmethod/shadhin.conf" "$SHARE/fcitx5/inputmethod/shadhin.conf"
  fi
  if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q "$SHARE/applications" || true
  fi
  if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t -f "$SHARE/icons/hicolor" || true
  fi
  if [[ -d /etc/xdg/autostart ]]; then
    SYSCONFDIR="${SYSCONFDIR:-/etc}"
    install -d "$SYSCONFDIR/xdg/autostart"
    printf '[Desktop Entry]\nType=Application\nName=Shadhin Input Setup\nComment=Enables Shadhin input source for zero-setup F12 typing\nExec=%s/shadhin-enable-input --no-gui\nTerminal=false\nStartupNotify=false\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\nX-GNOME-Autostart-Delay=0\n' \
      "$BIN" > "$SYSCONFDIR/xdg/autostart/shadhin-setup.desktop"
    printf '[Desktop Entry]\nType=Application\nName=Shadhin\nComment=Offline Bengali Input Method & Voice\nExec=%s/shadhin --tray\nIcon=shadhin\nTerminal=false\nStartupNotify=false\nCategories=Utility;\nStartupWMClass=shadhin\nX-GNOME-Autostart-enabled=true\nX-GNOME-Autostart-Delay=0\nX-MATE-Autostart-Delay=0\nX-KDE-autostart-phase=2\nX-LXQt-Need-Tray=true\n' \
      "$BIN" > "$SYSCONFDIR/xdg/autostart/shadhin.desktop"
    chmod 644 "$SYSCONFDIR/xdg/autostart/shadhin-setup.desktop" "$SYSCONFDIR/xdg/autostart/shadhin.desktop"
  fi
  if [[ -x "$BIN/shadhin-enable-input" ]]; then
    "$BIN/shadhin-enable-input" --system-sessions || true
  fi
  echo "System installation complete in $PREFIX (active desktop sessions activated; new sessions auto-activate at login)."
else
  BIN="${XDG_BIN_HOME:-$HOME/.local/bin}"
  SHARE="${XDG_DATA_HOME:-$HOME/.local/share}"
  CFG="${XDG_CONFIG_HOME:-$HOME/.config}"

  install -d \
    "$BIN" "$SHARE/shadhin" "$SHARE/fonts/shadhin" "$SHARE/ibus/component" "$SHARE/applications" \
    "$SHARE/icons/hicolor/scalable/apps" "$SHARE/icons/hicolor/scalable/status" "$CFG/autostart"

  install -m 755 "$HERE/bin/bangla-ibus" "$BIN/bangla-ibus"
  install -m 755 "$HERE/bin/bangla-wayland" "$BIN/bangla-wayland"
  install -m 755 "$HERE/bin/bangla-voice-cli" "$BIN/bangla-voice-cli"
  install -m 755 "$HERE/bin/shadhin-enable-input" "$BIN/shadhin-enable-input"
  if [[ -x "$HERE/bin/shadhin" ]]; then
    install -m 755 "$HERE/bin/shadhin" "$BIN/shadhin"
  fi
  sed "s|/usr/lib/shadhin/bangla-ibus|$BIN/bangla-ibus|g" \
    "$HERE/share/ibus/component/shadhin.xml" > "$SHARE/ibus/component/shadhin.xml"
  sed "s|^Exec=.*|Exec=$BIN/shadhin|" \
    "$HERE/share/applications/shadhin.desktop" > "$SHARE/applications/shadhin.desktop"
  SHADHIN_SETTINGS="$CFG/shadhin/settings.ini"
  if [[ -f "$SHADHIN_SETTINGS" ]] && grep -Eqi '^[[:space:]]*run_at_startup[[:space:]]*=[[:space:]]*(false|0|no|off)[[:space:]]*$' "$SHADHIN_SETTINGS"; then
    echo "Respecting run_at_startup=false in $SHADHIN_SETTINGS (leaving autostart disabled)."
    chmod 644 "$SHARE/ibus/component/shadhin.xml" "$SHARE/applications/shadhin.desktop"
  else
    printf '[Desktop Entry]\nType=Application\nName=Shadhin\nComment=Offline Bengali Input Method & Voice\nExec="%s/shadhin" --tray\nIcon=shadhin\nTerminal=false\nStartupNotify=false\nCategories=Utility;\nStartupWMClass=shadhin\nX-GNOME-Autostart-enabled=true\nX-GNOME-Autostart-Delay=0\nX-MATE-Autostart-Delay=0\nX-KDE-autostart-phase=2\nX-LXQt-Need-Tray=true\n' \
      "$BIN" > "$CFG/autostart/shadhin.desktop"
    chmod 644 "$SHARE/ibus/component/shadhin.xml" "$SHARE/applications/shadhin.desktop" "$CFG/autostart/shadhin.desktop"
  fi

  install -m 644 "$HERE/share/shadhin/bn_seed.fst" "$SHARE/shadhin/bn_seed.fst"
  fonts_updated=0
  if [[ -f "$HERE/share/shadhin/99-shadhin-bengali.conf" ]]; then
    install -m 644 "$HERE/share/shadhin/99-shadhin-bengali.conf" "$SHARE/shadhin/99-shadhin-bengali.conf"
    mkdir -p "$CFG/fontconfig/conf.d"
    if should_update_fontconfig "$CFG/fontconfig/conf.d/99-shadhin-bengali.conf"; then
      install -m 644 "$HERE/share/shadhin/99-shadhin-bengali.conf" "$CFG/fontconfig/conf.d/99-shadhin-bengali.conf"
      fonts_updated=1
    fi
  fi
  install -m 644 "$HERE/share/icons/hicolor/scalable/apps/shadhin.svg" "$SHARE/icons/hicolor/scalable/apps/shadhin.svg"
  install -m 644 "$HERE/share/icons/hicolor/scalable/status/shadhin.svg" "$SHARE/icons/hicolor/scalable/status/shadhin.svg"
  install -m 644 "$HERE/share/icons/hicolor/scalable/apps/fcitx-shadhin.svg" "$SHARE/icons/hicolor/scalable/apps/fcitx-shadhin.svg"
  for font_asset in \
    NotoSansBengali-Regular.ttf \
    NotoSansBengali-Bold.ttf \
    OFL-NotoSansBengali.txt \
    Kalpurush.ttf \
    OFL-Kalpurush.txt \
    NotoSansSylotiNagri-Regular.ttf \
    OFL-NotoSansSylotiNagri.txt; do
    if [[ -f "$HERE/share/fonts/shadhin/$font_asset" ]] && { [[ ! -f "$SHARE/fonts/shadhin/$font_asset" ]] || ! cmp -s "$HERE/share/fonts/shadhin/$font_asset" "$SHARE/fonts/shadhin/$font_asset"; }; then
      install -m 644 "$HERE/share/fonts/shadhin/$font_asset" "$SHARE/fonts/shadhin/$font_asset"
      fonts_updated=1
    fi
  done
  if [[ "$fonts_updated" -eq 1 ]] && command -v fc-cache >/dev/null 2>&1; then
    fc-cache -f >/dev/null 2>&1 || true
  fi

  if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q "$SHARE/applications" || true
  fi
  if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t -f "$SHARE/icons/hicolor" || true
  fi

  XDG_BIN_HOME="$BIN" "$BIN/shadhin-enable-input" --force || true
  echo "User installation complete in $BIN and $SHARE."
fi

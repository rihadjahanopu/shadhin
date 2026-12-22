#!/usr/bin/env bash
set -euo pipefail

# Shadhin Linux activation & environment diagnostic helper.
# Uses native OS IME protocols (Fcitx5 addon, IBus D-Bus, Wayland zwp_input_method_v2).
# Never installs global hooks, uinput injectors, or /dev/input/event* listeners.

MODE="activate"
for arg in "$@"; do
  case "$arg" in
    --check|--doctor) MODE="check" ;;
    --activate) MODE="activate" ;;
    -h|--help)
      echo "Usage: $0 [--activate|--check|--doctor]"
      exit 0
      ;;
  esac
done

echo "== Shadhin Linux Activation & Diagnostic =="
session_type="${XDG_SESSION_TYPE:-unknown}"
echo "Session type : $session_type (WAYLAND_DISPLAY=${WAYLAND_DISPLAY:-none}, DISPLAY=${DISPLAY:-none})"

has_fcitx5=0
has_ibus=0
if command -v fcitx5 >/dev/null 2>&1; then
  has_fcitx5=1
  echo "Fcitx5       : installed ($(command -v fcitx5))"
else
  echo "Fcitx5       : not installed"
fi

if command -v ibus >/dev/null 2>&1; then
  has_ibus=1
  echo "IBus         : installed ($(command -v ibus))"
else
  echo "IBus         : not installed"
fi

if [[ "$has_fcitx5" -eq 0 && "$has_ibus" -eq 0 ]]; then
  echo "WARNING: Neither Fcitx5 nor IBus was found. Install fcitx5 or ibus for X11/GNOME/KDE input."
fi

# Informational check only: Shadhin intentionally does NOT require uinput, evdev, or `input` group.
if [[ -e /dev/uinput ]]; then
  uinput_perms="$(stat -c '%a %U:%G' /dev/uinput 2>/dev/null || echo 'present')"
  echo "uinput/evdev : /dev/uinput ($uinput_perms) [not required by Shadhin]"
else
  echo "uinput/evdev : absent [not required by Shadhin]"
fi
if id -nG 2>/dev/null | grep -qw input; then
  echo "input group  : member [not required; Shadhin uses native IME protocols only]"
else
  echo "input group  : not a member [not required; zero /dev/input sniffing]"
fi

if [[ "$MODE" == "check" ]]; then
  if command -v shadhin >/dev/null 2>&1; then
    shadhin --doctor || true
  fi
  exit 0
fi

# Refresh desktop/IME caches on a best-effort basis without failing activation.
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q "${XDG_DATA_HOME:-$HOME/.local/share}/applications" 2>/dev/null || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f "${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor" 2>/dev/null || true
fi
if command -v ibus >/dev/null 2>&1; then
  ibus write-cache 2>/dev/null || true
fi
if command -v fcitx5-remote >/dev/null 2>&1; then
  fcitx5-remote -r 2>/dev/null || true
fi

if command -v shadhin-enable-input >/dev/null 2>&1; then
  exec shadhin-enable-input --force
fi

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if [[ -x "$here/shadhin-enable-input" ]]; then
  exec "$here/shadhin-enable-input" --force
fi
if [[ -x "$here/../../scripts/shadhin-enable-input.sh" ]]; then
  exec "$here/../../scripts/shadhin-enable-input.sh" --force
fi

echo "NOTE: shadhin-enable-input not found; ensure Shadhin binaries are in PATH."
exit 0

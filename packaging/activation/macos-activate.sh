#!/usr/bin/env bash
set -euo pipefail

# Shadhin macOS InputMethodKit activation & diagnostic helper.
# Uses native InputMethodKit (zero CGEventTap / global Input Monitoring required).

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

IMK_APP="/Library/Input Methods/Shadhin.app"
GUI_APP="/Applications/Shadhin.app"
LSREGISTER="/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"

echo "== Shadhin macOS Activation & Diagnostic =="
if [[ -d "$IMK_APP" ]]; then
  echo "[OK]   IMK bundle present: $IMK_APP"
else
  echo "[MISS] IMK bundle not found at $IMK_APP"
  echo "       Install via Shadhin-macOS-Universal.pkg or copy Shadhin.app to '/Library/Input Methods/'."
fi

if [[ -d "$GUI_APP" ]]; then
  echo "[OK]   GUI/Tray app present: $GUI_APP"
else
  echo "[INFO] GUI/Tray app not found at $GUI_APP (optional companion)"
fi

echo "[INFO] Input Monitoring permission: NOT required (Shadhin uses native InputMethodKit, zero CGEventTap)."

if [[ "$MODE" == "check" ]]; then
  if [[ -d "$IMK_APP" ]] && command -v codesign >/dev/null 2>&1; then
    if codesign --verify --deep --strict "$IMK_APP"; then
      echo "[OK]   Signature valid"
    else
      echo "[WARN] Signature verification failed (ad-hoc/unsigned?)"
    fi
  fi
  if [[ -x "$GUI_APP/Contents/MacOS/Shadhin" ]]; then
    "$GUI_APP/Contents/MacOS/Shadhin" --doctor || true
  fi
  exit 0
fi

if [[ -d "$IMK_APP" ]]; then
  if [[ -x "$LSREGISTER" ]]; then
    "$LSREGISTER" -f -R "$IMK_APP" 2>/dev/null || true
  fi
  if [[ -x "$IMK_APP/Contents/MacOS/Shadhin" ]]; then
    "$IMK_APP/Contents/MacOS/Shadhin" --register-only || true
  fi
fi

if [[ -d "$GUI_APP" && -x "$LSREGISTER" ]]; then
  "$LSREGISTER" -f -R "$GUI_APP" 2>/dev/null || true
fi

echo "==> Done. Log out/in if macOS does not yet list Shadhin under System Settings -> Keyboard -> Input Sources."
exit 0

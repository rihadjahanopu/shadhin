#!/usr/bin/env bash
set -euo pipefail

# Idempotent per-user Linux activation helper for Bangla IME:
# 1) Seeds $XDG_CONFIG_HOME/bangla-ime/config.ini (F12 toggle enabled, EN pass-through default)
# 2) If Fcitx5 is active/installed (Deepin, KDE, Hyprland, etc.), restarts Fcitx5 cleanly if
#    newly installed `libbangla.so` isn't loaded yet, adds `bangla` to the active group via
#    live Controller1 D-Bus (and offline config), sets ActiveByDefault=True, and activates `bangla`
# 3) If native IBus is active (GNOME, Ubuntu, XFCE), registers ('ibus', 'bangla-phonetic')
#    in GNOME gsettings & selects `bangla-phonetic` without fighting Fcitx5's IBus frontend
# 4) Optionally launches bangla-gui --tray

XDG_CONFIG_HOME="${XDG_CONFIG_HOME:-$HOME/.config}"
CONF_DIR="$XDG_CONFIG_HOME/bangla-ime"
CONF_FILE="$CONF_DIR/config.ini"

mkdir -p "$CONF_DIR"
chmod 700 "$CONF_DIR" 2>/dev/null || true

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

FORCE_REAPPLY=0
LAUNCH_GUI=1
for arg in "$@"; do
  case "$arg" in
    --force) FORCE_REAPPLY=1 ;;
    --no-gui) LAUNCH_GUI=0 ;;
  esac
done

MARKER="$CONF_DIR/.session-initialized-v3"
if [[ "$FORCE_REAPPLY" -eq 0 && -f "$MARKER" ]]; then
  exit 0
fi

fcitx5_owns_bus=0
if command -v dbus-send >/dev/null 2>&1; then
  if dbus-send --session --dest=org.freedesktop.DBus --type=method_call --print-reply \
      /org/freedesktop/DBus org.freedesktop.DBus.NameHasOwner string:org.fcitx.Fcitx5 \
      2>/dev/null | grep -q 'boolean true'; then
    fcitx5_owns_bus=1
  fi
fi

using_fcitx5=0
if command -v fcitx5 >/dev/null 2>&1 && [[ "$fcitx5_owns_bus" -eq 1 || -d "$XDG_CONFIG_HOME/fcitx5" || -f /etc/xdg/autostart/org.fcitx.Fcitx5.desktop ]]; then
  using_fcitx5=1
  FCITX_CONF_DIR="$XDG_CONFIG_HOME/fcitx5"
  mkdir -p "$FCITX_CONF_DIR"

  # Ensure im-config selects `fcitx5` cleanly even on desktops (e.g. Deepin DDE) whose
  # system default falls back to `ibus` whenever the `ibus` package happens to be present.
  if [[ -f /usr/share/im-config/data/23_fcitx5.conf ]]; then
    python3 - "$HOME/.xinputrc" <<'PY' || true
import hashlib, pathlib, subprocess, sys

rc = pathlib.Path(sys.argv[1])
should_write = False
if not rc.exists():
    should_write = True
else:
    raw = rc.read_text(encoding="utf-8", errors="ignore")
    lines = raw.splitlines(keepends=True)
    if len(lines) >= 2:
        body = "".join(lines[:-1])
        last = lines[-1].rstrip("\r\n")
        expected = hashlib.md5(body.encode("utf-8")).hexdigest()
        if last in (f"# im-config signature: {expected}  -", f"# im-config signiture: {expected}  -"):
            if "run_im fcitx5" not in body:
                should_write = True
    elif raw.strip() in ("", "run_im auto", "run_im ibus", "run_im default"):
        should_write = True

if should_write:
    body = "# im-config(8) generated for Bangla IME Fcitx5 integration\nrun_im fcitx5\n"
    sig = hashlib.md5(body.encode("utf-8")).hexdigest()
    rc.write_text(f"{body}# im-config signature: {sig}  -\n", encoding="utf-8")
PY
  fi

  # Update live session D-Bus & systemd user environment so newly launched GTK/Qt/Linyaps
  # apps immediately connect to Fcitx5 (`frontend:dbus`) without waiting for a relogin.
  export GTK_IM_MODULE=fcitx
  export QT_IM_MODULE=fcitx
  export XMODIFIERS=@im=fcitx
  export CLUTTER_IM_MODULE=xim
  export SDL_IM_MODULE=fcitx
  if command -v dbus-update-activation-environment >/dev/null 2>&1; then
    dbus-update-activation-environment --systemd GTK_IM_MODULE QT_IM_MODULE XMODIFIERS CLUTTER_IM_MODULE SDL_IM_MODULE >/dev/null 2>&1 || true
  fi
  if command -v systemctl >/dev/null 2>&1; then
    systemctl --user set-environment GTK_IM_MODULE=fcitx QT_IM_MODULE=fcitx XMODIFIERS=@im=fcitx CLUTTER_IM_MODULE=xim SDL_IM_MODULE=fcitx >/dev/null 2>&1 || true
  fi

  # Update static config first (`ActiveByDefault=True` so `bangla` is ready for instant F12).
  python3 - "$FCITX_CONF_DIR/config" "$FCITX_CONF_DIR/profile" "$fcitx5_owns_bus" <<'PY'
import pathlib, re, sys

config_path = pathlib.Path(sys.argv[1])
profile_path = pathlib.Path(sys.argv[2])
live_running = sys.argv[3] == "1"

if config_path.exists():
    cfg_lines = config_path.read_text(encoding="utf-8", errors="ignore").splitlines()
    out_cfg = []
    in_behavior = False
    active_set = False
    for line in cfg_lines:
        st = line.strip()
        if st == "[Behavior]":
            in_behavior = True
            out_cfg.append(line)
            continue
        if st.startswith("[") and st != "[Behavior]":
            if in_behavior and not active_set:
                out_cfg.append("ActiveByDefault=True")
                active_set = True
            in_behavior = False
        if in_behavior and st.startswith("ActiveByDefault="):
            out_cfg.append("ActiveByDefault=True")
            active_set = True
            continue
        out_cfg.append(line)
    if in_behavior and not active_set:
        out_cfg.append("ActiveByDefault=True")
    elif not active_set:
        out_cfg.extend(["", "[Behavior]", "ActiveByDefault=True"])
    config_path.write_text("\n".join(out_cfg).rstrip() + "\n", encoding="utf-8")
else:
    config_path.write_text("[Behavior]\nActiveByDefault=True\n", encoding="utf-8")

# Only mutate profile directly on disk when Fcitx5 is not running (live daemon updates via D-Bus).
if not live_running:
    if profile_path.exists():
        text = profile_path.read_text(encoding="utf-8", errors="ignore")
    else:
        text = "[Groups/0]\nName=Default\nDefault Layout=us\nDefaultIM=bangla\n\n[Groups/0/Items/0]\nName=keyboard-us\nLayout=\n\n[Groups/0/Items/1]\nName=bangla\nLayout=\n\n[GroupOrder]\n0=Default\n"
    lines = text.splitlines()
    if not any(l.strip() == "Name=bangla" for l in lines):
        item_re = re.compile(r"^\[Groups/0/Items/(\d+)\]\s*$")
        max_idx = max((int(m.group(1)) for l in lines for m in [item_re.match(l.strip())] if m), default=-1)
        next_idx = max_idx + 1 if max_idx >= 0 else 0
        new_lines = []
        placed = False
        for line in lines:
            if line.strip().startswith("DefaultIM="):
                new_lines.append("DefaultIM=bangla")
                continue
            if line.strip() == "[GroupOrder]" and not placed:
                new_lines.extend([f"[Groups/0/Items/{next_idx}]", "Name=bangla", "Layout=", ""])
                placed = True
            new_lines.append(line)
        if not placed:
            new_lines.extend(["", f"[Groups/0/Items/{next_idx}]", "Name=bangla", "Layout="])
        profile_path.write_text("\n".join(new_lines).rstrip() + "\n", encoding="utf-8")
PY

  if [[ "$fcitx5_owns_bus" -eq 1 ]] && command -v gdbus >/dev/null 2>&1; then
    need_restart=0
    if [[ "$FORCE_REAPPLY" -eq 1 ]]; then
      need_restart=1
    elif ! gdbus call --session --dest org.fcitx.Fcitx5 --object-path /controller \
        --method org.fcitx.Fcitx.Controller1.AvailableInputMethods 2>/dev/null | grep -q "'bangla'"; then
      need_restart=1
    fi

    if [[ "$need_restart" -eq 1 ]]; then
      can_restart="$(gdbus call --session --dest org.fcitx.Fcitx5 --object-path /controller \
        --method org.fcitx.Fcitx.Controller1.CanRestart 2>/dev/null || true)"
      if [[ "$can_restart" == *"true"* ]]; then
        gdbus call --session --dest org.fcitx.Fcitx5 --object-path /controller \
          --method org.fcitx.Fcitx.Controller1.Restart >/dev/null 2>&1 || true
      elif command -v fcitx5-remote >/dev/null 2>&1; then
        fcitx5-remote -r >/dev/null 2>&1 || true
      fi
      for _ in $(seq 1 16); do
        sleep 0.25
        if gdbus call --session --dest org.fcitx.Fcitx5 --object-path /controller \
            --method org.fcitx.Fcitx.Controller1.AvailableInputMethods 2>/dev/null | grep -q "'bangla'"; then
          break
        fi
      done
    fi

    # Register `bangla` in the active Fcitx5 group cleanly via Gio DBus and activate it.
    python3 - <<'PY' || true
from gi.repository import Gio, GLib

bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
ctrl = Gio.DBusProxy.new_sync(
    bus, Gio.DBusProxyFlags.NONE, None,
    "org.fcitx.Fcitx5", "/controller", "org.fcitx.Fcitx.Controller1", None
)
ctrl.call_sync("ReloadConfig", None, Gio.DBusCallFlags.NONE, -1, None)
avail = ctrl.call_sync("AvailableInputMethods", None, Gio.DBusCallFlags.NONE, -1, None).unpack()[0]
if not any(item[0] == "bangla" for item in avail):
    raise SystemExit(0)

grp = ctrl.call_sync("CurrentInputMethodGroup", None, Gio.DBusCallFlags.NONE, -1, None).unpack()[0] or "Default"
layout, items = ctrl.call_sync("InputMethodGroupInfo", GLib.Variant("(s)", (grp,)), Gio.DBusCallFlags.NONE, -1, None).unpack()
items = list(items)
if not any(name == "bangla" for name, _ in items):
    items.append(("bangla", ""))
    ctrl.call_sync(
        "SetInputMethodGroupInfo",
        GLib.Variant("(ssa(ss))", (grp, layout or "us", items)),
        Gio.DBusCallFlags.NONE, -1, None
    )
elif items == [("bangla", ""), ("keyboard-us", "")]:
    items = [("keyboard-us", ""), ("bangla", "")]
    ctrl.call_sync(
        "SetInputMethodGroupInfo",
        GLib.Variant("(ssa(ss))", (grp, layout or "us", items)),
        Gio.DBusCallFlags.NONE, -1, None
    )
ctrl.call_sync("SetCurrentIM", GLib.Variant("(s)", ("bangla",)), Gio.DBusCallFlags.NONE, -1, None)
ctrl.call_sync("Save", None, Gio.DBusCallFlags.NONE, -1, None)
PY
  fi
fi

# Configure native IBus & GNOME input-sources (only when Fcitx5 is not the desktop IM framework).
if [[ "$using_fcitx5" -eq 0 ]] && command -v gsettings >/dev/null 2>&1 && command -v python3 >/dev/null 2>&1; then
  if gsettings list-schemas 2>/dev/null | grep -qx 'org.gnome.desktop.input-sources'; then
    current_sources="$(gsettings get org.gnome.desktop.input-sources sources 2>/dev/null || echo '[]')"
    readarray -t updated < <(
      python3 - "$current_sources" <<'PY'
import ast, re, sys

raw = sys.argv[1].strip()
cleaned = re.sub(r'^@[a-zA-Z0-9_()\[\]{}]+\s+', '', raw)
try:
    items = list(ast.literal_eval(cleaned))
    if not isinstance(items, list):
        items = []
except Exception:
    items = []

target = ('ibus', 'bangla-phonetic')
if not items:
    items = [('xkb', 'us'), target]
elif target not in items:
    items.append(target)

idx = items.index(target)
gvariant_items = ", ".join(f"('{a}', '{b}')" for a, b in items)
print(f"[{gvariant_items}]")
print(idx)
PY
    )
    if [[ "${#updated[@]}" -ge 2 ]]; then
      gsettings set org.gnome.desktop.input-sources sources "${updated[0]}" 2>/dev/null || true
      gsettings set org.gnome.desktop.input-sources current "${updated[1]}" 2>/dev/null || true
    fi
  fi
fi

if [[ "$using_fcitx5" -eq 0 ]] && command -v ibus >/dev/null 2>&1; then
  if pgrep -x ibus-daemon >/dev/null 2>&1; then
    ibus write-cache 2>/dev/null || true
    ibus restart 2>/dev/null || true
    sleep 0.4
    ibus engine bangla-phonetic 2>/dev/null || true
  fi
fi

touch "$MARKER"

launch_tray_bg() {
  local gui_bin="$1"
  if command -v systemd-run >/dev/null 2>&1; then
    systemd-run --user --collect --quiet "$gui_bin" --tray >/dev/null 2>&1 && return 0
  fi
  nohup "$gui_bin" --tray </dev/null >/dev/null 2>&1 &
}

if [[ -n "${DISPLAY:-}" || -n "${WAYLAND_DISPLAY:-}" ]]; then
  for gui_bin in "${XDG_BIN_HOME:-$HOME/.local/bin}/bangla-gui" "/usr/bin/bangla-gui" "/usr/local/bin/bangla-gui"; do
    if [[ -x "$gui_bin" ]]; then
      if [[ "$LAUNCH_GUI" -eq 1 ]]; then
        if ! pgrep -x bangla-gui >/dev/null 2>&1; then
          launch_tray_bg "$gui_bin"
        fi
      elif [[ "$FORCE_REAPPLY" -eq 1 ]] && pgrep -u "$USER" -x bangla-gui >/dev/null 2>&1; then
        pkill -u "$USER" -x bangla-gui >/dev/null 2>&1 || true
        sleep 0.2
        launch_tray_bg "$gui_bin"
      fi
      break
    fi
  done
fi

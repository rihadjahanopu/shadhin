#!/usr/bin/env bash
set -euo pipefail

# Idempotent per-user Linux activation helper for Shadhin:
# 1) Migrates any legacy ~/.config/bangla-ime config into ~/.config/shadhin
# 2) Seeds $XDG_CONFIG_HOME/shadhin/settings.ini (F12 toggle enabled, EN pass-through default)
# 3) If Fcitx5 is active/installed (Deepin, KDE, Hyprland, etc.), restarts Fcitx5 cleanly if
#    `libshadhin.so` isn't loaded yet, adds `shadhin` to the active group via Controller1 D-Bus
#    (and offline config), sets ActiveByDefault=True, and activates `shadhin` when requested
# 4) If native IBus is active (GNOME, Ubuntu, XFCE), registers ('ibus', 'shadhin-phonetic')
#    in GNOME gsettings & selects `shadhin-phonetic` without fighting Fcitx5's IBus frontend
# 5) Optionally launches a single `shadhin --tray` instance

XDG_CONFIG_HOME="${XDG_CONFIG_HOME:-$HOME/.config}"
XDG_DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
CONF_DIR="$XDG_CONFIG_HOME/shadhin"
LEGACY_DIR="$XDG_CONFIG_HOME/bangla-ime"
CONF_FILE="$CONF_DIR/settings.ini"

mkdir -p "$CONF_DIR"
chmod 700 "$CONF_DIR" 2>/dev/null || true

if [[ -d "$LEGACY_DIR" ]]; then
  for fname in settings.ini config.ini autocorrect.tsv user_words.tsv; do
    if [[ -f "$LEGACY_DIR/$fname" && ! -f "$CONF_DIR/$fname" ]]; then
      cp -a "$LEGACY_DIR/$fname" "$CONF_DIR/$fname" 2>/dev/null || true
    fi
  done
fi

if [[ ! -f "$CONF_FILE" ]]; then
  if [[ -f "$CONF_DIR/config.ini" ]]; then
    cp -a "$CONF_DIR/config.ini" "$CONF_FILE" 2>/dev/null || true
  else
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
fi

# Clean legacy autostart & IBus component duplicates so only one Shadhin tray runs.
rm -f "$XDG_CONFIG_HOME/autostart/bangla-ime.desktop" \
      "$XDG_CONFIG_HOME/autostart/bangla-ime-setup.desktop" \
      "$XDG_DATA_HOME/ibus/component/bangla.xml" 2>/dev/null || true

FORCE_REAPPLY=0
ENSURE_ONLY=0
ACTIVATE_NOW=0
LAUNCH_GUI=1
for arg in "$@"; do
  case "$arg" in
    --force) FORCE_REAPPLY=1; ACTIVATE_NOW=1 ;;
    --ensure-only) ENSURE_ONLY=1; LAUNCH_GUI=0 ;;
    --activate) ACTIVATE_NOW=1 ;;
    --no-gui) LAUNCH_GUI=0 ;;
  esac
done

MARKER="$CONF_DIR/.session-initialized-v4"
if [[ "$ENSURE_ONLY" -eq 0 && "$FORCE_REAPPLY" -eq 0 && -f "$MARKER" ]]; then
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

  # Ensure im-config selects `fcitx5` cleanly even on desktops whose fallback hits `ibus`.
  if [[ -f /usr/share/im-config/data/23_fcitx5.conf ]]; then
    python3 - "$HOME/.xinputrc" <<'PY' || true
import hashlib, pathlib, sys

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
    body = "# im-config(8) generated for Shadhin Fcitx5 integration\nrun_im fcitx5\n"
    sig = hashlib.md5(body.encode("utf-8")).hexdigest()
    rc.write_text(f"{body}# im-config signature: {sig}  -\n", encoding="utf-8")
PY
  fi

  if [[ "$ENSURE_ONLY" -eq 0 || "$FORCE_REAPPLY" -eq 1 ]]; then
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
  fi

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

# Only mutate profile directly on disk when Fcitx5 is not running.
if not live_running:
    if profile_path.exists():
        text = profile_path.read_text(encoding="utf-8", errors="ignore")
    else:
        text = "[Groups/0]\nName=Default\nDefault Layout=us\nDefaultIM=shadhin\n\n[Groups/0/Items/0]\nName=keyboard-us\nLayout=\n\n[Groups/0/Items/1]\nName=shadhin\nLayout=\n\n[GroupOrder]\n0=Default\n"
    # Replace legacy `Name=bangla` / `DefaultIM=bangla` entries cleanly.
    lines = [
        ("Name=shadhin" if l.strip() == "Name=bangla" else ("DefaultIM=shadhin" if l.strip() == "DefaultIM=bangla" else l))
        for l in text.splitlines()
    ]
    if not any(l.strip() == "Name=shadhin" for l in lines):
        item_re = re.compile(r"^\[Groups/0/Items/(\d+)\]\s*$")
        max_idx = max((int(m.group(1)) for l in lines for m in [item_re.match(l.strip())] if m), default=-1)
        next_idx = max_idx + 1 if max_idx >= 0 else 0
        new_lines = []
        placed = False
        for line in lines:
            if line.strip().startswith("DefaultIM="):
                new_lines.append("DefaultIM=shadhin")
                continue
            if line.strip() == "[GroupOrder]" and not placed:
                new_lines.extend([f"[Groups/0/Items/{next_idx}]", "Name=shadhin", "Layout=", ""])
                placed = True
            new_lines.append(line)
        if not placed:
            new_lines.extend(["", f"[Groups/0/Items/{next_idx}]", "Name=shadhin", "Layout="])
        profile_path.write_text("\n".join(new_lines).rstrip() + "\n", encoding="utf-8")
    else:
        profile_path.write_text("\n".join(lines).rstrip() + "\n", encoding="utf-8")
PY

  if [[ "$fcitx5_owns_bus" -eq 0 && "$FORCE_REAPPLY" -eq 1 && ( -n "${DISPLAY:-}" || -n "${WAYLAND_DISPLAY:-}" ) ]]; then
    if ! pgrep -u "$USER" -x ibus-daemon >/dev/null 2>&1; then
      fcitx5 -d >/dev/null 2>&1 || true
      for _ in $(seq 1 12); do
        sleep 0.25
        if dbus-send --session --dest=org.freedesktop.DBus --type=method_call --print-reply \
            /org/freedesktop/DBus org.freedesktop.DBus.NameHasOwner string:org.fcitx.Fcitx5 \
            2>/dev/null | grep -q 'boolean true'; then
          fcitx5_owns_bus=1
          break
        fi
      done
    fi
  fi

  if [[ "$fcitx5_owns_bus" -eq 1 ]] && command -v gdbus >/dev/null 2>&1; then
    need_restart=0
    if [[ "$FORCE_REAPPLY" -eq 1 ]]; then
      need_restart=1
    elif ! gdbus call --session --dest org.fcitx.Fcitx5 --object-path /controller \
        --method org.fcitx.Fcitx.Controller1.AvailableInputMethods 2>/dev/null | grep -q "'shadhin'"; then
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
      for _ in $(seq 1 20); do
        sleep 0.25
        if gdbus call --session --dest org.fcitx.Fcitx5 --object-path /controller \
            --method org.fcitx.Fcitx.Controller1.AvailableInputMethods 2>/dev/null | grep -q "'shadhin'"; then
          break
        fi
      done
    fi

    # Register `shadhin` in active Fcitx5 group cleanly via Gio DBus and optionally activate it.
    python3 - "$ACTIVATE_NOW" <<'PY' || true
import sys
from gi.repository import Gio, GLib

activate_now = sys.argv[1] == "1"
bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
ctrl = Gio.DBusProxy.new_sync(
    bus, Gio.DBusProxyFlags.NONE, None,
    "org.fcitx.Fcitx5", "/controller", "org.fcitx.Fcitx.Controller1", None
)
ctrl.call_sync("ReloadConfig", None, Gio.DBusCallFlags.NONE, -1, None)
avail = ctrl.call_sync("AvailableInputMethods", None, Gio.DBusCallFlags.NONE, -1, None).unpack()[0]
if not any(item[0] == "shadhin" for item in avail):
    raise SystemExit(0)

grp = ctrl.call_sync("CurrentInputMethodGroup", None, Gio.DBusCallFlags.NONE, -1, None).unpack()[0] or "Default"
layout, items = ctrl.call_sync("InputMethodGroupInfo", GLib.Variant("(s)", (grp,)), Gio.DBusCallFlags.NONE, -1, None).unpack()
orig = list(items)
cleaned = [(name, l) for name, l in orig if name != "bangla"]
newly_added = False
if not any(name == "shadhin" for name, _ in cleaned):
    if not any(name == "keyboard-us" for name, _ in cleaned):
        cleaned.append(("keyboard-us", ""))
    cleaned.append(("shadhin", ""))
    newly_added = True
elif cleaned == [("shadhin", ""), ("keyboard-us", "")]:
    cleaned = [("keyboard-us", ""), ("shadhin", "")]

if cleaned != orig:
    ctrl.call_sync(
        "SetInputMethodGroupInfo",
        GLib.Variant("(ssa(ss))", (grp, layout or "us", cleaned)),
        Gio.DBusCallFlags.NONE, -1, None
    )

if activate_now or newly_added:
    ctrl.call_sync("SetCurrentIM", GLib.Variant("(s)", ("shadhin",)), Gio.DBusCallFlags.NONE, -1, None)
    ctrl.call_sync("Activate", None, Gio.DBusCallFlags.NONE, -1, None)

ctrl.call_sync("Save", None, Gio.DBusCallFlags.NONE, -1, None)
PY
  fi
fi

# Configure native IBus & GNOME input-sources (only when Fcitx5 is not the desktop IM framework).
ibus_newly_added=0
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

legacy = {('ibus', 'bangla-phonetic'), ('ibus', 'bangla-probhat'), ('ibus', 'bangla-jatiya')}
filtered = [it for it in items if it not in legacy]
target = ('ibus', 'shadhin-phonetic')
newly_added = target not in filtered
if not filtered:
    filtered = [('xkb', 'us'), target]
elif newly_added:
    filtered.append(target)

idx = filtered.index(target)
gvariant_items = ", ".join(f"('{a}', '{b}')" for a, b in filtered)
print(f"[{gvariant_items}]")
print(idx)
print("1" if newly_added else "0")
PY
    )
    if [[ "${#updated[@]}" -ge 3 ]]; then
      gsettings set org.gnome.desktop.input-sources sources "${updated[0]}" 2>/dev/null || true
      if [[ "${updated[2]}" == "1" || "$ACTIVATE_NOW" -eq 1 ]]; then
        gsettings set org.gnome.desktop.input-sources current "${updated[1]}" 2>/dev/null || true
      fi
      ibus_newly_added="${updated[2]}"
    fi
  fi
fi

if [[ "$using_fcitx5" -eq 0 ]] && command -v ibus >/dev/null 2>&1; then
  if pgrep -x ibus-daemon >/dev/null 2>&1; then
    if [[ "$FORCE_REAPPLY" -eq 1 ]] || ! ibus list-engine 2>/dev/null | grep -q 'shadhin-phonetic'; then
      ibus write-cache 2>/dev/null || true
      ibus restart 2>/dev/null || true
      sleep 0.4
    fi
    if [[ "$ACTIVATE_NOW" -eq 1 || "$ibus_newly_added" -eq 1 ]]; then
      ibus engine shadhin-phonetic 2>/dev/null || true
    fi
  fi
fi

if [[ "$ENSURE_ONLY" -eq 1 ]]; then
  exit 0
fi

touch "$MARKER"

launch_tray_bg() {
  local gui_bin="$1"
  if command -v systemd-run >/dev/null 2>&1; then
    systemd-run --user --collect --quiet "$gui_bin" --tray >/dev/null 2>&1 && return 0
  fi
  nohup "$gui_bin" --tray </dev/null >/dev/null 2>&1 &
}

if [[ "$LAUNCH_GUI" -eq 1 ]] && [[ -n "${DISPLAY:-}" || -n "${WAYLAND_DISPLAY:-}" ]]; then
  for gui_bin in "${XDG_BIN_HOME:-$HOME/.local/bin}/shadhin" "/usr/bin/shadhin" "/usr/local/bin/shadhin"; do
    if [[ -x "$gui_bin" ]]; then
      if [[ "$FORCE_REAPPLY" -eq 1 ]] && pgrep -u "$USER" -x shadhin >/dev/null 2>&1; then
        pkill -u "$USER" -x bangla-gui >/dev/null 2>&1 || true
        pkill -u "$USER" -x shadhin >/dev/null 2>&1 || true
        sleep 0.25
        launch_tray_bg "$gui_bin"
      elif ! pgrep -u "$USER" -x shadhin >/dev/null 2>&1; then
        pkill -u "$USER" -x bangla-gui >/dev/null 2>&1 || true
        launch_tray_bg "$gui_bin"
      fi
      break
    fi
  done
fi

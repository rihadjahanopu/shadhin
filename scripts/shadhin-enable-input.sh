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

# Parse CLI flags before touching user config directories so `--system-sessions` can safely run as root.
FORCE_REAPPLY=0
ENSURE_ONLY=0
ACTIVATE_NOW=0
LAUNCH_GUI=1
SYSTEM_SESSIONS=0
FROM_SYSTEM=0
for arg in "$@"; do
  case "$arg" in
    --force) FORCE_REAPPLY=1; ACTIVATE_NOW=1 ;;
    --ensure-only) ENSURE_ONLY=1; LAUNCH_GUI=0 ;;
    --activate) ACTIVATE_NOW=1 ;;
    --no-gui) LAUNCH_GUI=0 ;;
    --system-sessions) SYSTEM_SESSIONS=1 ;;
    --from-system) FROM_SYSTEM=1 ;;
  esac
done

run_system_sessions() {
  rm -f \
    /usr/lib/*/fcitx5/libbangla.so /usr/lib/fcitx5/libbangla.so /usr/lib64/fcitx5/libbangla.so \
    /usr/share/fcitx5/addon/bangla.conf /usr/share/fcitx5/inputmethod/bangla.conf \
    /usr/share/ibus/component/bangla.xml /etc/xdg/autostart/bangla-ime.desktop \
    /etc/xdg/autostart/bangla-ime-setup.desktop 2>/dev/null || true

  local self_script script_dir
  self_script="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/$(basename "${BASH_SOURCE[0]}")"
  script_dir="$(dirname "$self_script")"

  if [[ "$(id -u)" -ne 0 ]]; then
    exec "$self_script" --force
  fi

  local x_disp=""
  local xs xnum
  for xs in /tmp/.X11-unix/X*; do
    [[ -S "$xs" ]] || continue
    xnum="${xs##*/X}"
    [[ "$xnum" =~ ^[0-9]+$ ]] || continue
    x_disp=":$xnum"
    break
  done

  local bus uid usr homedir wayland_disp ws
  for bus in /run/user/*/bus; do
    [[ -S "$bus" ]] || continue
    uid="$(basename "$(dirname "$bus")")"
    [[ "$uid" =~ ^[0-9]+$ ]] || continue
    (( uid >= 1000 )) || continue
    usr="$(id -nu "$uid" 2>/dev/null || true)"
    [[ -n "$usr" && "$usr" != "root" ]] || continue
    homedir="$(getent passwd "$usr" 2>/dev/null | cut -d: -f6 || true)"
    [[ -n "$homedir" && -d "$homedir" ]] || continue

    wayland_disp=""
    for ws in "/run/user/$uid"/wayland-*; do
      [[ -S "$ws" && "$ws" != *.lock ]] || continue
      wayland_disp="$(basename "$ws")"
      break
    done

    su -s /bin/sh "$usr" -c \
      'HOME="$1" XDG_RUNTIME_DIR="/run/user/$2" DBUS_SESSION_BUS_ADDRESS="unix:path=$3" SHADHIN_FALLBACK_DISPLAY="$4" SHADHIN_FALLBACK_WAYLAND="$5" XDG_BIN_HOME="$6" exec "$7" --force --from-system' \
      sh "$homedir" "$uid" "$bus" "$x_disp" "$wayland_disp" "$script_dir" "$self_script" </dev/null >/dev/null 2>&1 || true
  done
}

if [[ "$SYSTEM_SESSIONS" -eq 1 ]]; then
  run_system_sessions
  exit 0
fi

hydrate_session_env() {
  if command -v systemctl >/dev/null 2>&1 && [[ -d /run/systemd/system ]]; then
    local k v
    while IFS='=' read -r k v; do
      case "$k" in
        DISPLAY|WAYLAND_DISPLAY|XDG_CURRENT_DESKTOP|DESKTOP_SESSION|XDG_SESSION_TYPE|KDE_FULL_SESSION|GTK_IM_MODULE|QT_IM_MODULE|XMODIFIERS|IBUS_ADDRESS|FCITX_ADDON_DIRS)
          if [[ -z "${!k:-}" && -n "$v" ]]; then
            export "${k}=${v}"
          fi
          ;;
      esac
    done < <(systemctl --user show-environment 2>/dev/null || true)
  fi
  if [[ -z "${WAYLAND_DISPLAY:-}" && -n "${SHADHIN_FALLBACK_WAYLAND:-}" ]]; then
    export WAYLAND_DISPLAY="$SHADHIN_FALLBACK_WAYLAND"
  fi
  if [[ -z "${DISPLAY:-}" && -n "${SHADHIN_FALLBACK_DISPLAY:-}" ]]; then
    export DISPLAY="$SHADHIN_FALLBACK_DISPLAY"
  fi
}

if [[ "$FROM_SYSTEM" -eq 1 || ( -n "${DBUS_SESSION_BUS_ADDRESS:-}" && -z "${DISPLAY:-}" && -z "${WAYLAND_DISPLAY:-}" ) ]]; then
  hydrate_session_env
fi

CURRENT_USER="$(id -un)"
XDG_CONFIG_HOME="${XDG_CONFIG_HOME:-$HOME/.config}"
XDG_DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
CONF_DIR="$XDG_CONFIG_HOME/shadhin"
LEGACY_DIR="$XDG_CONFIG_HOME/bangla-ime"
CONF_FILE="$CONF_DIR/settings.ini"

proc_running() {
  local name="$1"
  pgrep -u "$CURRENT_USER" -x "$name" >/dev/null 2>&1 || pgrep -x "$name" >/dev/null 2>&1
}

export_session_im_env() {
  local vars=("$@")
  if command -v dbus-update-activation-environment >/dev/null 2>&1; then
    dbus-update-activation-environment --systemd "${vars[@]}" >/dev/null 2>&1 \
      || dbus-update-activation-environment "${vars[@]}" >/dev/null 2>&1 || true
  fi
  if command -v systemctl >/dev/null 2>&1 && [[ -d /run/systemd/system ]]; then
    local kv_args=()
    local k
    for k in "${vars[@]}"; do
      kv_args+=("${k}=${!k:-}")
    done
    systemctl --user set-environment "${kv_args[@]}" >/dev/null 2>&1 || true
  fi
}

sync_xprofile_block() {
  local content="$1"
  [[ -z "${WAYLAND_DISPLAY:-}" && ! -d /run/systemd/system && "${SHADHIN_WRITE_XPROFILE:-1}" == "1" ]] || return 0
  command -v python3 >/dev/null 2>&1 || return 0
  python3 - "$HOME/.xprofile" "$content" <<'PY' || true
import pathlib, re, sys

xp = pathlib.Path(sys.argv[1])
block = sys.argv[2].strip()
start = "# >>> shadhin-im >>>"
end = "# <<< shadhin-im <<<"
section = f"{start}\n{block}\n{end}\n" if block else ""
existing = xp.read_text(encoding="utf-8", errors="ignore") if xp.exists() else ""
cleaned = re.sub(r"# >>> shadhin-im >>>.*?# <<< shadhin-im <<<\n?", "", existing, flags=re.S)
updated = (cleaned.rstrip() + "\n\n" + section) if (section and cleaned.strip()) else (section if section else cleaned)
if updated != existing:
    xp.write_text(updated, encoding="utf-8")
PY
}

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

# Tier 3 sandbox safety: never mutate host .xinputrc, kwinrc, or launch host daemons inside Flatpak/Snap.
if [[ -n "${FLATPAK_ID:-}" || -f "/.flatpak-info" || -n "${SNAP:-}" ]]; then
  exit 0
fi

# Respect explicit user disable flag unless the user ran `--force`.
if [[ "$FORCE_REAPPLY" -eq 0 && -f "$CONF_FILE" ]]; then
  if grep -Eq '^[[:space:]]*activation\.auto_activate[[:space:]]*=[[:space:]]*(false|0|no|off)[[:space:]]*$' "$CONF_FILE" 2>/dev/null; then
    exit 0
  fi
fi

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
elif command -v fcitx5-remote >/dev/null 2>&1; then
  if fcitx5-remote >/dev/null 2>&1; then
    fcitx5_owns_bus=1
  fi
fi

ibus_running=0
if proc_running ibus-daemon; then
  ibus_running=1
elif command -v ibus >/dev/null 2>&1; then
  ibus_addr="$(ibus address 2>/dev/null || true)"
  if [[ -n "$ibus_addr" && "$ibus_addr" != "(null)" ]]; then
    ibus_running=1
  fi
fi

gnome_desktop=0
case ":${XDG_CURRENT_DESKTOP:-}:${DESKTOP_SESSION:-}:" in
  *GNOME*|*gnome*|*Unity*|*ubuntu*|*Budgie*)
    if command -v gsettings >/dev/null 2>&1 && gsettings list-schemas 2>/dev/null | grep -qx 'org.gnome.desktop.input-sources'; then
      gnome_desktop=1
    fi
    ;;
esac

explicit_fcitx5=0
if [[ "${GTK_IM_MODULE:-}" == *fcitx* || "${QT_IM_MODULE:-}" == *fcitx* || "${XMODIFIERS:-}" == *fcitx* || -f "$XDG_CONFIG_HOME/fcitx5/profile" ]]; then
  explicit_fcitx5=1
elif [[ -f "$HOME/.xinputrc" ]] && grep -q 'run_im fcitx5' "$HOME/.xinputrc" 2>/dev/null; then
  explicit_fcitx5=1
fi

using_fcitx5=0
if command -v fcitx5 >/dev/null 2>&1; then
  if [[ "$fcitx5_owns_bus" -eq 1 ]]; then
    using_fcitx5=1
  elif [[ "$gnome_desktop" -eq 1 && "$explicit_fcitx5" -eq 0 ]]; then
    # GNOME natively integrates with IBus; avoid letting Recommends-installed Fcitx5 hijack GNOME.
    using_fcitx5=0
  elif [[ "$ibus_running" -eq 0 && ( "$explicit_fcitx5" -eq 1 || -d "$XDG_CONFIG_HOME/fcitx5" || -f /etc/xdg/autostart/org.fcitx.Fcitx5.desktop ) ]]; then
    using_fcitx5=1
  fi
fi

if [[ "$using_fcitx5" -eq 1 ]]; then
  using_fcitx5=1
  FCITX_CONF_DIR="$XDG_CONFIG_HOME/fcitx5"
  mkdir -p "$FCITX_CONF_DIR"

  # Ensure Debian/Ubuntu im-config selects `fcitx5` cleanly even on desktops whose fallback hits `ibus`.
  if compgen -G "/usr/share/im-config/data/*_fcitx5.conf" >/dev/null 2>&1; then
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
  elif [[ -z "${WAYLAND_DISPLAY:-}" ]] && command -v imsettings-switch >/dev/null 2>&1; then
    # Fedora/RHEL/CentOS X11 imsettings support.
    if [[ -f /etc/X11/xinit/xinput.d/fcitx5.conf ]]; then
      imsettings-switch -n fcitx5 >/dev/null 2>&1 || true
    fi
  fi

  if [[ "$ENSURE_ONLY" -eq 0 || "$FORCE_REAPPLY" -eq 1 ]]; then
    export XMODIFIERS=@im=fcitx
    export SDL_IM_MODULE=fcitx
    local_fcitx_addon=""
    for cad in /usr/local/lib/*/fcitx5 /usr/local/lib64/fcitx5 /usr/local/lib/fcitx5; do
      if [[ -f "$cad/libshadhin.so" && ! -f /usr/lib/fcitx5/libshadhin.so && ! -f /usr/lib64/fcitx5/libshadhin.so && -z "$(compgen -G '/usr/lib/*/fcitx5/libshadhin.so' 2>/dev/null || true)" ]]; then
        local_fcitx_addon="$cad"
        break
      fi
    done
    if [[ -n "$local_fcitx_addon" ]]; then
      export FCITX_ADDON_DIRS="${FCITX_ADDON_DIRS:+${FCITX_ADDON_DIRS}:}${local_fcitx_addon}:/usr/lib/fcitx5:/usr/lib64/fcitx5"
    fi
    if [[ -z "${WAYLAND_DISPLAY:-}" || "${XDG_SESSION_TYPE:-}" == "x11" ]]; then
      export GTK_IM_MODULE=fcitx
      export QT_IM_MODULE=fcitx
      export CLUTTER_IM_MODULE=xim
      env_vars=(GTK_IM_MODULE QT_IM_MODULE XMODIFIERS CLUTTER_IM_MODULE SDL_IM_MODULE)
      if [[ -n "$local_fcitx_addon" ]]; then
        env_vars+=(FCITX_ADDON_DIRS)
      fi
      export_session_im_env "${env_vars[@]}"
      mkdir -p "$XDG_CONFIG_HOME/environment.d"
      env_text=$'GTK_IM_MODULE=fcitx\nQT_IM_MODULE=fcitx\nXMODIFIERS=@im=fcitx\nCLUTTER_IM_MODULE=xim\nSDL_IM_MODULE=fcitx\n'
      if [[ -n "$local_fcitx_addon" ]]; then
        env_text+="FCITX_ADDON_DIRS=${FCITX_ADDON_DIRS}"$'\n'
      fi
      printf '%s' "$env_text" > "$XDG_CONFIG_HOME/environment.d/60-shadhin-im.conf"
      sync_xprofile_block "$(printf 'export GTK_IM_MODULE=fcitx\nexport QT_IM_MODULE=fcitx\nexport XMODIFIERS=@im=fcitx\nexport CLUTTER_IM_MODULE=xim\nexport SDL_IM_MODULE=fcitx\n%s' "${local_fcitx_addon:+export FCITX_ADDON_DIRS=\"$FCITX_ADDON_DIRS\"}")"
    else
      env_vars=(XMODIFIERS SDL_IM_MODULE)
      if [[ -n "$local_fcitx_addon" ]]; then
        env_vars+=(FCITX_ADDON_DIRS)
      fi
      export_session_im_env "${env_vars[@]}"
      mkdir -p "$XDG_CONFIG_HOME/environment.d"
      env_text=$'XMODIFIERS=@im=fcitx\nSDL_IM_MODULE=fcitx\n'
      if [[ -n "$local_fcitx_addon" ]]; then
        env_text+="FCITX_ADDON_DIRS=${FCITX_ADDON_DIRS}"$'\n'
      fi
      printf '%s' "$env_text" > "$XDG_CONFIG_HOME/environment.d/60-shadhin-im.conf"
    fi

    # KDE Plasma Wayland (Fedora KDE / Arch / openSUSE / Kubuntu) launches Fcitx5 via kwinrc.
    if [[ -n "${WAYLAND_DISPLAY:-}" ]] && [[ "${KDE_FULL_SESSION:-}" == "true" || "${XDG_CURRENT_DESKTOP:-}" == *KDE* ]]; then
      fcitx_desktop=""
      for cand in /usr/share/applications/fcitx5-wayland-launcher.desktop /usr/share/applications/org.fcitx.Fcitx5.desktop; do
        if [[ -f "$cand" ]]; then
          fcitx_desktop="$cand"
          break
        fi
      done
      if [[ -n "$fcitx_desktop" ]]; then
        for kwc in kwriteconfig6 kwriteconfig5; do
          if command -v "$kwc" >/dev/null 2>&1; then
            "$kwc" --file "$XDG_CONFIG_HOME/kwinrc" --group Wayland --key "InputMethod[\$e]" "$fcitx_desktop" >/dev/null 2>&1 || true
            break
          fi
        done
      fi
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
    if ! proc_running ibus-daemon; then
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

    # Register `shadhin` in active Fcitx5 group via Gio DBus or gdbus/python3 stdlib fallback (no python3-gi required).
    if command -v python3 >/dev/null 2>&1; then
      python3 - "$ACTIVATE_NOW" <<'PY' || true
import ast, re, subprocess, sys

activate_now = sys.argv[1] == "1"

def via_gi():
    from gi.repository import Gio, GLib
    bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    ctrl = Gio.DBusProxy.new_sync(
        bus, Gio.DBusProxyFlags.NONE, None,
        "org.fcitx.Fcitx5", "/controller", "org.fcitx.Fcitx.Controller1", None
    )
    ctrl.call_sync("ReloadConfig", None, Gio.DBusCallFlags.NONE, -1, None)
    avail = ctrl.call_sync("AvailableInputMethods", None, Gio.DBusCallFlags.NONE, -1, None).unpack()[0]
    if not any(item[0] == "shadhin" for item in avail):
        return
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

def gdbus(method, *args):
    cmd = [
        "gdbus", "call", "--session",
        "--dest", "org.fcitx.Fcitx5",
        "--object-path", "/controller",
        "--method", f"org.fcitx.Fcitx.Controller1.{method}",
        *args,
    ]
    return subprocess.check_output(cmd, text=True, stderr=subprocess.DEVNULL).strip()

def via_gdbus():
    gdbus("ReloadConfig")
    avail_raw = gdbus("AvailableInputMethods")
    if "'shadhin'" not in avail_raw:
        return
    grp_raw = gdbus("CurrentInputMethodGroup")
    m = re.match(r"^\('([^']*)',?\)$", grp_raw)
    grp = (m.group(1) if m else "") or "Default"
    info_raw = gdbus("InputMethodGroupInfo", grp)
    cleaned_info = re.sub(r"@[a-zA-Z0-9_()\[\]{}]+\s+", "", info_raw)
    layout, items = ast.literal_eval(cleaned_info)
    orig = [(str(a), str(b)) for a, b in items]
    cleaned = [(n, l) for n, l in orig if n != "bangla"]
    newly_added = False
    if not any(n == "shadhin" for n, _ in cleaned):
        if not any(n == "keyboard-us" for n, _ in cleaned):
            cleaned.append(("keyboard-us", ""))
        cleaned.append(("shadhin", ""))
        newly_added = True
    elif cleaned == [("shadhin", ""), ("keyboard-us", "")]:
        cleaned = [("keyboard-us", ""), ("shadhin", "")]
    if cleaned != orig:
        gv_items = ", ".join(f"('{n}', '{l}')" for n, l in cleaned)
        gdbus("SetInputMethodGroupInfo", grp, layout or "us", f"[{gv_items}]")
    if activate_now or newly_added:
        gdbus("SetCurrentIM", "shadhin")
        gdbus("Activate")
    gdbus("Save")

try:
    via_gi()
except ImportError:
    via_gdbus()
PY
    elif command -v fcitx5-remote >/dev/null 2>&1; then
      if [[ "$ACTIVATE_NOW" -eq 1 ]]; then
        fcitx5-remote -s shadhin >/dev/null 2>&1 || true
        fcitx5-remote -o >/dev/null 2>&1 || true
      fi
    fi
  fi
fi

# Configure native IBus & desktop input-sources (only when Fcitx5 is not the desktop IM framework).
ibus_newly_added=0
if [[ "$using_fcitx5" -eq 0 ]]; then
  # When running from a portable AppImage without system shadhin.xml, install a user IBus component pointing to the AppImage.
  if [[ -n "${APPIMAGE:-}" && -x "${APPIMAGE:-}" && ! -f /usr/share/ibus/component/shadhin.xml && -f "${SHADHIN_APPDIR:-}/usr/share/ibus/component/shadhin.xml" ]]; then
    mkdir -p "$XDG_DATA_HOME/ibus/component"
    sed "s|<exec>[^<]*</exec>|<exec>${APPIMAGE} --ibus</exec>|g" \
      "${SHADHIN_APPDIR}/usr/share/ibus/component/shadhin.xml" > "$XDG_DATA_HOME/ibus/component/shadhin.xml"
  fi
  # Ensure user-local / AppImage /usr/local IBus component XMLs are discoverable by ibus-daemon.
  extra_ibus_comp=""
  for comp_dir in "${SHADHIN_APPDIR:-}/usr/share/ibus/component" "$XDG_DATA_HOME/ibus/component" "/usr/local/share/ibus/component"; do
    if [[ -n "$comp_dir" && -f "$comp_dir/shadhin.xml" && ! -f /usr/share/ibus/component/shadhin.xml ]]; then
      extra_ibus_comp="$comp_dir"
      break
    fi
  done
  if [[ -n "$extra_ibus_comp" ]]; then
    comp_path="/usr/share/ibus/component:$extra_ibus_comp"
    if [[ -n "${IBUS_COMPONENT_PATH:-}" && ":${IBUS_COMPONENT_PATH}:" != *":$extra_ibus_comp:"* ]]; then
      comp_path="${IBUS_COMPONENT_PATH}:$extra_ibus_comp"
    elif [[ -n "${IBUS_COMPONENT_PATH:-}" ]]; then
      comp_path="${IBUS_COMPONENT_PATH}"
    fi
    export IBUS_COMPONENT_PATH="$comp_path"
    export_session_im_env IBUS_COMPONENT_PATH
    mkdir -p "$XDG_CONFIG_HOME/environment.d"
    printf 'IBUS_COMPONENT_PATH=%s\n' "$IBUS_COMPONENT_PATH" > "$XDG_CONFIG_HOME/environment.d/60-shadhin-im.conf"
    sync_xprofile_block "export IBUS_COMPONENT_PATH=\"$IBUS_COMPONENT_PATH\""
  fi

  if command -v gsettings >/dev/null 2>&1 && command -v python3 >/dev/null 2>&1; then
    schemas="$(gsettings list-schemas 2>/dev/null || true)"
    if printf '%s\n' "$schemas" | grep -qx 'org.gnome.desktop.input-sources'; then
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

    # Non-GNOME X11 / Wayland desktops (XFCE, Cinnamon, MATE, LXQt, i3, Openbox) using IBus.
    if printf '%s\n' "$schemas" | grep -qx 'org.freedesktop.ibus.general'; then
      preload_raw="$(gsettings get org.freedesktop.ibus.general preload-engines 2>/dev/null || echo '[]')"
      readarray -t ibus_pre < <(
        python3 - "$preload_raw" <<'PY'
import ast, re, sys

raw = sys.argv[1].strip()
cleaned = re.sub(r'^@[a-zA-Z0-9_()\[\]{}]+\s+', '', raw)
try:
    items = list(ast.literal_eval(cleaned))
    if not isinstance(items, list):
        items = []
except Exception:
    items = []

legacy = {'bangla-phonetic', 'bangla-probhat', 'bangla-jatiya'}
filtered = [str(it) for it in items if str(it) not in legacy]
newly_added = 'shadhin-phonetic' not in filtered
if not filtered:
    filtered = ['xkb:us::eng', 'shadhin-phonetic']
elif newly_added:
    filtered.append('shadhin-phonetic')

gv = ", ".join(f"'{x}'" for x in filtered)
print(f"[{gv}]")
print("1" if newly_added else "0")
PY
      )
      if [[ "${#ibus_pre[@]}" -ge 2 ]]; then
        gsettings set org.freedesktop.ibus.general preload-engines "${ibus_pre[0]}" 2>/dev/null || true
        if [[ "${ibus_pre[1]}" == "1" ]]; then
          ibus_newly_added=1
        fi
      fi
    fi
  fi
fi

if [[ "$using_fcitx5" -eq 0 ]] && command -v ibus >/dev/null 2>&1; then
  if proc_running ibus-daemon; then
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

# wlroots / Sway / Hyprland / River fallback when neither Fcitx5 nor IBus is active.
if [[ "$using_fcitx5" -eq 0 && "$ibus_running" -eq 0 && -n "${WAYLAND_DISPLAY:-}" ]]; then
  if [[ "${XDG_CURRENT_DESKTOP:-}" != *GNOME* ]]; then
    if [[ "$FORCE_REAPPLY" -eq 1 ]] && proc_running bangla-wayland; then
      pkill -u "$CURRENT_USER" -x bangla-wayland >/dev/null 2>&1 || pkill -x bangla-wayland >/dev/null 2>&1 || true
      sleep 0.2
    fi
    if ! proc_running bangla-wayland; then
      script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
      for wl_bin in "$script_dir/bangla-wayland" "${SHADHIN_APPDIR:-}/usr/bin/bangla-wayland" "${XDG_BIN_HOME:-$HOME/.local/bin}/bangla-wayland" "/usr/bin/bangla-wayland" "/usr/local/bin/bangla-wayland"; do
        if [[ -n "$wl_bin" && -x "$wl_bin" ]]; then
          nohup "$wl_bin" </dev/null >/dev/null 2>&1 &
          break
        fi
      done
    fi
  fi
fi

if [[ "$ENSURE_ONLY" -eq 1 ]]; then
  exit 0
fi

if [[ -n "${DISPLAY:-}" || -n "${WAYLAND_DISPLAY:-}" ]]; then
  touch "$MARKER"
fi

launch_tray_bg() {
  local gui_bin="$1"
  if command -v systemd-run >/dev/null 2>&1 && [[ -d /run/systemd/system ]]; then
    systemd-run --user --collect --quiet "$gui_bin" --tray >/dev/null 2>&1 && return 0
  fi
  nohup "$gui_bin" --tray </dev/null >/dev/null 2>&1 &
}

if [[ "$LAUNCH_GUI" -eq 1 ]] && [[ -n "${DISPLAY:-}" || -n "${WAYLAND_DISPLAY:-}" ]]; then
  script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
  cmd_shadhin="$(command -v shadhin 2>/dev/null || true)"
  for gui_bin in "${APPIMAGE:-}" "$script_dir/shadhin" "${XDG_BIN_HOME:-$HOME/.local/bin}/shadhin" "/usr/bin/shadhin" "/usr/local/bin/shadhin" "/run/current-system/sw/bin/shadhin" "$cmd_shadhin"; do
    if [[ -n "$gui_bin" && -x "$gui_bin" ]]; then
      if [[ "$FORCE_REAPPLY" -eq 1 ]] && proc_running shadhin; then
        pkill -u "$CURRENT_USER" -x bangla-gui >/dev/null 2>&1 || pkill -x bangla-gui >/dev/null 2>&1 || true
        pkill -u "$CURRENT_USER" -x shadhin >/dev/null 2>&1 || pkill -x shadhin >/dev/null 2>&1 || true
        sleep 0.25
        launch_tray_bg "$gui_bin"
      elif ! proc_running shadhin; then
        pkill -u "$CURRENT_USER" -x bangla-gui >/dev/null 2>&1 || pkill -x bangla-gui >/dev/null 2>&1 || true
        launch_tray_bg "$gui_bin"
      fi
      break
    fi
  done
fi

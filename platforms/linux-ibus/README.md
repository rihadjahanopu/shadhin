# Bangla IBus Engine (`bangla-ibus`)

Pure-Rust IBus D-Bus engine (`org.freedesktop.IBus.Engine` via `zbus`, MIT license) serving:

- **GNOME Wayland** (Mutter integrates external IMEs via IBus over D-Bus instead of `zwp_input_method_v2`)
- **Linux X11** & **XWayland** (`XMODIFIERS=@im=ibus`)
- **GTK4 `text-input-v3` quirk protection**: Clears active preedit and lookup table atomically before emitting `CommitText`, and cleanly tears down preedit on `FocusOut` / `Reset`.

## User Install (No Root Needed for Local Testing)

```bash
cargo build --release -p bangla-ibus
mkdir -p "${XDG_DATA_HOME:-$HOME/.local/share}/ibus/component"
sed "s|/usr/lib/bangla-ime/bangla-ibus|$(pwd)/target/release/bangla-ibus|" \
  platforms/linux-ibus/data/bangla.xml \
  > "${XDG_DATA_HOME:-$HOME/.local/share}/ibus/component/bangla.xml"
ibus restart
```

For XWayland legacy X11 clients, ensure:
```bash
export XMODIFIERS=@im=ibus
export QT_IM_MODULE=ibus
```

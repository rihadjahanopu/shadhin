# Shadhin IBus Engine (`bangla-ibus`)

Pure-Rust IBus D-Bus engine (`org.freedesktop.IBus.Engine` via `zbus`, `MIT OR Apache-2.0`) serving:

- **GNOME Wayland** (Mutter integrates external IMEs via IBus over D-Bus instead of `zwp_input_method_v2`)
- **Linux X11** & **XWayland** (`XMODIFIERS=@im=ibus`)
- **GTK4 `text-input-v3` quirk protection**: Clears active preedit and lookup table atomically before emitting `CommitText`, and cleanly tears down preedit on `FocusOut` / `Reset`.

## User Install (No Root Needed for Local Testing)

```bash
cargo build --release -p bangla-ibus
mkdir -p "${XDG_DATA_HOME:-$HOME/.local/share}/ibus/component"
sed "s|/usr/lib/shadhin/bangla-ibus|$(pwd)/target/release/bangla-ibus|" \
  platforms/linux-ibus/data/shadhin.xml \
  > "${XDG_DATA_HOME:-$HOME/.local/share}/ibus/component/shadhin.xml"
ibus restart
```

For XWayland legacy X11 clients, ensure:

```bash
export XMODIFIERS=@im=ibus
export QT_IM_MODULE=ibus
```

## Activation & Diagnostics

```bash
./scripts/shadhin-enable-input.sh --force
./packaging/activation/linux-activate.sh --doctor
```

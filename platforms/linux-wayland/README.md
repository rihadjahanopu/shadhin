# Shadhin Wayland IME (`bangla-wayland`)

Pure-Rust Wayland input method client (`wayland-client` + `wayland-protocols-misc`, `MIT OR Apache-2.0`) supporting:

- `zwp_input_method_v2` (wlroots / Sway / Hyprland / River / KDE KWin)
- `zwp_input_method_keyboard_grab_v2` with matched press/release tracking
- `zwp_virtual_keyboard_v1` pass-through for unconsumed keys and shortcuts
- Exact double-buffered `activate`/`deactivate`/`done` serial tracking and atomic preedit clearance before commits

> **GNOME Mutter Note**: GNOME Shell does not expose `zwp_input_method_v2` to external clients. Use [`platforms/linux-ibus`](../linux-ibus/README.md) (or [`platforms/linux-fcitx5`](../linux-fcitx5/README.md)) on GNOME Wayland and X11/XWayland.

## Diagnostics

```bash
./packaging/activation/linux-activate.sh --doctor
```

# Bangla Wayland IME (`bangla-wayland`)

Pure-Rust Wayland input method client (`wayland-client` + `wayland-protocols-misc`, MIT license) supporting:

- `zwp_input_method_v2` (wlroots / Sway / Hyprland / River / KDE KWin)
- `zwp_input_method_keyboard_grab_v2` with matched press/release tracking
- `zwp_virtual_keyboard_v1` pass-through for unconsumed keys and shortcuts
- Exact double-buffered `activate`/`deactivate`/`done` serial tracking and atomic preedit clearance before commits

> **GNOME Mutter Note**: GNOME Shell does not expose `zwp_input_method_v2` to external clients. Run `platforms/linux-ibus` on GNOME Wayland and X11/XWayland.

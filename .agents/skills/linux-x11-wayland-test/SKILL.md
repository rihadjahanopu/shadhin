---
name: linux-x11-wayland-test
description: Builds and verifies the Linux IBus D-Bus engine, Wayland input-method-v2 client, and Fcitx5 C++ addon across X11, XWayland, and Wayland compositors. Use when working on platforms/linux-ibus, platforms/linux-wayland, or platforms/linux-fcitx5.
---

# Linux X11, XWayland & Wayland Verification

1. Build and run unit/protocol tests for the pure-Rust Linux backends:
   ```bash
   cargo test -p bangla-ibus -p bangla-wayland
   ```
2. Verify GNOME / X11 / XWayland IBus integration when `ibus-daemon` is available:
   - Install or symlink `platforms/linux-ibus/data/bangla.xml` into `${XDG_DATA_HOME:-$HOME/.local/share}/ibus/component/bangla.xml` (or `/usr/share/ibus/component/`).
   - Ensure `XMODIFIERS=@im=ibus` for XWayland/XIM apps and test preedit reset behavior on GTK4 `text-input-v3` focus-out.
3. Verify wlroots/Sway/KWin Wayland integration:
   - Run `target/debug/bangla-wayland` under a compositor exposing `zwp_input_method_v2`.
   - Confirm compositor keyboard grab release and preedit clearance on focus loss.
4. Build the optional C++ Fcitx5 addon (when `Fcitx5Core` dev headers and `cmake` are installed):
   ```bash
   cargo build --release -p bangla-ffi
   cmake -S platforms/linux-fcitx5 -B target/fcitx5-build && cmake --build target/fcitx5-build
   ```

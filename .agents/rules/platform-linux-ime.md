---
trigger: model_decision
description: Apply when editing, reviewing, or testing Linux IME adapters under platforms/linux-ibus, platforms/linux-wayland, or platforms/linux-fcitx5.
---

# Linux X11, XWayland & Wayland IME Rules

- **Compositor Protocol Split**:
  - `platforms/linux-wayland/` implements `zwp_input_method_v2` (+ keyboard grab & popup surface) for wlroots/Sway/Hyprland/KWin.
  - GNOME Mutter does **not** expose `zwp_input_method_v2` to external IMEs; GNOME Wayland, X11, and XWayland (`XMODIFIERS=@im=ibus`) are served by `platforms/linux-ibus/` over D-Bus (`org.freedesktop.IBus` via `zbus`).
  - `platforms/linux-fcitx5/` provides native Fcitx5 C++20 addon coverage (`XMODIFIERS=@im=fcitx` / `GTK_IM_MODULE=fcitx` / `QT_IM_MODULE=fcitx`).
- **GTK `text-input-v3` & Preedit Quirks**:
  - Track client capabilities (`PREEDIT_TEXT`, `SURROUNDING_TEXT`).
  - Always clear preedit atomically (empty preedit update before `CommitText` or clean reset on `FocusOut`/`Reset`) so GTK4 `text-input-v3` and XWayland clients do not duplicate or orphan preedit underscores.
  - Never use global `XGrabKey`, `XRecord`, or `/dev/input/event*` listeners.

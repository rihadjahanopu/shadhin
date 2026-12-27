# Shadhin Fcitx5 Addon (`platforms/linux-fcitx5`)

Thin C++20 `fcitx::InputMethodEngineV2` addon (`LGPL-2.1-or-later` strictly isolated boundary) linking against the permissive (`MIT OR Apache-2.0`) static library `libbangla_ffi.a`.

Supports:

- Native Wayland (`text-input-v3`), X11, and XWayland (`XMODIFIERS=@im=fcitx`, `GTK_IM_MODULE=fcitx`, `QT_IM_MODULE=fcitx`).

## Build (when `libfcitx5core-dev` and `cmake` are installed)

```bash
cargo build --release -p bangla-ffi
cmake -S platforms/linux-fcitx5 -B target/fcitx5-build
cmake --build target/fcitx5-build
```

## Activation & Diagnostics

```bash
./scripts/shadhin-enable-input.sh --force
./packaging/activation/linux-activate.sh --doctor
```

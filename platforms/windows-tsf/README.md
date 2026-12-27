# Shadhin Windows TSF COM Adapter (`bangla-windows-tsf`)

In-process Windows 10/11 Text Services Framework (TSF) COM DLL built in pure Rust (`windows-rs`, `MIT OR Apache-2.0`) directly embedding `bangla-core`.

## Key Design Points

- **Unified COM Identity**: `BanglaTextService` implements `ITfTextInputProcessorEx`, `ITfKeyEventSink`, `ITfThreadMgrEventSink`, `ITfCompositionSink`, and `ITfDisplayAttributeProvider` on a single `#[implement(...)]` struct so `AdviseKeyEventSink` receives the matching `IUnknown` identity without `E_INVALIDARG`.
- **Win11 UWP & AppContainer (`S-1-16-4096`)**:
  - Registers `GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT`, `UIELEMENTENABLED`, `SECUREMODE`, and `SYSTRAYSUPPORT`.
  - Safe `GetFocus` → `CreateDocumentMgr` probe fallback without leaking `ITfDocumentMgr` references.
  - Zero runtime writes to `HKLM`, `Program Files`, or user config outside the sandbox.
- **Full-Color Emoji & Per-Monitor DPI v2 Popup**:
  - Non-activating candidate popup (`WS_EX_NOACTIVATE`) anchored via `ITfContextView::GetTextExt`.
  - Uses **Direct2D + DirectWrite (`D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT`)** to render `COLR`/`CPAL` color emojis alongside Bengali conjuncts, with automatic GDI fallback.
- **Installers & Activation**:
  - Ships Inno Setup (`shadhin-windows-x64-setup.exe`), WiX Toolset (`shadhin-windows-x64-setup.msi`), and portable archive (`shadhin-windows-x64-portable.zip`).
  - PE icon resource ID `1` embedded via `res/bangla_tsf.rc` and `res/shadhin.ico`.

## Build & Verify

Cross-check from Linux:

```bash
cargo test -p bangla-windows-tsf --lib
cargo check -p bangla-windows-tsf --target x86_64-pc-windows-gnu
```

Build, sign, register, and verify on Windows 10/11:

```powershell
cargo build --release -p bangla-windows-tsf --target x86_64-pc-windows-msvc
powershell -ExecutionPolicy Bypass -File platforms/windows-tsf/scripts/sign-tsf.ps1 -DllPath target\x86_64-pc-windows-msvc\release\bangla_windows_tsf.dll -CertThumbprint <THUMBPRINT>
powershell -ExecutionPolicy Bypass -File platforms/windows-tsf/scripts/install-tsf.ps1 -DllPath target\x86_64-pc-windows-msvc\release\bangla_windows_tsf.dll
powershell -ExecutionPolicy Bypass -File packaging/activation/windows-activate.ps1 -Doctor
```

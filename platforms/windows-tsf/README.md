# Bangla Windows TSF COM Adapter (`bangla-windows-tsf`)

In-process Windows 10/11 Text Services Framework (TSF) COM DLL built in pure Rust (`windows-rs`, `MIT OR Apache-2.0`) directly embedding `bangla-core`.

## Key Design Points

- **Unified COM Identity**: `BanglaTextService` implements `ITfTextInputProcessorEx`, `ITfKeyEventSink`, `ITfThreadMgrEventSink`, `ITfCompositionSink`, and `ITfDisplayAttributeProvider` on a single `#[implement(...)]` struct so `AdviseKeyEventSink` receives the matching `IUnknown` identity without `E_INVALIDARG`.
- **Win11 UWP & AppContainer (`S-1-16-4096`)**:
  - Registers `GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT`, `UIELEMENTENABLED`, `SECUREMODE`, and `SYSTRAYSUPPORT`.
  - Safe `GetFocus` -> `CreateDocumentMgr` probe fallback without leaking `ITfDocumentMgr` references.
  - Zero runtime writes to `HKLM`, `Program Files`, or user config outside the sandbox.
  - Per-Monitor DPI v2 non-activating candidate popup (`WS_EX_NOACTIVATE`) anchored via `ITfContextView::GetTextExt`.
- **PE Icon Resource ID `1`**: Embedded via `res/bangla_tsf.rc` and `res/shadhin.ico`.

## Build & Verify

Cross-check from Linux:
```bash
cargo test -p bangla-windows-tsf --lib
cargo check -p bangla-windows-tsf --target x86_64-pc-windows-gnu
```

Build, sign, and register on Windows 10/11:
```powershell
cargo build --release -p bangla-windows-tsf --target x86_64-pc-windows-msvc
powershell -ExecutionPolicy Bypass -File platforms/windows-tsf/scripts/sign-tsf.ps1 -DllPath target\x86_64-pc-windows-msvc\release\bangla_windows_tsf.dll -CertThumbprint <THUMBPRINT>
powershell -ExecutionPolicy Bypass -File platforms/windows-tsf/scripts/install-tsf.ps1 -DllPath target\x86_64-pc-windows-msvc\release\bangla_windows_tsf.dll
```

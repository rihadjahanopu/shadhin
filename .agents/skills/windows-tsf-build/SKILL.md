---
name: windows-tsf-build
description: Cross-checks, builds, registers, ACL-hardens, and Authenticode-signs the Windows Text Services Framework (TSF) COM DLL for Win32 and UWP/AppContainer environments. Use when modifying platforms/windows-tsf.
---

# Windows TSF COM DLL Build & AppContainer Verification

1. Cross-check Rust/COM types from Linux or build natively on Windows:
   ```bash
   cargo check -p bangla-windows-tsf --target x86_64-pc-windows-gnu
   ```
2. On a Windows 10/11 build host (MSVC + Windows SDK):
   - Build release DLL (`cargo build --release -p bangla-windows-tsf --target x86_64-pc-windows-msvc`) ensuring PE icon resource ID `1` is linked via `build.rs` / `bangla_tsf.rc`.
   - Verify `DisableThreadLibraryCalls` in `DllMain`, unified `#[implement(ITfTextInputProcessorEx, ITfKeyEventSink, ...)]` COM identity, and `TF_ES_SYNC | TF_ES_READWRITE` edit sessions.
3. Apply AppContainer (`S-1-16-4096`) / `ALL APPLICATION PACKAGES` (`S-1-15-2-1`) read+execute ACLs and register TSF categories via PowerShell:
   ```powershell
   powershell -ExecutionPolicy Bypass -File platforms/windows-tsf/scripts/install-tsf.ps1
   ```
4. Sign with `signtool.exe` Authenticode SHA-256 before testing inside UWP / Edge AppContainer apps:
   ```powershell
   powershell -ExecutionPolicy Bypass -File platforms/windows-tsf/scripts/sign-tsf.ps1 -DllPath target\release\bangla_windows_tsf.dll -CertThumbprint <THUMBPRINT>
   ```

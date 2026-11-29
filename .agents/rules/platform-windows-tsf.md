---
trigger: model_decision
description: Apply when editing, reviewing, or building the Windows Text Services Framework (TSF) COM DLL under platforms/windows-tsf.
---

# Windows TSF & UWP/AppContainer Rules

- **Single COM Identity**: Implement `ITfTextInputProcessor`, `ITfTextInputProcessorEx`, `ITfKeyEventSink`, `ITfThreadMgrEventSink`, and `ITfCompositionSink` on one single `#[implement(...)]` COM struct so `QueryInterface` returns the same `IUnknown` identity (`AdviseKeyEventSink` rejects split identities with `E_INVALIDARG`).
- **DLL Lifecycle**: Call `DisableThreadLibraryCalls` on `DLL_PROCESS_ATTACH` in `DllMain`. Never block inside `DllMain`.
- **Synchronous Edit Sessions & UWP Focus**: Execute composition edits exclusively via `ITfContext::RequestEditSession` with `TF_ES_SYNC | TF_ES_READWRITE`. Handle Win11 UWP/CoreWindow focus nuances with safe `GetFocus` -> `CreateDocumentMgr` / `GetDocumentMgr` fallback without leaking `ITfDocumentMgr` references.
- **AppContainer (`S-1-16-4096`) & `ALL APPLICATION PACKAGES` (`S-1-15-2-1`)**:
  - Never write config, logs, or state to `HKLM`, `Program Files`, or medium-integrity paths at runtime inside the TSF DLL.
  - Register `GUID_TFCAT_TIP_KEYBOARD` and `GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT` via `ITfCategoryMgr::RegisterCategory`.
  - Embed PE icon resource ID `1`, scale candidate popups with Per-Monitor DPI v2 (`GetDpiForWindow` / `WM_DPICHANGED`), and prepare `signtool.exe` Authenticode signing.
- Never use `SetWindowsHookEx(WH_KEYBOARD_LL)` or global hooks.

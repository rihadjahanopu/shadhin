---
trigger: always_on
---

# License Hygiene & Dependency Boundaries

- Audit every dependency added to `Cargo.toml` or native platform build manifests and record it in `THIRD_PARTY_NOTICES.md` and `scripts/audit_licenses.py`.
- Allowed runtime crate licenses in `core/`, `platforms/linux-ibus/`, `platforms/linux-wayland/`, `platforms/windows-tsf/`, and `platforms/macos-imk/`: `MIT`, `Apache-2.0`, `Unlicense`, `ISC`, `Unicode-3.0`, and `BSD-2-Clause`/`BSD-3-Clause` (if needed).
- `MPL-2.0` tools (such as `cbindgen`) are permitted **only** as build-time/codegen utilities and must never be linked into runtime artifacts.
- `LGPL-2.1-or-later` native plugin APIs (such as `fcitx5` C++ headers) are strictly isolated inside `platforms/linux-fcitx5/`, linking against the permissive `libbangla_ffi.a` static/C-ABI core.
- Reject any `GPL-3.0` / `AGPL-3.0` dependencies or wordlists in `core/`, `windows-tsf/`, or `macos-imk/`.

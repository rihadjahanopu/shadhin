#!/usr/bin/env python3
"""Audit Rust workspace crate licenses from `cargo metadata --format-version=1`.

Rules:
- Reject `GPL-3.0`, `AGPL-3.0`, `GPL-2.0`, and `LGPL-` everywhere across the Rust graph.
- Allow build-time `MPL-2.0` codegen tools (such as `cbindgen`) per `license-hygiene.md`.
- Keep core (`bangla-core`, `bangla-dict-builder`, `bangla-ffi`) and all IME adapters
  (`bangla-ibus`, `bangla-wayland`, `bangla-windows-tsf`) strictly free of `MPL-2.0` runtime deps.
- Allow documented `MPL-2.0` runtime crates (`dwrote`, `option-ext` via `zed-font-kit`)
  strictly inside the isolated desktop companion `bangla-gui`.
"""

import json
import sys

ALLOWED_TOKENS = {
    "MIT",
    "Apache-2.0",
    "Apache-2.0 WITH LLVM-exception",
    "Unlicense",
    "ISC",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "Unicode-3.0",
    "Unicode-DFS-2016",
    "Zlib",
    "BSL-1.0",
    "CC0-1.0",
}

FORBIDDEN_SUBSTRINGS = ("GPL-3.0", "AGPL-3.0", "GPL-2.0", "LGPL-")
GUI_ISOLATED_MPL_CRATES = {"dwrote", "option-ext"}


def normalize_expr(expr: str) -> list[str]:
    cleaned = expr.replace("(", " ").replace(")", " ")
    for sep in (" AND ", " OR ", "/"):
        cleaned = cleaned.replace(sep, "|")
    return [tok.strip() for tok in cleaned.split("|") if tok.strip()]


def collect_reachable_kinds(meta: dict) -> tuple[set[str], set[str], set[str]]:
    pkgs = {p["id"]: p for p in meta.get("packages", [])}
    nodes = {n["id"]: n for n in meta.get("resolve", {}).get("nodes", [])}

    strict_runtime: set[str] = set()
    gui_runtime: set[str] = set()
    build_or_dev: set[str] = set()

    def walk(start_id: str, target_runtime: set[str]) -> None:
        stack = [(start_id, "normal")]
        seen = set()
        while stack:
            nid, kind = stack.pop()
            if (nid, kind) in seen or nid not in nodes:
                continue
            seen.add((nid, kind))
            if kind == "normal":
                target_runtime.add(nid)
            else:
                build_or_dev.add(nid)
            for dep in nodes[nid].get("deps", []):
                dkinds = [dk.get("kind") or "normal" for dk in dep.get("dep_kinds", [{"kind": None}])]
                for dk in dkinds:
                    next_kind = "normal" if (kind == "normal" and dk == "normal") else "build_dev"
                    stack.append((dep["pkg"], next_kind))

    for wid in meta.get("workspace_members", []):
        name = pkgs.get(wid, {}).get("name", "")
        if name in ("bangla-gui", "bangla-gui-support"):
            walk(wid, gui_runtime)
        else:
            walk(wid, strict_runtime)

    return strict_runtime, gui_runtime, build_or_dev


def main() -> int:
    raw = sys.stdin.read().strip()
    if not raw:
        print("ERROR: expected JSON on stdin from `cargo metadata --format-version=1`", file=sys.stderr)
        return 2

    meta = json.loads(raw)
    packages = meta.get("packages", [])
    strict_runtime, gui_runtime, _ = collect_reachable_kinds(meta)

    failures: list[str] = []
    audited = 0

    for pkg in packages:
        pid = pkg.get("id", "")
        name = pkg.get("name", "<unknown>")
        version = pkg.get("version", "")
        lic = pkg.get("license") or ""
        if pkg.get("source") is None:
            if not lic:
                failures.append(f"Workspace crate {name} missing `license` in Cargo.toml")
            continue

        audited += 1
        if not lic:
            failures.append(f"External crate {name} {version} has empty license field")
            continue

        tokens = normalize_expr(lic)
        if " OR " in lic:
            if not any(tok in ALLOWED_TOKENS for tok in tokens):
                failures.append(f"Unapproved OR license `{lic}` in {name} {version}")
            continue

        for bad in FORBIDDEN_SUBSTRINGS:
            if bad in lic:
                failures.append(f"Forbidden license `{lic}` in {name} {version}")

        unknown = [tok for tok in tokens if tok not in ALLOWED_TOKENS]
        if unknown:
            if unknown == ["MPL-2.0"]:
                if pid in strict_runtime:
                    failures.append(
                        f"MPL-2.0 runtime dependency `{name} {version}` is forbidden in core/IME crates"
                    )
                elif pid in gui_runtime and name not in GUI_ISOLATED_MPL_CRATES:
                    failures.append(
                        f"Undocumented MPL-2.0 runtime dependency `{name} {version}` in bangla-gui"
                    )
                # Build-only MPL-2.0 (`cbindgen`) and documented `bangla-gui` font-kit wrappers pass cleanly.
            else:
                failures.append(f"Unapproved license token(s) {unknown} (`{lic}`) in {name} {version}")

    if failures:
        print("LICENSE AUDIT FAILED:")
        for item in failures:
            print(f"  - {item}")
        return 1

    print(f"LICENSE AUDIT PASSED: {audited} external crates checked cleanly.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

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
BUILD_DEV_EXTRA_TOKENS = {"NCSA"}


def tokenize_spdx(expr: str) -> list[str]:
    raw_tokens: list[str] = []
    i = 0
    n = len(expr)
    while i < n:
        ch = expr[i]
        if ch.isspace():
            i += 1
        elif ch in ("(", ")", "/"):
            raw_tokens.append("OR" if ch == "/" else ch)
            i += 1
        else:
            j = i
            while j < n and not expr[j].isspace() and expr[j] not in ("(", ")", "/"):
                j += 1
            raw_tokens.append(expr[i:j])
            i = j

    tokens: list[str] = []
    idx = 0
    while idx < len(raw_tokens):
        if idx + 2 < len(raw_tokens) and raw_tokens[idx + 1] == "WITH":
            tokens.append(f"{raw_tokens[idx]} WITH {raw_tokens[idx + 2]}")
            idx += 3
        else:
            tokens.append(raw_tokens[idx])
            idx += 1
    return tokens


def evaluate_spdx_expression(
    expr: str,
    pid: str,
    name: str,
    strict_runtime: set[str],
    gui_runtime: set[str],
) -> tuple[bool, str | None]:
    tokens = tokenize_spdx(expr)
    if not tokens:
        return False, "empty SPDX expression"
    pos = 0

    def peek() -> str | None:
        return tokens[pos] if pos < len(tokens) else None

    def leaf_allowed(tok: str) -> bool:
        if tok in ("(", ")", "AND", "OR", "WITH"):
            raise ValueError(f"unexpected SPDX syntax token `{tok}`")
        if any(bad in tok for bad in FORBIDDEN_SUBSTRINGS):
            return False
        if tok in ALLOWED_TOKENS:
            return True
        if tok in BUILD_DEV_EXTRA_TOKENS and pid not in strict_runtime and pid not in gui_runtime:
            return True
        if tok == "MPL-2.0":
            if pid in strict_runtime:
                return False
            if pid in gui_runtime and name not in GUI_ISOLATED_MPL_CRATES:
                return False
            return True
        return False

    def parse_atom() -> bool:
        nonlocal pos
        tok = peek()
        if tok is None:
            raise ValueError("unexpected end of SPDX expression")
        if tok == "(":
            pos += 1
            val = parse_or()
            if peek() != ")":
                raise ValueError("missing closing `)` in SPDX expression")
            pos += 1
            return val
        pos += 1
        return leaf_allowed(tok)

    def parse_and() -> bool:
        nonlocal pos
        val = parse_atom()
        while peek() == "AND":
            pos += 1
            rhs = parse_atom()
            val = val and rhs
        return val

    def parse_or() -> bool:
        nonlocal pos
        val = parse_and()
        while peek() == "OR":
            pos += 1
            rhs = parse_and()
            val = val or rhs
        return val

    try:
        ok = parse_or()
        if pos != len(tokens):
            return False, f"unexpected trailing SPDX token `{tokens[pos]}`"
        return ok, None
    except ValueError as exc:
        return False, str(exc)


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
                dkinds = dep.get("dep_kinds") or [{"kind": None}]
                for dk in dkinds:
                    if dk.get("target") == "cfg(fuzzing)":
                        continue
                    dkind = dk.get("kind") or "normal"
                    next_kind = "normal" if (kind == "normal" and dkind == "normal") else "build_dev"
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

        ok, parse_err = evaluate_spdx_expression(
            lic, pid, name, strict_runtime, gui_runtime
        )
        if not ok:
            if parse_err:
                failures.append(f"Invalid SPDX license `{lic}` ({parse_err}) in {name} {version}")
            elif "MPL-2.0" in lic and pid in strict_runtime:
                failures.append(
                    f"MPL-2.0 runtime dependency `{name} {version}` is forbidden in core/IME crates"
                )
            elif "MPL-2.0" in lic and pid in gui_runtime and name not in GUI_ISOLATED_MPL_CRATES:
                failures.append(
                    f"Undocumented MPL-2.0 runtime dependency `{name} {version}` in bangla-gui"
                )
            else:
                failures.append(f"Unapproved or forbidden license `{lic}` in {name} {version}")

    if failures:
        print("LICENSE AUDIT FAILED:")
        for item in failures:
            print(f"  - {item}")
        return 1

    print(f"LICENSE AUDIT PASSED: {audited} external crates checked cleanly.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

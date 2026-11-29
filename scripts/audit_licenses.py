#!/usr/bin/env python3
"""Audit Rust workspace crate licenses from `cargo metadata --format-version=1`."""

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


def normalize_expr(expr: str) -> list[str]:
    cleaned = expr.replace("(", " ").replace(")", " ")
    for sep in (" AND ", " OR ", "/"):
        cleaned = cleaned.replace(sep, "|")
    return [tok.strip() for tok in cleaned.split("|") if tok.strip()]


def main() -> int:
    raw = sys.stdin.read().strip()
    if not raw:
        print("ERROR: expected JSON on stdin from `cargo metadata --format-version=1`", file=sys.stderr)
        return 2

    meta = json.loads(raw)
    packages = meta.get("packages", [])
    failures: list[str] = []
    audited = 0

    for pkg in packages:
        name = pkg.get("name", "<unknown>")
        version = pkg.get("version", "")
        lic = pkg.get("license") or ""
        if pkg.get("source") is None:
            # Workspace member
            if not lic:
                failures.append(f"Workspace crate {name} missing `license` in Cargo.toml")
            continue

        audited += 1
        if not lic:
            failures.append(f"External crate {name} {version} has empty license field")
            continue

        tokens = normalize_expr(lic)
        # For `OR`, at least one branch must be allowed (e.g., `MIT OR Apache-2.0 OR LGPL-2.1-or-later`
        # allows electing MIT/Apache-2.0). Without `OR`, forbid copyleft substrings and unknown tokens.
        if " OR " in lic:
            if not any(tok in ALLOWED_TOKENS for tok in tokens):
                failures.append(f"Unapproved OR license `{lic}` in {name} {version}")
        else:
            for bad in FORBIDDEN_SUBSTRINGS:
                if bad in lic:
                    failures.append(f"Forbidden license `{lic}` in {name} {version}")
            unknown = [tok for tok in tokens if tok not in ALLOWED_TOKENS]
            if unknown:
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

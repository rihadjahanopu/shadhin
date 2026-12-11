#!/usr/bin/env python3
"""Print the canonical Shadhin version and reject workspace version drift."""

import json
import os
import subprocess
import sys
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]


def main() -> int:
    cargo = os.environ.get("CARGO", "cargo")
    result = subprocess.run(
        [cargo, "metadata", "--no-deps", "--format-version", "1", "--manifest-path", str(ROOT / "Cargo.toml")],
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
    )
    metadata = json.loads(result.stdout)
    member_ids = set(metadata["workspace_members"])
    packages = [package for package in metadata["packages"] if package["id"] in member_ids]
    core = next((package for package in packages if package["name"] == "bangla-core"), None)
    if core is None:
        raise SystemExit("Could not find bangla-core in the Cargo workspace")

    versions = {package["version"] for package in packages}
    if versions != {core["version"]}:
        details = ", ".join(f'{package["name"]}={package["version"]}' for package in packages)
        raise SystemExit(f"Workspace package versions differ: {details}")

    print(core["version"])
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except subprocess.CalledProcessError as error:
        sys.stderr.write(error.stderr or f"Could not run {error.cmd[0]} metadata\n")
        raise SystemExit(error.returncode)

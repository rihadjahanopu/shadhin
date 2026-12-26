#!/usr/bin/env python3
"""Generate flat release manifests, package-manager templates, and release notes matrix."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from datetime import datetime, timezone
from pathlib import Path


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def render_template(src: Path, dst: Path, replacements: dict[str, str]) -> None:
    text = src.read_text(encoding="utf-8")
    for key, val in replacements.items():
        text = text.replace(key, val)
    dst.write_text(text, encoding="utf-8")


def classify_asset(name: str) -> tuple[str, str]:
    low = name.lower()
    if low.endswith(".deb"):
        return ("linux", "deb")
    if low.endswith(".rpm"):
        return ("linux", "rpm")
    if low.endswith(".appimage"):
        return ("linux", "appimage")
    if low.endswith("-debug.pkg.tar.zst"):
        return ("linux", "arch-pkg-debug")
    if low.endswith(".pkg.tar.zst"):
        return ("linux", "arch-pkg")
    if low.startswith("pkgbuild") or low == "shadhin.install" or low.endswith(".srcinfo"):
        return ("linux", "arch-meta")
    if low.endswith(".flatpak"):
        return ("linux", "flatpak")
    if low.endswith(".snap"):
        return ("linux", "snap")
    if low.endswith(".tar.gz"):
        return ("linux", "tarball")
    if low == "shadhin-windows-x64-setup.exe":
        return ("windows", "inno-exe")
    if low == "shadhin-windows-x64-setup.msi":
        return ("windows", "wix-msi")
    if low == "shadhin-windows-x64-portable.zip" or ("windows" in low and low.endswith(".zip")):
        return ("windows", "portable-zip")
    if low == "shadhin-macos-universal.pkg":
        return ("macos", "pkg")
    if low == "shadhin-macos-universal.dmg":
        return ("macos", "dmg")
    if low == "shadhin-macos-universal-portable.zip" or ("macos" in low and low.endswith(".zip")):
        return ("macos", "portable-zip")
    if low.endswith(".cdx.json") or low.endswith(".spdx.json"):
        return ("security", "sbom")
    if low.endswith(".rb") or low.endswith(".yaml") or low.endswith(".json"):
        return ("package-manager", "manifest")
    return ("other", "file")


def find_asset(assets: dict[str, dict[str, object]], predicate) -> str | None:
    for name in sorted(assets):
        if predicate(name):
            return name
    return None


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--assets-dir", required=True)
    ap.add_argument("--version", required=True)
    ap.add_argument("--tag", required=True)
    ap.add_argument("--repo", required=True)
    ap.add_argument("--sha", default=os.environ.get("GITHUB_SHA", ""))
    ap.add_argument("--notes-in", default="")
    ap.add_argument("--body-out", default="release-body.md")
    args = ap.parse_args()

    assets_dir = Path(args.assets_dir)
    root = Path(__file__).resolve().parents[1]

    assets: dict[str, dict[str, object]] = {}
    for entry in sorted(assets_dir.iterdir()):
        if not entry.is_file():
            continue
        if entry.name.endswith(".sha256") or entry.name in {"SHA256SUMS.txt", "SHA256SUMS.txt.bundle", "release-manifest.json"}:
            continue
        digest = sha256_file(entry)
        platform, kind = classify_asset(entry.name)
        assets[entry.name] = {
            "file": entry.name,
            "size": entry.stat().st_size,
            "sha256": digest,
            "platform": platform,
            "kind": kind,
        }

    # Render package-manager manifests flat into release-assets/ when backing artifacts exist.
    dmg_name = "shadhin-macos-universal.dmg"
    pkg_name = "shadhin-macos-universal.pkg"
    mac_zip = "shadhin-macos-universal-portable.zip"
    exe_name = "shadhin-windows-x64-setup.exe"
    msi_name = "shadhin-windows-x64-setup.msi"
    win_zip = "shadhin-windows-x64-portable.zip"

    common = {"@VERSION@": args.version, "@REPO@": args.repo}
    rendered: list[Path] = []

    if dmg_name in assets:
        out = assets_dir / "shadhin.rb"
        render_template(
            root / "packaging/homebrew/shadhin.rb.tmpl",
            out,
            {**common, "@DMG_SHA256@": str(assets[dmg_name]["sha256"])},
        )
        rendered.append(out)

    if exe_name in assets:
        msi_sha = str(assets[msi_name]["sha256"]) if msi_name in assets else "0" * 64
        exe_sha = str(assets[exe_name]["sha256"]).upper()
        msi_sha_up = msi_sha.upper()
        for src_name, dst_name in [
            ("Shadhin.Shadhin.yaml.tmpl", "shadhin-winget-version.yaml"),
            ("Shadhin.Shadhin.locale.en-US.yaml.tmpl", "shadhin-winget-locale.yaml"),
            ("Shadhin.Shadhin.installer.yaml.tmpl", "shadhin-winget-installer.yaml"),
        ]:
            src = root / "packaging/winget" / src_name
            dst = assets_dir / dst_name
            if msi_name in assets or src_name != "Shadhin.Shadhin.installer.yaml.tmpl":
                render_template(src, dst, {**common, "@EXE_SHA256@": exe_sha, "@MSI_SHA256@": msi_sha_up})
            else:
                text = src.read_text(encoding="utf-8")
                # Drop optional MSI block if MSI was skipped on this run.
                kept = text.split("  - Architecture: x64\n    InstallerType: wix")[0] + (
                    "ManifestType: installer\nManifestVersion: 1.6.0\n"
                )
                for k, v in {**common, "@EXE_SHA256@": exe_sha}.items():
                    kept = kept.replace(k, v)
                dst.write_text(kept, encoding="utf-8")
            rendered.append(dst)

    if win_zip in assets:
        out = assets_dir / "shadhin-scoop.json"
        render_template(
            root / "packaging/scoop/shadhin.json.tmpl",
            out,
            {**common, "@ZIP_SHA256@": str(assets[win_zip]["sha256"])},
        )
        rendered.append(out)

    for entry in rendered:
        platform, kind = classify_asset(entry.name)
        assets[entry.name] = {
            "file": entry.name,
            "size": entry.stat().st_size,
            "sha256": sha256_file(entry),
            "platform": platform,
            "kind": kind,
        }

    manifest = {
        "schema": "shadhin.release-manifest.v1",
        "version": args.version,
        "tag": args.tag,
        "repository": args.repo,
        "commit": args.sha,
        "generated_at": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "assets": [assets[k] for k in sorted(assets)],
    }
    (assets_dir / "release-manifest.json").write_text(
        json.dumps(manifest, indent=2) + "\n", encoding="utf-8"
    )

    # Build Download & Install Matrix markdown appended to existing release notes.
    rows: list[tuple[str, str, str]] = []
    deb_x64 = find_asset(assets, lambda n: n == "shadhin-linux-x86_64.deb")
    deb_arm = find_asset(assets, lambda n: n == "shadhin-linux-aarch64.deb")
    rpm_x64 = find_asset(assets, lambda n: n == "shadhin-linux-x86_64.rpm")
    rpm_arm = find_asset(assets, lambda n: n == "shadhin-linux-aarch64.rpm")
    app_x64 = find_asset(assets, lambda n: n == "shadhin-linux-x86_64.AppImage")
    app_arm = find_asset(assets, lambda n: n == "shadhin-linux-aarch64.AppImage")
    arch_zst = find_asset(assets, lambda n: n.endswith(".pkg.tar.zst") and not n.endswith("-debug.pkg.tar.zst"))
    arch_dbg = find_asset(assets, lambda n: n.endswith("-debug.pkg.tar.zst"))
    tar_x64 = find_asset(assets, lambda n: n == "shadhin-linux-x86_64.tar.gz")
    tar_arm = find_asset(assets, lambda n: n == "shadhin-linux-aarch64.tar.gz")
    flatpak_f = find_asset(assets, lambda n: n.endswith(".flatpak"))
    snap_f = find_asset(assets, lambda n: n.endswith(".snap"))

    if deb_x64:
        rows.append(("Ubuntu / Debian / Mint (`x86_64`)", f"`{deb_x64}`", f"`sudo apt install ./{deb_x64} && shadhin-enable-input --force`"))
    if deb_arm:
        rows.append(("Ubuntu / Debian (`aarch64`)", f"`{deb_arm}`", f"`sudo apt install ./{deb_arm} && shadhin-enable-input --force`"))
    if rpm_x64:
        rows.append(("Fedora / RHEL / openSUSE (`x86_64`)", f"`{rpm_x64}`", f"`sudo dnf install ./{rpm_x64} && shadhin-enable-input --force`"))
    if rpm_arm:
        rows.append(("Fedora / RHEL / openSUSE (`aarch64`)", f"`{rpm_arm}`", f"`sudo dnf install ./{rpm_arm} && shadhin-enable-input --force`"))
    if arch_zst:
        rows.append(("Arch / Manjaro (`x86_64`)", f"`{arch_zst}`", f"`sudo pacman -U ./{arch_zst}`"))
    if arch_dbg:
        rows.append(("Arch Debug Symbols (optional)", f"`{arch_dbg}`", f"`sudo pacman -U ./{arch_dbg}`"))
    if "PKGBUILD-x86_64" in assets:
        rows.append(("Arch / AUR (`PKGBUILD`)", "`PKGBUILD-x86_64`", "`makepkg -si`"))
    if app_x64:
        rows.append(("Linux Universal (`AppImage`, `x86_64`)", f"`{app_x64}`", f"`chmod +x {app_x64} && ./{app_x64}`"))
    if app_arm:
        rows.append(("Linux Universal (`AppImage`, `aarch64`)", f"`{app_arm}`", f"`chmod +x {app_arm} && ./{app_arm}`"))
    if tar_x64:
        rows.append(("Linux Portable (`tar.gz`, `x86_64`)", f"`{tar_x64}`", f"`tar -xzf {tar_x64} && ./shadhin-linux-x86_64/install.sh`"))
    if tar_arm:
        rows.append(("Linux Portable (`tar.gz`, `aarch64`)", f"`{tar_arm}`", f"`tar -xzf {tar_arm} && ./shadhin-linux-aarch64/install.sh`"))
    if flatpak_f:
        rows.append(("Linux Flatpak (optional)", f"`{flatpak_f}`", f"`flatpak install --user ./{flatpak_f}`"))
    if snap_f:
        rows.append(("Linux Snap (optional)", f"`{snap_f}`", f"`sudo snap install --dangerous ./{snap_f}`"))
    if exe_name in assets:
        rows.append(("Windows 10/11 (`x64` Inno)", f"`{exe_name}`", f"`{exe_name} /SILENT` (auto-registers TSF)"))
    if msi_name in assets:
        rows.append(("Windows 10/11 (`x64` MSI)", f"`{msi_name}`", f"`msiexec /i {msi_name} /qn`"))
    if win_zip in assets:
        rows.append(("Windows Portable (`x64` ZIP)", f"`{win_zip}`", "`powershell -ExecutionPolicy Bypass -File .\\windows-activate.ps1 -Install`"))
    if pkg_name in assets:
        rows.append(("macOS 13+ Universal (`.pkg`)", f"`{pkg_name}`", f"`sudo installer -pkg {pkg_name} -target /`"))
    if dmg_name in assets:
        rows.append(("macOS 13+ Universal (`.dmg`)", f"`{dmg_name}`", f"Mount `{dmg_name}` -> drag bundles -> `bash macos-activate.sh`"))
    if mac_zip in assets:
        rows.append(("macOS Portable (`.zip`)", f"`{mac_zip}`", f"`unzip {mac_zip} && bash macos-activate.sh`"))

    base_notes = ""
    if args.notes_in and Path(args.notes_in).is_file():
        base_notes = Path(args.notes_in).read_text(encoding="utf-8").strip()

    matrix_lines = [
        "### Download & Install Matrix",
        "",
        "| OS / Distro | File | One-line Install & Activation |",
        "| --- | --- | --- |",
    ]
    for os_label, file_col, cmd_col in rows:
        matrix_lines.append(f"| {os_label} | {file_col} | {cmd_col} |")
    matrix_lines.extend(
        [
            "",
            "> **Verification:** Checksums are in `SHA256SUMS.txt` (`sha256sum -c SHA256SUMS.txt`), metadata in `release-manifest.json`, and SLSA provenance via GitHub Attestations (`gh attestation verify`).",
        ]
    )

    body = (base_notes + "\n\n" if base_notes else "") + "\n".join(matrix_lines) + "\n"
    Path(args.body_out).write_text(body, encoding="utf-8")
    print(f"Generated release-manifest.json ({len(assets)} assets) and {args.body_out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

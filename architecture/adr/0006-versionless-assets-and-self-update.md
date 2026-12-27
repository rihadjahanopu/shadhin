# ADR-0006: Versionless Permanent Release Assets & Fail-Closed In-App Self-Update

## Context

Embedding semantic version strings inside release artifact filenames (e.g., `Shadhin-0.1.6-x86_64.AppImage`) breaks permanent `/releases/latest/download/<asset>` links, website buttons, and self-upgrade checks on every release.

## Decision

1. Standardize all uploaded release artifacts on lowercase, versionless, OS/architecture/variant-explicit names (`shadhin-<os>-<arch>[-<variant>].<ext>`), keeping semantic versioning exclusively on Git/GitHub Release tags, internal package metadata, `release-manifest.json`, and store manifests (`WinGet`/`Scoop`/`Homebrew`).
2. Regenerate per-file `.sha256` digests and `SHA256SUMS.txt` strictly after final asset renaming, paired with SLSA build provenance attestations.
3. Implement opt-in in-app self-update (`check_for_updates = false` by default) over pure-Rust `rustls` + OS CA roots with fail-closed SHA-256 and binary magic header verification prior to launch or atomic replacement.

## Consequences

- Permanent download links in `README.md`, `README.bn.md`, and the desktop updater never 404 across version bumps.
- Self-update remains strictly offline by default and rejects tampered, truncated, or mismatched downloads.

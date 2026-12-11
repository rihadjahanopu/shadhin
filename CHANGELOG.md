# Changelog

All notable changes to Shadhin will be documented in this file.

## [0.1.3] - 2026-12-11

### Fixed

- Use the Fcitx5 Utils event API available in Ubuntu 22.04's 5.0.14 headers.

### Changed

- Centralize product version metadata on the Cargo workspace version for platform packages and installers.

## [0.1.2] - 2026-12-11

### Fixed

- Fixed Linux Fcitx5 addon builds by explicitly locating and linking the Fcitx5 Utils development headers and target.
- Rebuilt release artifacts for both x86_64 and aarch64 Linux.

## [0.1.1] - 2026-12-11

### Fixed

- Resolved the macOS Swift 6 build failure caused by the `BANGLA_CMD_NONE` `UInt32` to `Int32` mismatch.
- Improved macOS IMK controller actor isolation for Swift concurrency diagnostics.
- Updated macOS package and application version metadata to `0.1.1`.
- Expanded the README with feature scope, prerequisites, source install, troubleshooting, and targeted developer commands.

### Changed

- Updated release versions across workspace, Linux packaging, Windows installer, macOS bundle, and GUI metadata.
- Refreshed the project README with platform support, installation, architecture, and verification guidance.
- Fixed ARM Linux Fcitx5 builds by linking and locating the separate Fcitx5 Utils headers and target.

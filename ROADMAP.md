# Shadhin Roadmap

Shadhin is built in the open. This roadmap reflects engineering priorities, **not** fixed release dates or guaranteed delivery schedules. Priorities evolve as users, contributors, and platform maintainers uncover new needs.

## Shipped Milestones (`0.1.x` through `0.1.8`)

- **Shared Safe-Rust Language Core (`bangla-core` + `bangla-ffi`)**:
  - `99,535`-word offline FST dictionary, bounded Levenshtein DFA (`<= 32` bytes, `<= 10,000` states), `#![deny(unsafe_code)]`, and panic-guarded C ABI.
  - **7 Unicode NFC layouts**: `Avro Phonetic`, `Probhat`, `National (Jatiya)`, `UniJoy`, `InScript`, `Munir Optima`, and `Bornona`.
  - Full Avro Phonetic conjunct audit (`238` unique entries covering `221/221` reference manual rows), `38` built-in shortcuts, `58` productive Bengali suffixes, and `204` curated searchable emojis.
- **Smart, Non-Forcing Typing**:
  - Literal `#1` protection prevents speculative typos, prefixes, or cross-word picks from hijacking typed words (`auto_apply_typo_correction = false` by default).
  - Exact-key `(Banglish → বাংলা)` habit learning (`BNWC0003`) with privacy filtering.
- **Pure-Rust Offline Voice (`engine/bangla-voice`)**:
  - `pure_nn` in-process ONNX engine (`silero-vad-v5`, `zipformer-bn-int8`, optional `whisper-turbo-bn-q5`), 80 Hz HPF + RNNoise denoising, anti-hallucination abstention, and 12+ spoken Bengali commands.
  - Recoverable Windows WASAPI `Xrun` capture handling and dedicated `shadhin-voice-worker` background decoding thread.
- **Native Desktop Companion & UX**:
  - Compact `348×44` floating Top Bar with vector `১২`/`12` numeral toggle, click-through `F12` mode/layout/numeral switch toast, 5 themes (including Custom Hex builder), 11 Settings tabs (including the interactive **Avro Guide / অভ্র শেখা ও রুল** Learning Studio), and unified Smart Tools tab.
  - Instant tray registration with cached RGBA icons, on-demand lazy-loaded offline voice/GPU/mic probes, `O(1)` first-byte phonetic rule dispatch, fat LTO + deduplicated `resvg 0.49`, and adaptive `200 ms` idle / `30 ms` active tray polling.
  - Windows Direct2D + DirectWrite (`ENABLE_COLOR_FONT`) full-color emoji candidate popup with GDI fallback.
  - VS Code-style opt-in in-app self-update with fail-closed SHA-256 + binary magic verification.
- **Packaging, Releases & Documentation**:
  - Versionless permanent `/releases/latest/download/` asset naming across Windows (`.exe`, `.msi`, portable `.zip`), macOS (`.pkg`, `.dmg`, portable `.zip`), and Linux (`.deb`, `.rpm`, `.pkg.tar.zst`, `PKGBUILD`, `.AppImage`, `.tar.gz`).
  - Dual-theme dark/light SVG visuals, concise Bengali [README.bn.md](README.bn.md), automated [scripts/sync_readme.py](scripts/sync_readme.py), and CI docs verification (`docs-check.yml`).

## Now

- Capture fresh post-`0.1.8` desktop screenshots and optional short demo GIF under `data/screenshots/` (wired automatically through `make docs-sync`).
- Continue hardening installation, activation, upgrade, and uninstall diagnostics across Windows TSF, macOS IMK, GNOME Wayland (IBus), KDE, and wlroots compositors.
- Maintain and test ready-to-submit package-manager templates under `packaging/` (`WinGet`, `Scoop`, `Homebrew`, `Flatpak`, `Snap`).

## Next

- Expand reproducible cross-platform integration tests covering native adapter behavior and packaging upgrades.
- Grow Bengali linguistic, suffix, and offline ASR evaluation suites across representative hardware and microphones.
- Improve accessibility, keyboard navigation, and localization across desktop UI surfaces.

## Later

- Publish a browsable, searchable documentation website (e.g., `mdBook` / GitHub Pages) from version-controlled Markdown while keeping `README.md` concise.
- Add optional reproducible benchmark dashboards from `make bench` output with tracked hardware metadata.
- Expand contributor-friendly documentation, voice-model diagnostics, and additional community themes.

## How Priorities Are Chosen

Real user reports, reproducible bugs, platform reliability, Bengali language accuracy, security/privacy invariants, maintainability, and contributor bandwidth all guide prioritization. An item listed here is not a committed deadline or assigned task.

To propose an improvement, open a **Feature Request** issue using the repository templates—and discuss large or cross-platform changes before investing in a big pull request.

## Related Project Guidance

- [README.md](README.md) — product overview, downloads, learning guide, and build commands.
- [README.bn.md](README.bn.md) — concise Bengali overview and quick start.
- [CONTRIBUTING.md](CONTRIBUTING.md) — engineering invariants and verification checks.
- [SECURITY.md](SECURITY.md) — vulnerability reporting and security guarantees.
- [architecture/adr/README.md](architecture/adr/README.md) — accepted Architecture Decision Records.

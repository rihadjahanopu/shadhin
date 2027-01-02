# Changelog

All notable changes to Shadhin will be documented in this file.

## [0.6.0] - 2027-01-02

### Added

- **Dedicated `Updates` (`UPDATE`) Tab with Animated Progress (`platforms/bangla-gui`)**:
  - Added `platforms/bangla-gui/src/tabs/updates.rs`, `DOWNLOAD` SVG icon, bilingual `UPDATE` / `আপডেট` sidebar group, sidebar accent dot badge, and live `%` progress bar in the update banner and Tray label.
  - Wired `fetch_url_to_file_with_progress()` and `DownloadVerifying` events through `self_update.rs` and `app_state.rs` with a 4-stage tracker (`Check` → `Download` → `Verify SHA-256` → `Ready ✓`) and animated shimmer progress bar (`MB/s` + ETA).
  - Removed duplicate `Check for Updates` buttons from `General` and `Output & Converter`, routing Tray update clicks, health pill, search, and `Ctrl+K` directly to `SettingsTab::Updates`.
- **Dedicated `Fonts` Sidebar Tab (`platforms/bangla-gui`)**:
  - Moved the SIL OFL Font Pack (`Noto Sans Bengali`, `Kalpurush`, `Noto Sans Syloti Nagri`, `Repair All` / `Install Missing`, `Use as UI`) and Candidate Bar Typography cards into `platforms/bangla-gui/src/tabs/fonts.rs` under `CORE` with a new `TYPE` SVG icon and a warning dot badge when fonts are missing.
  - Updated `General`'s `Open Font Studio` shortcut and bilingual Settings search to open `SettingsTab::Fonts` directly.
- **Floating Live Transcript Bubble (`platforms/bangla-gui/src/transcript_bubble.rs`)**:
  - Added a click-through, non-activating `360 × 52 px` live voice dictation pill (modeled on `toast.rs`) displaying a pulsing 5-bar RMS meter, trailing 44 UTF-8-safe chars of live transcript, and a `1.2 s` commit/abstain flash while Settings is closed.
- **Community Theme Presets & Hex JSON Copy/Paste (`platforms/bangla-gui/src/tabs/interface.rs`)**:
  - Added one-click `Nord`, `Dracula`, `Catppuccin`, `Solarized Dark`, and `AMOLED Black` presets wired to `ThemeKind::Custom` (WCAG `>= 4.5:1` contrast) plus dependency-free `Copy Theme JSON` / `Paste Theme JSON` (`<= 512` bytes, strict `#RRGGBB` validation).
- **Practice Mode Live WPM & Accuracy% (`platforms/bangla-gui/src/layout_viewer.rs`)**:
  - Added live bounded `WPM`, `Accuracy %`, `Words`, and `Reset Stats` tracking to the ANSI 60% Layout Viewer `Practice` strip.
- **Read-Only Settings Backup Export (`platforms/bangla-gui/src/tabs/output.rs`)**:
  - Added `Copy Settings Backup` and non-destructive `Save Backup to Downloads` (`shadhin-backup-YYYY-MM-DD.txt` via `create_new(true)` with `-2..99` suffixing) covering `settings.ini`, `autocorrect.tsv`, and `user_words.tsv`.

### Changed

- Made the Floating Top Bar's `• EN` / `• বা` / `• ꠍꠤ` badge clickable to toggle Bangla/English mode directly without triggering window drag.
- Added a quick Bengali & Syloti fonts status row (`Repair All Fonts` / `Install Missing Fonts` + `Open Font Studio`) in `General` and added a `"Reload"` text label beside the footer rotate icon button.

### Fixed

- Kept the Floating Top Bar's `• EN` / `• বা` / `• ꠍꠤ` context badge visible on hover so trailing icons stop shifting left and leaving blank space at the right edge of the capsule.

## [0.5.0] - 2027-01-01

### Added

- **World-Class UI/UX Redesign, `Ctrl+K` Palette & Welcome Wizard (`platforms/bangla-gui`, `core/bangla-core`)**:
  - Added floating `Ctrl+K` Command Palette (`command_palette.rs`) with `↑`/`↓`/`Enter`/`Esc` navigation and EN/বাংলা fuzzy filtering across layouts, themes, tabs, and actions.
  - Added skippable 3-step first-run Welcome Wizard (`welcome_wizard.rs`) persisted via `ui.onboarding_done` (auto-defaulting to `true` for legacy INIs without the key).
  - Redesigned the Settings window with 19 clean-room inline 24×24 stroke SVGs (`icons.rs`), bilingual EN/বাংলা search across 11 tabs (`settings_search.rs`), selectable starter preset cards, segmented toggles (`[English|বাংলা]`, `[০-৯|0-9]`), miniature Theme Preview Cards with conjunct font specimens, and DPI-enlarged Windows TSF candidate rows (`candidate_ui.rs`).
  - Replaced the keyboard viewer with an exact 5-row ANSI 60% (`15.0u`) deck featuring anodized chassis framing, `CAPS`/`SHIFT`/`বাংলা` LEDs, 3D PBT keycaps, `F`/`J` homing bars, `Auto`/`Obsidian`/`Light PBT` material presets, reactive `wgpu` hover glow, toggleable `Practice` mode with next-key illumination and verified `Jatiya` drills, and a `Fingers` zone strip.
  - Upgraded the Floating Top Bar with compact idle context badges (`EN`/`বা`/`ꠍꠤ`) and a live 5-bar RMS equalizer, and upgraded **Settings → Voice** with live download progress (`MB/s` + ETA), `Test My Mic (3s)` peak analysis, missing-verifier warnings, and a `100% Local • Zero Audio Stored` badge.
- **Voice Accuracy, Beam Search & Cross-Platform `DeletePrevWord` / `DeleteLine` (`core/bangla-core`, `core/bangla-ffi`, `engine/bangla-voice`, `platforms/*`)**:
  - Added `VoiceIpcOp::DeletePrevWord = 4` and `VoiceIpcOp::DeleteLine = 5` across `voice_ipc.rs`, byte-identical `bangla_core.h`, Windows TSF, Linux IBus/Wayland/Fcitx5, and macOS IMK (`lastVoiceText` + UTF-16 `NSRange` deletion).
  - Added `rescore_asr_word_with_confidence()` / `rescore_asr_sentence_with_confidences()`, `Dict`/bigram shallow beam fusion, adaptive `beam_size=4` (`MAX_SYM_PER_FRAME=3`, fast-path `>= 0.90`), decoder cache, adaptive RNNoise wet/dry blending with soft auto-gain, and `engine/bangla-voice/tests/voice_accuracy_bench.rs`.
- **Cross-Platform Repo & CI Hygiene (`.gitattributes`, `core/bangla-ffi`, `.githooks`)**:
  - Added `.gitattributes` enforcing `eol=lf` on text sources (matching `.editorconfig` and `rustfmt.toml`) and `binary` markers for fonts, images, PDFs, models, and archives.
  - Added `ffi_header_matches_macos_copy_and_voice_ops()` in `core/bangla-ffi` to fail `cargo test` immediately if `bangla_core.h` copies drift or `VoiceIpcOp` discriminants mismatch.

### Changed

- Defaulted `VoiceStrictness` to `Balanced (0.72)` with non-destructive borderline commits, tail-only destructive spoken-command gating derived from `COMMAND_PHRASES`, a bounded 16-entry `gui_cmd.seq` queue, and tuned VAD buffers (`pre_roll_ms: 300`, `min_speech_ms: 140`, `endpoint_silence_ms: 650`, `keep_tail: 180 ms`).
- Updated `.githooks/pre-commit` and `.githooks/pre-push` to trigger FFI parity checks on `core/bangla-ffi/*` and `voice_ipc.rs`, split overlapping `case` branches cleanly for `shellcheck` (`SC2221`/`SC2222`), and fall back cleanly when `make` is unavailable on Windows.

### Fixed

- Synced `platforms/macos-imk/Sources/BanglaCBridge/include/bangla_core.h` byte-for-byte with `core/bangla-ffi/include/bangla_core.h`.
- Replaced manual char `matches!` closures with char-array patterns in `platforms/linux-wayland/src/lib.rs` and `platforms/linux-ibus/src/engine.rs` (`clippy::manual_pattern_char_comparison`), and applied `rustfmt` formatting across 18 Rust files.
- Fixed discarded `SpeechStarted` audio chunks in the voice capture pipeline.

### Security

- Patched `RUSTSEC-2026-0752` (medium severity D-Bus deadlock) in `Cargo.lock` by updating `zbus` `5.19.2 → 5.19.3` and `6.11.1 → 6.12.0` (with `zbus_macros 5.19.3`/`6.12.0` and `zbus_utils 6.3.0`).

## [0.4.0] - 2026-12-31

### Added

- **Realtime Streaming Bengali Voice Typing (`core/bangla-core`, `engine/bangla-voice`, `platforms/*`)**:
  - Added `StreamingKaldiFbank` (`O(new_samples)` incremental log-Mel extraction matching batch extraction within `< 1e-4`) and stateful `StreamingZipformerState` with non-mutating `peek_streaming_tail()`, replacing `O(N²)` full re-decodes from `t = 0`.
  - Tuned mode-aware low-latency VAD (`partial_emit_ms`: `180 ms` `FastStreaming`, `220 ms` `Balanced`, `260 ms` `Strict99`; `min_speech_ms`: `120–180 ms`; `endpoint_silence_ms`: `380–560 ms`) and immediate `TrailingSilence` partial flushing so single short words appear live before silence finishes.
  - Added `HallucinationGuard::evaluate_provisional()` (keeping silence, repetition-loop, phantom-phrase, and script-purity blocks active while showing live underlined `Preedit` text), removed the `3.5 s` partial cutoff for incremental backends, and added Google-style Local-Agreement prefix commits (`voice.realtime_word_commit`, default `true`) holding back spoken-command words for final processing.
  - Shrunk `VoiceResampler` chunk hop (`40 ms` → `~16 ms`), routed `AudioCaptureHandle::take_receiver()` straight into `shadhin-voice-worker`, coalesced superseded `Preedit` IPC frames, tightened Windows TSF (`25 ms`) and Wayland (`20 ms`) poll intervals, added the `Realtime Word-by-Word Commit` toggle + `First Word: XX ms` telemetry in **Settings → Voice**, and switched Top Bar live previews to show the trailing `30` characters.
- **Bundled Standalone `SIL OFL` Font Pack & Settings Font Studio (`data/fonts/`, `platforms/bangla-gui-support`, `platforms/bangla-gui`, installers)**:
  - Shipped standalone verified TTFs outside Rust binaries (`0 B` binary impact) across Windows Inno Setup & WiX MSI, macOS PKG, Linux RPM/tarball/Flatpak/Snap, and `Makefile`: `NotoSansBengali-Regular.ttf` (`200,048 B`), `NotoSansBengali-Bold.ttf` (`209,084 B`), `Kalpurush.ttf` (`314,592 B`, RFN: `Kalpurush`), and `NotoSansSylotiNagri-Regular.ttf` (`67,252 B`) with full `OFL-*.txt` notices in `THIRD_PARTY_NOTICES.md`.
  - Refactored `font_installer.rs` into a unified `FontId` / `FontAsset` / `FONT_CATALOG` engine with single-batch `fc-cache -f` / `WM_FONTCHANGE` refreshes, added `bengali_noto_installed` and `kalpurush_installed` to `shadhin --doctor`, and upgraded **Settings → Interface** with live Regular/Bold previews, `Install Missing (N)` / `Repair All`, and one-click `Use as UI` switching.
- **`About Shadhin` Popup Dialog (`platforms/bangla-gui/src/about_dialog.rs`)**:
  - Added a centered, draggable, theme-aware modal popup (`520 × 410 px`) with the full-color Shadhin logo, `About` / `Contributors` / `Models & Fonts` tabs, live version, GPU renderer info, GitHub links, `Copy Info`, and `OK` (`Esc`/`Enter` to close), accessible from the System Tray, Settings sidebar, and Output & Diagnostics tab.

### Fixed

- **Windows TSF Voice Caret Placement (`platforms/windows-tsf/src/com.rs`)**:
  - Fixed `VoiceIpcOp::Preedit` hardcoding `cursor_chars: 0` via `voice_frame_to_engine_action()`, placing the caret at `text.chars().count()` so the cursor stays at the end of live dictated text and Windows 11 Notepad / RichEdit inline replacement stays aligned.
- **Syloti Nagri → Bengali Suggestion Isolation (`core/bangla-core`)**:
  - Added `contains_syloti_nagri()` (`U+A800..=U+A82F`) guards across `is_learnable_token()`, `commit_chosen_token()`, `record_committed_word_with_weight()`, `record_external_sentence()`, `record_recent_pick()`, `apply_layout_change()`, `predict.rs`, and `engine/mod.rs` so Syloti Nagri or mixed-script tokens never leak into Bengali suggestions or `learned_cache.bin`.
- **Deepin OS / Qt Editor Bengali Conjunct Rendering (`packaging/linux/99-shadhin-bengali.conf`, `platforms/linux-fcitx5`, `doctor.rs`, installers)**:
  - Added `lang=bn`-scoped Fontconfig policy prioritizing `Noto Sans Bengali` (and `Noto Serif Bengali` → `Kalpurush` for `serif`) while overriding GNU FreeFont (`FreeMono`/`FreeSans`/`FreeSerif`), added `fonts-noto-core` / `fcitx5-frontend-qt5/qt6` package recommendations, `doctor.rs` FreeFont conflict detection, opt-in `SHADHIN_FCITX5_EXTERNAL_PREEDIT=1`, and fixed an unbound `$CFG` bug in `tarball-install.sh` (`MODE="system"`).
- **OS Autostart Self-Healing Across Upgrades (`platforms/bangla-gui-support`, `platforms/bangla-gui`, installers)**:
  - Reconciled OS startup automatically from `settings.ini`, added `-AutostartMode RespectConfig|Enable|Disable` in `install-tsf.ps1`, `USERNAME`-only Task Scheduler fallback, and `HKCU Run` cleanup strictly after Task Scheduler creation succeeds; respected `run_at_startup=false` across Inno Setup, WiX, Linux tarball, and macOS PKG installers.
- **PowerShell CI Lint (`platforms/windows-tsf/scripts/install-tsf.ps1`)**:
  - Added `[CmdletBinding(SupportsShouldProcess = $true)]` and `$PSCmdlet.ShouldProcess(...)` to `Set-ConfiguredRunAtStartup` to satisfy `PSScriptAnalyzer` (`PSUseShouldProcessForStateChangingFunctions`).

## [0.3.0] - 2026-12-31

### Added

- **Sylheti Phonetic (`ꠍꠤꠟꠐꠤ ꠘꠣꠉꠞꠤ`, Unicode `U+A800..=U+A82C`) Layout & Lexicon (`core/bangla-core`, `core/bangla-dict-builder`, `core/bangla-ffi`, `platforms/*`)**:
  - Added Avro-aligned `LayoutKind::SylhetiPhonetic = 7` (`BANGLA_LAYOUT_SYLHETI_PHONETIC = 7` in byte-identical `bangla_core.h`), `SylotiTransliterator`, `bengali_to_syloti()` script converter, `is_valid_syloti_word()`, and a **63-entry** conjunct (`Juktakhor`) catalog including historic `ꠞ꠆ꠟ`.
  - Added `--convert-bn-to-syloti` in `bangla-dict-builder` and generated `data/syloti_words.tsv` + `data/syloti_seed.fst` (`SYFST001`, **95,355** unique entries from converted `CC0-1.0` `data/bn_words.tsv` + clean-room `data/syloti_core_words.tsv`), loaded lazily via `OnceLock` (`Dict::embedded_syloti()`).
  - Supports inherent `o` vs explicit `O` (`ꠧ`), diphthongs (`oi`/`OI` → `ꠂ`, `ou`/`OU` → `ꠧꠃ`), joining Hasanta `꠆` (`U+A806`, auto & `,,`) vs pure vowel killer `꠬` (`U+A82C`, `` ` `` / `t```), `s`/`sh`/`S` → `ꠡ` with authentic `ꠍ` `#2+` alternates (`Literal-First` default + `Smart Dictionary`), live URL/email pass-through, Bengali/ASCII digits (`০–৯` / `0–9` per Unicode 16/17), and `U+A830..=U+A839` fraction hints / `U+A828..=U+A82B` poetry marks in the Layout Viewer (`F9`).
  - Wired across Windows TSF (DirectWrite `"Noto Sans Syloti Nagri"` detection), Linux IBus (`shadhin-sylheti`, label `সি`) & Fcitx5, macOS IMK, Tray, Floating Top Bar, `Settings → General` / `Interface` / `Phonetic` / `Tools` (live `Bengali -> Syloti Nagri Converter`), and `Layout Viewer`.
- **Google `Noto Sans Syloti Nagri` (`SIL OFL 1.1`) Auto-Install & GUI Repair (`data/fonts/`, `platforms/bangla-gui-support/src/font_installer.rs`, installers)**:
  - Bundled verified `NotoSansSylotiNagri-Regular.ttf` (`67,252 B`, `SHA-256: 86125713777b45f80ea7f08abe9cc02e2e25cf9a475f8c7e15d29180ab980571`) across Windows Inno Setup & WiX MSI, macOS PKG, Linux RPM/Arch/tarball, and `Makefile`, plus one-click offline-first per-user install/repair inside the GUI with pinned SHA-256 HTTPS fallback.
- **Auto-Synced Sylheti Phonetic README Learning Guide & Dual-Theme SVGs (`README.md`, `scripts/sync_readme.py`, `data/assets/`)**:
  - Extended `scripts/sync_readme.py` to generate dual-theme `sylheti-keymap-dark.svg` / `sylheti-keymap-light.svg` diagrams and auto-verified keymap, 63-conjunct, and 12-drill collapsible reference tables; updated `README.bn.md` layout count to `8`.

### Performance

- **Cross-Platform Zero-Delay Autostart & Async Subprocess-Free Font Probe (`platforms/bangla-gui-support`, `platforms/bangla-gui`, `platforms/windows-tsf`, `packaging/*`)**:
  - **Windows:** Switched autostart from the throttled `HKCU\...\Run` queue to a non-admin per-user Task Scheduler `AtLogOn` task (**`Shadhin Tray`**, `PT0S` delay, `Priority=5`, `InteractiveToken`, `LeastPrivilege`, no `RestartOnFailure`), cleaning legacy `Run` entries on success and falling back automatically to `HKCU\...\Run` if Task Scheduler is blocked by policy. Synced across `autostart.rs`, `install-tsf.ps1`, `Shadhin.iss`, `Shadhin.wxs`, and `windows-activate.ps1`.
  - **Linux:** Added `StartupNotify=false`, `X-GNOME-Autostart-Delay=0`, `X-MATE-Autostart-Delay=0`, `X-KDE-autostart-phase=2`, and `X-LXQt-Need-Tray=true` across `autostart.rs`, `PKGBUILD`, and `tarball-install.sh`.
  - **macOS:** Added `ProcessType = Interactive`, `LimitLoadToSessionType = Aqua`, and `AbandonProcessGroup = true` (without `KeepAlive`) to `LaunchAgents` in `autostart.rs` and `package-macos-pkg.sh`.
  - **Zero-Subprocess Boot:** Replaced synchronous `reg.exe query` in `font_installer.rs` with native Win32 `RegGetValueW`, added an `800 ms` bounded timeout to Linux `fc-list`, and moved `detect_syloti_font()` off `AppState::bootstrap()` onto a background thread (`SylotiFontInstallState::Checking`).
  - Added `autostart_backend` reporting to `shadhin --doctor` (`summary` & `--json`) and `windows-activate.ps1 -Doctor`.

### Security

- **Patched `zbus` & `zvariant` Advisories (`Cargo.lock`, `.cargo/audit.toml`, `deny.toml`)**:
  - Upgraded `zbus` `5.19.0` → **`5.19.2`** and `6.9.0` → **`6.11.1`**, and `zvariant` `5.15.1` → **`5.15.2`** (plus `zbus_macros`, `zbus_utils 6.2.2`, `zocket 0.3.0`, `zruntime 0.3.1`, `zvariant_utils 4.2.1`), resolving **`RUSTSEC-2026-0740`**, **`RUSTSEC-2026-0741`**, and **`RUSTSEC-2026-0724`**.
  - Removed the now-resolved temporary `RUSTSEC-2026-0724` ignore entry from `.cargo/audit.toml` and `deny.toml`.

## [0.2.0] - 2026-12-28

### Added

- **Real-Time Settings Auto-Apply & Cross-Process Live Reload (`core/bangla-core`, `core/bangla-ffi`, `platforms/*`)**:
  - Added dual-signal `ConfigRevision` (`config_epoch.seq` commit barrier + `(mtime, size)` fingerprint) and `save_config_dir_with_revision()` with bounded Windows sharing-violation rename retries (`fs_util.rs`).
  - Added **Instant Auto-Apply (live across all apps)** (`auto_apply_settings`, default `true`, `180 ms` debounce) with `session_backup` rollback on **Cancel**, a `500 ms` external-change disk watcher (never clobbering dirty `draft`), a footer **Reload** button with live sync status, and a **Reload Settings Now** tray menu item.
  - Wired zero-restart live config reload (throttled `120–250 ms`, composition-safe, zero ABI breakage in `bangla_core.h`) across Windows TSF (`OnSetFocus`, `OnTestKeyDown`, and focused `50 ms` timer polling), Linux IBus/Wayland/Fcitx5, and macOS IMK.
- **Cross-Platform Auto-Activation State Machine & Self-Healing Config v2 (`core/bangla-core/src/activation.rs`, `platforms/*`)**:
  - Added deterministic `ActivationMachine` (`Idle -> Detecting -> Activating(Tier) -> Active(Tier) -> Cooldown -> ManualOverride -> Degraded`) with focus-epoch guards, capped exponential backoff, per-app override precedence, and sandbox Tier 3 entry.
  - Upgraded `settings.ini` to schema v2 with `sync_all()`, `settings.ini.bak` backup recovery (`settings.ini.corrupt` evidence preservation), monotonic `ime_mode_state.tsv` sequence numbers, timeout-bounded `shadhin doctor --json` v2, and password/secure-input bypasses across Windows TSF, Linux IBus/Wayland/Fcitx5, and macOS IMK.
- **Probhat & National (Jatiya) README Guides & Dual-Theme SVGs (`README.md`, `scripts/sync_readme.py`)**:
  - Added auto-synced Probhat and Jatiya keymaps, drills, and 4 dual-theme SVG 1.1 keyboard diagrams under `data/assets/`.

### Changed

- **Default Phonetic Mode Switched to `Literal-First / Suggest Only` (`core/bangla-core`, `platforms/bangla-gui`, `README.md`)**:
  - Set `PhoneticOptions::default().character_mode_default = true` so raw transliteration stays at `#1` (`সন্নি`, `ব্রিস্তি`, `সুরু`, `কস্ত`, `ধন্নবাদ`) while dictionary and typo suggestions remain safely selectable at `#2+` (`Tab` or `2-9`).
  - Promoted **Literal-First / Suggest Only (Recommended)** to the top radio slot in **Settings → Phonetic**; **Smart Non-Forcing Dictionary Mode** remains available as an optional choice.
- **Live URL, Domain, Email & Identifier Pass-Through (`core/bangla-core/src/phonetic/codemix.rs`, `engine/mod.rs`)**:
  - Enabled `smart_english_passthrough` independently of `character_mode_default`, kept live URLs/domains/emails/paths/`snake_case` intact in `raw_buffer` (`google.com`, `google.co.uk`, `google.com/search?q=bangla`, `https://shadhin.dev/docs`, `http://localhost:8080/api`, `user@gmail.com`), preserved ASCII `.` after `CodeMixPrimary` stems, kept Bengali `।` for `ami.`/`ami.tumi` and `…` for `ami...`, and kept `git`/`wifi` at `#2+`.

### Fixed

- **C ABI Smoke Test Alignment (`tests/ffi_smoke.c`)**:
  - Updated `ffi_smoke.c` to verify `সুরু` at `#1` / `শুরু` at `#2+` under default `Literal-First` mode and `শুরু` at `#1` when opting into `phonetic.character_mode_default=false`.
- **Dependency & Docs Alignment (`Cargo.lock`, `.github/dependabot.yml`, `README.md`)**:
  - Aligned `resvg` back to `0.49.0` with `xgpui` (resolving CI `E0061` after Dependabot PR #11) and guarded `resvg` minor/major updates in `.github/dependabot.yml`.
  - Merged Dependabot updates (`thiserror 2.0.26`, `tray-icon 0.29.0`) and removed duplicate Fixed Layout Guides section from `README.md`.

## [0.1.9] - 2026-12-27

### Added

- **Interactive Avro Phonetic Learning Studio (`core/bangla-core/src/phonetic/guide.rs`, `platforms/bangla-gui/src/tabs/avro_guide.rs`)**:
  - Added the 11th Settings tab (`Avro Guide` / `অভ্র শেখা ও রুল`, `LRN`) with universal search, Live Try-It Bar, 4 sub-views, and a 238-conjunct browser featuring 6 category filters and progressive pagination (`48 -> +60 -> Show All`).
- **Dynamic AutoCorrect Snippet Presets (`platforms/bangla-gui/src/tabs/autocorrect.rs`)**:
  - Added a **Dynamic Date & Time Snippets (Local Time)** card with live previews and 5 one-click presets (`dt`, `today`, `tm`, `tmbn`, `yr`), clear trigger usage guidance, and **Apply** / **OK** activation reminders.
- **Dual-Theme Docs Visuals, Bengali README & ADRs**:
  - Added 9 dual-theme SVG 1.1 assets under `data/assets/`, `README.bn.md`, `scripts/sync_readme.py` (`docs-sync` / `docs-check`), `.github/workflows/docs-check.yml`, and ADR-0005 / ADR-0006.

### Changed

- **Instant Tray Startup & Lazy Subsystem Loading (`platforms/bangla-gui`, `platforms/bangla-gui-support`)**:
  - Registered the OS system tray immediately with cached RGBA icons (`OnceLock`), deferred heavy GPU/mic/voice model loading off the UI thread, cached `voice_model_statuses`, and shared `cached_dict`.
- **Release Optimization & Lower Idle Overhead (`Cargo.toml`, `core/bangla-core`, `platforms/bangla-gui`)**:
  - Enabled `lto = "fat"`, `strip = true`, and cold-crate `opt-level = "s"` (keeping `panic = "unwind"` and `overflow-checks = true`), deduplicated `resvg` (`0.51 -> 0.49`), switched phonetic rule lookup to `O(1)` first-byte buckets, avoided prediction clones, and switched tray polling to an adaptive `200 ms` idle / `30 ms` active loop.
- **Documentation & Governance Refresh**:
  - Updated `README.md`, `ROADMAP.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, `SUPPORT.md`, `CONTRIBUTING.md`, issue/PR templates, and platform READMEs.

### Fixed

- **Cross-OS Local Timezone & Bengali Digit Preservation for Snippets (`core/bangla-core`, `platforms/windows-tsf`, `platforms/bangla-gui`)**:
  - Added local UTC offset synchronization across Windows (`GetTimeZoneInformation`), Linux (`IBus`, `Wayland`, `Fcitx5`, GUI), and macOS (`IMK`, GUI) using a pure-Rust bounds-checked TZif v2/v3/v4 `/etc/localtime` parser in `bangla-core` (60 s throttled, zero `unsafe`).
  - Preserved Bengali digits for `{date_bn}` / `{time_bn}` AutoCorrect hits (including trailing punctuation) even when `NumeralMode::Ascii` is active.
  - Updated `(UTC)` labels to `(Local Time)` / `(লোকাল টাইম)` in `avro_guide.rs` and `README.md`, and documented the 5 one-click presets (`dt`, `today`, `tm`, `tmbn`, `yr`).
- **Docs Lint & Platform README Accuracy**:
  - Resolved all `markdownlint-cli2` errors in `README.md` and `README.bn.md`, and corrected platform activation filenames in `linux-ibus` and `macos-imk` READMEs.

### Security

- **Patched `zbus 6.6.0 -> 6.9.0` (`Cargo.lock`)**:
  - Upgraded `zbus` 6.x (`zbus_macros 6.9.0`, `zruntime 0.2.5`, `zocket 0.2.2`) to resolve `RUSTSEC-2026-0724` in the `notify-rust` dependency tree.
  - Tracked a temporary documented `RUSTSEC-2026-0724` exception in `.cargo/audit.toml` and `deny.toml` for upstream transitive `zbus 5.19.0` (`accesskit_unix`, `atspi`, `ashpd`, `oo7`, `ksni`, `bangla-ibus`) until upstream migrates to `zbus >= 6.9.0` or backports a `5.x` fix.

## [0.1.8] - 2026-12-27

### Added

- **Mode, Layout & Numeral Switch Toast (`platforms/bangla-gui/src/toast.rs`)**:
  - Added a non-activating, click-through translucent bottom-center toast pill (`256×54`, `1200 ms` auto-dismiss, in-place updates without flicker) confirming live Bangla/English mode (`F12`), layout (`Ctrl+Shift+L`), and numeral (`০-৯` / `0-9`) switches triggered from hotkeys, Top Bar, or tray.
  - Added Win32 `WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` styling in `platforms/bangla-gui/src/utility_window.rs` (reusing Linux X11 utility/above hints) so the toast never steals focus or appears in the taskbar/Alt+Tab.
- **Global "Suggest, Never Force" Opt-In Control (`core/bangla-core`, `platforms/bangla-gui`)**:
  - Added `auto_apply_typo_correction` (`phonetic.auto_apply_typo_correction`, default `false`) in `PhoneticOptions` and Settings → Phonetic alongside clearer Literal-First vs Smart Non-Forcing Dictionary Mode labels.

### Changed

- **Compact Floating Top Bar & Vector Numeral Icons (`platforms/bangla-gui/src/top_bar.rs`)**:
  - Resized the floating Top Bar from `472×56 px` to a sleek `348×44 px` pill (expanding to `378×44 px` only during exit confirmation) and replaced the wide `১২৩` button with crisp `15×15` pure-vector SVG icons (`ICON_NUMERAL_BN_SVG` / `ICON_NUMERAL_EN_SVG`) inside matching `28×28` drag-friendly slots with status dots and realigned tooltip anchors.

### Fixed

- **Global Anti-Hijack Phonetic Ranking (`core/bangla-core`)**:
  - Prevented speculative `RomanTypo`, `Fuzzy`, and unpicked `Prefix` suggestions from hijacking literal `#1` / preedit (e.g., `sonni` -> `সন্নি` stays `#1` with `সনি`/`শনি` offered safely at `#2+`; `munni`, `rabbi`, `bappa`, `jannat`, `bnagla`, `kemonn` stay literal until explicitly chosen).
  - Fixed global `recent_picks` (`+900.0`) cross-word bleed (demoted to a `<= 3.0` tie-breaker), tracked `is_exact_primary` explicitly to eliminate `base_rank > 0` collapse, restricted `user_dict` `+2_000.0` dominance to exact/beam/shortcut matches, protected valid dictionary words against rival `BeamVariant`s unless canonical frequency is `>= 10x`, and differentiated word-final key bounce (`0.32`) vs medial geminate collapse (`0.42`).
  - Kept `typo::generate_roman_typos` active in Literal-First mode so smart typo suggestions remain accessible at `#2+`.
- **Full-Color Emoji Rendering in Windows TSF Candidate Popup (`platforms/windows-tsf/src/candidate_ui.rs`)**:
  - Upgraded the Windows TSF candidate popup from monochrome GDI `DrawTextW` to Direct2D `CreateDCRenderTarget` + DirectWrite (`D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT`) with DirectWrite width measurement and seamless GDI fallback so Windows `COLR`/`CPAL` emojis render in full color alongside Bengali conjuncts.
- **Release Pipeline Timeout & Build Script Cleanliness**:
  - Raised Windows/macOS release job timeouts to `90` minutes, avoided duplicate `bangla-core` compilation during Windows `bangla-dict-builder` execution, and silenced harmless non-Unix `build.rs` warnings in `platforms/bangla-gui/build.rs`.

## [0.1.7] - 2026-12-26

### Added

- **Bengali Intelligence Engine (`core/bangla-core`)**:
  - Added FST-guided phonetic beam candidate generation (`phonetic/beam.rs`) and bounded Roman-space typo recovery (`phonetic/typo.rs`) for transpositions, key-bounce deduplication, and dropped vowels.
  - Added zero-regex Banglish/English code-mix detection (`phonetic/codemix.rs`): URLs, emails, `snake_case`/`camelCase` identifiers, and all-caps acronyms take slot `#1`, while curated tech/everyday English words appear safely in slot `#2` without hijacking Bengali typing.
  - Added offline Bengali bigram/trigram contextual prediction (`dict/bigram.rs`, `predict.rs`) and enhanced persistent local adaptive caching (`smart_cache.rs`) across typing and voice dictation.
  - Added offline Bengali South Asian Crore/Lakh number-to-words conversion (`numwords.rs`: `কোটি`, `লক্ষ`, `হাজার`, `শত`).
  - Added dynamic AutoCorrect snippet placeholders (`snippets.rs`: `{date}`, `{date_bn}`, `{time}`, `{time_bn}`, `{year}`).
  - Added emoji skin-tone/recency preferences (`emoji/prefs.rs`) and expanded one-shot emoji picker insertion support via `voice_ipc.rs`.
  - Added spoken editing commands (`DeletePrevWord`, `DeleteLine`, `StopListening`) and optional numeral normalization support in `engine/bangla-voice`.
  - Added intelligence regression evaluation suite (`core/bangla-core/tests/intelligence_eval.rs`).
- **Unified Desktop Smart Tools Tab (`platforms/bangla-gui/src/tabs/tools.rs`)**:
  - Offline Bengali Spell Checker reusing `bangla-core` `Dict` and `rescore_asr_sentence`.
  - Interactive Conjunct (`যুক্তাক্ষর`) Finder across the expanded catalog.
  - Crore/Lakh Bengali Number-to-Words converter.
  - Local RAM-only Clipboard History Manager with pinning (`clipboard_mgr.rs`) and Unicode NFC <-> legacy Bijoy ANSI conversion (`ansi_converter.rs`).
- **Quick Numeral Toggle, Custom Themes & Native Candidate UI**:
  - Added one-click `১২৩` / `123` numeral mode toggle directly in the desktop Floating Top Bar and synchronized across tray/engine/IBus/Windows TSF.
  - Added Custom hex color theme builder alongside all built-in palettes and candidate scaling controls.
  - Upgraded the Windows TSF Per-Monitor DPI v2 candidate popup (`platforms/windows-tsf/src/candidate_ui.rs`) with all 5 theme palettes (including Custom hex), horizontal chip bar vs vertical stack layout, dynamic Bengali text measurement, rounded corners, subtle raw Roman buffer header, and mouse hover highlighting.
  - Propagated horizontal/vertical lookup table style and page size to Linux IBus (`platforms/linux-ibus/src/engine.rs`).
- **VS Code-Style In-App Self-Update & Restart (`platforms/bangla-gui/src/self_update.rs`)**:
  - Added opt-in startup and manual update checks in the GUI, in-app update banner, Settings controls, and tray integration.
  - Performs TLS-validated checks and downloads via `bangla-voice::{pure_fetch, updater}` (`rustls` + OS CA roots, zero external `curl`/`wget`), verifies SHA-256 checksums and binary magic headers, stages updates safely, and supports one-click update & restart for Windows Inno Setup, Windows Portable ZIP, Linux AppImage, system packages (`.deb`/`.rpm`/Arch), user tarballs, and macOS `.pkg`.

### Changed

- Standardized release asset filenames across `.github/workflows/release.yml`, `.github/workflows/ci.yml`, `Makefile`, `README.md`, packaging templates (Inno Setup, Homebrew, Winget, Scoop, macOS scripts), `scripts/generate-release-metadata.py`, and `engine/bangla-voice/src/updater.rs` to permanent versionless names for reliable `/releases/latest/download/<asset>` URLs while keeping semantic versions on Git tags.
- Updated `bangla-voice` updater logic to check `.sha256` checksums against local binaries before downloading or replacing artifacts.

### Fixed

- Completed Avro Phonetic conjunct formation rules (`AfterExplicitHasanta`, `r-phala + y/Z`, `raZ` ZWJ, collision-free pairs, and beam fallback rules) and expanded the conjunct catalog (`core/bangla-core/src/conjuncts.rs`) to 238 unique entries covering the full Avro reference set.
- Fixed silent microphone death on Windows Intel SST/WASAPI capture: recoverable `cpal::ErrorKind` events (`Xrun`, `DeviceChanged`, `RealtimeDenied`) no longer terminate live recording, fatal errors stop cleanly with a visible Bengali hint, `I16`/`U16` microphone sample formats are supported alongside `F32`, capture queue capacity increased (`64` -> `256`), and live microphone sample rate syncs into `VoicePipeline` (bypassing RNNoise cleanly on non-48 kHz devices).
- Offloaded `VoicePipeline::push_capture_audio()` onto a dedicated background `shadhin-voice-worker` thread inside `platforms/bangla-gui` so neural decoding never freezes the GUI or exacerbates audio buffer overruns.
- Fixed Windows TSF voice commit drops during transient focus gaps by resolving `ITfContext` before advancing `voice_sub.last_seq`.
- Fixed `bangla-ibus` compilation error (`E0424`) by passing lookup table style explicitly into `emit_commands`.

### Documentation

- Improved project onboarding and download links (`README.md`, `ROADMAP.md`, `SUPPORT.md`, `CODE_OF_CONDUCT.md`), refreshed GitHub issue templates, and added `.github/FUNDING.yml` for GitHub Sponsors.

## [0.1.6] - 2026-12-22

### Fixed

- Fix YAML block-scalar indentation (and replace em-dash with ASCII `-`) in the Windows portable archive step of `.github/workflows/release.yml`.
- Fix `PSScriptAnalyzer` warnings in `platforms/windows-tsf/scripts/install-tsf.ps1` (empty `catch` blocks and plural helper noun `Invoke-CheckedIcacls` -> `Invoke-IcaclsCommand`).
- Add `options=('!lto')` to `packaging/linux/PKGBUILD` so Arch Linux `makepkg` does not emit GCC `-flto=auto` bytecode inside `ring`'s staticlib when linking with `ld.lld`.
- Fix WiX v5 MSI packaging in `platforms/windows-tsf/installer/Shadhin.wxs` and `.github/workflows/release.yml`: declare `<StandardDirectory Id="System64Folder" />`, split Start Menu shortcuts into a dedicated `ShadhinShortcuts` component with `Target` and `HKCU` `KeyPath` (`ICE38`/`ICE43`/`ICE57`/`ICE64`), resolve `AppVersion` dynamically from `SHADHIN_VERSION`/`Cargo.toml` (no hardcoded version), use ASCII description and absolute `BuildRoot` paths, pin WiX Toolset to `5.0.2`, and check `$LASTEXITCODE`.

## [0.1.5] - 2026-12-22

### Fixed

- Always start fresh Shadhin desktop sessions from `start_bangla_mode` (default: English) instead of restoring a stale `ime_mode_state.tsv` left over from a previous OS boot.
- Fix Windows PowerShell 5.1 parse error in `install-tsf.ps1` caused by a non-ASCII em-dash in a UTF-8 file without BOM.
- Remove `--keepParent` from macOS portable ZIP packaging so `macos-activate.sh` extracts directly at archive root, and use explicit `[System64Folder]` paths in WiX custom actions.

### Added

- Add additive, non-blocking release artifacts and jobs in `.github/workflows/release.yml`: Arch `.pkg.tar.zst` + `.SRCINFO`, optional Flatpak/Snap template jobs, WiX Toolset `.msi` (with Authenticode signing reuse), Windows portable `.zip`, macOS `.dmg`/`.zip` + optional notarization/stapling, pre-upload smoke checks, optional CycloneDX SBOM, `release-manifest.json`, optional Cosign bundle, and an auto-appended Download & Install Matrix.
- Add unified activation/diagnostic scripts under `packaging/activation/`, store manifest templates (`packaging/homebrew/`, `packaging/winget/`, `packaging/scoop/`, `packaging/flatpak/`, `packaging/snap/`), and `scripts/generate-release-metadata.py`.
- Add best-effort IBus/Fcitx5 cache refresh and `.deb` `postrm` handling in Linux packaging scripts.

## [0.1.4] - 2026-12-21

### Fixed

- Achieve Avro Keyboard 5 phonetic parity across Reph-before-`y`/`w`/`Z` (`PrevState::AfterReph`), ZWJ `র‍্য` (`rZab`), non-greedy `ngk`/`ngg`/`nng` clusters (`সংখ্যা`, `অঙ্ক`/`অংক`, `বঙ্গ`), strict `t'` vs `` t`` `` (`ৎ`), safe `C+া+Z` reordering (`baZ` -> `ব্যা`), and `Stage-2` variant budget headroom (`bristi` -> `বৃষ্টি`).
- Fix Windows 11 Notepad (`RichEditD2DPT` / `NotepadTextBox`) live Bengali preedit shaping via composition-free inline range replacement while preserving native `ITfComposition` in other hosts.
- Move auto-conjunct unjoin expansion before variant capping so `debjani` surfaces `দেবযানী` while explicit `deb,,jani` locks `দেব্জানি`.
- Enable native dragging on the frameless Windows Top Bar and Emoji Picker via `ReleaseCapture` + `PostMessageW(WM_SYSCOMMAND, SC_MOVE | HTCAPTION)`.
- Hide the release GUI startup console window (attaching parent console for `--version`/`--doctor`), keep the tray icon alive after closing Settings, disable tray left-click menu, and avoid mtime-only Windows voice inbox polling.
- Add `ActivateShadhinProfile` export + module definition file (eliminating `LNK4104`), auto-discover Windows Kits `rc.exe` for PE icons, rename locked TSF DLLs during upgrade, and harden AppContainer ACLs and PE export checks in `install-tsf.ps1`.
- Support Ubuntu 22.04 Fcitx5 Utils headers and update `logo.rs` for `usvg` 0.51.

### Added

- Add `phonetic.jo_nukta_shift_j` option (`Shift+J` Jo+Nukta toggle) in config and Settings UI, plus clean-room `sir` -> `স্যার` shortcut.
- Add `make exe` target for Windows release packaging and installer SHA-256 generation.

### Changed

- Migrate `.github/release-drafter.yml` to the `release-drafter@v8` schema and update dependencies (`resvg`, `ureq`, `rubato`, `patch-and-minor-crates`, `release-drafter`).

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

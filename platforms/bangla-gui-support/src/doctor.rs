use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use bangla_core::{ActivationDiagnostic, Dict, default_config_dir, load_config_dir_with_report};

const PROBE_TIMEOUT: Duration = Duration::from_millis(800);

/// Cross-platform system diagnostic snapshot (`schema_version = 2`) with activation-tier status,
/// sandbox detection, config recovery telemetry, and timeout-bounded host probes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShadhinDoctorReport {
    pub schema_version: u32,
    pub os: String,
    pub arch: String,
    pub version: String,
    pub config_dir: String,
    pub config_schema_version: u32,
    pub config_recovered_from_backup: bool,
    pub config_corrupt_preserved: bool,
    pub settings_ini_present: bool,
    pub user_dict_present: bool,
    pub embedded_dict_words: usize,
    pub voice_models_dir_present: bool,
    pub session_type: String,
    pub desktop_env: String,
    pub wayland_display: String,
    pub x11_display: String,
    pub is_flatpak: bool,
    pub is_snap: bool,
    pub gtk_im_module: String,
    pub qt_im_module: String,
    pub xmodifiers: String,
    pub ibus_running: bool,
    pub fcitx5_running: bool,
    pub bengali_font_detected: bool,
    pub bengali_mono_font: String,
    pub bengali_sans_font: String,
    pub bengali_serif_font: String,
    pub bengali_font_conflict: bool,
    pub freefont_claims_bengali: bool,
    pub fontconfig_policy_version: Option<u32>,
    pub fcitx5_qt_plugin_present: Option<bool>,
    pub bengali_noto_installed: bool,
    pub kalpurush_installed: bool,
    pub syloti_font_detected: bool,
    pub autostart_backend: String,
    pub windows_tsf_registered: bool,
    pub windows_input_override_active: bool,
    pub macos_imk_bundle_present: bool,
    pub auto_activate_enabled: bool,
    pub respect_secure_fields: bool,
    pub activation_state: String,
    pub active_tier: String,
    pub last_error_code: String,
    pub cooldown_remaining_ms: u64,
    pub override_count: usize,
    pub overall_score: u8,
    pub notes: Vec<String>,
}

/// Optional host environment overrides for deterministic cross-platform tests.
#[derive(Debug, Clone, Default)]
pub struct DoctorEnvProbe<'a> {
    pub os: Option<&'a str>,
    pub arch: Option<&'a str>,
    pub env_vars: BTreeMap<&'a str, &'a str>,
    pub ibus_running: Option<bool>,
    pub fcitx5_running: Option<bool>,
    pub bengali_font_detected: Option<bool>,
    pub bengali_mono_font: Option<&'a str>,
    pub bengali_sans_font: Option<&'a str>,
    pub bengali_serif_font: Option<&'a str>,
    pub bengali_mono_charset_font: Option<&'a str>,
    pub bengali_sans_charset_font: Option<&'a str>,
    pub bengali_serif_charset_font: Option<&'a str>,
    pub freefont_claims_bengali: Option<bool>,
    pub fontconfig_policy_version: Option<Option<u32>>,
    pub fcitx5_qt_plugin_present: Option<bool>,
    pub bengali_noto_installed: Option<bool>,
    pub kalpurush_installed: Option<bool>,
    pub syloti_font_detected: Option<bool>,
    pub is_flatpak: Option<bool>,
    pub is_snap: Option<bool>,
    pub windows_tsf_registered: Option<bool>,
    pub windows_input_override_active: Option<bool>,
    pub macos_imk_bundle_present: Option<bool>,
    pub activation: Option<ActivationDiagnostic>,
}

impl ShadhinDoctorReport {
    /// Collects live diagnostics from the active host environment.
    pub fn collect(config_dir: Option<&Path>) -> Self {
        Self::collect_with_activation(config_dir, None)
    }

    /// Collects live diagnostics enriched with the active in-process `ActivationDiagnostic`.
    pub fn collect_with_activation(
        config_dir: Option<&Path>,
        activation: Option<ActivationDiagnostic>,
    ) -> Self {
        let resolved_dir: PathBuf = config_dir
            .map(Path::to_path_buf)
            .or_else(default_config_dir)
            .unwrap_or_else(|| PathBuf::from("."));

        let keys = [
            "XDG_SESSION_TYPE",
            "XDG_CURRENT_DESKTOP",
            "DESKTOP_SESSION",
            "WAYLAND_DISPLAY",
            "DISPLAY",
            "FLATPAK_ID",
            "SNAP",
            "GTK_IM_MODULE",
            "QT_IM_MODULE",
            "XMODIFIERS",
        ];
        let owned: Vec<(&'static str, String)> = keys
            .iter()
            .map(|&k| (k, std::env::var(k).unwrap_or_default()))
            .collect();
        let mut vars = BTreeMap::new();
        for (k, v) in &owned {
            vars.insert(*k, v.as_str());
        }

        let probe = DoctorEnvProbe {
            os: Some(std::env::consts::OS),
            arch: Some(std::env::consts::ARCH),
            env_vars: vars,
            activation,
            ..DoctorEnvProbe::default()
        };
        Self::collect_with_probe(&resolved_dir, &probe)
    }

    /// Deterministic diagnostic collector used by both host detection and unit tests.
    pub fn collect_with_probe(config_dir: &Path, probe: &DoctorEnvProbe<'_>) -> Self {
        let os = probe.os.unwrap_or(std::env::consts::OS).to_owned();
        let arch = probe.arch.unwrap_or(std::env::consts::ARCH).to_owned();
        let settings_ini_present = config_dir.join("settings.ini").is_file();
        let cfg_report = load_config_dir_with_report(config_dir);
        let user_dict_present = config_dir.join("user_dict.fst").is_file();
        let embedded_dict_words = Dict::embedded().seed_len();
        let voice_models_dir_present = config_dir.join("voice-models").is_dir();

        let get_env = |k: &str| {
            probe
                .env_vars
                .get(k)
                .map(|s| (*s).to_owned())
                .unwrap_or_default()
        };
        let session_type = get_env("XDG_SESSION_TYPE");
        let wayland_display = get_env("WAYLAND_DISPLAY");
        let x11_display = get_env("DISPLAY");
        let desktop_env = {
            let cur = get_env("XDG_CURRENT_DESKTOP");
            if cur.is_empty() {
                get_env("DESKTOP_SESSION")
            } else {
                cur
            }
        };
        let gtk_im_module = get_env("GTK_IM_MODULE");
        let qt_im_module = get_env("QT_IM_MODULE");
        let xmodifiers = get_env("XMODIFIERS");

        let is_linux = os == "linux";
        let is_windows = os == "windows";
        let is_macos = os == "macos";

        let is_flatpak = probe.is_flatpak.unwrap_or_else(|| {
            !get_env("FLATPAK_ID").is_empty() || Path::new("/.flatpak-info").is_file()
        });
        let is_snap = probe.is_snap.unwrap_or_else(|| !get_env("SNAP").is_empty());

        let ibus_running = if is_linux {
            probe
                .ibus_running
                .unwrap_or_else(|| process_running("ibus-daemon"))
        } else {
            false
        };
        let fcitx5_running = if is_linux {
            probe
                .fcitx5_running
                .unwrap_or_else(|| process_running("fcitx5"))
        } else {
            false
        };
        let bengali_font_detected = if is_linux {
            probe
                .bengali_font_detected
                .unwrap_or_else(linux_has_bengali_font)
        } else {
            true
        };
        let (
            bengali_mono_font,
            bengali_sans_font,
            bengali_serif_font,
            bengali_mono_charset_font,
            bengali_sans_charset_font,
            bengali_serif_charset_font,
            freefont_claims_bengali,
            fontconfig_policy_version,
            fcitx5_qt_plugin_present,
        ) = if is_linux {
            let user_cfg_root = config_dir.parent();
            let mono_bn = probe
                .bengali_mono_font
                .map(str::to_owned)
                .unwrap_or_else(|| linux_fc_match_family("monospace:lang=bn"));
            let sans_bn = probe
                .bengali_sans_font
                .map(str::to_owned)
                .unwrap_or_else(|| linux_fc_match_family("sans-serif:lang=bn"));
            let serif_bn = probe
                .bengali_serif_font
                .map(str::to_owned)
                .unwrap_or_else(|| linux_fc_match_family("serif:lang=bn"));
            let mono_cs = probe
                .bengali_mono_charset_font
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    if probe.bengali_mono_font.is_some() {
                        String::new()
                    } else {
                        linux_fc_match_family("monospace:charset=09ac")
                    }
                });
            let sans_cs = probe
                .bengali_sans_charset_font
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    if probe.bengali_sans_font.is_some() {
                        String::new()
                    } else {
                        linux_fc_match_family("sans-serif:charset=09ac")
                    }
                });
            let serif_cs = probe
                .bengali_serif_charset_font
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    if probe.bengali_serif_font.is_some() {
                        String::new()
                    } else {
                        linux_fc_match_family("serif:charset=09ac")
                    }
                });
            let claims_bn = probe
                .freefont_claims_bengali
                .unwrap_or_else(linux_freefont_claims_bengali);
            let fc_ver = probe.fontconfig_policy_version.unwrap_or_else(|| {
                crate::font_installer::detect_linux_fontconfig_version(user_cfg_root)
            });
            let qt_plugin = probe
                .fcitx5_qt_plugin_present
                .or_else(detect_linux_fcitx5_qt_plugin);
            (
                mono_bn, sans_bn, serif_bn, mono_cs, sans_cs, serif_cs, claims_bn, fc_ver,
                qt_plugin,
            )
        } else {
            (
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                false,
                None,
                None,
            )
        };
        let conflict_culprit = [
            bengali_mono_charset_font.as_str(),
            bengali_sans_charset_font.as_str(),
            bengali_serif_charset_font.as_str(),
            bengali_mono_font.as_str(),
            bengali_sans_font.as_str(),
            bengali_serif_font.as_str(),
        ]
        .into_iter()
        .find(|f| is_broken_bengali_fallback_font(f));
        let bengali_font_conflict = conflict_culprit.is_some() || freefont_claims_bengali;
        let bengali_noto_installed = probe.bengali_noto_installed.unwrap_or_else(|| {
            crate::font_installer::detect_font(crate::font_installer::font_asset(
                crate::font_installer::FontId::BengaliSansRegular,
            ))
            .is_installed()
                && crate::font_installer::detect_font(crate::font_installer::font_asset(
                    crate::font_installer::FontId::BengaliSansBold,
                ))
                .is_installed()
        });
        let kalpurush_installed = probe.kalpurush_installed.unwrap_or_else(|| {
            crate::font_installer::detect_font(crate::font_installer::font_asset(
                crate::font_installer::FontId::Kalpurush,
            ))
            .is_installed()
        });
        let syloti_font_detected = probe
            .syloti_font_detected
            .unwrap_or_else(|| crate::font_installer::detect_syloti_font().is_installed());
        let autostart_backend = if probe.os.is_some_and(|o| o != std::env::consts::OS) {
            if is_windows {
                "Task Scheduler (probe skipped cross-OS)".to_owned()
            } else if is_macos {
                "LaunchAgent (ProcessType=Interactive, Aqua)".to_owned()
            } else {
                "XDG Autostart (StartupNotify=false, Delay=0)".to_owned()
            }
        } else {
            crate::autostart::autostart_backend_label().to_owned()
        };

        let (windows_tsf_registered, windows_input_override_active) = if is_windows {
            (
                probe
                    .windows_tsf_registered
                    .unwrap_or_else(detect_windows_tsf_clsid),
                probe
                    .windows_input_override_active
                    .unwrap_or_else(detect_windows_input_override),
            )
        } else {
            (false, false)
        };

        let macos_imk_bundle_present = if is_macos {
            probe
                .macos_imk_bundle_present
                .unwrap_or_else(|| Path::new("/Library/Input Methods/Shadhin.app").is_dir())
        } else {
            false
        };

        let (
            activation_state,
            active_tier,
            last_error_code,
            cooldown_remaining_ms,
            override_count,
            auto_activate_enabled,
            respect_secure_fields,
        ) = if let Some(diag) = probe.activation {
            (
                diag.state.as_str().to_owned(),
                diag.active_tier.map_or("none", |t| t.as_str()).to_owned(),
                diag.last_error_code.as_str().to_owned(),
                diag.cooldown_remaining_ms,
                diag.override_count,
                diag.auto_activate,
                diag.respect_secure_fields,
            )
        } else {
            let inferred_tier = if is_windows {
                if windows_tsf_registered {
                    "tier1_primary"
                } else {
                    "tier4_degraded"
                }
            } else if is_macos {
                if macos_imk_bundle_present {
                    "tier1_primary"
                } else {
                    "tier4_degraded"
                }
            } else if is_linux {
                if is_flatpak || is_snap {
                    "tier3_fallback"
                } else if ibus_running || fcitx5_running || !wayland_display.is_empty() {
                    "tier1_primary"
                } else {
                    "tier4_degraded"
                }
            } else {
                "tier4_degraded"
            };
            (
                if cfg_report.config.activation.auto_activate {
                    "idle"
                } else {
                    "manual_override"
                }
                .to_owned(),
                inferred_tier.to_owned(),
                if cfg_report.corrupt_preserved {
                    "config_corrupted"
                } else {
                    "none"
                }
                .to_owned(),
                0,
                cfg_report.config.activation.app_overrides.len(),
                cfg_report.config.activation.auto_activate,
                cfg_report.config.activation.respect_secure_fields,
            )
        };

        let mut score: u8 = 100;
        let mut notes = Vec::new();

        if embedded_dict_words == 0 {
            score = score.saturating_sub(25);
            notes.push("Embedded FST dictionary reports 0 entries.".to_owned());
        }
        if cfg_report.recovered_from_backup {
            score = score.saturating_sub(10);
            notes.push(
                "Recovered settings.ini from settings.ini.bak (original saved as settings.ini.corrupt)."
                    .to_owned(),
            );
        } else if cfg_report.corrupt_preserved {
            score = score.saturating_sub(15);
            notes.push(
                "settings.ini was corrupt (saved as settings.ini.corrupt); using safe defaults."
                    .to_owned(),
            );
        } else if !settings_ini_present {
            score = score.saturating_sub(5);
            notes.push("settings.ini not yet created (using clean built-in defaults).".to_owned());
        }
        if !auto_activate_enabled {
            notes.push(
                "Auto-activation disabled by user (activation.auto_activate=false).".to_owned(),
            );
        }
        if is_windows && !windows_tsf_registered {
            score = score.saturating_sub(30);
            notes.push(
                "Windows TSF COM CLSID not registered; run install-tsf.ps1 as Administrator."
                    .to_owned(),
            );
        }
        if is_macos && !macos_imk_bundle_present {
            score = score.saturating_sub(30);
            notes.push(
                "macOS InputMethodKit bundle missing at /Library/Input Methods/Shadhin.app."
                    .to_owned(),
            );
        }
        if is_linux {
            if is_flatpak || is_snap {
                notes.push(
                    "Running inside Linux sandbox (Flatpak/Snap): Tier 3 portal-safe mode active."
                        .to_owned(),
                );
            }
            if !ibus_running && !fcitx5_running && session_type.eq_ignore_ascii_case("x11") {
                score = score.saturating_sub(25);
                notes.push(
                    "Neither ibus-daemon nor fcitx5 is running under X11; run shadhin-enable-input."
                        .to_owned(),
                );
            }
            if gtk_im_module.is_empty() && qt_im_module.is_empty() && wayland_display.is_empty() {
                score = score.saturating_sub(10);
                notes.push(
                    "GTK_IM_MODULE / QT_IM_MODULE are unset in current environment.".to_owned(),
                );
            }
            if !bengali_font_detected {
                score = score.saturating_sub(15);
                notes.push(
                    "No Bengali font detected via fc-list; install Noto Sans Bengali.".to_owned(),
                );
            }
            if bengali_font_conflict {
                score = score.saturating_sub(15);
                let culprit = conflict_culprit.unwrap_or("FreeFont/Unifont");
                notes.push(format!(
                    "Incompatible fallback font ({culprit}) conflicts with Bengali shaping (e.g. রাব্বি); click Settings -> Fonts -> Repair All (installs v3 99-shadhin-bengali.conf + global fc-cache -f)."
                ));
            }
            if fontconfig_policy_version
                .is_some_and(|v| v < crate::font_installer::LINUX_FONTCONFIG_VERSION)
            {
                score = score.saturating_sub(10);
                notes.push(format!(
                    "Outdated 99-shadhin-bengali.conf detected (v{}); run Settings -> Fonts -> Repair All to upgrade to locale-independent v3.",
                    fontconfig_policy_version.unwrap_or(1)
                ));
            }
            let de_lower = desktop_env.to_ascii_lowercase();
            let is_qt_de = de_lower.contains("dde")
                || de_lower.contains("deepin")
                || de_lower.contains("kde")
                || de_lower.contains("lxqt");
            if fcitx5_running && is_qt_de {
                if fcitx5_qt_plugin_present == Some(false) {
                    score = score.saturating_sub(10);
                    notes.push(
                        "Fcitx5 Qt platform plugin missing; install fcitx5-frontend-qt5/qt6 (Debian/Deepin) or fcitx5-qt5/qt6 (Fedora/openSUSE)."
                            .to_owned(),
                    );
                } else {
                    notes.push(
                        "Qt/Deepin tip: auto plain preedit is active for Qt/DTK editors; set linux_preedit_mode=panel in settings.ini (or SHADHIN_FCITX5_EXTERNAL_PREEDIT=1) if an app still breaks underlined preedit."
                            .to_owned(),
                    );
                }
            }
        }
        if !syloti_font_detected && cfg_report.config.enabled_sylheti_phonetic {
            score = score.saturating_sub(5);
            notes.push(
                "Noto Sans Syloti Nagri font not detected; install it from Shadhin Settings for Sylheti Nagri.".to_owned(),
            );
        }
        if notes.is_empty() {
            notes.push("All checked subsystems look healthy.".to_owned());
        }

        Self {
            schema_version: 2,
            os,
            arch,
            version: env!("CARGO_PKG_VERSION").to_owned(),
            config_dir: config_dir.display().to_string(),
            config_schema_version: cfg_report.schema_version_read,
            config_recovered_from_backup: cfg_report.recovered_from_backup,
            config_corrupt_preserved: cfg_report.corrupt_preserved,
            settings_ini_present,
            user_dict_present,
            embedded_dict_words,
            voice_models_dir_present,
            session_type,
            desktop_env,
            wayland_display,
            x11_display,
            is_flatpak,
            is_snap,
            gtk_im_module,
            qt_im_module,
            xmodifiers,
            ibus_running,
            fcitx5_running,
            bengali_font_detected,
            bengali_mono_font,
            bengali_sans_font,
            bengali_serif_font,
            bengali_font_conflict,
            freefont_claims_bengali,
            fontconfig_policy_version,
            fcitx5_qt_plugin_present,
            bengali_noto_installed,
            kalpurush_installed,
            syloti_font_detected,
            autostart_backend,
            windows_tsf_registered,
            windows_input_override_active,
            macos_imk_bundle_present,
            auto_activate_enabled,
            respect_secure_fields,
            activation_state,
            active_tier,
            last_error_code,
            cooldown_remaining_ms,
            override_count,
            overall_score: score,
            notes,
        }
    }

    /// Renders a compact human-readable diagnostics card.
    pub fn to_summary(&self) -> String {
        let mut out = format!(
            "Shadhin Doctor v{} ({}/{}) — Health {}/100\n\
             Config Dir : {} (schema=v{}, settings.ini={}, recovered_bak={}, user_dict.fst={}, voice-models={})\n\
             Activation : state={} tier={} last_err={} cooldown_ms={} auto={} secure_guard={} overrides={}\n\
             Autostart  : {}\n\
             FST Dict   : {} entries\n",
            self.version,
            self.os,
            self.arch,
            self.overall_score,
            self.config_dir,
            self.config_schema_version,
            self.settings_ini_present,
            self.config_recovered_from_backup,
            self.user_dict_present,
            self.voice_models_dir_present,
            self.activation_state,
            self.active_tier,
            self.last_error_code,
            self.cooldown_remaining_ms,
            self.auto_activate_enabled,
            self.respect_secure_fields,
            self.override_count,
            self.autostart_backend,
            self.embedded_dict_words,
        );
        if self.os == "linux" {
            out.push_str(&format!(
                "Linux IME  : session='{}' de='{}' wayland='{}' display='{}' flatpak={} snap={} gtk='{}' qt='{}' xmod='{}' ibus={} fcitx5={} bn_font={} bn_mono='{}' bn_sans='{}' bn_serif='{}' freefont_conflict={} freefont_claims_bn={} fc_policy={:?} fcitx5_qt_plugin={:?} noto_bn={} kalpurush={} syloti={}\n",
                self.session_type,
                self.desktop_env,
                self.wayland_display,
                self.x11_display,
                self.is_flatpak,
                self.is_snap,
                self.gtk_im_module,
                self.qt_im_module,
                self.xmodifiers,
                self.ibus_running,
                self.fcitx5_running,
                self.bengali_font_detected,
                self.bengali_mono_font,
                self.bengali_sans_font,
                self.bengali_serif_font,
                self.bengali_font_conflict,
                self.freefont_claims_bengali,
                self.fontconfig_policy_version,
                self.fcitx5_qt_plugin_present,
                self.bengali_noto_installed,
                self.kalpurush_installed,
                self.syloti_font_detected,
            ));
        } else if self.os == "windows" {
            out.push_str(&format!(
                "Windows TSF: clsid_registered={} input_override_active={}\n",
                self.windows_tsf_registered, self.windows_input_override_active,
            ));
        } else if self.os == "macos" {
            out.push_str(&format!(
                "macOS IMK  : bundle_present={}\n",
                self.macos_imk_bundle_present,
            ));
        }
        for note in &self.notes {
            out.push_str(&format!("  - {note}\n"));
        }
        out
    }

    /// Serializes diagnostics into formatted JSON without pulling extra dependencies.
    pub fn to_json_pretty(&self) -> String {
        let notes_json: Vec<String> = self
            .notes
            .iter()
            .map(|n| format!("    \"{}\"", json_escape(n)))
            .collect();
        format!(
            "{{\n  \"schema_version\": {},\n  \"version\": \"{}\",\n  \"os\": \"{}\",\n  \"arch\": \"{}\",\n  \"overall_score\": {},\n  \"config_dir\": \"{}\",\n  \"config_schema_version\": {},\n  \"config_recovered_from_backup\": {},\n  \"config_corrupt_preserved\": {},\n  \"settings_ini_present\": {},\n  \"user_dict_present\": {},\n  \"embedded_dict_words\": {},\n  \"voice_models_dir_present\": {},\n  \"session_type\": \"{}\",\n  \"desktop_env\": \"{}\",\n  \"wayland_display\": \"{}\",\n  \"x11_display\": \"{}\",\n  \"is_flatpak\": {},\n  \"is_snap\": {},\n  \"gtk_im_module\": \"{}\",\n  \"qt_im_module\": \"{}\",\n  \"xmodifiers\": \"{}\",\n  \"ibus_running\": {},\n  \"fcitx5_running\": {},\n  \"bengali_font_detected\": {},\n  \"bengali_mono_font\": \"{}\",\n  \"bengali_sans_font\": \"{}\",\n  \"bengali_serif_font\": \"{}\",\n  \"bengali_font_conflict\": {},\n  \"freefont_claims_bengali\": {},\n  \"fontconfig_policy_version\": {},\n  \"fcitx5_qt_plugin_present\": {},\n  \"bengali_noto_installed\": {},\n  \"kalpurush_installed\": {},\n  \"syloti_font_detected\": {},\n  \"autostart_backend\": \"{}\",\n  \"windows_tsf_registered\": {},\n  \"windows_input_override_active\": {},\n  \"macos_imk_bundle_present\": {},\n  \"auto_activate_enabled\": {},\n  \"respect_secure_fields\": {},\n  \"activation_state\": \"{}\",\n  \"active_tier\": \"{}\",\n  \"last_error_code\": \"{}\",\n  \"cooldown_remaining_ms\": {},\n  \"override_count\": {},\n  \"notes\": [\n{}\n  ]\n}}\n",
            self.schema_version,
            json_escape(&self.version),
            json_escape(&self.os),
            json_escape(&self.arch),
            self.overall_score,
            json_escape(&self.config_dir),
            self.config_schema_version,
            self.config_recovered_from_backup,
            self.config_corrupt_preserved,
            self.settings_ini_present,
            self.user_dict_present,
            self.embedded_dict_words,
            self.voice_models_dir_present,
            json_escape(&self.session_type),
            json_escape(&self.desktop_env),
            json_escape(&self.wayland_display),
            json_escape(&self.x11_display),
            self.is_flatpak,
            self.is_snap,
            json_escape(&self.gtk_im_module),
            json_escape(&self.qt_im_module),
            json_escape(&self.xmodifiers),
            self.ibus_running,
            self.fcitx5_running,
            self.bengali_font_detected,
            json_escape(&self.bengali_mono_font),
            json_escape(&self.bengali_sans_font),
            json_escape(&self.bengali_serif_font),
            self.bengali_font_conflict,
            self.freefont_claims_bengali,
            self.fontconfig_policy_version
                .map_or_else(|| "null".to_owned(), |v| v.to_string()),
            self.fcitx5_qt_plugin_present
                .map_or_else(|| "null".to_owned(), |b| b.to_string()),
            self.bengali_noto_installed,
            self.kalpurush_installed,
            self.syloti_font_detected,
            json_escape(&self.autostart_backend),
            self.windows_tsf_registered,
            self.windows_input_override_active,
            self.macos_imk_bundle_present,
            self.auto_activate_enabled,
            self.respect_secure_fields,
            json_escape(&self.activation_state),
            json_escape(&self.active_tier),
            json_escape(&self.last_error_code),
            self.cooldown_remaining_ms,
            self.override_count,
            notes_json.join(",\n")
        )
    }
}

fn json_escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// Runs a short diagnostic subprocess with a strict wall-clock timeout so wedged OS caches
/// (`fc-list`, `pgrep`, `reg query`) can never hang `shadhin doctor --json`.
fn run_cmd_with_timeout(program: &str, args: &[&str], timeout: Duration) -> Option<(bool, String)> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().ok()?;
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut buf = String::new();
                if let Some(stdout) = child.stdout.take() {
                    use std::io::Read;
                    let _ = stdout.take(16 * 1024).read_to_string(&mut buf);
                }
                return Some((status.success(), buf));
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            Err(_) => return None,
        }
    }
}

fn process_running(name: &str) -> bool {
    run_cmd_with_timeout("pgrep", &["-x", name], PROBE_TIMEOUT).is_some_and(|(ok, _)| ok)
}

fn linux_has_bengali_font() -> bool {
    let Some((ok, stdout)) = run_cmd_with_timeout("fc-list", &[":lang=bn"], PROBE_TIMEOUT) else {
        return true;
    };
    if !ok {
        return true;
    }
    !stdout.trim().is_empty()
}

fn linux_fc_match_family(pattern: &str) -> String {
    let Some((ok, stdout)) =
        run_cmd_with_timeout("fc-match", &["--format=%{family}", pattern], PROBE_TIMEOUT)
    else {
        return String::new();
    };
    if !ok {
        return String::new();
    }
    stdout
        .lines()
        .next()
        .unwrap_or("")
        .split(',')
        .next()
        .unwrap_or("")
        .trim()
        .to_owned()
}

fn is_broken_bengali_fallback_font(family: &str) -> bool {
    matches!(
        family.trim().to_ascii_lowercase().as_str(),
        "freesans"
            | "freemono"
            | "freeserif"
            | "unifont"
            | "unifont jp"
            | "unifont upper"
            | "droid sans fallback"
            | "droid sans fallback full"
            | "code2000"
    )
}

fn linux_freefont_claims_bengali() -> bool {
    let Some((ok, stdout)) =
        run_cmd_with_timeout("fc-list", &[":charset=09ac", "family"], PROBE_TIMEOUT)
    else {
        return false;
    };
    if !ok {
        return false;
    }
    stdout
        .lines()
        .flat_map(|line| line.split(','))
        .any(is_broken_bengali_fallback_font)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn detect_linux_fcitx5_qt_plugin() -> Option<bool> {
    const PLUGIN_NAME: &str = "libfcitx5platforminputcontextplugin.so";
    let roots = ["/usr/lib", "/usr/lib64"];
    let mut saw_qt_dir = false;
    for root in roots {
        let root_path = Path::new(root);
        let Ok(entries) = std::fs::read_dir(root_path) else {
            continue;
        };
        let mut candidates = vec![root_path.to_path_buf()];
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.contains("linux-gnu") || name.contains("linux-musl") {
                    candidates.push(p);
                }
            }
        }
        for base in candidates {
            for qt in ["qt5", "qt6"] {
                let pdir = base.join(qt).join("plugins").join("platforminputcontexts");
                if pdir.is_dir() {
                    saw_qt_dir = true;
                    if pdir.join(PLUGIN_NAME).is_file() {
                        return Some(true);
                    }
                }
            }
        }
    }
    saw_qt_dir.then_some(false)
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
fn detect_linux_fcitx5_qt_plugin() -> Option<bool> {
    None
}

#[cfg(target_os = "windows")]
fn detect_windows_tsf_clsid() -> bool {
    run_cmd_with_timeout(
        "reg",
        &[
            "query",
            r"HKLM\SOFTWARE\Classes\CLSID\{A3B7E840-6D4B-4E91-9A2D-5F1B0C8D4E10}",
        ],
        PROBE_TIMEOUT,
    )
    .is_some_and(|(ok, _)| ok)
}

#[cfg(not(target_os = "windows"))]
fn detect_windows_tsf_clsid() -> bool {
    false
}

#[cfg(target_os = "windows")]
fn detect_windows_input_override() -> bool {
    run_cmd_with_timeout(
        "reg",
        &[
            "query",
            r"HKCU\Control Panel\International\User Profile",
            "/v",
            "InputMethodOverride",
        ],
        PROBE_TIMEOUT,
    )
    .is_some_and(|(ok, out)| {
        ok && out
            .to_ascii_lowercase()
            .contains("a3b7e840-6d4b-4e91-9a2d-5f1b0c8d4e10")
    })
}

#[cfg(not(target_os = "windows"))]
fn detect_windows_input_override() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use bangla_core::{ActivationErrorCode, ActivationState, ActivationTier};

    #[test]
    fn doctor_flags_missing_x11_ime_and_font_deterministically() {
        let dir = std::env::temp_dir().join("shadhin_doctor_unit_missing");
        let _ = std::fs::remove_dir_all(&dir);
        let mut vars = BTreeMap::new();
        vars.insert("XDG_SESSION_TYPE", "x11");
        let probe = DoctorEnvProbe {
            os: Some("linux"),
            arch: Some("x86_64"),
            env_vars: vars,
            ibus_running: Some(false),
            fcitx5_running: Some(false),
            bengali_font_detected: Some(false),
            is_flatpak: Some(false),
            is_snap: Some(false),
            ..DoctorEnvProbe::default()
        };
        let rep = ShadhinDoctorReport::collect_with_probe(&dir, &probe);
        assert!(rep.overall_score <= 50);
        assert!(rep.notes.iter().any(|n| n.contains("ibus-daemon")));
        assert!(rep.notes.iter().any(|n| n.contains("Noto Sans Bengali")));
        assert_eq!(rep.active_tier, "tier4_degraded");
        assert!(rep.to_json_pretty().contains("\"schema_version\": 2"));
    }

    #[test]
    fn doctor_reports_healthy_wayland_fcitx5_and_activation_telemetry() {
        let dir = std::env::temp_dir().join(format!("shadhin_doctor_ok_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("settings.ini"), "layout=phonetic\n");
        let mut vars = BTreeMap::new();
        vars.insert("XDG_SESSION_TYPE", "wayland");
        vars.insert("WAYLAND_DISPLAY", "wayland-0");
        vars.insert("GTK_IM_MODULE", "fcitx");
        vars.insert("QT_IM_MODULE", "fcitx");
        vars.insert("XMODIFIERS", "@im=fcitx");
        let probe = DoctorEnvProbe {
            os: Some("linux"),
            arch: Some("x86_64"),
            env_vars: vars,
            ibus_running: Some(false),
            fcitx5_running: Some(true),
            bengali_font_detected: Some(true),
            bengali_mono_font: Some("Noto Sans Bengali"),
            bengali_sans_font: Some("Noto Sans Bengali"),
            bengali_serif_font: Some("Noto Serif Bengali"),
            freefont_claims_bengali: Some(false),
            fontconfig_policy_version: Some(Some(3)),
            fcitx5_qt_plugin_present: Some(true),
            is_flatpak: Some(false),
            is_snap: Some(false),
            activation: Some(ActivationDiagnostic {
                state: ActivationState::Active(ActivationTier::Tier1Primary),
                active_tier: Some(ActivationTier::Tier1Primary),
                last_error_code: ActivationErrorCode::None,
                focus_epoch: 7,
                cooldown_remaining_ms: 0,
                consecutive_failures: 0,
                override_count: 1,
                auto_activate: true,
                respect_secure_fields: true,
            }),
            ..DoctorEnvProbe::default()
        };
        let rep = ShadhinDoctorReport::collect_with_probe(&dir, &probe);
        assert_eq!(rep.overall_score, 100);
        assert_eq!(rep.activation_state, "active");
        assert_eq!(rep.active_tier, "tier1_primary");
        assert_eq!(rep.override_count, 1);
        assert!(rep.to_summary().contains("Health 100/100"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn doctor_reports_flatpak_sandbox_as_tier3_fallback() {
        let dir = std::env::temp_dir().join(format!("shadhin_doctor_fp_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("settings.ini"), "layout=phonetic\n");
        let mut vars = BTreeMap::new();
        vars.insert("XDG_SESSION_TYPE", "wayland");
        vars.insert("WAYLAND_DISPLAY", "wayland-0");
        let probe = DoctorEnvProbe {
            os: Some("linux"),
            arch: Some("x86_64"),
            env_vars: vars,
            is_flatpak: Some(true),
            is_snap: Some(false),
            bengali_font_detected: Some(true),
            bengali_mono_font: Some("Noto Sans Bengali"),
            bengali_sans_font: Some("Noto Sans Bengali"),
            bengali_serif_font: Some("Noto Serif Bengali"),
            freefont_claims_bengali: Some(false),
            fontconfig_policy_version: Some(Some(2)),
            ..DoctorEnvProbe::default()
        };
        let rep = ShadhinDoctorReport::collect_with_probe(&dir, &probe);
        assert!(rep.is_flatpak);
        assert_eq!(rep.active_tier, "tier3_fallback");
        assert!(!rep.bengali_font_conflict);
        assert!(rep.notes.iter().any(|n| n.contains("Flatpak/Snap")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn doctor_flags_freefont_conflict_on_deepin_monospace() {
        let dir = std::env::temp_dir().join(format!("shadhin_doctor_ff_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("settings.ini"), "layout=phonetic\n");
        let mut vars = BTreeMap::new();
        vars.insert("XDG_SESSION_TYPE", "x11");
        vars.insert("XDG_CURRENT_DESKTOP", "Deepin");
        vars.insert("QT_IM_MODULE", "fcitx");
        let probe = DoctorEnvProbe {
            os: Some("linux"),
            arch: Some("x86_64"),
            env_vars: vars,
            fcitx5_running: Some(true),
            bengali_font_detected: Some(true),
            bengali_mono_font: Some("FreeMono"),
            bengali_sans_font: Some("Noto Sans Bengali"),
            bengali_serif_font: Some("Noto Serif Bengali"),
            freefont_claims_bengali: Some(true),
            fontconfig_policy_version: Some(Some(1)),
            fcitx5_qt_plugin_present: Some(false),
            is_flatpak: Some(false),
            is_snap: Some(false),
            ..DoctorEnvProbe::default()
        };
        let rep = ShadhinDoctorReport::collect_with_probe(&dir, &probe);
        assert!(rep.bengali_font_conflict);
        assert_eq!(rep.bengali_mono_font, "FreeMono");
        assert!(rep.overall_score <= 75);
        assert!(rep.notes.iter().any(|n| n.contains("FreeMono")));
        assert!(
            rep.notes
                .iter()
                .any(|n| n.contains("Outdated 99-shadhin-bengali.conf"))
        );
        assert!(rep.notes.iter().any(|n| n.contains("fcitx5-frontend-qt5")));
        assert!(
            rep.notes
                .iter()
                .any(|n| n.contains("Settings -> Fonts -> Repair All"))
        );
        assert!(
            rep.to_json_pretty()
                .contains("\"bengali_font_conflict\": true")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn doctor_catches_en_us_charset_freefont_even_when_lang_bn_is_clean() {
        let dir =
            std::env::temp_dir().join(format!("shadhin_doctor_enus_ff_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("settings.ini"), "layout=phonetic\n");
        let mut vars = BTreeMap::new();
        vars.insert("XDG_SESSION_TYPE", "wayland");
        vars.insert("WAYLAND_DISPLAY", "wayland-0");
        vars.insert("XDG_CURRENT_DESKTOP", "KDE");
        let probe = DoctorEnvProbe {
            os: Some("linux"),
            arch: Some("x86_64"),
            env_vars: vars,
            fcitx5_running: Some(true),
            bengali_font_detected: Some(true),
            bengali_mono_font: Some("Noto Sans Bengali"),
            bengali_sans_font: Some("Noto Sans Bengali"),
            bengali_serif_font: Some("Noto Serif Bengali"),
            bengali_mono_charset_font: Some("FreeMono"),
            bengali_sans_charset_font: Some("Noto Sans Bengali"),
            bengali_serif_charset_font: Some("Noto Serif Bengali"),
            freefont_claims_bengali: Some(false),
            fontconfig_policy_version: Some(Some(3)),
            fcitx5_qt_plugin_present: Some(true),
            is_flatpak: Some(false),
            is_snap: Some(false),
            ..DoctorEnvProbe::default()
        };
        let rep = ShadhinDoctorReport::collect_with_probe(&dir, &probe);
        assert!(rep.bengali_font_conflict);
        assert!(rep.notes.iter().any(|n| n.contains("FreeMono")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn doctor_flags_unifont_and_droid_fallback_for_bengali() {
        assert!(is_broken_bengali_fallback_font("Unifont"));
        assert!(is_broken_bengali_fallback_font("Unifont Upper"));
        assert!(is_broken_bengali_fallback_font("Droid Sans Fallback"));
        assert!(is_broken_bengali_fallback_font("Code2000"));
        assert!(!is_broken_bengali_fallback_font("Noto Sans Bengali"));
        assert!(!is_broken_bengali_fallback_font("Kalpurush"));

        let dir =
            std::env::temp_dir().join(format!("shadhin_doctor_unifont_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("settings.ini"), "layout=phonetic\n");
        let mut vars = BTreeMap::new();
        vars.insert("XDG_SESSION_TYPE", "wayland");
        vars.insert("WAYLAND_DISPLAY", "wayland-0");
        let probe = DoctorEnvProbe {
            os: Some("linux"),
            arch: Some("x86_64"),
            env_vars: vars,
            fcitx5_running: Some(true),
            bengali_font_detected: Some(true),
            bengali_mono_font: Some("Noto Sans Bengali"),
            bengali_sans_font: Some("Noto Sans Bengali"),
            bengali_serif_font: Some("Noto Serif Bengali"),
            bengali_mono_charset_font: Some("Unifont"),
            freefont_claims_bengali: Some(false),
            fontconfig_policy_version: Some(Some(3)),
            fcitx5_qt_plugin_present: Some(true),
            is_flatpak: Some(false),
            is_snap: Some(false),
            ..DoctorEnvProbe::default()
        };
        let rep = ShadhinDoctorReport::collect_with_probe(&dir, &probe);
        assert!(rep.bengali_font_conflict);
        assert!(rep.notes.iter().any(|n| n.contains("Unifont")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

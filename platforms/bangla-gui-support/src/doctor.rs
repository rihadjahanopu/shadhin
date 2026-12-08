use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use bangla_core::{Dict, default_config_dir};

/// Cross-platform system diagnostic snapshot inspired by structured `SystemReport`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShadhinDoctorReport {
    pub schema_version: u32,
    pub os: String,
    pub arch: String,
    pub version: String,
    pub config_dir: String,
    pub settings_ini_present: bool,
    pub user_dict_present: bool,
    pub embedded_dict_words: usize,
    pub voice_models_dir_present: bool,
    pub session_type: String,
    pub gtk_im_module: String,
    pub qt_im_module: String,
    pub xmodifiers: String,
    pub ibus_running: bool,
    pub fcitx5_running: bool,
    pub bengali_font_detected: bool,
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
}

impl ShadhinDoctorReport {
    /// Collects live diagnostics from the active host environment.
    pub fn collect(config_dir: Option<&Path>) -> Self {
        let resolved_dir: PathBuf = config_dir
            .map(Path::to_path_buf)
            .or_else(default_config_dir)
            .unwrap_or_else(|| PathBuf::from("."));

        let session = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
        let gtk = std::env::var("GTK_IM_MODULE").unwrap_or_default();
        let qt = std::env::var("QT_IM_MODULE").unwrap_or_default();
        let xmod = std::env::var("XMODIFIERS").unwrap_or_default();
        let mut vars = BTreeMap::new();
        vars.insert("XDG_SESSION_TYPE", session.as_str());
        vars.insert("GTK_IM_MODULE", gtk.as_str());
        vars.insert("QT_IM_MODULE", qt.as_str());
        vars.insert("XMODIFIERS", xmod.as_str());

        let probe = DoctorEnvProbe {
            os: Some(std::env::consts::OS),
            arch: Some(std::env::consts::ARCH),
            env_vars: vars,
            ibus_running: None,
            fcitx5_running: None,
            bengali_font_detected: None,
        };
        Self::collect_with_probe(&resolved_dir, &probe)
    }

    /// Deterministic diagnostic collector used by both host detection and unit tests.
    pub fn collect_with_probe(config_dir: &Path, probe: &DoctorEnvProbe<'_>) -> Self {
        let os = probe.os.unwrap_or(std::env::consts::OS).to_owned();
        let arch = probe.arch.unwrap_or(std::env::consts::ARCH).to_owned();
        let settings_ini_present = config_dir.join("settings.ini").is_file();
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
        let gtk_im_module = get_env("GTK_IM_MODULE");
        let qt_im_module = get_env("QT_IM_MODULE");
        let xmodifiers = get_env("XMODIFIERS");

        let is_linux = os == "linux";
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

        let mut score: u8 = 100;
        let mut notes = Vec::new();

        if embedded_dict_words == 0 {
            score = score.saturating_sub(25);
            notes.push("Embedded FST dictionary reports 0 entries.".to_owned());
        }
        if !settings_ini_present {
            score = score.saturating_sub(5);
            notes.push("settings.ini not yet created (using clean built-in defaults).".to_owned());
        }
        if is_linux {
            if !ibus_running && !fcitx5_running && session_type.eq_ignore_ascii_case("x11") {
                score = score.saturating_sub(25);
                notes.push(
                    "Neither ibus-daemon nor fcitx5 is running under X11; run shadhin-enable-input."
                        .to_owned(),
                );
            }
            if gtk_im_module.is_empty() && qt_im_module.is_empty() {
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
        }
        if notes.is_empty() {
            notes.push("All checked subsystems look healthy.".to_owned());
        }

        Self {
            schema_version: 1,
            os,
            arch,
            version: env!("CARGO_PKG_VERSION").to_owned(),
            config_dir: config_dir.display().to_string(),
            settings_ini_present,
            user_dict_present,
            embedded_dict_words,
            voice_models_dir_present,
            session_type,
            gtk_im_module,
            qt_im_module,
            xmodifiers,
            ibus_running,
            fcitx5_running,
            bengali_font_detected,
            overall_score: score,
            notes,
        }
    }

    /// Renders a compact human-readable diagnostics card.
    pub fn to_summary(&self) -> String {
        let mut out = format!(
            "Shadhin Doctor v{} ({}/{}) — Health {}/100\n\
             Config Dir : {} (settings.ini={}, user_dict.fst={}, voice-models={})\n\
             FST Dict   : {} entries\n",
            self.version,
            self.os,
            self.arch,
            self.overall_score,
            self.config_dir,
            self.settings_ini_present,
            self.user_dict_present,
            self.voice_models_dir_present,
            self.embedded_dict_words,
        );
        if self.os == "linux" {
            out.push_str(&format!(
                "Linux IME  : session='{}' gtk='{}' qt='{}' xmod='{}' ibus={} fcitx5={} bn_font={}\n",
                self.session_type,
                self.gtk_im_module,
                self.qt_im_module,
                self.xmodifiers,
                self.ibus_running,
                self.fcitx5_running,
                self.bengali_font_detected,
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
            "{{\n  \"schema_version\": {},\n  \"version\": \"{}\",\n  \"os\": \"{}\",\n  \"arch\": \"{}\",\n  \"overall_score\": {},\n  \"config_dir\": \"{}\",\n  \"settings_ini_present\": {},\n  \"user_dict_present\": {},\n  \"embedded_dict_words\": {},\n  \"voice_models_dir_present\": {},\n  \"session_type\": \"{}\",\n  \"gtk_im_module\": \"{}\",\n  \"qt_im_module\": \"{}\",\n  \"xmodifiers\": \"{}\",\n  \"ibus_running\": {},\n  \"fcitx5_running\": {},\n  \"bengali_font_detected\": {},\n  \"notes\": [\n{}\n  ]\n}}\n",
            self.schema_version,
            json_escape(&self.version),
            json_escape(&self.os),
            json_escape(&self.arch),
            self.overall_score,
            json_escape(&self.config_dir),
            self.settings_ini_present,
            self.user_dict_present,
            self.embedded_dict_words,
            self.voice_models_dir_present,
            json_escape(&self.session_type),
            json_escape(&self.gtk_im_module),
            json_escape(&self.qt_im_module),
            json_escape(&self.xmodifiers),
            self.ibus_running,
            self.fcitx5_running,
            self.bengali_font_detected,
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

fn process_running(name: &str) -> bool {
    Command::new("pgrep")
        .arg("-x")
        .arg(name)
        .output()
        .is_ok_and(|out| out.status.success())
}

fn linux_has_bengali_font() -> bool {
    let Ok(out) = Command::new("fc-list").arg(":lang=bn").output() else {
        return true;
    };
    if !out.status.success() {
        return true;
    }
    !String::from_utf8_lossy(&out.stdout).trim().is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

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
        };
        let rep = ShadhinDoctorReport::collect_with_probe(&dir, &probe);
        assert!(rep.overall_score <= 50);
        assert!(rep.notes.iter().any(|n| n.contains("ibus-daemon")));
        assert!(rep.notes.iter().any(|n| n.contains("Noto Sans Bengali")));
        assert!(rep.to_json_pretty().contains("\"schema_version\": 1"));
    }

    #[test]
    fn doctor_reports_healthy_wayland_fcitx5_environment() {
        let dir = std::env::temp_dir().join(format!("shadhin_doctor_ok_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("settings.ini"), "layout=phonetic\n");
        let mut vars = BTreeMap::new();
        vars.insert("XDG_SESSION_TYPE", "wayland");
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
        };
        let rep = ShadhinDoctorReport::collect_with_probe(&dir, &probe);
        assert_eq!(rep.overall_score, 100);
        assert!(rep.to_summary().contains("Health 100/100"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

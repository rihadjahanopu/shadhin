use std::fs;
use std::path::{Path, PathBuf};

/// Generates XDG autostart `.desktop` content for Linux desktops.
pub fn generate_xdg_desktop_entry(exe_path: &Path) -> String {
    let escaped = exe_path.display();
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Shadhin\n\
         Comment=Offline Bengali Input Method & Voice Engine\n\
         Exec=\"{escaped}\" --tray\n\
         Icon=shadhin\n\
         Terminal=false\n\
         Categories=Utility;Settings;\n\
         StartupWMClass=shadhin\n\
         X-GNOME-Autostart-enabled=true\n"
    )
}

/// Generates macOS per-user `LaunchAgents` plist content.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn generate_launch_agent_plist(exe_path: &Path) -> String {
    let escaped = exe_path
        .to_string_lossy()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
           <key>Label</key>\n\
           <string>dev.shadhin.inputmethod.gui</string>\n\
           <key>ProgramArguments</key>\n\
           <array>\n\
             <string>{escaped}</string>\n\
             <string>--tray</string>\n\
           </array>\n\
           <key>RunAtLoad</key>\n\
           <true/>\n\
         </dict>\n\
         </plist>\n"
    )
}

/// Enables or disables OS-native per-user startup registration without elevation.
pub fn apply_run_at_startup(enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    apply_run_at_startup_for_exe(&exe, enabled)
}

pub fn apply_run_at_startup_for_exe(exe_path: &Path, enabled: bool) -> Result<(), String> {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let autostart_dir = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .ok_or_else(|| "Unable to determine XDG autostart directory".to_owned())?
            .join("autostart");
        // Clean legacy `bangla-ime.desktop` autostart entry so only one tray host runs per user.
        let legacy_file = autostart_dir.join("bangla-ime.desktop");
        if legacy_file.exists() {
            let _ = fs::remove_file(&legacy_file);
        }
        let desktop_file = autostart_dir.join("shadhin.desktop");
        if enabled {
            fs::create_dir_all(&autostart_dir).map_err(|e| e.to_string())?;
            fs::write(&desktop_file, generate_xdg_desktop_entry(exe_path))
                .map_err(|e| e.to_string())?;
        } else if desktop_file.exists() {
            fs::remove_file(&desktop_file).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")
            .ok_or_else(|| "Unable to determine HOME for LaunchAgents".to_owned())?;
        let agents_dir = PathBuf::from(home).join("Library").join("LaunchAgents");
        let _ = fs::remove_file(agents_dir.join("dev.bangla.inputmethod.gui.plist"));
        let plist = agents_dir.join("dev.shadhin.inputmethod.gui.plist");
        if enabled {
            fs::create_dir_all(&agents_dir).map_err(|e| e.to_string())?;
            fs::write(&plist, generate_launch_agent_plist(exe_path))
                .map_err(|e| e.to_string())?;
        } else if plist.exists() {
            fs::remove_file(&plist).map_err(|e| e.to_string())?;
        }
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("reg")
            .args(["delete", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run", "/v", "BanglaIME", "/f"])
            .status();
        let exe_str = format!("\"{}\" --tray", exe_path.display());
        let status = if enabled {
            std::process::Command::new("reg")
                .args([
                    "add",
                    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                    "/v",
                    "Shadhin",
                    "/t",
                    "REG_SZ",
                    "/d",
                    &exe_str,
                    "/f",
                ])
                .status()
        } else {
            std::process::Command::new("reg")
                .args([
                    "delete",
                    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                    "/v",
                    "Shadhin",
                    "/f",
                ])
                .status()
        }
        .map_err(|e| e.to_string())?;
        if enabled && !status.success() {
            return Err(format!("Registry Run key update failed: {status}"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_autostart_manifests() {
        let exe = Path::new("/usr/bin/shadhin");
        let desktop = generate_xdg_desktop_entry(exe);
        assert!(desktop.contains("Exec=\"/usr/bin/shadhin\" --tray"));
        assert!(desktop.contains("Icon=shadhin"));
        assert!(desktop.contains("Name=Shadhin"));
        assert!(desktop.contains("X-GNOME-Autostart-enabled=true"));

        let plist = generate_launch_agent_plist(exe);
        assert!(plist.contains("<string>/usr/bin/shadhin</string>"));
        assert!(plist.contains("<string>--tray</string>"));
        assert!(plist.contains("<key>RunAtLoad</key>"));
    }
}

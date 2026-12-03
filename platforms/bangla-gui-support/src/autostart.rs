use std::fs;
use std::path::{Path, PathBuf};

/// Generates XDG autostart `.desktop` content for Linux desktops.
pub fn generate_xdg_desktop_entry(exe_path: &Path) -> String {
    let escaped = exe_path.display();
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Bangla IME Settings & Tray\n\
         Comment=Offline-first Bengali Input Method Control Center\n\
         Exec=\"{escaped}\"\n\
         Icon=input-keyboard\n\
         Terminal=false\n\
         Categories=Utility;Settings;\n\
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
           <string>dev.bangla.inputmethod.gui</string>\n\
           <key>ProgramArguments</key>\n\
           <array>\n\
             <string>{escaped}</string>\n\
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
        let desktop_file = autostart_dir.join("bangla-ime.desktop");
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
        let plist = agents_dir.join("dev.bangla.inputmethod.gui.plist");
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
        let exe_str = format!("\"{}\"", exe_path.display());
        let status = if enabled {
            std::process::Command::new("reg")
                .args([
                    "add",
                    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                    "/v",
                    "BanglaIME",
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
                    "BanglaIME",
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
        let exe = Path::new("/usr/bin/bangla-gui");
        let desktop = generate_xdg_desktop_entry(exe);
        assert!(desktop.contains("Exec=\"/usr/bin/bangla-gui\""));
        assert!(desktop.contains("X-GNOME-Autostart-enabled=true"));

        let plist = generate_launch_agent_plist(exe);
        assert!(plist.contains("<string>/usr/bin/bangla-gui</string>"));
        assert!(plist.contains("<key>RunAtLoad</key>"));
    }
}

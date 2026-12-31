#[cfg(unix)]
use std::fs;
use std::path::{Path, PathBuf};

/// Task Scheduler task name for Windows zero-delay per-user tray startup.
pub const WINDOWS_TASK_NAME: &str = "Shadhin Tray";

/// Generates XDG autostart `.desktop` content for Linux desktops.
/// Uses `StartupNotify=false` and zero-delay keys across GNOME, MATE, KDE, and LXQt
/// without blocking GNOME's `Initialization` session phase.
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
         StartupNotify=false\n\
         Categories=Utility;\n\
         StartupWMClass=shadhin\n\
         X-GNOME-Autostart-enabled=true\n\
         X-GNOME-Autostart-Delay=0\n\
         X-MATE-Autostart-Delay=0\n\
         X-KDE-autostart-phase=2\n\
         X-LXQt-Need-Tray=true\n"
    )
}

/// Generates macOS per-user `LaunchAgents` plist content with interactive login priority.
/// Deliberately omits `KeepAlive` so clicking Exit in the tray stays exited.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn generate_launch_agent_plist(exe_path: &Path) -> String {
    let escaped = escape_xml(&exe_path.to_string_lossy());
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
           <key>ProcessType</key>\n\
           <string>Interactive</string>\n\
           <key>LimitLoadToSessionType</key>\n\
           <string>Aqua</string>\n\
           <key>AbandonProcessGroup</key>\n\
           <true/>\n\
         </dict>\n\
         </plist>\n"
    )
}

/// Escapes special XML characters safely for plist and Task Scheduler XML manifests.
fn escape_xml(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Generates a per-user Windows Task Scheduler XML manifest (`AtLogOn`, `PT0S` zero delay,
/// `Priority=5` Normal, `InteractiveToken`, `LeastPrivilege`) that bypasses Explorer's
/// throttled `HKCU\...\Run` startup queue without requiring administrator rights.
pub fn generate_windows_task_xml(exe_path: &Path, user_id: &str) -> String {
    let exe_esc = escape_xml(&exe_path.to_string_lossy());
    let work_dir = exe_path
        .parent()
        .map(|p| escape_xml(&p.to_string_lossy()))
        .unwrap_or_default();
    let user_block = if user_id.trim().is_empty() {
        String::new()
    } else {
        format!("      <UserId>{}</UserId>\n", escape_xml(user_id.trim()))
    };
    let principal_user = if user_id.trim().is_empty() {
        String::new()
    } else {
        format!("      <UserId>{}</UserId>\n", escape_xml(user_id.trim()))
    };

    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\r\n\
         <Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\r\n\
           <RegistrationInfo>\r\n\
             <Description>Starts Shadhin Bengali IME tray indicator immediately at logon with zero delay.</Description>\r\n\
           </RegistrationInfo>\r\n\
           <Triggers>\r\n\
             <LogonTrigger>\r\n\
               <Enabled>true</Enabled>\r\n\
               <Delay>PT0S</Delay>\r\n\
         {user_block}\
             </LogonTrigger>\r\n\
           </Triggers>\r\n\
           <Principals>\r\n\
             <Principal id=\"Author\">\r\n\
         {principal_user}\
               <LogonType>InteractiveToken</LogonType>\r\n\
               <RunLevel>LeastPrivilege</RunLevel>\r\n\
             </Principal>\r\n\
           </Principals>\r\n\
           <Settings>\r\n\
             <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\r\n\
             <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\r\n\
             <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\r\n\
             <AllowHardTerminate>true</AllowHardTerminate>\r\n\
             <StartWhenAvailable>false</StartWhenAvailable>\r\n\
             <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>\r\n\
             <IdleSettings>\r\n\
               <StopOnIdleEnd>false</StopOnIdleEnd>\r\n\
               <RestartOnIdle>false</RestartOnIdle>\r\n\
             </IdleSettings>\r\n\
             <AllowStartOnDemand>true</AllowStartOnDemand>\r\n\
             <Enabled>true</Enabled>\r\n\
             <Hidden>false</Hidden>\r\n\
             <RunOnlyIfIdle>false</RunOnlyIfIdle>\r\n\
             <WakeToRun>false</WakeToRun>\r\n\
             <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>\r\n\
             <Priority>5</Priority>\r\n\
           </Settings>\r\n\
           <Actions Context=\"Author\">\r\n\
             <Exec>\r\n\
               <Command>{exe_esc}</Command>\r\n\
               <Arguments>--tray</Arguments>\r\n\
               <WorkingDirectory>{work_dir}</WorkingDirectory>\r\n\
             </Exec>\r\n\
           </Actions>\r\n\
         </Task>\r\n"
    )
}

/// Encodes XML text into UTF-16LE with BOM as required by `schtasks.exe /Create /XML`.
#[cfg(any(target_os = "windows", test))]
fn encode_utf16le_bom(text: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(2 + text.len() * 2);
    bytes.extend_from_slice(&[0xFF, 0xFE]);
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

#[cfg(target_os = "windows")]
fn current_windows_user_id() -> String {
    let user = std::env::var("USERNAME").unwrap_or_default();
    let domain = std::env::var("USERDOMAIN").unwrap_or_default();
    if user.is_empty() {
        String::new()
    } else if domain.is_empty() {
        user
    } else {
        format!("{domain}\\{user}")
    }
}

/// Reports the active OS autostart mechanism label for diagnostics (`shadhin --doctor`).
pub fn autostart_backend_label() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if std::process::Command::new("schtasks.exe")
            .args(["/Query", "/TN", WINDOWS_TASK_NAME])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .is_ok_and(|o| o.status.success())
        {
            return "Task Scheduler (AtLogOn, PT0S, Priority=5)";
        }
        if windows_run_key_has_shadhin() {
            return "HKCU Run (fallback)";
        }
        "Disabled"
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        "XDG Autostart (StartupNotify=false, Delay=0)"
    }
    #[cfg(target_os = "macos")]
    {
        "LaunchAgent (ProcessType=Interactive, Aqua)"
    }
}

#[cfg(target_os = "windows")]
fn windows_run_key_has_shadhin() -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
    use windows::core::PCWSTR;

    let subkey: Vec<u16> = std::ffi::OsStr::new(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let value: Vec<u16> = std::ffi::OsStr::new("Shadhin")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut size: u32 = 0;
    // SAFETY: both pointers are valid NUL-terminated UTF-16 buffers outliving the call.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
    };
    status.is_ok() && size > 0
}

/// Resolves the persistent executable path for OS startup registration (respecting AppImage).
fn resolve_autostart_exe(
    current_exe: PathBuf,
    appimage_env: Option<std::ffi::OsString>,
) -> PathBuf {
    #[cfg(all(unix, not(target_os = "macos")))]
    if let Some(appimage) = appimage_env.filter(|v| !v.is_empty()) {
        let p = PathBuf::from(appimage);
        if p.is_file() {
            return p;
        }
    }
    #[cfg(not(all(unix, not(target_os = "macos"))))]
    let _ = appimage_env;
    current_exe
}

/// Enables or disables OS-native per-user startup registration without elevation.
pub fn apply_run_at_startup(enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let persistent_exe = resolve_autostart_exe(exe, std::env::var_os("APPIMAGE"));
    apply_run_at_startup_for_exe(&persistent_exe, enabled)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn apply_xdg_autostart_in_dirs(
    autostart_dir: &Path,
    system_autostart_dirs: &[&Path],
    exe_path: &Path,
    enabled: bool,
) -> Result<(), String> {
    // Clean legacy `bangla-ime.desktop` autostart entry so only one tray host runs per user.
    let legacy_file = autostart_dir.join("bangla-ime.desktop");
    if legacy_file.exists() {
        let _ = fs::remove_file(&legacy_file);
    }
    let desktop_file = autostart_dir.join("shadhin.desktop");
    if enabled {
        fs::create_dir_all(autostart_dir).map_err(|e| e.to_string())?;
        fs::write(&desktop_file, generate_xdg_desktop_entry(exe_path))
            .map_err(|e| e.to_string())?;
    } else if system_autostart_dirs
        .iter()
        .any(|dir| dir.join("shadhin.desktop").is_file())
    {
        // Mask `/etc/xdg/autostart/shadhin.desktop` per the XDG Autostart spec when disabling
        // autostart on packaged (.deb/.rpm/Arch/--system) installs.
        fs::create_dir_all(autostart_dir).map_err(|e| e.to_string())?;
        fs::write(
            &desktop_file,
            "[Desktop Entry]\nType=Application\nName=Shadhin\nHidden=true\n",
        )
        .map_err(|e| e.to_string())?;
    } else if desktop_file.exists() {
        fs::remove_file(&desktop_file).map_err(|e| e.to_string())?;
    }
    Ok(())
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
        apply_xdg_autostart_in_dirs(
            &autostart_dir,
            &[
                Path::new("/etc/xdg/autostart"),
                Path::new("/usr/local/etc/xdg/autostart"),
            ],
            exe_path,
            enabled,
        )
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
            fs::write(&plist, generate_launch_agent_plist(exe_path)).map_err(|e| e.to_string())?;
        } else if plist.exists() {
            fs::remove_file(&plist).map_err(|e| e.to_string())?;
        }
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        use std::io::Write;
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let delete_run_keys = || {
            for val in ["BanglaIME", "Shadhin"] {
                let _ = std::process::Command::new("reg.exe")
                    .args([
                        "delete",
                        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                        "/v",
                        val,
                        "/f",
                    ])
                    .creation_flags(CREATE_NO_WINDOW)
                    .status();
            }
        };

        if enabled {
            // Tier 1: Per-user Task Scheduler `AtLogOn` fast lane (`PT0S`, `Priority=5`, zero admin).
            let user_id = current_windows_user_id();
            let xml = generate_windows_task_xml(exe_path, &user_id);
            let tmp_path =
                std::env::temp_dir().join(format!("shadhin-task-{}.xml", std::process::id()));
            let task_ok = std::fs::File::create(&tmp_path)
                .and_then(|mut f| f.write_all(&encode_utf16le_bom(&xml)))
                .is_ok()
                && {
                    let ok = std::process::Command::new("schtasks.exe")
                        .args([
                            "/Create",
                            "/TN",
                            WINDOWS_TASK_NAME,
                            "/XML",
                            &tmp_path.to_string_lossy(),
                            "/F",
                        ])
                        .creation_flags(CREATE_NO_WINDOW)
                        .status()
                        .is_ok_and(|s| s.success());
                    let _ = std::fs::remove_file(&tmp_path);
                    ok
                };

            if task_ok {
                // Remove old Run entries so Explorer never queues a duplicate launch ~70 s later.
                delete_run_keys();
                return Ok(());
            }

            // Tier 2 fallback: locked-down / GPO environments where Task Scheduler denies creation.
            let _ = std::process::Command::new("reg.exe")
                .args([
                    "delete",
                    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                    "/v",
                    "BanglaIME",
                    "/f",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .status();
            let exe_str = format!("\"{}\" --tray", exe_path.display());
            let status = std::process::Command::new("reg.exe")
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
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map_err(|e| e.to_string())?;
            if !status.success() {
                return Err(format!("Registry Run key update failed: {status}"));
            }
            Ok(())
        } else {
            let _ = std::process::Command::new("schtasks.exe")
                .args(["/Delete", "/TN", WINDOWS_TASK_NAME, "/F"])
                .creation_flags(CREATE_NO_WINDOW)
                .status();
            delete_run_keys();
            Ok(())
        }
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
        assert!(desktop.contains("StartupNotify=false"));
        assert!(desktop.contains("X-GNOME-Autostart-enabled=true"));
        assert!(desktop.contains("X-GNOME-Autostart-Delay=0"));
        assert!(desktop.contains("X-MATE-Autostart-Delay=0"));
        assert!(desktop.contains("X-KDE-autostart-phase=2"));
        assert!(desktop.contains("X-LXQt-Need-Tray=true"));
        assert!(!desktop.contains("X-GNOME-Autostart-Phase=Initialization"));

        let plist = generate_launch_agent_plist(exe);
        assert!(plist.contains("<string>/usr/bin/shadhin</string>"));
        assert!(plist.contains("<string>--tray</string>"));
        assert!(plist.contains("<key>RunAtLoad</key>"));
        assert!(plist.contains("<key>ProcessType</key>"));
        assert!(plist.contains("<string>Interactive</string>"));
        assert!(plist.contains("<key>LimitLoadToSessionType</key>"));
        assert!(plist.contains("<string>Aqua</string>"));
        assert!(plist.contains("<key>AbandonProcessGroup</key>"));
        assert!(!plist.contains("KeepAlive"));

        let win_exe = Path::new(r"C:\Program Files\Shadhin & Co\shadhin.exe");
        let xml = generate_windows_task_xml(win_exe, r"PC\user&1");
        assert!(xml.contains("encoding=\"UTF-16\""));
        assert!(xml.contains("<Delay>PT0S</Delay>"));
        assert!(xml.contains("<Priority>5</Priority>"));
        assert!(xml.contains("<LogonType>InteractiveToken</LogonType>"));
        assert!(xml.contains("<RunLevel>LeastPrivilege</RunLevel>"));
        assert!(xml.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
        assert!(xml.contains("<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>"));
        assert!(xml.contains("<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>"));
        assert!(xml.contains("Shadhin &amp; Co"));
        assert!(xml.contains("PC\\user&amp;1"));
        assert!(xml.contains("<Arguments>--tray</Arguments>"));
        assert!(!xml.contains("RestartOnFailure"));

        let utf16 = encode_utf16le_bom(xml.as_str());
        assert_eq!(&utf16[..2], &[0xFF, 0xFE]);

        let fallback = PathBuf::from("/tmp/.mount_Shadhin/usr/bin/shadhin");
        assert_eq!(resolve_autostart_exe(fallback.clone(), None), fallback);

        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let tmp =
                std::env::temp_dir().join(format!("shadhin_autostart_{}", std::process::id()));
            let user_auto = tmp.join("user-autostart");
            let sys_auto = tmp.join("etc-autostart");
            let _ = fs::create_dir_all(&sys_auto);
            fs::write(
                sys_auto.join("shadhin.desktop"),
                "[Desktop Entry]\nName=Shadhin\n",
            )
            .expect("sys");

            apply_xdg_autostart_in_dirs(&user_auto, &[sys_auto.as_path()], exe, false)
                .expect("disable overrides system autostart");
            let masked = fs::read_to_string(user_auto.join("shadhin.desktop")).expect("masked");
            assert!(masked.contains("Hidden=true"));

            apply_xdg_autostart_in_dirs(&user_auto, &[sys_auto.as_path()], exe, true)
                .expect("enable writes exec");
            let enabled_txt =
                fs::read_to_string(user_auto.join("shadhin.desktop")).expect("enabled");
            assert!(enabled_txt.contains("Exec=\"/usr/bin/shadhin\" --tray"));
            assert!(!enabled_txt.contains("Hidden=true"));

            let _ = fs::remove_dir_all(&tmp);
        }
    }
}

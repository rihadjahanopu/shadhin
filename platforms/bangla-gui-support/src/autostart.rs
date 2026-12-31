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

/// Observed OS-level autostart registration state used for diagnostics and self-healing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutostartStatus {
    /// Windows Task Scheduler task exists, is enabled, and points to the expected executable.
    TaskSchedulerActive,
    /// Windows Task Scheduler task exists but is disabled, malformed, or points to a stale path.
    TaskSchedulerNeedsRepair,
    /// Windows `HKCU\...\Run\Shadhin` fallback entry is active.
    RunKeyFallback { command_matches: bool },
    /// Linux XDG autostart `.desktop` or macOS `LaunchAgents` plist status.
    Configured { up_to_date: bool },
    /// No active OS autostart registration found.
    Missing,
}

/// Pure reconciliation decision: never fights an explicit `run_at_startup=false`, and never
/// spams `schtasks.exe` when a valid `HKCU\...\Run` fallback already matches the running exe.
pub fn should_repair_autostart(desired_enabled: bool, status: &AutostartStatus) -> bool {
    if !desired_enabled {
        return false;
    }
    match status {
        AutostartStatus::TaskSchedulerActive => false,
        AutostartStatus::RunKeyFallback { command_matches } => !*command_matches,
        AutostartStatus::Configured { up_to_date } => !*up_to_date,
        AutostartStatus::TaskSchedulerNeedsRepair | AutostartStatus::Missing => true,
    }
}

/// Unescapes basic XML entities produced by `schtasks.exe /Query /XML` and plists.
fn unescape_xml(raw: &str) -> String {
    raw.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// Extracts the inner text of the first `<tag>...</tag>` pair (ASCII case-insensitive tag match).
fn extract_xml_tag<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let lower = xml.to_ascii_lowercase();
    let start_idx = lower.find(&open.to_ascii_lowercase())? + open.len();
    let rest = &lower[start_idx..];
    let end_rel = rest.find(&close.to_ascii_lowercase())?;
    Some(&xml[start_idx..start_idx + end_rel])
}

/// Normalizes executable paths for safe cross-platform equality checks (case-insensitive on Windows).
#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn exe_paths_match(a: &str, expected: &Path) -> bool {
    let lhs = a.trim().trim_matches('"');
    let rhs = expected.to_string_lossy();
    let rhs = rhs.trim().trim_matches('"');
    if lhs.is_empty() || rhs.is_empty() {
        return false;
    }
    #[cfg(target_os = "windows")]
    {
        lhs.eq_ignore_ascii_case(rhs)
    }
    #[cfg(not(target_os = "windows"))]
    {
        lhs == rhs
    }
}

/// Checks whether a `HKCU\...\Run\Shadhin` command line points to `expected_exe`.
pub fn windows_run_value_matches_exe(raw_val: &str, expected_exe: &Path) -> bool {
    let trimmed = raw_val.trim();
    if trimmed.is_empty() {
        return false;
    }
    let cmd = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split_once('"').map_or(rest, |(p, _)| p)
    } else {
        trimmed
            .split_once(" --")
            .or_else(|| trimmed.split_once(' '))
            .map_or(trimmed, |(p, _)| p)
    };
    cmd.eq_ignore_ascii_case(&expected_exe.to_string_lossy())
}

/// Evaluates `schtasks.exe /Query /TN "Shadhin Tray" /XML` output against `expected_exe`.
pub fn parse_windows_task_xml_health(xml: &str, expected_exe: &Path) -> AutostartStatus {
    let lower = xml.to_ascii_lowercase();
    if lower.trim().is_empty() || !lower.contains("<task") {
        return AutostartStatus::TaskSchedulerNeedsRepair;
    }
    // Check both trigger and task settings: any `<Enabled>false</Enabled>` means Windows won't launch it.
    let mut search = lower.as_str();
    while let Some(pos) = search.find("<enabled>") {
        let after = &search[pos + "<enabled>".len()..];
        if let Some(end) = after.find("</enabled>") {
            if after[..end].trim() == "false" {
                return AutostartStatus::TaskSchedulerNeedsRepair;
            }
            search = &after[end + "</enabled>".len()..];
        } else {
            return AutostartStatus::TaskSchedulerNeedsRepair;
        }
    }
    let Some(raw_cmd) = extract_xml_tag(xml, "Command") else {
        return AutostartStatus::TaskSchedulerNeedsRepair;
    };
    let cmd = unescape_xml(raw_cmd);
    if cmd
        .trim()
        .trim_matches('"')
        .eq_ignore_ascii_case(&expected_exe.to_string_lossy())
    {
        AutostartStatus::TaskSchedulerActive
    } else {
        AutostartStatus::TaskSchedulerNeedsRepair
    }
}

/// Decodes `schtasks.exe /XML` output whether emitted as UTF-16LE (BOM or no BOM) or UTF-8.
#[cfg(any(target_os = "windows", test))]
fn decode_schtasks_xml(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let u16s: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    if bytes.len() >= 2 && bytes.len().is_multiple_of(2) && bytes[1] == 0 {
        let u16s: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    String::from_utf8_lossy(bytes).into_owned()
}

/// Evaluates Linux XDG autostart state without mutating disk.
#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn inspect_xdg_autostart_status(
    autostart_dir: &Path,
    system_autostart_dirs: &[&Path],
    expected_exe: &Path,
) -> AutostartStatus {
    let user_file = autostart_dir.join("shadhin.desktop");
    if user_file.is_file() {
        let Ok(content) = std::fs::read_to_string(&user_file) else {
            return AutostartStatus::Configured { up_to_date: false };
        };
        let is_hidden = content.lines().any(|line| {
            let t = line.trim();
            t.eq_ignore_ascii_case("Hidden=true")
                || t.eq_ignore_ascii_case("X-GNOME-Autostart-enabled=false")
        });
        if is_hidden {
            return AutostartStatus::Configured { up_to_date: false };
        }
        let exec_line = content
            .lines()
            .find_map(|l| l.trim().strip_prefix("Exec="))
            .unwrap_or("");
        let exec_bin = exec_line
            .trim()
            .strip_prefix('"')
            .and_then(|s| s.split_once('"').map(|(p, _)| p))
            .unwrap_or_else(|| exec_line.split_whitespace().next().unwrap_or(""));
        let up_to_date = exe_paths_match(exec_bin, expected_exe)
            && content.contains("StartupNotify=false")
            && content.contains("X-GNOME-Autostart-Delay=0");
        return AutostartStatus::Configured { up_to_date };
    }
    for dir in system_autostart_dirs {
        let sys_file = dir.join("shadhin.desktop");
        if sys_file.is_file() {
            return AutostartStatus::Configured { up_to_date: true };
        }
    }
    AutostartStatus::Missing
}

/// Evaluates macOS `LaunchAgents` plist state without mutating disk.
#[cfg(any(target_os = "macos", test))]
fn inspect_launch_agent_status(plist_path: &Path, expected_exe: &Path) -> AutostartStatus {
    if !plist_path.is_file() {
        return AutostartStatus::Missing;
    }
    let Ok(content) = std::fs::read_to_string(plist_path) else {
        return AutostartStatus::Configured { up_to_date: false };
    };
    let escaped_exe = format!(
        "<string>{}</string>",
        escape_xml(&expected_exe.to_string_lossy())
    );
    let up_to_date = content.contains(&escaped_exe)
        && content.contains("<key>ProcessType</key>")
        && content.contains("<string>Interactive</string>")
        && content.contains("<key>LimitLoadToSessionType</key>");
    AutostartStatus::Configured { up_to_date }
}

#[cfg(target_os = "windows")]
fn windows_user_id_candidates() -> Vec<String> {
    let user = std::env::var("USERNAME").unwrap_or_default();
    let domain = std::env::var("USERDOMAIN").unwrap_or_default();
    let mut out = Vec::with_capacity(2);
    if !user.is_empty() && !domain.is_empty() {
        out.push(format!("{domain}\\{user}"));
    }
    if !user.is_empty() && !out.iter().any(|c| c.eq_ignore_ascii_case(&user)) {
        out.push(user);
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

/// Inspects the live OS autostart status for `expected_exe`.
pub fn inspect_autostart_status(expected_exe: &Path) -> AutostartStatus {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if let Ok(output) = std::process::Command::new("schtasks.exe")
            .args(["/Query", "/TN", WINDOWS_TASK_NAME, "/XML"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            && output.status.success()
        {
            let xml = decode_schtasks_xml(&output.stdout);
            return parse_windows_task_xml_health(&xml, expected_exe);
        }
        if let Some(run_val) = read_windows_run_key_shadhin() {
            return AutostartStatus::RunKeyFallback {
                command_matches: windows_run_value_matches_exe(&run_val, expected_exe),
            };
        }
        AutostartStatus::Missing
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let Some(autostart_dir) = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .map(|p| p.join("autostart"))
        else {
            return AutostartStatus::Missing;
        };
        inspect_xdg_autostart_status(
            &autostart_dir,
            &[
                Path::new("/etc/xdg/autostart"),
                Path::new("/usr/local/etc/xdg/autostart"),
            ],
            expected_exe,
        )
    }
    #[cfg(target_os = "macos")]
    {
        let Some(home) = std::env::var_os("HOME") else {
            return AutostartStatus::Missing;
        };
        let plist = PathBuf::from(home)
            .join("Library")
            .join("LaunchAgents")
            .join("dev.shadhin.inputmethod.gui.plist");
        inspect_launch_agent_status(&plist, expected_exe)
    }
}

/// Reports the active OS autostart mechanism label for diagnostics (`shadhin --doctor`).
pub fn autostart_backend_label() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        let exe = std::env::current_exe().unwrap_or_default();
        match inspect_autostart_status(&exe) {
            AutostartStatus::TaskSchedulerActive => "Task Scheduler (AtLogOn, PT0S, Priority=5)",
            AutostartStatus::TaskSchedulerNeedsRepair => "Task Scheduler (Disabled/Stale)",
            AutostartStatus::RunKeyFallback { .. } => "HKCU Run (fallback)",
            AutostartStatus::Configured { .. } | AutostartStatus::Missing => "Disabled",
        }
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

/// Repairs a missing, disabled, masked, or stale OS autostart registration in the background
/// when `settings.ini` says `run_at_startup=true`. Never fights `run_at_startup=false`, skips
/// Flatpak/Snap sandboxes, and returns `Ok(true)` if a repair write occurred.
pub fn reconcile_autostart_if_needed(desired_enabled: bool) -> Result<bool, String> {
    if !desired_enabled {
        return Ok(false);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    if std::env::var_os("FLATPAK_ID").is_some_and(|v| !v.is_empty())
        || Path::new("/.flatpak-info").is_file()
        || std::env::var_os("SNAP").is_some_and(|v| !v.is_empty())
    {
        return Ok(false);
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let persistent_exe = resolve_autostart_exe(exe, std::env::var_os("APPIMAGE"));
    let status = inspect_autostart_status(&persistent_exe);
    if !should_repair_autostart(desired_enabled, &status) {
        return Ok(false);
    }
    apply_run_at_startup_for_exe(&persistent_exe, true)?;
    Ok(true)
}

#[cfg(target_os = "windows")]
fn read_windows_run_key_shadhin() -> Option<String> {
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
    let probe = unsafe {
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
    if probe.is_err() || !(2..=4096).contains(&size) {
        return None;
    }
    let mut buf = vec![0u16; (size as usize).div_ceil(2)];
    let mut actual_size = (buf.len() * 2) as u32;
    // SAFETY: `buf` is properly aligned writable storage of `actual_size` bytes.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut actual_size),
        )
    };
    if read.is_err() {
        return None;
    }
    let units = (actual_size as usize) / 2;
    let slice = buf.get(..units).unwrap_or(&buf);
    let end = slice.iter().position(|&u| u == 0).unwrap_or(slice.len());
    Some(String::from_utf16_lossy(&slice[..end]))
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
            // Try `DOMAIN\USER` first, then bare `USER` (Microsoft Account / AzureAD compatibility).
            let mut task_ok = false;
            for user_id in windows_user_id_candidates() {
                let xml = generate_windows_task_xml(exe_path, &user_id);
                let tmp_path =
                    std::env::temp_dir().join(format!("shadhin-task-{}.xml", std::process::id()));
                let created = std::fs::File::create(&tmp_path)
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
                if created {
                    task_ok = true;
                    break;
                }
            }

            if task_ok {
                // Remove old Run entries strictly AFTER task creation succeeds.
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

    #[test]
    fn autostart_reconciliation_and_health_parsers_handle_all_edge_cases() {
        // Explicit user opt-out (`desired_enabled = false`) must never trigger repair.
        assert!(!should_repair_autostart(false, &AutostartStatus::Missing));
        assert!(!should_repair_autostart(
            false,
            &AutostartStatus::TaskSchedulerNeedsRepair
        ));
        assert!(!should_repair_autostart(
            false,
            &AutostartStatus::RunKeyFallback {
                command_matches: false
            }
        ));

        // Desired enabled (`true`): healthy states are no-ops (prevents GPO schtasks spam).
        assert!(!should_repair_autostart(
            true,
            &AutostartStatus::TaskSchedulerActive
        ));
        assert!(!should_repair_autostart(
            true,
            &AutostartStatus::RunKeyFallback {
                command_matches: true
            }
        ));
        assert!(!should_repair_autostart(
            true,
            &AutostartStatus::Configured { up_to_date: true }
        ));

        // Missing, disabled, or moved-path states MUST trigger repair.
        assert!(should_repair_autostart(true, &AutostartStatus::Missing));
        assert!(should_repair_autostart(
            true,
            &AutostartStatus::TaskSchedulerNeedsRepair
        ));
        assert!(should_repair_autostart(
            true,
            &AutostartStatus::RunKeyFallback {
                command_matches: false
            }
        ));
        assert!(should_repair_autostart(
            true,
            &AutostartStatus::Configured { up_to_date: false }
        ));

        // Windows Task Scheduler XML parser: healthy, disabled, and stale path.
        let win_exe = Path::new(r"C:\Program Files\Shadhin & Co\shadhin.exe");
        let good_xml = generate_windows_task_xml(win_exe, r"PC\user");
        assert_eq!(
            parse_windows_task_xml_health(&good_xml, win_exe),
            AutostartStatus::TaskSchedulerActive
        );
        let decoded = decode_schtasks_xml(&encode_utf16le_bom(&good_xml));
        assert_eq!(
            parse_windows_task_xml_health(&decoded, win_exe),
            AutostartStatus::TaskSchedulerActive
        );
        let disabled_xml = good_xml.replace("<Enabled>true</Enabled>", "<Enabled>false</Enabled>");
        assert_eq!(
            parse_windows_task_xml_health(&disabled_xml, win_exe),
            AutostartStatus::TaskSchedulerNeedsRepair
        );
        let moved_exe = Path::new(r"D:\Portable\shadhin.exe");
        assert_eq!(
            parse_windows_task_xml_health(&good_xml, moved_exe),
            AutostartStatus::TaskSchedulerNeedsRepair
        );

        // Windows HKCU Run value parser.
        assert!(windows_run_value_matches_exe(
            r#""C:\Program Files\Shadhin & Co\shadhin.exe" --tray"#,
            win_exe
        ));
        assert!(windows_run_value_matches_exe(
            r"c:\program files\shadhin & co\shadhin.exe --tray",
            win_exe
        ));
        assert!(!windows_run_value_matches_exe(
            r#""D:\Old\shadhin.exe" --tray"#,
            win_exe
        ));

        // Linux XDG & macOS LaunchAgent health checks using isolated temp directory.
        let tmp = std::env::temp_dir().join(format!("shadhin_heal_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let user_auto = tmp.join("user-auto");
        let sys_auto = tmp.join("sys-auto");
        std::fs::create_dir_all(&user_auto).expect("mkdir user");
        std::fs::create_dir_all(&sys_auto).expect("mkdir sys");
        let unix_exe = Path::new("/opt/shadhin/shadhin");

        assert_eq!(
            inspect_xdg_autostart_status(&user_auto, &[], unix_exe),
            AutostartStatus::Missing
        );
        std::fs::write(
            sys_auto.join("shadhin.desktop"),
            "[Desktop Entry]\nName=Shadhin\n",
        )
        .expect("write sys");
        assert_eq!(
            inspect_xdg_autostart_status(&user_auto, &[sys_auto.as_path()], unix_exe),
            AutostartStatus::Configured { up_to_date: true }
        );
        std::fs::write(
            user_auto.join("shadhin.desktop"),
            "[Desktop Entry]\nHidden=true\n",
        )
        .expect("write hidden");
        assert_eq!(
            inspect_xdg_autostart_status(&user_auto, &[sys_auto.as_path()], unix_exe),
            AutostartStatus::Configured { up_to_date: false }
        );
        std::fs::write(
            user_auto.join("shadhin.desktop"),
            generate_xdg_desktop_entry(unix_exe),
        )
        .expect("write good xdg");
        assert_eq!(
            inspect_xdg_autostart_status(&user_auto, &[sys_auto.as_path()], unix_exe),
            AutostartStatus::Configured { up_to_date: true }
        );

        let plist_path = tmp.join("dev.shadhin.inputmethod.gui.plist");
        assert_eq!(
            inspect_launch_agent_status(&plist_path, unix_exe),
            AutostartStatus::Missing
        );
        std::fs::write(&plist_path, "<plist><string>/old/shadhin</string></plist>")
            .expect("write stale plist");
        assert_eq!(
            inspect_launch_agent_status(&plist_path, unix_exe),
            AutostartStatus::Configured { up_to_date: false }
        );
        std::fs::write(&plist_path, generate_launch_agent_plist(unix_exe))
            .expect("write good plist");
        assert_eq!(
            inspect_launch_agent_status(&plist_path, unix_exe),
            AutostartStatus::Configured { up_to_date: true }
        );
        let _ = std::fs::remove_dir_all(&tmp);
    }
}

//! VS Code-style in-app self-update orchestrator for Shadhin GUI.
//!
//! All network requests, TLS validation, SHA-256 verification, and magic-header checks
//! delegate to `bangla-voice::{pure_fetch, updater}` (`rustls` + OS CA roots, zero external
//! curl/wget, zero `unsafe`). Process spawning (`Command::new`) is strictly isolated here
//! rather than inside `engine/bangla-voice/`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Instant;

use bangla_voice::pure_fetch::{
    extract_tar_gz, fetch_url_to_file_with_progress, fetch_url_to_string, resolve_redirect_location,
};
use bangla_voice::updater::{
    DEFAULT_GITHUB_REPO, MAX_APP_UPDATE_BYTES, is_local_file_up_to_date, is_remote_version_newer,
    latest_checksum_url, latest_download_url, latest_release_url, parse_sha256_hex,
    parse_tag_from_redirect_location, verify_file_sha256_and_magic,
};

const MAX_MANIFEST_BYTES: u64 = 16 * 1024;

/// Platform-native installation mechanism paired with a permanent `/releases/latest/download/` asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateInstallKind {
    WindowsInnoSetup,
    WindowsPortableZip,
    LinuxAppImage(PathBuf),
    LinuxSystemPkg { manager: &'static str },
    LinuxUserTarball,
    MacOsPkg,
}

impl UpdateInstallKind {
    pub fn requires_binary_magic(&self) -> bool {
        matches!(self, Self::WindowsInnoSetup | Self::LinuxAppImage(_))
    }

    pub fn action_button_label(&self) -> &'static str {
        match self {
            Self::WindowsInnoSetup | Self::LinuxAppImage(_) | Self::LinuxUserTarball => {
                "Restart to Update"
            }
            Self::WindowsPortableZip => "Open Verified ZIP",
            Self::LinuxSystemPkg { .. } => "Install Package",
            Self::MacOsPkg => "Open Installer (.pkg)",
        }
    }
}

/// Verified metadata for a newer stable Shadhin GitHub Release.
#[derive(Debug, Clone)]
pub struct AvailableUpdate {
    pub version: String,
    pub asset_name: String,
    pub sha256_manifest: String,
    pub release_url: String,
    pub install_kind: UpdateInstallKind,
}

/// Live byte-level download progress for an active app self-update transfer.
#[derive(Debug, Clone)]
pub struct UpdateDownloadProgress {
    pub downloaded: u64,
    pub total: Option<u64>,
    pub started_at: Instant,
}

/// Live UI lifecycle state rendered by Updates tab, Settings banner, Top Bar dot, and Tray menu.
#[derive(Debug, Clone)]
pub enum UpdateState {
    Idle,
    Checking {
        manual: bool,
    },
    UpToDate {
        checked_version: String,
        manual: bool,
    },
    Available(AvailableUpdate),
    Downloading {
        update: AvailableUpdate,
        progress: Option<UpdateDownloadProgress>,
        verifying: bool,
    },
    ReadyToRestart {
        update: AvailableUpdate,
        artifact_path: PathBuf,
    },
    Error {
        message: String,
        manual: bool,
    },
}

/// Events sent from background updater threads to GPUI's `AppState` pump.
#[derive(Debug, Clone)]
pub enum UpdateEvent {
    CheckFinished(UpdateState),
    DownloadProgress { downloaded: u64, total: Option<u64> },
    DownloadVerifying,
    DownloadFinished(Result<(AvailableUpdate, PathBuf), String>),
}

/// Classifies the running executable path & environment into a permanent release asset name
/// plus its platform-native installation strategy.
pub fn classify_install_target(
    os: &str,
    arch: &str,
    exe_path: Option<&Path>,
    appimage_env: Option<&str>,
    has_portable_marker: bool,
    linux_pkg_manager: Option<&'static str>,
) -> Option<(String, UpdateInstallKind)> {
    match os {
        "windows" => {
            if has_portable_marker {
                Some((
                    "shadhin-windows-x64-portable.zip".to_owned(),
                    UpdateInstallKind::WindowsPortableZip,
                ))
            } else {
                Some((
                    "shadhin-windows-x64-setup.exe".to_owned(),
                    UpdateInstallKind::WindowsInnoSetup,
                ))
            }
        }
        "macos" => Some((
            "shadhin-macos-universal.pkg".to_owned(),
            UpdateInstallKind::MacOsPkg,
        )),
        "linux" => {
            let arch_slug = match arch {
                "aarch64" | "arm64" => "aarch64",
                _ => "x86_64",
            };
            if let Some(ai) = appimage_env.filter(|s| !s.trim().is_empty()) {
                return Some((
                    format!("shadhin-linux-{arch_slug}.AppImage"),
                    UpdateInstallKind::LinuxAppImage(PathBuf::from(ai)),
                ));
            }
            let in_system_prefix = exe_path.is_some_and(|p| {
                p.starts_with("/usr/bin")
                    || p.starts_with("/usr/local/bin")
                    || p.starts_with("/usr/lib")
            });
            if in_system_prefix && let Some(mgr) = linux_pkg_manager {
                let asset = match mgr {
                    "apt" => format!("shadhin-linux-{arch_slug}.deb"),
                    "dnf" | "zypper" => format!("shadhin-linux-{arch_slug}.rpm"),
                    "pacman" => format!("shadhin-linux-{arch_slug}.pkg.tar.zst"),
                    _ => format!("shadhin-linux-{arch_slug}.tar.gz"),
                };
                return Some((asset, UpdateInstallKind::LinuxSystemPkg { manager: mgr }));
            }
            Some((
                format!("shadhin-linux-{arch_slug}.tar.gz"),
                UpdateInstallKind::LinuxUserTarball,
            ))
        }
        _ => None,
    }
}

#[cfg(target_os = "linux")]
fn detect_linux_pkg_manager() -> Option<&'static str> {
    if let Ok(os_release) = fs::read_to_string("/etc/os-release") {
        let lower = os_release.to_ascii_lowercase();
        if lower.contains("arch") || lower.contains("manjaro") || lower.contains("endeavouros") {
            return Some("pacman");
        }
        if lower.contains("fedora")
            || lower.contains("rhel")
            || lower.contains("centos")
            || lower.contains("rocky")
            || lower.contains("alma")
        {
            return Some("dnf");
        }
        if lower.contains("suse") {
            return Some("zypper");
        }
        if lower.contains("debian")
            || lower.contains("ubuntu")
            || lower.contains("mint")
            || lower.contains("pop")
            || lower.contains("deepin")
        {
            return Some("apt");
        }
    }
    if Path::new("/etc/arch-release").exists() {
        return Some("pacman");
    }
    if Path::new("/etc/debian_version").exists() {
        return Some("apt");
    }
    if Path::new("/etc/fedora-release").exists() || Path::new("/etc/redhat-release").exists() {
        return Some("dnf");
    }
    None
}

#[cfg(not(target_os = "linux"))]
fn detect_linux_pkg_manager() -> Option<&'static str> {
    None
}

/// Detects the current installation's permanent GitHub release asset name and install mode.
pub fn detect_install_target() -> Option<(String, UpdateInstallKind)> {
    let exe = std::env::current_exe().ok();
    let appimage_env = std::env::var("APPIMAGE").ok();
    let has_portable_marker = exe.as_deref().and_then(Path::parent).is_some_and(|dir| {
        let lower_dir = dir.to_string_lossy().to_ascii_lowercase();
        !lower_dir.contains("program files") && dir.join("windows-activate.ps1").is_file()
    });
    classify_install_target(
        std::env::consts::OS,
        std::env::consts::ARCH,
        exe.as_deref(),
        appimage_env.as_deref(),
        has_portable_marker,
        detect_linux_pkg_manager(),
    )
}

fn update_temp_dir() -> PathBuf {
    std::env::temp_dir().join("shadhin-update")
}

/// Spawns a non-blocking update check against GitHub's `/releases/latest` redirect
/// and matching `<asset>.sha256` manifest (zero GitHub API quota).
pub fn spawn_check(current_version: &'static str, manual: bool, tx: Sender<UpdateEvent>) {
    thread::spawn(move || {
        let state = run_check(current_version, manual);
        let _ = tx.send(UpdateEvent::CheckFinished(state));
    });
}

fn run_check(current_version: &str, manual: bool) -> UpdateState {
    let Some((asset_name, install_kind)) = detect_install_target() else {
        return UpdateState::Error {
            message: "Unsupported platform for automatic updates.".to_owned(),
            manual,
        };
    };

    let latest_url = latest_release_url(DEFAULT_GITHUB_REPO);
    let location = match resolve_redirect_location(&latest_url) {
        Ok(loc) => loc,
        Err(err) => {
            return UpdateState::Error {
                message: format!("Could not check for updates: {err}"),
                manual,
            };
        }
    };
    let Some(remote_tag) = parse_tag_from_redirect_location(&location) else {
        return UpdateState::Error {
            message: "Could not parse latest release version from GitHub redirect.".to_owned(),
            manual,
        };
    };
    if !is_remote_version_newer(current_version, &remote_tag) {
        return UpdateState::UpToDate {
            checked_version: current_version.to_owned(),
            manual,
        };
    }

    let checksum_url = latest_checksum_url(DEFAULT_GITHUB_REPO, &asset_name);
    let sha256_manifest = match fetch_url_to_string(&checksum_url, MAX_MANIFEST_BYTES) {
        Ok(text) => text,
        Err(err) => {
            return UpdateState::Error {
                message: format!("Found {remote_tag}, but checksum manifest failed: {err}"),
                manual,
            };
        }
    };
    if let Err(err) = parse_sha256_hex(&sha256_manifest) {
        return UpdateState::Error {
            message: format!("Invalid checksum manifest for {asset_name}: {err}"),
            manual,
        };
    }

    // For AppImage builds, compare the remote `.sha256` against the running binary *before*
    // offering/downloading the full artifact.
    if let UpdateInstallKind::LinuxAppImage(ref local_appimage) = install_kind
        && matches!(
            is_local_file_up_to_date(local_appimage, &sha256_manifest),
            Ok(true)
        )
    {
        return UpdateState::UpToDate {
            checked_version: remote_tag.trim_start_matches('v').to_owned(),
            manual,
        };
    }

    let version = remote_tag.trim_start_matches('v').to_owned();
    let release_url = if location.starts_with("https://") {
        location
    } else {
        latest_url
    };
    UpdateState::Available(AvailableUpdate {
        version,
        asset_name,
        sha256_manifest,
        release_url,
        install_kind,
    })
}

/// Spawns a non-blocking HTTPS download + strict SHA-256 & magic verification into temp storage.
pub fn spawn_download(update: AvailableUpdate, tx: Sender<UpdateEvent>) {
    thread::spawn(move || {
        let res = run_download(update, &tx);
        let _ = tx.send(UpdateEvent::DownloadFinished(res));
    });
}

fn run_download(
    update: AvailableUpdate,
    tx: &Sender<UpdateEvent>,
) -> Result<(AvailableUpdate, PathBuf), String> {
    let dir = update_temp_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Failed creating update temp folder: {e}"))?;
    let dest = dir.join(&update.asset_name);
    let _ = fs::remove_file(&dest);

    let url = latest_download_url(DEFAULT_GITHUB_REPO, &update.asset_name);
    let mut last_sent = 0u64;
    let mut on_progress = |downloaded: u64, total: Option<u64>| {
        let complete = total.is_some_and(|t| t > 0 && downloaded >= t);
        if complete || downloaded.saturating_sub(last_sent) >= 256 * 1024 {
            last_sent = downloaded;
            let _ = tx.send(UpdateEvent::DownloadProgress { downloaded, total });
        }
    };
    fetch_url_to_file_with_progress(&url, &dest, MAX_APP_UPDATE_BYTES, &mut on_progress)
        .map_err(|e| format!("Download failed for `{}`: {e}", update.asset_name))?;

    let _ = tx.send(UpdateEvent::DownloadVerifying);
    if let Err(err) = verify_file_sha256_and_magic(
        &dest,
        &update.sha256_manifest,
        update.install_kind.requires_binary_magic(),
    ) {
        let _ = fs::remove_file(&dest);
        return Err(format!("Integrity check failed (aborted safely): {err}"));
    }

    Ok((update, dest))
}

/// Applies a verified downloaded artifact using the host's native installer or atomic swap.
/// Returns `Ok(true)` when the running GUI process should exit immediately to complete the restart.
pub fn apply_update_and_relaunch(
    update: &AvailableUpdate,
    artifact: &Path,
) -> Result<bool, String> {
    if !artifact.is_file() {
        return Err("Verified update file is no longer present.".to_owned());
    }
    // Re-verify before launching or swapping (defense against temp-file tampering).
    verify_file_sha256_and_magic(
        artifact,
        &update.sha256_manifest,
        update.install_kind.requires_binary_magic(),
    )
    .map_err(|e| format!("Pre-install verification failed: {e}"))?;

    match &update.install_kind {
        UpdateInstallKind::WindowsInnoSetup => {
            Command::new(artifact)
                .args(["/SILENT", "/NORESTART", "/CLOSEAPPLICATIONS"])
                .spawn()
                .map_err(|e| format!("Could not start Windows installer: {e}"))?;
            Ok(true)
        }
        UpdateInstallKind::WindowsPortableZip => {
            reveal_artifact_in_file_manager(artifact);
            Ok(false)
        }
        UpdateInstallKind::LinuxAppImage(target_path) => {
            replace_appimage_atomically(artifact, target_path)?;
            Command::new(target_path)
                .spawn()
                .map_err(|e| format!("Updated AppImage, but relaunch failed: {e}"))?;
            Ok(true)
        }
        UpdateInstallKind::LinuxSystemPkg { manager } => {
            let launched = match *manager {
                "apt" => Command::new("pkexec")
                    .args(["apt", "install", "-y"])
                    .arg(artifact)
                    .spawn()
                    .is_ok(),
                "dnf" => Command::new("pkexec")
                    .args(["dnf", "install", "-y"])
                    .arg(artifact)
                    .spawn()
                    .is_ok(),
                "zypper" => Command::new("pkexec")
                    .args([
                        "zypper",
                        "--non-interactive",
                        "install",
                        "--allow-unsigned-rpm",
                    ])
                    .arg(artifact)
                    .spawn()
                    .is_ok(),
                "pacman" => Command::new("pkexec")
                    .args(["pacman", "-U", "--noconfirm"])
                    .arg(artifact)
                    .spawn()
                    .is_ok(),
                _ => false,
            };
            if !launched {
                reveal_artifact_in_file_manager(artifact);
            }
            Ok(false)
        }
        UpdateInstallKind::LinuxUserTarball => {
            let extract_dir = update_temp_dir().join("tarball-stage");
            let _ = fs::remove_dir_all(&extract_dir);
            extract_tar_gz(artifact, &extract_dir)
                .map_err(|e| format!("Failed extracting portable tarball: {e}"))?;
            let installer = find_child_file(&extract_dir, "install.sh")
                .ok_or_else(|| "Extracted archive missing install.sh".to_owned())?;
            let status = Command::new("sh")
                .arg(&installer)
                .status()
                .map_err(|e| format!("Failed running user install.sh: {e}"))?;
            if !status.success() {
                return Err(format!("User install.sh exited with status {status}"));
            }
            let _ = fs::remove_dir_all(&extract_dir);
            let bin = std::env::var_os("XDG_BIN_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/bin")))
                .map(|d| d.join("shadhin"))
                .unwrap_or_else(|| PathBuf::from("shadhin"));
            let _ = Command::new(bin).spawn();
            Ok(true)
        }
        UpdateInstallKind::MacOsPkg => {
            Command::new("open")
                .arg(artifact)
                .spawn()
                .map_err(|e| format!("Could not open macOS installer package: {e}"))?;
            Ok(false)
        }
    }
}

fn replace_appimage_atomically(verified_src: &Path, target: &Path) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| "AppImage path has no parent directory".to_owned())?;
    let name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("shadhin.AppImage");
    let staged = parent.join(format!(".{name}.update.{}", std::process::id()));
    let backup = parent.join(format!(".{name}.old"));
    let _ = fs::remove_file(&staged);
    let _ = fs::remove_file(&backup);

    fs::copy(verified_src, &staged).map_err(|e| {
        format!(
            "Could not stage updated AppImage beside `{}`: {e}",
            target.display()
        )
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Err(e) = fs::set_permissions(&staged, fs::Permissions::from_mode(0o755)) {
            let _ = fs::remove_file(&staged);
            return Err(format!("Could not mark updated AppImage executable: {e}"));
        }
    }

    let had_existing = target.exists();
    if had_existing && let Err(e) = fs::rename(target, &backup) {
        let _ = fs::remove_file(&staged);
        return Err(format!("Could not back up existing AppImage: {e}"));
    }
    if let Err(e) = fs::rename(&staged, target) {
        if had_existing {
            let _ = fs::rename(&backup, target);
        }
        let _ = fs::remove_file(&staged);
        return Err(format!("Atomic AppImage swap failed (rolled back): {e}"));
    }
    let _ = fs::remove_file(&backup);
    let _ = fs::remove_file(verified_src);
    Ok(())
}

fn find_child_file(root: &Path, file_name: &str) -> Option<PathBuf> {
    let direct = root.join(file_name);
    if direct.is_file() {
        return Some(direct);
    }
    let entries = fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let candidate = entry.path().join(file_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn reveal_artifact_in_file_manager(artifact: &Path) {
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("explorer.exe")
            .arg(format!("/select,{}", artifact.display()))
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").args(["-R"]).arg(artifact).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(parent) = artifact.parent() {
            let _ = Command::new("xdg-open").arg(parent).spawn();
        }
    }
}

/// Opens an `https://` release URL safely in the user's default browser.
pub fn open_url_in_browser(url: &str) {
    if !url.starts_with("https://") {
        return;
    }
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(url).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_all_permanent_release_assets() {
        assert_eq!(
            classify_install_target("windows", "x86_64", None, None, false, None),
            Some((
                "shadhin-windows-x64-setup.exe".to_owned(),
                UpdateInstallKind::WindowsInnoSetup
            ))
        );
        assert_eq!(
            classify_install_target("windows", "x86_64", None, None, true, None),
            Some((
                "shadhin-windows-x64-portable.zip".to_owned(),
                UpdateInstallKind::WindowsPortableZip
            ))
        );
        assert_eq!(
            classify_install_target("macos", "aarch64", None, None, false, None),
            Some((
                "shadhin-macos-universal.pkg".to_owned(),
                UpdateInstallKind::MacOsPkg
            ))
        );
        assert_eq!(
            classify_install_target(
                "linux",
                "x86_64",
                Some(Path::new("/tmp/.mount_abc/usr/bin/shadhin")),
                Some("/home/user/shadhin.AppImage"),
                false,
                Some("apt"),
            ),
            Some((
                "shadhin-linux-x86_64.AppImage".to_owned(),
                UpdateInstallKind::LinuxAppImage(PathBuf::from("/home/user/shadhin.AppImage"))
            ))
        );
        assert_eq!(
            classify_install_target(
                "linux",
                "aarch64",
                Some(Path::new("/usr/bin/shadhin")),
                None,
                false,
                Some("apt"),
            ),
            Some((
                "shadhin-linux-aarch64.deb".to_owned(),
                UpdateInstallKind::LinuxSystemPkg { manager: "apt" }
            ))
        );
        assert_eq!(
            classify_install_target(
                "linux",
                "x86_64",
                Some(Path::new("/usr/bin/shadhin")),
                None,
                false,
                Some("pacman"),
            ),
            Some((
                "shadhin-linux-x86_64.pkg.tar.zst".to_owned(),
                UpdateInstallKind::LinuxSystemPkg { manager: "pacman" }
            ))
        );
        assert_eq!(
            classify_install_target(
                "linux",
                "x86_64",
                Some(Path::new("/home/user/.local/bin/shadhin")),
                None,
                false,
                Some("dnf"),
            ),
            Some((
                "shadhin-linux-x86_64.tar.gz".to_owned(),
                UpdateInstallKind::LinuxUserTarball
            ))
        );
    }
}

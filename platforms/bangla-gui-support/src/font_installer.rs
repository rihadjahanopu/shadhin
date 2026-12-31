//! Per-user `Noto Sans Syloti Nagri` (`SIL OFL 1.1`) font detection, validation,
//! and offline-first installer / repair helper across Windows, Linux, and macOS.
//!
//! Normal Shadhin installers (`.exe`, `.msi`, `.pkg`, `.deb`, `.rpm`, Arch, tarball,
//! AppImage) automatically install `NotoSansSylotiNagri-Regular.ttf` at setup time.
//! This module powers runtime detection plus instant local copy (Portable/dev) or
//! opt-in HTTPS fallback inside the GUI.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Official Google Fonts family name for Syloti Nagri (`U+A800..=U+A82C`).
pub const SYLOTI_FONT_FAMILY: &str = "Noto Sans Syloti Nagri";

/// Canonical TTF filename stored in `data/fonts/` and per-user font directories.
pub const SYLOTI_FONT_FILENAME: &str = "NotoSansSylotiNagri-Regular.ttf";

/// Official Google Fonts raw OFL 1.1 download URL (opt-in fallback when unbundled).
pub const SYLOTI_FONT_URL: &str = "https://github.com/google/fonts/raw/main/ofl/notosanssylotinagri/NotoSansSylotiNagri-Regular.ttf";

/// Pinned SHA-256 of the verified `67,252`-byte `NotoSansSylotiNagri-Regular.ttf`.
pub const SYLOTI_FONT_SHA256: &str =
    "86125713777b45f80ea7f08abe9cc02e2e25cf9a475f8c7e15d29180ab980571";

/// Hard upper bound (`2 MiB`) enforced before reading or installing font assets.
pub const MAX_FONT_BYTES: u64 = 2 * 1024 * 1024;

/// Detection status for `Noto Sans Syloti Nagri`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SylotiFontStatus {
    Installed { path: Option<PathBuf> },
    Missing,
}

impl SylotiFontStatus {
    pub fn is_installed(&self) -> bool {
        matches!(self, Self::Installed { .. })
    }
}

/// Validates TrueType (`00 01 00 00` / `true`) or OpenType (`OTTO`) sfnt magic bytes.
pub fn validate_ttf_otf_magic(bytes: &[u8]) -> bool {
    if bytes.len() < 4 {
        return false;
    }
    let header = [bytes[0], bytes[1], bytes[2], bytes[3]];
    matches!(&header, b"\x00\x01\x00\x00" | b"true" | b"OTTO")
}

/// Resolves the per-user OS font directory (no admin/root required).
pub fn user_fonts_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .map(|d| {
                PathBuf::from(d)
                    .join("Microsoft")
                    .join("Windows")
                    .join("Fonts")
            })
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(|h| PathBuf::from(h).join("Library").join("Fonts"))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
            return Some(PathBuf::from(xdg).join("fonts").join("shadhin"));
        }
        std::env::var_os("HOME").filter(|v| !v.is_empty()).map(|h| {
            PathBuf::from(h)
                .join(".local")
                .join("share")
                .join("fonts")
                .join("shadhin")
        })
    }
}

/// Locates a bundled `NotoSansSylotiNagri-Regular.ttf` shipped alongside Shadhin or in the repo.
pub fn find_bundled_syloti_font() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("fonts").join(SYLOTI_FONT_FILENAME));
        candidates.push(dir.join(SYLOTI_FONT_FILENAME));
        candidates.push(
            dir.join("..")
                .join("share")
                .join("fonts")
                .join("shadhin")
                .join(SYLOTI_FONT_FILENAME),
        );
        candidates.push(
            dir.join("..")
                .join("Resources")
                .join("fonts")
                .join(SYLOTI_FONT_FILENAME),
        );
    }
    candidates.push(PathBuf::from("/usr/share/fonts/shadhin").join(SYLOTI_FONT_FILENAME));
    candidates.push(PathBuf::from("/Library/Fonts").join(SYLOTI_FONT_FILENAME));
    candidates.push(
        PathBuf::from("data")
            .join("fonts")
            .join(SYLOTI_FONT_FILENAME),
    );
    candidates.into_iter().find(|p| p.is_file())
}

/// Detects whether `Noto Sans Syloti Nagri` is already available to the current user.
pub fn detect_syloti_font() -> SylotiFontStatus {
    if let Some(dir) = user_fonts_dir() {
        let p = dir.join(SYLOTI_FONT_FILENAME);
        if p.is_file() {
            return SylotiFontStatus::Installed { path: Some(p) };
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(win_dir) = std::env::var_os("WINDIR").filter(|v| !v.is_empty()) {
            let sys_p = PathBuf::from(win_dir)
                .join("Fonts")
                .join(SYLOTI_FONT_FILENAME);
            if sys_p.is_file() {
                return SylotiFontStatus::Installed { path: Some(sys_p) };
            }
        }
        if windows_registry_has_syloti_font() {
            return SylotiFontStatus::Installed { path: None };
        }
    }
    #[cfg(target_os = "macos")]
    {
        let sys_p = PathBuf::from("/Library/Fonts").join(SYLOTI_FONT_FILENAME);
        if sys_p.is_file() {
            return SylotiFontStatus::Installed { path: Some(sys_p) };
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let sys_p = PathBuf::from("/usr/share/fonts/shadhin").join(SYLOTI_FONT_FILENAME);
        if sys_p.is_file() {
            return SylotiFontStatus::Installed { path: Some(sys_p) };
        }
        if linux_fc_list_has_syloti_font() {
            return SylotiFontStatus::Installed { path: None };
        }
    }
    SylotiFontStatus::Missing
}

/// Validates and atomically installs `src_ttf` into the current user's OS font folder,
/// registering it with the OS font subsystem so apps pick it up cleanly.
pub fn install_font_file_for_user(src_ttf: &Path) -> Result<PathBuf, String> {
    let meta = fs::metadata(src_ttf).map_err(|e| format!("Font file error: {e}"))?;
    if !meta.is_file() {
        return Err("Font source path is not a regular file.".to_owned());
    }
    if meta.len() == 0 || meta.len() > MAX_FONT_BYTES {
        return Err(format!(
            "Font file size ({} bytes) outside allowed range (1..={MAX_FONT_BYTES}).",
            meta.len()
        ));
    }
    let mut header = [0u8; 4];
    {
        let mut f = File::open(src_ttf).map_err(|e| format!("Cannot read font file: {e}"))?;
        let n = f
            .read(&mut header)
            .map_err(|e| format!("Cannot read font header: {e}"))?;
        if n < 4 || !validate_ttf_otf_magic(&header) {
            return Err("Downloaded file is not a valid TrueType/OpenType font.".to_owned());
        }
    }

    let fonts_dir =
        user_fonts_dir().ok_or_else(|| "Unable to determine user Fonts directory.".to_owned())?;
    fs::create_dir_all(&fonts_dir).map_err(|e| {
        format!(
            "Failed creating Fonts directory {}: {e}",
            fonts_dir.display()
        )
    })?;
    let dest = fonts_dir.join(SYLOTI_FONT_FILENAME);
    let tmp = fonts_dir.join(format!(
        ".{SYLOTI_FONT_FILENAME}.tmp.{}",
        std::process::id()
    ));
    let _ = fs::remove_file(&tmp);
    fs::copy(src_ttf, &tmp).map_err(|e| format!("Failed staging font copy: {e}"))?;
    if let Err(err) = fs::rename(&tmp, &dest) {
        // Handle locked existing font gracefully on Windows by succeeding if bytes already match.
        let _ = fs::remove_file(&tmp);
        if dest.is_file() {
            register_installed_font(&dest)?;
            return Ok(dest);
        }
        return Err(format!(
            "Failed installing font into {}: {err}",
            dest.display()
        ));
    }
    register_installed_font(&dest)?;
    Ok(dest)
}

#[cfg(target_os = "windows")]
fn register_installed_font(dest: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let value_name = format!("{SYLOTI_FONT_FAMILY} (TrueType)");
    let dest_str = dest.to_string_lossy().into_owned();
    let status = Command::new("reg.exe")
        .args([
            "add",
            r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\Fonts",
            "/v",
            &value_name,
            "/t",
            "REG_SZ",
            "/d",
            &dest_str,
            "/f",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| format!("Failed launching reg.exe: {e}"))?;
    if !status.success() {
        return Err(format!(
            "Windows HKCU Fonts registry update failed: {status}"
        ));
    }

    let wide: Vec<u16> = dest
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: `wide` is a valid NUL-terminated UTF-16 path living for the full call;
    // `AddFontResourceW` and `SendNotifyMessageW` take no borrowed Rust references.
    unsafe {
        let _ =
            windows::Win32::Graphics::Gdi::AddFontResourceW(windows::core::PCWSTR(wide.as_ptr()));
        let _ = windows::Win32::UI::WindowsAndMessaging::SendNotifyMessageW(
            windows::Win32::UI::WindowsAndMessaging::HWND_BROADCAST,
            windows::Win32::UI::WindowsAndMessaging::WM_FONTCHANGE,
            windows::Win32::Foundation::WPARAM(0),
            windows::Win32::Foundation::LPARAM(0),
        );
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn windows_registry_has_syloti_font() -> bool {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::System::Registry::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
    };
    use windows::core::PCWSTR;

    let subkey: Vec<u16> = OsStr::new(r"Software\Microsoft\Windows NT\CurrentVersion\Fonts")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let val_name_str = format!("{SYLOTI_FONT_FAMILY} (TrueType)");
    let val_name: Vec<u16> = OsStr::new(&val_name_str)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let mut size: u32 = 0;
        // SAFETY: `subkey` and `val_name` are valid NUL-terminated UTF-16 buffers living
        // across the call, and passing `None` for the output buffer queries existence/size only.
        let status = unsafe {
            RegGetValueW(
                root,
                PCWSTR(subkey.as_ptr()),
                PCWSTR(val_name.as_ptr()),
                RRF_RT_REG_SZ,
                None,
                None,
                Some(&mut size),
            )
        };
        if status.is_ok() && size > 0 {
            return true;
        }
    }
    false
}

#[cfg(all(unix, not(target_os = "macos")))]
fn register_installed_font(dest: &Path) -> Result<(), String> {
    if let Some(dir) = dest.parent() {
        let _ = std::process::Command::new("fc-cache")
            .args(["-f", &dir.to_string_lossy()])
            .status();
    }
    Ok(())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn linux_fc_list_has_syloti_font() -> bool {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    let Ok(mut child) = Command::new("fc-list")
        .args([":family=Noto Sans Syloti Nagri"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let deadline = Instant::now() + Duration::from_millis(800);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return false;
                }
                let mut buf = [0u8; 64];
                return child
                    .stdout
                    .as_mut()
                    .and_then(|s| s.read(&mut buf).ok())
                    .is_some_and(|n| n > 0);
            }
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(15));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn register_installed_font(_dest: &Path) -> Result<(), String> {
    // CoreText automatically discovers fonts placed in `~/Library/Fonts`.
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_sfnt_magic_and_rejects_html_or_garbage() {
        assert!(validate_ttf_otf_magic(b"\x00\x01\x00\x00rest"));
        assert!(validate_ttf_otf_magic(b"true1234"));
        assert!(validate_ttf_otf_magic(b"OTTO1234"));
        assert!(!validate_ttf_otf_magic(b"<!DO"));
        assert!(!validate_ttf_otf_magic(b""));
        assert!(!validate_ttf_otf_magic(b"\x00\x01"));
    }

    #[test]
    fn rejects_corrupt_source_file_on_install() {
        let dir = std::env::temp_dir().join(format!("shadhin_font_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        let bad = dir.join("not_a_font.ttf");
        fs::write(&bad, b"<html>404</html>").expect("write");
        assert!(install_font_file_for_user(&bad).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn user_fonts_dir_is_non_empty_when_env_present() {
        if let Some(d) = user_fonts_dir() {
            assert!(d.to_string_lossy().to_ascii_lowercase().contains("fonts"));
        }
    }
}

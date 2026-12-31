//! Unified cross-platform `SIL OFL` font detection, validation, and offline-first
//! per-user installer / repair engine for Shadhin's standalone font pack:
//! - `Noto Sans Bengali` (Regular + Bold static hinted TTFs, `SIL OFL 1.1`)
//! - `Kalpurush` (classic Bengali serif, `SIL OFL 1.0/1.1`, RFN: `Kalpurush`)
//! - `Noto Sans Syloti Nagri` (Syloti Nagri script `U+A800..=U+A82C`, `SIL OFL 1.1`)
//!
//! Normal Shadhin installers (`.exe`, `.msi`, `.pkg`, `.deb`, `.rpm`, Arch, tarball,
//! AppImage, Flatpak, Snap) ship these fonts outside Rust binaries (`0 B` binary impact).
//! This module powers zero-subprocess startup probing, offline bundle copy (Portable/dev),
//! and explicit-click pinned-SHA-256 HTTPS fallback inside the GUI.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Hard upper bound (`2 MiB`) enforced before reading or installing font assets.
pub const MAX_FONT_BYTES: u64 = 2 * 1024 * 1024;

/// Canonical identifiers for Shadhin's bundled standalone font pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontId {
    BengaliSansRegular,
    BengaliSansBold,
    Kalpurush,
    SylotiNagri,
}

impl FontId {
    pub const ALL: [FontId; 4] = [
        FontId::BengaliSansRegular,
        FontId::BengaliSansBold,
        FontId::Kalpurush,
        FontId::SylotiNagri,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            FontId::BengaliSansRegular => "noto-sans-bengali-regular",
            FontId::BengaliSansBold => "noto-sans-bengali-bold",
            FontId::Kalpurush => "kalpurush",
            FontId::SylotiNagri => "noto-sans-syloti-nagri",
        }
    }
}

/// Static metadata describing a single verified standalone `.ttf` font asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FontAsset {
    pub id: FontId,
    pub display_name: &'static str,
    pub family: &'static str,
    pub registry_label: &'static str,
    pub alt_registry_label: Option<&'static str>,
    pub filename: &'static str,
    pub license_file: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub approx_size_label: &'static str,
    pub preview_text: &'static str,
    pub license_label: &'static str,
}

/// Verified standalone font pack shipped in `data/fonts/`.
pub const FONT_CATALOG: &[FontAsset] = &[
    FontAsset {
        id: FontId::BengaliSansRegular,
        display_name: "Noto Sans Bengali Regular",
        family: "Noto Sans Bengali",
        registry_label: "Noto Sans Bengali (TrueType)",
        alt_registry_label: Some("Noto Sans Bengali Regular (TrueType)"),
        filename: "NotoSansBengali-Regular.ttf",
        license_file: "OFL-NotoSansBengali.txt",
        url: "https://github.com/notofonts/noto-fonts/raw/main/hinted/ttf/NotoSansBengali/NotoSansBengali-Regular.ttf",
        sha256: "6300c5370cd688b0641343de4c786de6d412bb6c578d129dae75e93a0322dcab",
        approx_size_label: "195 KB",
        preview_text: "রাব্বি · যুক্তবর্ণ · ১২৩৪",
        license_label: "SIL OFL 1.1",
    },
    FontAsset {
        id: FontId::BengaliSansBold,
        display_name: "Noto Sans Bengali Bold",
        family: "Noto Sans Bengali",
        registry_label: "Noto Sans Bengali Bold (TrueType)",
        alt_registry_label: None,
        filename: "NotoSansBengali-Bold.ttf",
        license_file: "OFL-NotoSansBengali.txt",
        url: "https://github.com/notofonts/noto-fonts/raw/main/hinted/ttf/NotoSansBengali/NotoSansBengali-Bold.ttf",
        sha256: "7ad632c41ae1ac0931bfffb703470df0fd03e76bcb78f1fcd023d35fbed5ea8e",
        approx_size_label: "204 KB",
        preview_text: "রাব্বি · যুক্তবর্ণ · ১২৩৪",
        license_label: "SIL OFL 1.1",
    },
    FontAsset {
        id: FontId::Kalpurush,
        display_name: "Kalpurush",
        family: "Kalpurush",
        registry_label: "Kalpurush (TrueType)",
        alt_registry_label: None,
        filename: "Kalpurush.ttf",
        license_file: "OFL-Kalpurush.txt",
        url: "https://www.omicronlab.com/download/fonts/kalpurush.ttf",
        sha256: "83613a03e53aad8337f2be9fb974409a23c1d99b3b4b494567ba9d156c492b01",
        approx_size_label: "307 KB",
        preview_text: "আমার সোনার বাংলা · রাব্বি",
        license_label: "SIL OFL 1.0/1.1",
    },
    FontAsset {
        id: FontId::SylotiNagri,
        display_name: "Noto Sans Syloti Nagri",
        family: "Noto Sans Syloti Nagri",
        registry_label: "Noto Sans Syloti Nagri (TrueType)",
        alt_registry_label: Some("Noto Sans Syloti Nagri Regular (TrueType)"),
        filename: "NotoSansSylotiNagri-Regular.ttf",
        license_file: "OFL-NotoSansSylotiNagri.txt",
        url: "https://github.com/google/fonts/raw/main/ofl/notosanssylotinagri/NotoSansSylotiNagri-Regular.ttf",
        sha256: "86125713777b45f80ea7f08abe9cc02e2e25cf9a475f8c7e15d29180ab980571",
        approx_size_label: "66 KB",
        preview_text: "ꠍꠤꠟꠐꠤ ꠘꠣꠉꠞꠤ · ০১২৩",
        license_label: "SIL OFL 1.1",
    },
];

/// Returns the catalog descriptor for `id`.
pub fn font_asset(id: FontId) -> &'static FontAsset {
    match id {
        FontId::BengaliSansRegular => &FONT_CATALOG[0],
        FontId::BengaliSansBold => &FONT_CATALOG[1],
        FontId::Kalpurush => &FONT_CATALOG[2],
        FontId::SylotiNagri => &FONT_CATALOG[3],
    }
}

/// Official Google Fonts family name for Syloti Nagri (`U+A800..=U+A82C`).
pub const SYLOTI_FONT_FAMILY: &str = "Noto Sans Syloti Nagri";

/// Canonical TTF filename stored in `data/fonts/` and per-user font directories.
pub const SYLOTI_FONT_FILENAME: &str = "NotoSansSylotiNagri-Regular.ttf";

/// Official Google Fonts raw OFL 1.1 download URL (opt-in fallback when unbundled).
pub const SYLOTI_FONT_URL: &str = "https://github.com/google/fonts/raw/main/ofl/notosanssylotinagri/NotoSansSylotiNagri-Regular.ttf";

/// Pinned SHA-256 of the verified `67,252`-byte `NotoSansSylotiNagri-Regular.ttf`.
pub const SYLOTI_FONT_SHA256: &str =
    "86125713777b45f80ea7f08abe9cc02e2e25cf9a475f8c7e15d29180ab980571";

/// Availability status for a font asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FontStatus {
    Installed { path: Option<PathBuf> },
    Missing,
}

impl FontStatus {
    pub fn is_installed(&self) -> bool {
        matches!(self, Self::Installed { .. })
    }
}

/// Backwards-compatible alias kept for existing callers.
pub type SylotiFontStatus = FontStatus;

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

/// Locates a bundled `.ttf` shipped alongside Shadhin or in the repo `data/fonts/`.
pub fn find_bundled_font(asset: &FontAsset) -> Option<PathBuf> {
    let fname = asset.filename;
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("fonts").join(fname));
        candidates.push(dir.join(fname));
        candidates.push(
            dir.join("..")
                .join("share")
                .join("fonts")
                .join("shadhin")
                .join(fname),
        );
        candidates.push(dir.join("..").join("Resources").join("fonts").join(fname));
    }
    candidates.push(PathBuf::from("/usr/share/fonts/shadhin").join(fname));
    candidates.push(PathBuf::from("/Library/Fonts").join(fname));
    candidates.push(PathBuf::from("data").join("fonts").join(fname));
    candidates.into_iter().find(|p| p.is_file())
}

/// Backwards-compatible helper locating `NotoSansSylotiNagri-Regular.ttf`.
pub fn find_bundled_syloti_font() -> Option<PathBuf> {
    find_bundled_font(font_asset(FontId::SylotiNagri))
}

/// Detects whether `asset` is already available to the current user (zero subprocesses on Windows/macOS).
pub fn detect_font(asset: &FontAsset) -> FontStatus {
    if let Some(dir) = user_fonts_dir() {
        let p = dir.join(asset.filename);
        if p.is_file() {
            return FontStatus::Installed { path: Some(p) };
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(win_dir) = std::env::var_os("WINDIR").filter(|v| !v.is_empty()) {
            let sys_p = PathBuf::from(win_dir).join("Fonts").join(asset.filename);
            if sys_p.is_file() {
                return FontStatus::Installed { path: Some(sys_p) };
            }
        }
        if windows_registry_has_font(asset) {
            return FontStatus::Installed { path: None };
        }
    }
    #[cfg(target_os = "macos")]
    {
        let sys_p = PathBuf::from("/Library/Fonts").join(asset.filename);
        if sys_p.is_file() {
            return FontStatus::Installed { path: Some(sys_p) };
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let sys_p = PathBuf::from("/usr/share/fonts/shadhin").join(asset.filename);
        if sys_p.is_file() {
            return FontStatus::Installed { path: Some(sys_p) };
        }
        let fc_query = if asset.id == FontId::BengaliSansBold {
            format!(":family={}:style=Bold", asset.family)
        } else {
            format!(":family={}", asset.family)
        };
        if linux_fc_list_matches(&fc_query) {
            return FontStatus::Installed { path: None };
        }
    }
    FontStatus::Missing
}

/// Probes all fonts in `FONT_CATALOG` (intended for a single background thread after tray startup).
pub fn detect_all_fonts() -> Vec<(FontId, FontStatus)> {
    FONT_CATALOG
        .iter()
        .map(|asset| (asset.id, detect_font(asset)))
        .collect()
}

/// Backwards-compatible helper detecting `Noto Sans Syloti Nagri`.
pub fn detect_syloti_font() -> SylotiFontStatus {
    detect_font(font_asset(FontId::SylotiNagri))
}

/// Validates and atomically installs `src_ttf` for `asset` into the current user's OS font folder,
/// registering it with the OS font subsystem and notifying desktop apps.
pub fn install_font_for_user(asset: &FontAsset, src_ttf: &Path) -> Result<PathBuf, String> {
    let dest = stage_font_for_user(asset, src_ttf)?;
    finalize_font_batch(std::slice::from_ref(&dest))?;
    Ok(dest)
}

/// Copies and registers a single font without broadcasting `WM_FONTCHANGE` or running `fc-cache`
/// yet, so batch installs can call [`finalize_font_batch`] once.
pub fn stage_font_for_user(asset: &FontAsset, src_ttf: &Path) -> Result<PathBuf, String> {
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
            return Err("Font file is not a valid TrueType/OpenType font.".to_owned());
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
    let dest = fonts_dir.join(asset.filename);
    let tmp = fonts_dir.join(format!(".{}.tmp.{}", asset.filename, std::process::id()));
    let _ = fs::remove_file(&tmp);
    fs::copy(src_ttf, &tmp).map_err(|e| format!("Failed staging font copy: {e}"))?;
    if let Err(err) = fs::rename(&tmp, &dest) {
        let _ = fs::remove_file(&tmp);
        if dest.is_file() {
            register_installed_font(asset, &dest)?;
            return Ok(dest);
        }
        return Err(format!(
            "Failed installing font into {}: {err}",
            dest.display()
        ));
    }
    register_installed_font(asset, &dest)?;
    Ok(dest)
}

/// Refreshes OS font caches once after staging one or more fonts.
pub fn finalize_font_batch(installed: &[PathBuf]) -> Result<(), String> {
    if installed.is_empty() {
        return Ok(());
    }
    #[cfg(target_os = "windows")]
    {
        // SAFETY: `SendNotifyMessageW` with `HWND_BROADCAST` and `WM_FONTCHANGE` takes no Rust
        // pointers and broadcasts font-table updates asynchronously without blocking the UI thread.
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::SendNotifyMessageW(
                windows::Win32::UI::WindowsAndMessaging::HWND_BROADCAST,
                windows::Win32::UI::WindowsAndMessaging::WM_FONTCHANGE,
                windows::Win32::Foundation::WPARAM(0),
                windows::Win32::Foundation::LPARAM(0),
            );
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(dir) = installed.first().and_then(|p| p.parent()) {
            let _ = std::process::Command::new("fc-cache")
                .args(["-f", &dir.to_string_lossy()])
                .status();
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = installed;
    }
    Ok(())
}

/// Backwards-compatible single-font installer for `Noto Sans Syloti Nagri`.
pub fn install_font_file_for_user(src_ttf: &Path) -> Result<PathBuf, String> {
    install_font_for_user(font_asset(FontId::SylotiNagri), src_ttf)
}

#[cfg(target_os = "windows")]
fn register_installed_font(asset: &FontAsset, dest: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let dest_str = dest.to_string_lossy().into_owned();
    let status = Command::new("reg.exe")
        .args([
            "add",
            r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\Fonts",
            "/v",
            asset.registry_label,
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
    // SAFETY: `wide` is a valid NUL-terminated UTF-16 path living for the full call.
    unsafe {
        let _ =
            windows::Win32::Graphics::Gdi::AddFontResourceW(windows::core::PCWSTR(wide.as_ptr()));
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn windows_registry_has_font(asset: &FontAsset) -> bool {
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

    let mut labels = Vec::with_capacity(2);
    labels.push(asset.registry_label);
    if let Some(alt) = asset.alt_registry_label {
        labels.push(alt);
    }

    for label in labels {
        let val_name: Vec<u16> = OsStr::new(label)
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
    }
    false
}

#[cfg(all(unix, not(target_os = "macos")))]
fn register_installed_font(_asset: &FontAsset, _dest: &Path) -> Result<(), String> {
    // Fontconfig discovers files placed under `$XDG_DATA_HOME/fonts/shadhin`;
    // `finalize_font_batch` runs `fc-cache -f <dir>` once per batch.
    Ok(())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn linux_fc_list_matches(pattern: &str) -> bool {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    let Ok(mut child) = Command::new("fc-list")
        .args([pattern])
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
fn register_installed_font(_asset: &FontAsset, _dest: &Path) -> Result<(), String> {
    // CoreText automatically discovers fonts placed in `~/Library/Fonts`.
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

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
    fn catalog_entries_are_unique_and_sha256_pinned() {
        let mut ids = HashSet::new();
        let mut filenames = HashSet::new();
        for asset in FONT_CATALOG {
            assert!(ids.insert(asset.id), "duplicate FontId {:?}", asset.id);
            assert!(
                filenames.insert(asset.filename),
                "duplicate filename {}",
                asset.filename
            );
            assert!(!asset.family.is_empty());
            assert!(!asset.preview_text.is_empty());
            assert!(asset.url.starts_with("https://"));
            assert_eq!(asset.sha256.len(), 64);
            assert!(
                asset
                    .sha256
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            );
            assert_eq!(font_asset(asset.id).filename, asset.filename);
        }
        assert_eq!(FONT_CATALOG.len(), FontId::ALL.len());
    }

    #[test]
    fn rejects_corrupt_source_file_on_install() {
        let dir = std::env::temp_dir().join(format!("shadhin_font_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        let bad = dir.join("not_a_font.ttf");
        fs::write(&bad, b"<html>404</html>").expect("write");
        for asset in FONT_CATALOG {
            assert!(install_font_for_user(asset, &bad).is_err());
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn user_fonts_dir_is_non_empty_when_env_present() {
        if let Some(d) = user_fonts_dir() {
            assert!(d.to_string_lossy().to_ascii_lowercase().contains("fonts"));
        }
    }
}

//! COM CLSID registry registration, TSF language profiles, and AppContainer category tags.

use windows::core::{BOOL, GUID, PCSTR, PCWSTR};
use windows::Win32::Foundation::{FreeLibrary, E_FAIL, HMODULE, MAX_PATH, S_FALSE, S_OK};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW, HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE,
    KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{LoadKeyboardLayoutW, HKL, KLF_ACTIVATE};
use windows::Win32::UI::TextServices::{
    CLSID_TF_CategoryMgr, CLSID_TF_InputProcessorProfiles, ITfCategoryMgr,
    ITfInputProcessorProfileMgr, GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER,
    GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT, GUID_TFCAT_TIPCAP_SECUREMODE,
    GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT, GUID_TFCAT_TIPCAP_UIELEMENTENABLED, GUID_TFCAT_TIP_KEYBOARD,
    TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE, TF_IPPMF_ENABLEPROFILE, TF_IPPMF_FORSESSION,
    TF_PROFILETYPE_INPUTPROCESSOR,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_SETDEFAULTINPUTLANG,
};

use crate::keymap::{
    clsid_registry_path, format_guid, CLSID_BANGLA_TIP_BYTES, GUID_BANGLA_PROFILE_PHONETIC_BYTES,
    LANGID_BN_BD, LANGID_BN_IN,
};

pub const CLSID_BANGLA_TIP: GUID = GUID::from_values(
    CLSID_BANGLA_TIP_BYTES.0,
    CLSID_BANGLA_TIP_BYTES.1,
    CLSID_BANGLA_TIP_BYTES.2,
    CLSID_BANGLA_TIP_BYTES.3,
);

pub const GUID_BANGLA_PROFILE_PHONETIC: GUID = GUID::from_values(
    GUID_BANGLA_PROFILE_PHONETIC_BYTES.0,
    GUID_BANGLA_PROFILE_PHONETIC_BYTES.1,
    GUID_BANGLA_PROFILE_PHONETIC_BYTES.2,
    GUID_BANGLA_PROFILE_PHONETIC_BYTES.3,
);

fn to_wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(core::iter::once(0)).collect()
}

fn as_utf16_bytes(wide: &[u16]) -> &[u8] {
    unsafe { core::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2) }
}

fn current_module_path_wide(hmodule: HMODULE) -> windows::core::Result<Vec<u16>> {
    let mut buf = vec![0u16; MAX_PATH as usize * 2];
    let len = unsafe { GetModuleFileNameW(Some(hmodule), &mut buf) };
    if len == 0 {
        return Err(windows::core::Error::from(E_FAIL));
    }
    buf.truncate(len as usize);
    buf.push(0);
    Ok(buf)
}

fn set_reg_sz(
    subkey: &str,
    value_name: Option<&str>,
    data_wide_nul: &[u16],
) -> windows::core::Result<()> {
    let subkey_w = to_wide_nul(subkey);
    let val_w = value_name.map(to_wide_nul);
    let mut hkey = HKEY::default();
    let err = unsafe {
        RegCreateKeyExW(
            HKEY_CLASSES_ROOT,
            PCWSTR(subkey_w.as_ptr()),
            Some(0),
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
    };
    if err.0 != 0 {
        return Err(windows::core::Error::from(E_FAIL));
    }
    let val_ptr = val_w
        .as_ref()
        .map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr()));
    let set_err = unsafe {
        RegSetValueExW(
            hkey,
            val_ptr,
            Some(0),
            REG_SZ,
            Some(as_utf16_bytes(data_wide_nul)),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if set_err.0 != 0 {
        return Err(windows::core::Error::from(E_FAIL));
    }
    Ok(())
}

pub fn register_server(hmodule: HMODULE) -> windows::core::Result<()> {
    let clsid = clsid_registry_path();
    let base_key = format!("CLSID\\{clsid}");
    let inproc_key = format!("CLSID\\{clsid}\\InprocServer32");
    let dll_path_w = current_module_path_wide(hmodule)?;

    set_reg_sz(&base_key, None, &to_wide_nul("Shadhin (Offline Phonetic)"))?;
    set_reg_sz(&inproc_key, None, &dll_path_w)?;
    set_reg_sz(
        &inproc_key,
        Some("ThreadingModel"),
        &to_wide_nul("Apartment"),
    )?;

    let dll_no_nul = &dll_path_w[..dll_path_w.len().saturating_sub(1)];
    let desc_w: Vec<u16> = "Shadhin".encode_utf16().collect();

    unsafe {
        let profile_mgr: ITfInputProcessorProfileMgr =
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;

        for &langid in &[LANGID_BN_BD, LANGID_BN_IN] {
            profile_mgr.RegisterProfile(
                &CLSID_BANGLA_TIP,
                langid,
                &GUID_BANGLA_PROFILE_PHONETIC,
                &desc_w,
                dll_no_nul,
                0, // PE icon resource ID 1
                HKL::default(),
                0,
                true,
                0,
            )?;
        }

        let cat_mgr: ITfCategoryMgr =
            CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)?;
        // Essential categories required for keyboard + UWP/AppContainer discovery.
        for cat in [GUID_TFCAT_TIP_KEYBOARD, GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT] {
            cat_mgr.RegisterCategory(&CLSID_BANGLA_TIP, &cat, &CLSID_BANGLA_TIP)?;
        }
        // Optional capabilities degrade gracefully on locked-down Windows SKUs instead of aborting.
        for cat in [
            GUID_TFCAT_TIPCAP_UIELEMENTENABLED,
            GUID_TFCAT_TIPCAP_SECUREMODE,
            GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
            GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER,
        ] {
            let _ = cat_mgr.RegisterCategory(&CLSID_BANGLA_TIP, &cat, &CLSID_BANGLA_TIP);
        }
    }

    activate_tip_profile(true);

    Ok(())
}

/// Immediately switches the active interactive desktop session to Shadhin (`bn-BD`) without
/// requiring the user to press `Win+Space`. Intended to be run under the interactive user token
/// (e.g. via `rundll32.exe bangla_windows_tsf.dll,ActivateShadhinProfile`).
pub fn activate_profile_for_session() -> windows::core::Result<()> {
    // Respect explicit user disable flag before switching the active Windows profile.
    if let Some(cfg_dir) = bangla_core::default_config_dir() {
        let cfg = bangla_core::load_config_dir(&cfg_dir);
        if !cfg.activation.auto_activate {
            return Ok(());
        }
    }

    struct ComGuard(bool);
    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() };
            }
        }
    }

    let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let _com_guard = ComGuard(hr == S_OK || hr == S_FALSE);

    activate_tip_profile(true);

    unsafe {
        let profile_mgr: ITfInputProcessorProfileMgr =
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
        profile_mgr.ActivateProfile(
            TF_PROFILETYPE_INPUTPROCESSOR,
            LANGID_BN_BD,
            &CLSID_BANGLA_TIP,
            &GUID_BANGLA_PROFILE_PHONETIC,
            HKL::default(),
            TF_IPPMF_FORSESSION | TF_IPPMF_ENABLEPROFILE | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
        )?;

        let klid_w = to_wide_nul(&format!("{LANGID_BN_BD:08X}"));
        if let Ok(mut hkl) = LoadKeyboardLayoutW(PCWSTR(klid_w.as_ptr()), KLF_ACTIVATE) {
            if !hkl.0.is_null() {
                let _ = SystemParametersInfoW(
                    SPI_SETDEFAULTINPUTLANG,
                    0,
                    Some((&mut hkl as *mut HKL).cast::<core::ffi::c_void>()),
                    SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
                );
            }
        }
    }

    Ok(())
}

/// Enables/selects (or removes) the `bn-BD` TSF keyboard profile via `input.dll` so users can
/// press `F12` right away without visiting Windows Language Settings.
fn activate_tip_profile(install: bool) {
    type TipFn = unsafe extern "system" fn(PCWSTR, u32) -> BOOL;
    let tip_desc = format!(
        "{:04X}:{}{}",
        LANGID_BN_BD,
        format_guid(CLSID_BANGLA_TIP_BYTES),
        format_guid(GUID_BANGLA_PROFILE_PHONETIC_BYTES)
    );
    let tip_w = to_wide_nul(&tip_desc);
    let input_dll_w = to_wide_nul("input.dll");

    unsafe {
        let Ok(hmod) = LoadLibraryW(PCWSTR(input_dll_w.as_ptr())) else {
            return;
        };
        if let Some(proc_addr) =
            GetProcAddress(hmod, PCSTR(c"InstallLayoutOrTip".as_ptr() as *const u8))
        {
            let install_fn: TipFn = core::mem::transmute(proc_addr);
            let flags = if install { 0 } else { 1 }; // ILOT_DEFAULT = 0, ILOT_UNINSTALL = 1
            let _ = install_fn(PCWSTR(tip_w.as_ptr()), flags);
        }
        if install {
            if let Some(proc_addr) =
                GetProcAddress(hmod, PCSTR(c"SetDefaultLayoutOrTip".as_ptr() as *const u8))
            {
                let default_fn: TipFn = core::mem::transmute(proc_addr);
                let _ = default_fn(PCWSTR(tip_w.as_ptr()), 0);
            }
        }
        let _ = FreeLibrary(hmod);
    }
}

fn clear_input_method_override_if_ours() {
    let tip_desc = format!(
        "{:04X}:{}{}",
        LANGID_BN_BD,
        format_guid(CLSID_BANGLA_TIP_BYTES),
        format_guid(GUID_BANGLA_PROFILE_PHONETIC_BYTES)
    );
    let subkey_w = to_wide_nul(r"Control Panel\International\User Profile");
    let value_w = to_wide_nul("InputMethodOverride");
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            Some(0),
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            &mut hkey,
        )
        .0 != 0
        {
            return;
        }
        let mut val_type = REG_VALUE_TYPE::default();
        let mut cb_data = 0u32;
        let query_ok = RegQueryValueExW(
            hkey,
            PCWSTR(value_w.as_ptr()),
            None,
            Some(&mut val_type),
            None,
            Some(&mut cb_data),
        )
        .0 == 0;
        if query_ok && val_type == REG_SZ && (2..=1024).contains(&cb_data) {
            let mut buf = vec![0u16; (cb_data as usize).div_ceil(2)];
            let mut read_len = (buf.len() * 2) as u32;
            if RegQueryValueExW(
                hkey,
                PCWSTR(value_w.as_ptr()),
                None,
                Some(&mut val_type),
                Some(buf.as_mut_ptr().cast::<u8>()),
                Some(&mut read_len),
            )
            .0 == 0
            {
                let units = (read_len as usize / 2).min(buf.len());
                let trimmed = &buf[..units];
                let end = trimmed
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(trimmed.len());
                let current = String::from_utf16_lossy(&trimmed[..end]);
                if current.eq_ignore_ascii_case(&tip_desc) {
                    let _ = RegDeleteValueW(hkey, PCWSTR(value_w.as_ptr()));
                }
            }
        }
        let _ = RegCloseKey(hkey);
    }
}

pub fn unregister_server() -> windows::core::Result<()> {
    clear_input_method_override_if_ours();
    activate_tip_profile(false);
    unsafe {
        if let Ok(cat_mgr) =
            CoCreateInstance::<_, ITfCategoryMgr>(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)
        {
            for cat in [
                GUID_TFCAT_TIP_KEYBOARD,
                GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
                GUID_TFCAT_TIPCAP_UIELEMENTENABLED,
                GUID_TFCAT_TIPCAP_SECUREMODE,
                GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
                GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER,
            ] {
                let _ = cat_mgr.UnregisterCategory(&CLSID_BANGLA_TIP, &cat, &CLSID_BANGLA_TIP);
            }
        }
        if let Ok(profile_mgr) = CoCreateInstance::<_, ITfInputProcessorProfileMgr>(
            &CLSID_TF_InputProcessorProfiles,
            None,
            CLSCTX_INPROC_SERVER,
        ) {
            for &langid in &[LANGID_BN_BD, LANGID_BN_IN] {
                let _ = profile_mgr.UnregisterProfile(
                    &CLSID_BANGLA_TIP,
                    langid,
                    &GUID_BANGLA_PROFILE_PHONETIC,
                    0,
                );
            }
        }
    }

    let clsid_key = to_wide_nul(&format!("CLSID\\{}", clsid_registry_path()));
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CLASSES_ROOT, PCWSTR(clsid_key.as_ptr()));
    }
    Ok(())
}

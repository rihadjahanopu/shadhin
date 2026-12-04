//! COM CLSID registry registration, TSF language profiles, and AppContainer category tags.

use windows::core::{BOOL, GUID, PCSTR, PCWSTR};
use windows::Win32::Foundation::{FreeLibrary, E_FAIL, HMODULE, MAX_PATH};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW, HKEY, HKEY_CLASSES_ROOT,
    KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
};
use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
use windows::Win32::UI::TextServices::{
    CLSID_TF_CategoryMgr, CLSID_TF_InputProcessorProfiles, ITfCategoryMgr,
    ITfInputProcessorProfileMgr, GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER,
    GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT, GUID_TFCAT_TIPCAP_SECUREMODE,
    GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT, GUID_TFCAT_TIPCAP_UIELEMENTENABLED,
    GUID_TFCAT_TIP_KEYBOARD,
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

fn set_reg_sz(subkey: &str, value_name: Option<&str>, data_wide_nul: &[u16]) -> windows::core::Result<()> {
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

    set_reg_sz(&base_key, None, &to_wide_nul("Bangla IME (Offline Phonetic)"))?;
    set_reg_sz(&inproc_key, None, &dll_path_w)?;
    set_reg_sz(&inproc_key, Some("ThreadingModel"), &to_wide_nul("Apartment"))?;

    let dll_no_nul = &dll_path_w[..dll_path_w.len().saturating_sub(1)];
    let desc_w: Vec<u16> = "Bangla (Phonetic)".encode_utf16().collect();

    unsafe {
        let profile_mgr: ITfInputProcessorProfileMgr = CoCreateInstance(
            &CLSID_TF_InputProcessorProfiles,
            None,
            CLSCTX_INPROC_SERVER,
        )?;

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
        for cat in [
            GUID_TFCAT_TIP_KEYBOARD,
            GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
            GUID_TFCAT_TIPCAP_UIELEMENTENABLED,
            GUID_TFCAT_TIPCAP_SECUREMODE,
            GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
            GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER,
        ] {
            cat_mgr.RegisterCategory(&CLSID_BANGLA_TIP, &cat, &CLSID_BANGLA_TIP)?;
        }
    }

    activate_tip_profile(true);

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
            if let Some(proc_addr) = GetProcAddress(
                hmod,
                PCSTR(c"SetDefaultLayoutOrTip".as_ptr() as *const u8),
            ) {
                let default_fn: TipFn = core::mem::transmute(proc_addr);
                let _ = default_fn(PCWSTR(tip_w.as_ptr()), 0);
            }
        }
        let _ = FreeLibrary(hmod);
    }
}

pub fn unregister_server() -> windows::core::Result<()> {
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

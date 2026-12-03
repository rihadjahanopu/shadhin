//! Windows 10/11 Text Services Framework (TSF) COM DLL (`bangla_windows_tsf.dll`).

pub mod keymap;

#[cfg(windows)]
mod candidate_ui;
#[cfg(windows)]
mod com;
#[cfg(windows)]
mod edit_session;
#[cfg(windows)]
mod register;

#[cfg(windows)]
mod dll_exports {
    use core::ffi::c_void;
    use std::sync::atomic::{AtomicIsize, Ordering};

    use windows::core::{Interface, BOOL, GUID, HRESULT};
    use windows::Win32::Foundation::{
        CLASS_E_CLASSNOTAVAILABLE, E_FAIL, E_POINTER, HINSTANCE, HMODULE, S_FALSE, S_OK,
    };
    use windows::Win32::System::Com::IClassFactory;
    use windows::Win32::System::LibraryLoader::DisableThreadLibraryCalls;
    use windows::Win32::System::SystemServices::DLL_PROCESS_ATTACH;

    use crate::com::{BanglaClassFactory, ACTIVE_COM_OBJECTS};
    use crate::register::{register_server, unregister_server, CLSID_BANGLA_TIP};

    static MODULE_HANDLE: AtomicIsize = AtomicIsize::new(0);

    #[no_mangle]
    pub extern "system" fn DllMain(
        hinst_dll: HINSTANCE,
        fdw_reason: u32,
        _lpv_reserved: *mut c_void,
    ) -> BOOL {
        if fdw_reason == DLL_PROCESS_ATTACH {
            MODULE_HANDLE.store(hinst_dll.0 as isize, Ordering::SeqCst);
            let hmod = HMODULE(hinst_dll.0);
            unsafe {
                let _ = DisableThreadLibraryCalls(hmod);
            }
        }
        BOOL(1)
    }

    #[no_mangle]
    pub extern "system" fn DllGetClassObject(
        rclsid: *const GUID,
        riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> HRESULT {
        if rclsid.is_null() || riid.is_null() || ppv.is_null() {
            return E_POINTER;
        }
        unsafe {
            *ppv = core::ptr::null_mut();
            if *rclsid != CLSID_BANGLA_TIP {
                return CLASS_E_CLASSNOTAVAILABLE;
            }
            let hinst = HINSTANCE(MODULE_HANDLE.load(Ordering::SeqCst) as *mut c_void);
            let factory: IClassFactory = BanglaClassFactory::new(hinst).into();
            factory.query(&*riid, ppv)
        }
    }

    #[no_mangle]
    pub extern "system" fn DllCanUnloadNow() -> HRESULT {
        if ACTIVE_COM_OBJECTS.load(Ordering::Relaxed) == 0 {
            S_OK
        } else {
            S_FALSE
        }
    }

    #[no_mangle]
    pub extern "system" fn DllRegisterServer() -> HRESULT {
        let hmod = HMODULE(MODULE_HANDLE.load(Ordering::SeqCst) as *mut c_void);
        match register_server(hmod) {
            Ok(()) => S_OK,
            Err(_) => E_FAIL,
        }
    }

    #[no_mangle]
    pub extern "system" fn DllUnregisterServer() -> HRESULT {
        match unregister_server() {
            Ok(()) => S_OK,
            Err(_) => E_FAIL,
        }
    }
}

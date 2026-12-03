use std::ffi::CStr;
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::ptr;

use bangla_core::{Engine, EngineAction, KeyCode, KeyEvent, LayoutKind, Modifiers};

pub const BANGLA_OK: i32 = 0;
pub const BANGLA_ERR_NULL: i32 = -1;
pub const BANGLA_ERR_INVALID_ARG: i32 = -2;
pub const BANGLA_ERR_IO: i32 = -3;
pub const BANGLA_ERR_PANIC: i32 = -99;

/// C-compatible input key event.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct BanglaKeyEvent {
    pub keyval: u32,
    pub ascii: u8,
    pub modifiers: u32,
    pub is_press: u8,
}

/// C-compatible key event processing result.
///
/// UTF-8 pointers (`preedit_utf8`, `commit_utf8`) are valid until the next
/// mutating call on the same `BanglaEngine` instance or `bangla_engine_free`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct BanglaOutput {
    pub status: i32,
    pub consume: u8,
    pub preedit_utf8: *const u8,
    pub preedit_len: usize,
    pub commit_utf8: *const u8,
    pub commit_len: usize,
    pub candidate_count: usize,
    pub selected_candidate: usize,
    pub cursor_chars: usize,
}

impl Default for BanglaOutput {
    fn default() -> Self {
        Self {
            status: BANGLA_OK,
            consume: 0,
            preedit_utf8: ptr::null(),
            preedit_len: 0,
            commit_utf8: ptr::null(),
            commit_len: 0,
            candidate_count: 0,
            selected_candidate: 0,
            cursor_chars: 0,
        }
    }
}

/// Opaque FFI handle owning a `bangla_core::Engine` and reusable output buffers.
pub struct BanglaEngine {
    inner: Engine,
    preedit_buf: Vec<u8>,
    commit_buf: Vec<u8>,
    candidate_bufs: Vec<Vec<u8>>,
}

impl BanglaEngine {
    fn from_engine(inner: Engine) -> Self {
        Self {
            inner,
            preedit_buf: Vec::new(),
            commit_buf: Vec::new(),
            candidate_bufs: Vec::new(),
        }
    }

    fn sync_output(&mut self, action: EngineAction) -> BanglaOutput {
        self.preedit_buf.clear();
        self.preedit_buf.extend_from_slice(action.preedit.as_bytes());

        self.commit_buf.clear();
        self.commit_buf.extend_from_slice(action.commit.as_bytes());

        self.candidate_bufs.clear();
        for cand in &action.candidates {
            self.candidate_bufs.push(cand.as_bytes().to_vec());
        }

        BanglaOutput {
            status: BANGLA_OK,
            consume: u8::from(action.consume),
            preedit_utf8: if self.preedit_buf.is_empty() {
                ptr::null()
            } else {
                self.preedit_buf.as_ptr()
            },
            preedit_len: self.preedit_buf.len(),
            commit_utf8: if self.commit_buf.is_empty() {
                ptr::null()
            } else {
                self.commit_buf.as_ptr()
            },
            commit_len: self.commit_buf.len(),
            candidate_count: self.candidate_bufs.len(),
            selected_candidate: action.selected_candidate,
            cursor_chars: action.cursor_chars,
        }
    }
}

fn error_output(status: i32) -> BanglaOutput {
    BanglaOutput {
        status,
        ..BanglaOutput::default()
    }
}

/// Creates a new engine instance backed by the embedded offline FST dictionary.
#[no_mangle]
pub extern "C" fn bangla_engine_new() -> *mut BanglaEngine {
    catch_unwind(|| Box::into_raw(Box::new(BanglaEngine::from_engine(Engine::new()))))
        .unwrap_or(ptr::null_mut())
}

/// Creates a new engine instance backed by an `.fst` dictionary at `dict_path_utf8`.
///
/// # Safety
/// `dict_path_utf8` must be a valid NUL-terminated UTF-8 C string or null.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_new_with_dict_path(
    dict_path_utf8: *const c_char,
) -> *mut BanglaEngine {
    catch_unwind(AssertUnwindSafe(|| {
        if dict_path_utf8.is_null() {
            return bangla_engine_new();
        }
        // SAFETY: Caller guarantees NUL-terminated string pointer when non-null.
        let Ok(cstr) = unsafe { CStr::from_ptr(dict_path_utf8) }.to_str() else {
            return ptr::null_mut();
        };
        match Engine::with_dict_path(Path::new(cstr)) {
            Ok(engine) => Box::into_raw(Box::new(BanglaEngine::from_engine(engine))),
            Err(_) => ptr::null_mut(),
        }
    }))
    .unwrap_or(ptr::null_mut())
}

/// Frees an engine instance created by `bangla_engine_new*`.
///
/// # Safety
/// `engine` must be either null or a pointer previously returned by `bangla_engine_new*`
/// and not yet freed.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_free(engine: *mut BanglaEngine) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !engine.is_null() {
            // SAFETY: Pointer came from `Box::into_raw` in `bangla_engine_new*`.
            drop(unsafe { Box::from_raw(engine) });
        }
    }));
}

/// Sets active layout (`0 = Phonetic`, `1 = Probhat`, `2 = Jatiya`).
///
/// # Safety
/// `engine` must be a valid non-null pointer to `BanglaEngine`.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_set_layout(
    engine: *mut BanglaEngine,
    layout: u8,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return BANGLA_ERR_NULL;
        }
        let Some(kind) = LayoutKind::from_u8(layout) else {
            return BANGLA_ERR_INVALID_ARG;
        };
        // SAFETY: Caller guarantees unique mutable access to non-null `engine`.
        let handle = unsafe { &mut *engine };
        handle.inner.set_layout(kind);
        BANGLA_OK
    }))
    .unwrap_or(BANGLA_ERR_PANIC)
}

/// Processes a single normalized key event.
///
/// # Safety
/// `engine` must be a valid non-null pointer to `BanglaEngine`.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_process_key(
    engine: *mut BanglaEngine,
    event: BanglaKeyEvent,
) -> BanglaOutput {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return error_output(BANGLA_ERR_NULL);
        }
        // SAFETY: Caller guarantees unique mutable access to non-null `engine`.
        let handle = unsafe { &mut *engine };
        let ev = KeyEvent {
            code: KeyCode::from_u32(event.keyval),
            ascii: event.ascii,
            modifiers: Modifiers::from_bits_truncate(event.modifiers),
            is_press: event.is_press != 0,
        };
        let action = handle.inner.process_key(ev);
        handle.sync_output(action)
    }))
    .unwrap_or_else(|_| error_output(BANGLA_ERR_PANIC))
}

/// Resets active composition without committing text.
///
/// # Safety
/// `engine` must be a valid non-null pointer to `BanglaEngine`.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_reset(engine: *mut BanglaEngine) -> BanglaOutput {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return error_output(BANGLA_ERR_NULL);
        }
        // SAFETY: Caller guarantees unique mutable access to non-null `engine`.
        let handle = unsafe { &mut *engine };
        let action = handle.inner.reset();
        handle.sync_output(action)
    }))
    .unwrap_or_else(|_| error_output(BANGLA_ERR_PANIC))
}

/// Flushes and commits active preedit text (e.g., on focus-out).
///
/// # Safety
/// `engine` must be a valid non-null pointer to `BanglaEngine`.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_commit_preedit(
    engine: *mut BanglaEngine,
) -> BanglaOutput {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return error_output(BANGLA_ERR_NULL);
        }
        // SAFETY: Caller guarantees unique mutable access to non-null `engine`.
        let handle = unsafe { &mut *engine };
        let action = handle.inner.commit_preedit();
        handle.sync_output(action)
    }))
    .unwrap_or_else(|_| error_output(BANGLA_ERR_PANIC))
}

/// Selects candidate `index` and commits it immediately.
///
/// # Safety
/// `engine` must be a valid non-null pointer to `BanglaEngine`.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_select_candidate(
    engine: *mut BanglaEngine,
    index: usize,
) -> BanglaOutput {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return error_output(BANGLA_ERR_NULL);
        }
        // SAFETY: Caller guarantees unique mutable access to non-null `engine`.
        let handle = unsafe { &mut *engine };
        match handle.inner.select_candidate(index) {
            Some(action) => handle.sync_output(action),
            None => error_output(BANGLA_ERR_INVALID_ARG),
        }
    }))
    .unwrap_or_else(|_| error_output(BANGLA_ERR_PANIC))
}

/// Registers a runtime user-defined Bengali word in the session overlay dictionary.
///
/// # Safety
/// `engine` must be a valid non-null pointer to `BanglaEngine`, and `word_utf8`
/// must be a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_add_user_word(
    engine: *mut BanglaEngine,
    word_utf8: *const c_char,
    freq: u64,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() || word_utf8.is_null() {
            return BANGLA_ERR_NULL;
        }
        // SAFETY: Caller guarantees non-null valid C string.
        let Ok(word) = unsafe { CStr::from_ptr(word_utf8) }.to_str() else {
            return BANGLA_ERR_INVALID_ARG;
        };
        // SAFETY: Caller guarantees unique mutable access to non-null `engine`.
        let handle = unsafe { &mut *engine };
        if handle.inner.add_user_word(word, freq) {
            BANGLA_OK
        } else {
            BANGLA_ERR_INVALID_ARG
        }
    }))
    .unwrap_or(BANGLA_ERR_PANIC)
}

/// Returns a pointer and byte length to candidate `index` UTF-8 bytes from the last output.
///
/// # Safety
/// `engine` must be valid; `out_len` must be non-null and writable.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_get_candidate(
    engine: *const BanglaEngine,
    index: usize,
    out_len: *mut usize,
) -> *const u8 {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() || out_len.is_null() {
            return ptr::null();
        }
        // SAFETY: Caller guarantees valid pointer to `engine` and `out_len`.
        let handle = unsafe { &*engine };
        let Some(buf) = handle.candidate_bufs.get(index) else {
            unsafe { *out_len = 0 };
            return ptr::null();
        };
        unsafe { *out_len = buf.len() };
        buf.as_ptr()
    }))
    .unwrap_or(ptr::null())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_lifecycle_and_transliteration_work() {
        let engine = bangla_engine_new();
        assert!(!engine.is_null());

        for &b in b"bangla" {
            let out = unsafe {
                bangla_engine_process_key(
                    engine,
                    BanglaKeyEvent {
                        keyval: 0,
                        ascii: b,
                        modifiers: 0,
                        is_press: 1,
                    },
                )
            };
            assert_eq!(out.status, BANGLA_OK);
            assert_eq!(out.consume, 1);
        }

        let commit = unsafe { bangla_engine_commit_preedit(engine) };
        assert_eq!(commit.status, BANGLA_OK);
        let text = unsafe { std::slice::from_raw_parts(commit.commit_utf8, commit.commit_len) };
        assert_eq!(std::str::from_utf8(text).expect("utf8"), "বাংলা");

        unsafe { bangla_engine_free(engine) };
    }

    #[test]
    fn null_pointer_guards_return_error_codes_without_panicking() {
        let out = unsafe {
            bangla_engine_process_key(
                ptr::null_mut(),
                BanglaKeyEvent {
                    keyval: 0,
                    ascii: b'a',
                    modifiers: 0,
                    is_press: 1,
                },
            )
        };
        assert_eq!(out.status, BANGLA_ERR_NULL);
        assert_eq!(unsafe { bangla_engine_set_layout(ptr::null_mut(), 0) }, BANGLA_ERR_NULL);
        assert_eq!(
            unsafe { bangla_engine_add_user_word(ptr::null_mut(), ptr::null(), 1) },
            BANGLA_ERR_NULL
        );
    }

    #[test]
    fn user_word_ffi_promotes_custom_vocabulary() {
        let engine = bangla_engine_new();
        assert!(!engine.is_null());
        let word = std::ffi::CString::new("রাস্ট").expect("cstr");
        assert_eq!(
            unsafe { bangla_engine_add_user_word(engine, word.as_ptr(), 9_000_000) },
            BANGLA_OK
        );

        for &b in b"rasT" {
            let out = unsafe {
                bangla_engine_process_key(
                    engine,
                    BanglaKeyEvent {
                        keyval: 0,
                        ascii: b,
                        modifiers: 0,
                        is_press: 1,
                    },
                )
            };
            assert_eq!(out.status, BANGLA_OK);
        }

        let commit = unsafe { bangla_engine_commit_preedit(engine) };
        let text = unsafe { std::slice::from_raw_parts(commit.commit_utf8, commit.commit_len) };
        assert_eq!(std::str::from_utf8(text).expect("utf8"), "রাস্ট");
        unsafe { bangla_engine_free(engine) };
    }
}

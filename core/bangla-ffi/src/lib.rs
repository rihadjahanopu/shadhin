use std::collections::VecDeque;
use std::ffi::CStr;
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::ptr;
use std::time::{Duration, Instant};

use bangla_core::{
    AppConfig, ConfigRevision, Engine, EngineAction, KeyCode, KeyEvent, LayoutKind, Modifiers,
    VoiceInboundCommand, VoiceIpcFrame, VoiceIpcSubscriber, MAX_CONFIG_BYTES,
};

const FFI_RELOAD_DEBOUNCE: Duration = Duration::from_millis(120);

pub const BANGLA_OK: i32 = 0;
pub const BANGLA_ERR_NULL: i32 = -1;
pub const BANGLA_ERR_INVALID_ARG: i32 = -2;
pub const BANGLA_ERR_IO: i32 = -3;
pub const BANGLA_ERR_PANIC: i32 = -99;

pub const BANGLA_CMD_NONE: i32 = 0;
pub const BANGLA_CMD_TOGGLE_VOICE: i32 = 1;
pub const BANGLA_CMD_TOGGLE_TOPBAR: i32 = 2;
pub const BANGLA_CMD_OPEN_LAYOUT_VIEWER: i32 = 3;
pub const BANGLA_CMD_OPEN_EMOJI_PICKER: i32 = 4;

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
    last_config_rev: Option<ConfigRevision>,
    last_reload_check: Option<Instant>,
    preedit_buf: Vec<u8>,
    commit_buf: Vec<u8>,
    candidate_arena: Vec<u8>,
    candidate_ranges: Vec<(usize, usize)>,
}

impl BanglaEngine {
    fn from_engine(mut inner: Engine) -> Self {
        let mut last_config_rev = None;
        let _ = inner.reload_default_config_if_revision_changed(&mut last_config_rev);
        Self {
            inner,
            last_config_rev,
            last_reload_check: Some(Instant::now()),
            preedit_buf: Vec::with_capacity(128),
            commit_buf: Vec::with_capacity(128),
            candidate_arena: Vec::with_capacity(512),
            candidate_ranges: Vec::with_capacity(10),
        }
    }

    fn sync_output(&mut self, action: EngineAction) -> BanglaOutput {
        self.preedit_buf.clear();
        self.preedit_buf
            .extend_from_slice(action.preedit.as_bytes());

        self.commit_buf.clear();
        self.commit_buf.extend_from_slice(action.commit.as_bytes());

        self.candidate_arena.clear();
        self.candidate_ranges.clear();
        for cand in &action.candidates {
            let bytes = cand.as_bytes();
            let start = self.candidate_arena.len();
            self.candidate_arena.extend_from_slice(bytes);
            let end = self.candidate_arena.len();
            self.candidate_ranges.push((start, end));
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
            candidate_count: self.candidate_ranges.len(),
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

/// Sets active layout (`0 = Phonetic`, `1 = Probhat`, `2 = Jatiya`, `7 = SylhetiPhonetic`).
///
/// # Safety
/// `engine` must be a valid non-null pointer to `BanglaEngine`.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_set_layout(engine: *mut BanglaEngine, layout: u8) -> i32 {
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

/// Returns active layout (`0 = Phonetic`, `1 = Probhat`, `2 = Jatiya`, `7 = SylhetiPhonetic`) or negative error code.
///
/// # Safety
/// `engine` must be a valid non-null pointer to `BanglaEngine`.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_get_layout(engine: *const BanglaEngine) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return BANGLA_ERR_NULL;
        }
        // SAFETY: Caller guarantees valid immutable reference to non-null `engine`.
        let handle = unsafe { &*engine };
        i32::from(handle.inner.layout() as u8)
    }))
    .unwrap_or(BANGLA_ERR_PANIC)
}

/// Applies OS-adapter startup defaults (`start_bangla_mode` & live IPC sync) to `engine`.
///
/// # Safety
/// `engine` must be a valid non-null pointer to `BanglaEngine`.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_sync_startup_mode(engine: *mut BanglaEngine) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return BANGLA_ERR_NULL;
        }
        // SAFETY: Caller guarantees unique mutable access to non-null `engine`.
        let handle = unsafe { &mut *engine };
        handle.inner.sync_startup_mode();
        BANGLA_OK
    }))
    .unwrap_or(BANGLA_ERR_PANIC)
}

/// Explicitly toggles Bangla input (`active != 0`) vs English pass-through (`active == 0`).
///
/// # Safety
/// `engine` must be a valid non-null pointer to `BanglaEngine`.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_set_bangla_mode(
    engine: *mut BanglaEngine,
    active: u8,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return BANGLA_ERR_NULL;
        }
        // SAFETY: Caller guarantees unique mutable access to non-null `engine`.
        let handle = unsafe { &mut *engine };
        let _ = handle.inner.set_bangla_mode(active != 0);
        BANGLA_OK
    }))
    .unwrap_or(BANGLA_ERR_PANIC)
}

/// Explicitly toggles Bangla input (`active != 0`) vs English pass-through (`active == 0`)
/// and returns any flushed composition text in `BanglaOutput`.
///
/// # Safety
/// `engine` must be a valid non-null pointer to `BanglaEngine`.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_set_bangla_mode_with_output(
    engine: *mut BanglaEngine,
    active: u8,
) -> BanglaOutput {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return error_output(BANGLA_ERR_NULL);
        }
        // SAFETY: Caller guarantees unique mutable access to non-null `engine`.
        let handle = unsafe { &mut *engine };
        let action = handle.inner.set_bangla_mode(active != 0);
        handle.sync_output(action)
    }))
    .unwrap_or_else(|_| error_output(BANGLA_ERR_PANIC))
}

/// Returns a `BANGLA_CMD_*` constant matching configured non-text host hotkeys
/// (`voice_hotkey`, `toggle_topbar_hotkey`, `layout_viewer_hotkey`, `emoji_picker_hotkey`), or `< 0` on error.
///
/// # Safety
/// `engine` must be a valid non-null pointer to `BanglaEngine`.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_match_host_command(
    engine: *const BanglaEngine,
    event: BanglaKeyEvent,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return BANGLA_ERR_NULL;
        }
        if event.is_press == 0 {
            return BANGLA_CMD_NONE;
        }
        // SAFETY: Caller guarantees valid immutable reference to non-null `engine`.
        let handle = unsafe { &*engine };
        match handle.inner.match_host_command(
            KeyCode::from_u32(event.keyval),
            event.ascii,
            Modifiers::from_bits_truncate(event.modifiers),
        ) {
            Some(VoiceInboundCommand::ToggleListening) => BANGLA_CMD_TOGGLE_VOICE,
            Some(VoiceInboundCommand::ToggleTopBar) => BANGLA_CMD_TOGGLE_TOPBAR,
            Some(VoiceInboundCommand::OpenLayoutViewer) => BANGLA_CMD_OPEN_LAYOUT_VIEWER,
            Some(VoiceInboundCommand::OpenEmojiPicker) => BANGLA_CMD_OPEN_EMOJI_PICKER,
            None => BANGLA_CMD_NONE,
        }
    }))
    .unwrap_or(BANGLA_ERR_PANIC)
}

/// Returns `1` when `event` matches the configured `voice_hotkey`, `0` otherwise, or `< 0` on error.
///
/// # Safety
/// `engine` must be a valid non-null pointer to `BanglaEngine`.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_matches_voice_hotkey(
    engine: *const BanglaEngine,
    event: BanglaKeyEvent,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        let cmd = unsafe { bangla_engine_match_host_command(engine, event) };
        if cmd < 0 {
            cmd
        } else {
            i32::from(cmd == BANGLA_CMD_TOGGLE_VOICE)
        }
    }))
    .unwrap_or(BANGLA_ERR_PANIC)
}

/// Returns `1` when Bangla input mode is active, `0` in English pass-through, or `< 0` on error.
///
/// # Safety
/// `engine` must be a valid non-null pointer to `BanglaEngine`.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_get_bangla_mode(engine: *const BanglaEngine) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return BANGLA_ERR_NULL;
        }
        // SAFETY: Caller guarantees valid immutable reference to non-null `engine`.
        let handle = unsafe { &*engine };
        i32::from(handle.inner.bangla_mode())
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
pub unsafe extern "C" fn bangla_engine_commit_preedit(engine: *mut BanglaEngine) -> BanglaOutput {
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

/// Applies serialized `AppConfig` INI bytes (`<= MAX_CONFIG_BYTES`) to `engine`.
///
/// # Safety
/// `engine` must be a valid non-null pointer to `BanglaEngine`, and `ini_utf8`
/// must remain valid for `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_apply_config_ini_utf8(
    engine: *mut BanglaEngine,
    ini_utf8: *const u8,
    len: usize,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() || ini_utf8.is_null() {
            return BANGLA_ERR_NULL;
        }
        if len > MAX_CONFIG_BYTES {
            return BANGLA_ERR_INVALID_ARG;
        }
        // SAFETY: Caller guarantees `ini_utf8` points to `len` readable bytes.
        let bytes = unsafe { std::slice::from_raw_parts(ini_utf8, len) };
        let Ok(ini_str) = std::str::from_utf8(bytes) else {
            return BANGLA_ERR_INVALID_ARG;
        };
        let cfg = AppConfig::from_ini(ini_str);
        // SAFETY: Caller guarantees unique mutable access to non-null `engine`.
        let handle = unsafe { &mut *engine };
        handle.inner.apply_config(&cfg);
        BANGLA_OK
    }))
    .unwrap_or(BANGLA_ERR_PANIC)
}

/// Registers a custom AutoCorrect Roman-to-Bengali rule in `engine`.
///
/// # Safety
/// `engine`, `roman_utf8`, and `bangla_utf8` must be valid NUL-terminated UTF-8 pointers.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_add_autocorrect_rule(
    engine: *mut BanglaEngine,
    roman_utf8: *const c_char,
    bangla_utf8: *const c_char,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() || roman_utf8.is_null() || bangla_utf8.is_null() {
            return BANGLA_ERR_NULL;
        }
        // SAFETY: Caller guarantees non-null NUL-terminated C strings.
        let Ok(roman) = unsafe { CStr::from_ptr(roman_utf8) }.to_str() else {
            return BANGLA_ERR_INVALID_ARG;
        };
        let Ok(bangla) = unsafe { CStr::from_ptr(bangla_utf8) }.to_str() else {
            return BANGLA_ERR_INVALID_ARG;
        };
        // SAFETY: Caller guarantees unique mutable access to non-null `engine`.
        let handle = unsafe { &mut *engine };
        if handle.inner.add_autocorrect_rule(roman, bangla) {
            BANGLA_OK
        } else {
            BANGLA_ERR_INVALID_ARG
        }
    }))
    .unwrap_or(BANGLA_ERR_PANIC)
}

/// Clears in-memory session learned words, bigrams, custom words, and AutoCorrect rules.
///
/// # Safety
/// `engine` must be a valid non-null pointer to `BanglaEngine`.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_clear_user_data(engine: *mut BanglaEngine) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return BANGLA_ERR_NULL;
        }
        // SAFETY: Caller guarantees unique mutable access to non-null `engine`.
        let handle = unsafe { &mut *engine };
        handle.inner.clear_user_data();
        BANGLA_OK
    }))
    .unwrap_or(BANGLA_ERR_PANIC)
}

/// Loads or replaces an optional memory-mapped personal overlay `.fst` dictionary.
///
/// # Safety
/// `engine` and `path_utf8` must be valid pointers (`path_utf8` NUL-terminated UTF-8).
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_load_overlay_fst_utf8(
    engine: *mut BanglaEngine,
    path_utf8: *const c_char,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() || path_utf8.is_null() {
            return BANGLA_ERR_NULL;
        }
        // SAFETY: Caller guarantees unique mutable access and valid NUL-terminated UTF-8 path.
        let handle = unsafe { &mut *engine };
        let Ok(path_str) = unsafe { CStr::from_ptr(path_utf8) }.to_str() else {
            return BANGLA_ERR_INVALID_ARG;
        };
        match handle.inner.load_overlay_fst_path(Path::new(path_str)) {
            Ok(()) => BANGLA_OK,
            Err(_) => BANGLA_ERR_IO,
        }
    }))
    .unwrap_or(BANGLA_ERR_PANIC)
}

/// Detaches any optional local overlay `.fst` dictionary from `engine`.
///
/// # Safety
/// `engine` must be a valid non-null pointer to `BanglaEngine`.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_clear_overlay_fst(engine: *mut BanglaEngine) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return BANGLA_ERR_NULL;
        }
        // SAFETY: Caller guarantees unique mutable access to non-null `engine`.
        let handle = unsafe { &mut *engine };
        handle.inner.clear_overlay_fst();
        BANGLA_OK
    }))
    .unwrap_or(BANGLA_ERR_PANIC)
}

/// Binds an explicit cache directory for persistent `learned_cache.bin` storage.
///
/// # Safety
/// `engine` and `dir_utf8` must be valid pointers (`dir_utf8` NUL-terminated UTF-8).
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_set_cache_dir(
    engine: *mut BanglaEngine,
    dir_utf8: *const c_char,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() || dir_utf8.is_null() {
            return BANGLA_ERR_NULL;
        }
        // SAFETY: Caller guarantees unique mutable access and valid NUL-terminated UTF-8 path.
        let handle = unsafe { &mut *engine };
        let Ok(dir_str) = unsafe { CStr::from_ptr(dir_utf8) }.to_str() else {
            return BANGLA_ERR_INVALID_ARG;
        };
        handle.inner.attach_cache_dir(Path::new(dir_str));
        BANGLA_OK
    }))
    .unwrap_or(BANGLA_ERR_PANIC)
}

/// Flushes dirty persistent smart word cache entries cleanly to disk.
///
/// # Safety
/// `engine` must be a valid non-null pointer to `BanglaEngine`.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_flush_cache(engine: *mut BanglaEngine) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return BANGLA_ERR_NULL;
        }
        // SAFETY: Caller guarantees unique mutable access to non-null `engine`.
        let handle = unsafe { &mut *engine };
        match handle.inner.flush_cache() {
            Ok(()) => BANGLA_OK,
            Err(_) => BANGLA_ERR_IO,
        }
    }))
    .unwrap_or(BANGLA_ERR_PANIC)
}

/// Clears learned smart word frequencies/contexts in memory and removes disk `learned_cache.bin`.
///
/// # Safety
/// `engine` must be a valid non-null pointer to `BanglaEngine`.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_clear_learned_cache(engine: *mut BanglaEngine) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return BANGLA_ERR_NULL;
        }
        // SAFETY: Caller guarantees unique mutable access to non-null `engine`.
        let handle = unsafe { &mut *engine };
        handle.inner.clear_learned_cache();
        BANGLA_OK
    }))
    .unwrap_or(BANGLA_ERR_PANIC)
}

/// Writes learned cache statistics into optional non-null output pointers.
///
/// # Safety
/// `engine` must be valid; any non-null output pointer must be aligned and writable.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_cache_stats(
    engine: *const BanglaEngine,
    out_unigrams: *mut u64,
    out_bigrams: *mut u64,
    out_trigrams: *mut u64,
    out_bytes: *mut u64,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return BANGLA_ERR_NULL;
        }
        // SAFETY: Caller guarantees valid pointer to `engine` and valid output pointers when non-null.
        let handle = unsafe { &*engine };
        let stats = handle.inner.cache_stats();
        if !out_unigrams.is_null() {
            unsafe { *out_unigrams = stats.unigrams as u64 };
        }
        if !out_bigrams.is_null() {
            unsafe { *out_bigrams = stats.bigrams as u64 };
        }
        if !out_trigrams.is_null() {
            unsafe { *out_trigrams = stats.trigrams as u64 };
        }
        if !out_bytes.is_null() {
            unsafe { *out_bytes = stats.file_bytes };
        }
        BANGLA_OK
    }))
    .unwrap_or(BANGLA_ERR_PANIC)
}

/// Cheaply checks user config directory revision (`config_epoch.seq` + file fingerprint)
/// and reloads shared settings when modified.
///
/// # Safety
/// `engine` must be a valid non-null pointer to `BanglaEngine`.
#[no_mangle]
pub unsafe extern "C" fn bangla_engine_reload_default_config(engine: *mut BanglaEngine) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if engine.is_null() {
            return BANGLA_ERR_NULL;
        }
        // SAFETY: Caller guarantees unique mutable access to non-null `engine`.
        let handle = unsafe { &mut *engine };
        let now = Instant::now();
        if !handle.inner.is_composing()
            && handle
                .last_reload_check
                .is_none_or(|prev| now.duration_since(prev) >= FFI_RELOAD_DEBOUNCE)
        {
            handle.last_reload_check = Some(now);
            let _ = handle
                .inner
                .reload_default_config_if_revision_changed(&mut handle.last_config_rev);
        } else {
            handle.inner.sync_live_mode_if_changed();
        }
        BANGLA_OK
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
        let Some(&(start, end)) = handle.candidate_ranges.get(index) else {
            unsafe { *out_len = 0 };
            return ptr::null();
        };
        let Some(buf) = handle.candidate_arena.get(start..end) else {
            unsafe { *out_len = 0 };
            return ptr::null();
        };
        unsafe { *out_len = buf.len() };
        buf.as_ptr()
    }))
    .unwrap_or(ptr::null())
}

/// C-compatible Voice IPC event returned by `bangla_voice_client_poll`.
///
/// `text_utf8` remains valid until the next `bangla_voice_client_poll` or
/// `bangla_voice_client_free` call on the same client.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct BanglaVoiceEvent {
    pub status: i32,
    pub op: u8,
    pub utterance_id: u64,
    pub confidence_bps: u16,
    pub text_utf8: *const u8,
    pub text_len: usize,
}

impl Default for BanglaVoiceEvent {
    fn default() -> Self {
        Self {
            status: BANGLA_OK,
            op: 0,
            utterance_id: 0,
            confidence_bps: 0,
            text_utf8: ptr::null(),
            text_len: 0,
        }
    }
}

/// Opaque FFI handle polling authenticated local Voice preedit/commits cleanly for C++/Swift IMEs.
pub struct BanglaVoiceClient {
    sub: VoiceIpcSubscriber,
    pending: VecDeque<VoiceIpcFrame>,
    text_buf: Vec<u8>,
}

/// Allocates a new `BanglaVoiceClient` handle initialized at the current latest IPC sequence.
#[no_mangle]
pub extern "C" fn bangla_voice_client_new() -> *mut BanglaVoiceClient {
    catch_unwind(|| {
        let client = Box::new(BanglaVoiceClient {
            sub: VoiceIpcSubscriber::new(),
            pending: VecDeque::new(),
            text_buf: Vec::new(),
        });
        Box::into_raw(client)
    })
    .unwrap_or(ptr::null_mut())
}

/// Frees a `BanglaVoiceClient` allocated by `bangla_voice_client_new`.
///
/// # Safety
/// `client` must be null or a valid pointer returned by `bangla_voice_client_new`.
#[no_mangle]
pub unsafe extern "C" fn bangla_voice_client_free(client: *mut BanglaVoiceClient) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !client.is_null() {
            // SAFETY: Caller transfers exclusive ownership of non-null `client`.
            drop(unsafe { Box::from_raw(client) });
        }
    }));
}

/// Syncs focus-in baseline sequence so previous window utterances are not replayed.
///
/// # Safety
/// `client` must be a valid non-null pointer to `BanglaVoiceClient`.
#[no_mangle]
pub unsafe extern "C" fn bangla_voice_client_sync_baseline(client: *mut BanglaVoiceClient) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if client.is_null() {
            return BANGLA_ERR_NULL;
        }
        // SAFETY: Caller guarantees unique mutable access to non-null `client`.
        let handle = unsafe { &mut *client };
        handle.sub.sync_baseline();
        handle.pending.clear();
        BANGLA_OK
    }))
    .unwrap_or(BANGLA_ERR_PANIC)
}

/// Polls next queued Voice IPC event (`1` = event written to `out_event`, `0` = none, `< 0` = error).
///
/// # Safety
/// `client` and `out_event` must be valid non-null pointers.
#[no_mangle]
pub unsafe extern "C" fn bangla_voice_client_poll(
    client: *mut BanglaVoiceClient,
    out_event: *mut BanglaVoiceEvent,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if client.is_null() || out_event.is_null() {
            return BANGLA_ERR_NULL;
        }
        // SAFETY: Caller guarantees valid pointers to `client` and writable `out_event`.
        let handle = unsafe { &mut *client };
        if handle.pending.is_empty() {
            for frame in handle.sub.poll_events() {
                handle.pending.push_back(frame);
            }
        }
        let Some(frame) = handle.pending.pop_front() else {
            unsafe { *out_event = BanglaVoiceEvent::default() };
            return 0;
        };
        handle.text_buf.clear();
        handle.text_buf.extend_from_slice(frame.text.as_bytes());
        unsafe {
            *out_event = BanglaVoiceEvent {
                status: BANGLA_OK,
                op: frame.op as u8,
                utterance_id: frame.utterance_id,
                confidence_bps: frame.confidence_bps,
                text_utf8: handle.text_buf.as_ptr(),
                text_len: handle.text_buf.len(),
            };
        }
        1
    }))
    .unwrap_or(BANGLA_ERR_PANIC)
}

/// Sends a non-blocking toggle-microphone signal from active OS IME hotkey to the Voice Host.
///
/// # Safety
/// `client` must be a valid non-null pointer to `BanglaVoiceClient`.
#[no_mangle]
pub unsafe extern "C" fn bangla_voice_client_request_toggle(client: *mut BanglaVoiceClient) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if client.is_null() {
            return BANGLA_ERR_NULL;
        }
        // SAFETY: Caller guarantees unique mutable access to non-null `client`.
        let handle = unsafe { &mut *client };
        if handle.sub.request_toggle_listening() {
            BANGLA_OK
        } else {
            BANGLA_ERR_IO
        }
    }))
    .unwrap_or(BANGLA_ERR_PANIC)
}

/// Sends a non-blocking `BANGLA_CMD_*` request from an active OS IME adapter to `bangla-gui`.
///
/// # Safety
/// `client` must be a valid non-null pointer to `BanglaVoiceClient`.
#[no_mangle]
pub unsafe extern "C" fn bangla_voice_client_send_command(
    client: *mut BanglaVoiceClient,
    cmd: u8,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        if client.is_null() {
            return BANGLA_ERR_NULL;
        }
        let Some(command) = VoiceInboundCommand::from_u8(cmd) else {
            return BANGLA_ERR_INVALID_ARG;
        };
        // SAFETY: Caller guarantees unique mutable access to non-null `client`.
        let handle = unsafe { &mut *client };
        if handle.sub.request_command(command) {
            BANGLA_OK
        } else {
            BANGLA_ERR_IO
        }
    }))
    .unwrap_or(BANGLA_ERR_PANIC)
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
        assert_eq!(
            unsafe { bangla_engine_set_layout(ptr::null_mut(), 0) },
            BANGLA_ERR_NULL
        );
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

    #[test]
    fn ffi_applies_config_ini_and_autocorrect_safely() {
        let engine = bangla_engine_new();
        assert!(!engine.is_null());

        let ini = b"layout=phonetic\nphonetic.auto_correct=true\nphonetic.pipe_to_dot=true\n";
        assert_eq!(
            unsafe { bangla_engine_apply_config_ini_utf8(engine, ini.as_ptr(), ini.len()) },
            BANGLA_OK
        );

        let roman = std::ffi::CString::new("tyvm").expect("cstr");
        let bangla = std::ffi::CString::new("অনেক ধন্যবাদ").expect("cstr");
        assert_eq!(
            unsafe { bangla_engine_add_autocorrect_rule(engine, roman.as_ptr(), bangla.as_ptr()) },
            BANGLA_OK
        );

        for &b in b"tyvm" {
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
        let committed = unsafe { bangla_engine_commit_preedit(engine) };
        let text =
            unsafe { std::slice::from_raw_parts(committed.commit_utf8, committed.commit_len) };
        assert_eq!(std::str::from_utf8(text).expect("utf8"), "অনেক ধন্যবাদ");

        assert_eq!(unsafe { bangla_engine_clear_user_data(engine) }, BANGLA_OK);
        assert_eq!(
            unsafe { bangla_engine_reload_default_config(engine) },
            BANGLA_OK
        );

        let cache_dir =
            std::env::temp_dir().join(format!("bangla_ffi_cache_{}", std::process::id()));
        let cache_cstr =
            std::ffi::CString::new(cache_dir.to_string_lossy().as_ref()).expect("cstr");
        assert_eq!(
            unsafe { bangla_engine_set_cache_dir(engine, cache_cstr.as_ptr()) },
            BANGLA_OK
        );
        for &b in b"amar " {
            let kev = BanglaKeyEvent {
                keyval: if b == b' ' { 3 } else { 0 },
                ascii: b,
                modifiers: 0,
                is_press: 1,
            };
            assert_eq!(
                unsafe { bangla_engine_process_key(engine, kev) }.status,
                BANGLA_OK
            );
        }
        assert_eq!(unsafe { bangla_engine_flush_cache(engine) }, BANGLA_OK);
        let (mut u, mut bi, mut tri, mut bytes) = (0u64, 0u64, 0u64, 0u64);
        assert_eq!(
            unsafe { bangla_engine_cache_stats(engine, &mut u, &mut bi, &mut tri, &mut bytes) },
            BANGLA_OK
        );
        assert!(u >= 1 && bytes > 20);
        assert_eq!(
            unsafe { bangla_engine_clear_learned_cache(engine) },
            BANGLA_OK
        );
        assert_eq!(
            unsafe { bangla_engine_cache_stats(engine, &mut u, &mut bi, &mut tri, &mut bytes) },
            BANGLA_OK
        );
        assert_eq!(u, 0);
        let _ = std::fs::remove_dir_all(&cache_dir);

        // Verify Ctrl+Alt+E emoji picker host hotkey and F12 mode toggle over C ABI.
        let default_ini = b"emoji_picker_hotkey=Ctrl+Alt+E\n";
        assert_eq!(
            unsafe {
                bangla_engine_apply_config_ini_utf8(engine, default_ini.as_ptr(), default_ini.len())
            },
            BANGLA_OK
        );
        let ctrl_alt_e = BanglaKeyEvent {
            keyval: 0,
            ascii: b'e',
            modifiers: (1 << 1) | (1 << 2),
            is_press: 1,
        };
        assert_eq!(
            unsafe { bangla_engine_match_host_command(engine, ctrl_alt_e) },
            BANGLA_CMD_OPEN_EMOJI_PICKER
        );

        // Verify F12 mode toggle & mode getters/setters over C ABI.
        assert_eq!(unsafe { bangla_engine_get_bangla_mode(engine) }, 1);
        assert_eq!(
            unsafe { bangla_engine_set_bangla_mode(engine, 0) },
            BANGLA_OK
        );
        assert_eq!(unsafe { bangla_engine_get_bangla_mode(engine) }, 0);
        let en_out = unsafe {
            bangla_engine_process_key(
                engine,
                BanglaKeyEvent {
                    keyval: 0,
                    ascii: b'k',
                    modifiers: 0,
                    is_press: 1,
                },
            )
        };
        assert_eq!(en_out.consume, 0);
        let f12_out = unsafe {
            bangla_engine_process_key(
                engine,
                BanglaKeyEvent {
                    keyval: 12,
                    ascii: 12,
                    modifiers: 0,
                    is_press: 1,
                },
            )
        };
        assert_eq!(f12_out.consume, 1);
        assert_eq!(unsafe { bangla_engine_get_bangla_mode(engine) }, 1);
        assert!(unsafe { bangla_engine_get_layout(engine) } >= 0);

        // Verify null guards & load/clear overlay FST C ABI cleanly.
        assert_eq!(
            unsafe { bangla_engine_load_overlay_fst_utf8(ptr::null_mut(), ptr::null()) },
            BANGLA_ERR_NULL
        );
        assert_eq!(
            unsafe { bangla_engine_clear_overlay_fst(ptr::null_mut()) },
            BANGLA_ERR_NULL
        );
        assert_eq!(
            unsafe { bangla_engine_clear_overlay_fst(engine) },
            BANGLA_OK
        );

        unsafe { bangla_engine_free(engine) };
    }

    #[test]
    fn ffi_header_matches_macos_copy_and_voice_ops() {
        let core_header = include_bytes!("../include/bangla_core.h");
        let macos_header = include_bytes!(
            "../../../platforms/macos-imk/Sources/BanglaCBridge/include/bangla_core.h"
        );
        assert_eq!(
            core_header.as_slice(),
            macos_header.as_slice(),
            "bangla_core.h drifted between core/bangla-ffi and platforms/macos-imk; run `make ffi-header-sync`"
        );

        let text = std::str::from_utf8(core_header).expect("bangla_core.h must be valid UTF-8");
        for (name, val) in [
            (
                "BANGLA_VOICE_PREEDIT",
                bangla_core::VoiceIpcOp::Preedit as u8,
            ),
            ("BANGLA_VOICE_COMMIT", bangla_core::VoiceIpcOp::Commit as u8),
            (
                "BANGLA_VOICE_CLEAR_PREEDIT",
                bangla_core::VoiceIpcOp::ClearPreedit as u8,
            ),
            (
                "BANGLA_VOICE_UNDO_LAST",
                bangla_core::VoiceIpcOp::UndoLast as u8,
            ),
            (
                "BANGLA_VOICE_DELETE_PREV_WORD",
                bangla_core::VoiceIpcOp::DeletePrevWord as u8,
            ),
            (
                "BANGLA_VOICE_DELETE_LINE",
                bangla_core::VoiceIpcOp::DeleteLine as u8,
            ),
        ] {
            let needle = format!("{name} = {val}");
            assert!(
                text.contains(&needle),
                "core/bangla-ffi/include/bangla_core.h missing `{needle}`"
            );
        }
    }
}

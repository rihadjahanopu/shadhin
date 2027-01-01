//! Single-identity TSF COM service and class factory.
//!
//! `BanglaTextService` implements `ITfTextInputProcessorEx`, `ITfKeyEventSink`,
//! `ITfThreadMgrEventSink`, `ITfCompositionSink`, and `ITfDisplayAttributeProvider`
//! inside ONE `#[implement(...)]` struct so `QueryInterface` always returns the
//! same `IUnknown` identity (preventing `E_INVALIDARG` from `AdviseKeyEventSink`).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use bangla_core::{ConfigRevision, Engine, EngineAction, VoiceIpcOp, VoiceIpcSubscriber};
use windows::core::{implement, IUnknownImpl, Interface, Ref, Result, BOOL, BSTR, GUID};
use windows::Win32::Foundation::HWND;
use windows::Win32::Foundation::{
    CLASS_E_NOAGGREGATION, E_FAIL, E_INVALIDARG, E_NOINTERFACE, E_POINTER, HINSTANCE, LPARAM,
    S_FALSE, WPARAM,
};
use windows::Win32::System::Com::{
    CoCreateInstance, IClassFactory, IClassFactory_Impl, CLSCTX_INPROC_SERVER,
};
use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
use windows::Win32::System::Variant::VT_I4;
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
use windows::Win32::UI::TextServices::{
    CLSID_TF_CategoryMgr, IEnumTfDisplayAttributeInfo, IEnumTfDisplayAttributeInfo_Impl,
    ITfCategoryMgr, ITfCompartmentMgr, ITfComposition, ITfCompositionSink, ITfCompositionSink_Impl,
    ITfContext, ITfDisplayAttributeInfo, ITfDisplayAttributeInfo_Impl, ITfDisplayAttributeProvider,
    ITfDisplayAttributeProvider_Impl, ITfDocumentMgr, ITfEditSession, ITfKeyEventSink,
    ITfKeyEventSink_Impl, ITfKeystrokeMgr, ITfSource, ITfTextInputProcessorEx,
    ITfTextInputProcessorEx_Impl, ITfTextInputProcessor_Impl, ITfThreadMgr, ITfThreadMgrEventSink,
    ITfThreadMgrEventSink_Impl, GUID_COMPARTMENT_EMPTYCONTEXT, GUID_COMPARTMENT_KEYBOARD_DISABLED,
    TF_ATTR_INPUT, TF_CT_NONE, TF_DISPLAYATTRIBUTE, TF_ES_ASYNCDONTCARE, TF_ES_READWRITE,
    TF_ES_SYNC, TF_E_SYNCHRONOUS, TF_LS_DOT,
};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use crate::candidate_ui::{CandidateStyle, CandidateWindow};
use crate::edit_session::{
    acquire_focus_document_mgr, ApplyActionEditSession, CompositionTracker,
    UndoLastVoiceEditSession,
};
use crate::keymap::{
    is_non_intercepted_modifier_combo, vk_to_key_event, GUID_BANGLA_DISPLAY_ATTR_BYTES, VK_CAPITAL,
    VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};

/// Active COM server object count for `DllCanUnloadNow`.
pub static ACTIVE_COM_OBJECTS: AtomicUsize = AtomicUsize::new(0);

pub const GUID_BANGLA_DISPLAY_ATTR: GUID = GUID::from_values(
    GUID_BANGLA_DISPLAY_ATTR_BYTES.0,
    GUID_BANGLA_DISPLAY_ATTR_BYTES.1,
    GUID_BANGLA_DISPLAY_ATTR_BYTES.2,
    GUID_BANGLA_DISPLAY_ATTR_BYTES.3,
);

struct TextServiceState {
    hinstance: HINSTANCE,
    engine: Engine,
    last_config_rev: Option<ConfigRevision>,
    last_config_reload: Option<Instant>,
    popup_style_loaded: bool,
    focus_epoch: u64,
    thread_mgr: Option<ITfThreadMgr>,
    client_id: u32,
    thread_mgr_cookie: u32,
    tracker: Rc<RefCell<CompositionTracker>>,
    popup: Option<CandidateWindow>,
    voice_sub: VoiceIpcSubscriber,
    voice_timer_id: usize,
    voice_alive: Rc<Cell<bool>>,
    last_voice_text: String,
    last_voice_focus_epoch: u64,
}

const FOCUS_CONFIG_DEBOUNCE: Duration = Duration::from_millis(250);

/// Returns `true` when TSF marks the focused context disabled or empty (e.g. password/read-only
/// UI surfaces), strictly read-only and panic-free.
fn is_context_disabled_or_empty(context: Option<&ITfContext>) -> bool {
    let Some(ctx) = context else {
        return false;
    };
    let Ok(mgr) = ctx.cast::<ITfCompartmentMgr>() else {
        return false;
    };
    for guid in [
        &GUID_COMPARTMENT_KEYBOARD_DISABLED,
        &GUID_COMPARTMENT_EMPTYCONTEXT,
    ] {
        let Ok(comp) = (unsafe { mgr.GetCompartment(guid) }) else {
            continue;
        };
        if let Ok(val) = unsafe { comp.GetValue() } {
            let is_set = unsafe {
                let anon = &val.Anonymous.Anonymous;
                anon.vt == VT_I4 && anon.Anonymous.lVal != 0
            };
            if is_set {
                return true;
            }
        }
    }
    false
}

type VoicePollerSlot = Vec<(usize, Rc<Cell<bool>>, usize)>;

thread_local! {
    static ACTIVE_VOICE_POLLER: RefCell<VoicePollerSlot> = const { RefCell::new(Vec::new()) };
}

unsafe extern "system" fn voice_poll_timer_proc(
    _hwnd: HWND,
    _msg: u32,
    timer_id: usize,
    _time: u32,
) {
    let target = ACTIVE_VOICE_POLLER.with(|slot| {
        let mut list = slot.borrow_mut();
        list.retain(|(_, alive, _)| alive.get());
        list.iter()
            .find(|(registered_id, alive, _)| *registered_id == timer_id && alive.get())
            .map(|(_, _, ptr_addr)| *ptr_addr)
    });
    if let Some(addr) = target {
        let svc = unsafe { &*(addr as *const BanglaTextService_Impl) };
        svc.poll_config_reload_if_focused();
        svc.flush_voice_events_to_focused();
    }
}

/// Reads the current Windows local UTC offset without allocating or writing state.
fn sync_local_timezone_offset() {
    let mut tzi = TIME_ZONE_INFORMATION::default();
    let mode = unsafe { GetTimeZoneInformation(&mut tzi) };
    let effective_bias_min = match mode {
        0 => tzi.Bias,
        1 => tzi.Bias.saturating_add(tzi.StandardBias),
        2 => tzi.Bias.saturating_add(tzi.DaylightBias),
        _ => return,
    };
    let utc_offset_secs = effective_bias_min.saturating_mul(-60);
    bangla_core::set_local_utc_offset_secs(utc_offset_secs);
}

impl TextServiceState {
    fn new(hinstance: HINSTANCE) -> Self {
        sync_local_timezone_offset();
        #[cfg(not(test))]
        let engine = Engine::with_os_adapter_defaults();
        #[cfg(test)]
        let engine = Engine::new();
        let last_config_rev = None;
        Self {
            hinstance,
            engine,
            last_config_rev,
            last_config_reload: None,
            popup_style_loaded: false,
            focus_epoch: 0,
            thread_mgr: None,
            client_id: 0,
            thread_mgr_cookie: 0,
            tracker: Rc::new(RefCell::new(CompositionTracker::default())),
            popup: None,
            voice_sub: VoiceIpcSubscriber::new(),
            voice_timer_id: 0,
            voice_alive: Rc::new(Cell::new(true)),
            last_voice_text: String::new(),
            last_voice_focus_epoch: 0,
        }
    }

    fn reload_config_readonly(&mut self, force: bool) {
        let now = Instant::now();
        if !force {
            if self.engine.is_composing() {
                self.engine.sync_live_mode_if_changed();
                return;
            }
            if self
                .last_config_reload
                .is_some_and(|prev| now.duration_since(prev) < FOCUS_CONFIG_DEBOUNCE)
            {
                return;
            }
        }
        self.last_config_reload = Some(now);
        sync_local_timezone_offset();
        let reloaded_cfg = self
            .engine
            .reload_default_config_if_revision_changed(&mut self.last_config_rev);
        if let Some(cfg) = reloaded_cfg {
            if let Some(popup) = &self.popup {
                popup.set_style(CandidateStyle::from_config(&cfg));
                self.popup_style_loaded = true;
            } else {
                self.popup_style_loaded = false;
            }
        } else if !self.popup_style_loaded && self.popup.is_some() {
            let style = bangla_core::default_config_dir()
                .map(|dir| bangla_core::load_config_dir(&dir))
                .map(|cfg| CandidateStyle::from_config(&cfg))
                .unwrap_or_default();
            if let Some(popup) = &self.popup {
                popup.set_style(style);
            }
            self.popup_style_loaded = true;
        }
    }

    fn key_modifiers_snapshot() -> (bool, bool, bool, bool, bool) {
        unsafe {
            let shift = (GetKeyState(VK_SHIFT as i32) as u16 & 0x8000) != 0;
            let ctrl = (GetKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0;
            let alt = (GetKeyState(VK_MENU as i32) as u16 & 0x8000) != 0;
            let win = ((GetKeyState(VK_LWIN as i32) as u16 & 0x8000) != 0)
                || ((GetKeyState(VK_RWIN as i32) as u16 & 0x8000) != 0);
            let caps = (GetKeyState(VK_CAPITAL as i32) & 1) != 0;
            (shift, ctrl, alt, win, caps)
        }
    }
}

#[implement(
    ITfTextInputProcessorEx,
    ITfKeyEventSink,
    ITfThreadMgrEventSink,
    ITfCompositionSink,
    ITfDisplayAttributeProvider
)]
pub struct BanglaTextService {
    inner: RefCell<TextServiceState>,
}

impl BanglaTextService {
    pub fn new(hinstance: HINSTANCE) -> Self {
        ACTIVE_COM_OBJECTS.fetch_add(1, Ordering::Relaxed);
        Self {
            inner: RefCell::new(TextServiceState::new(hinstance)),
        }
    }
}

impl Drop for BanglaTextService {
    fn drop(&mut self) {
        if let Ok(mut st) = self.inner.try_borrow_mut() {
            st.voice_alive.set(false);
            if st.voice_timer_id != 0 {
                unsafe {
                    let _ = KillTimer(None, st.voice_timer_id);
                }
                let tid = st.voice_timer_id;
                ACTIVE_VOICE_POLLER.with(|slot| {
                    slot.borrow_mut()
                        .retain(|(id, alive, _)| *id != tid && alive.get());
                });
                st.voice_timer_id = 0;
            }
        }
        ACTIVE_COM_OBJECTS.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Executes an edit session synchronously via `TF_ES_SYNC | TF_ES_READWRITE`, falling back to
/// `TF_ES_ASYNCDONTCARE | TF_ES_READWRITE` only if the host rejects synchronous locks with
/// `TF_E_SYNCHRONOUS` (seen in Win11 Notepad / RichEdit during layout passes).
fn request_edit_session(context: &ITfContext, client_id: u32, session: &ITfEditSession) {
    let res =
        unsafe { context.RequestEditSession(client_id, session, TF_ES_SYNC | TF_ES_READWRITE) };
    let needs_async_fallback = matches!(res, Err(ref e) if e.code() == TF_E_SYNCHRONOUS)
        || matches!(res, Ok(hr) if hr == TF_E_SYNCHRONOUS);
    if needs_async_fallback {
        let _ = unsafe {
            context.RequestEditSession(client_id, session, TF_ES_ASYNCDONTCARE | TF_ES_READWRITE)
        };
    }
}

impl BanglaTextService_Impl {
    fn poll_config_reload_if_focused(&self) {
        let tm_opt = match self.inner.try_borrow() {
            Ok(st) => st.thread_mgr.clone(),
            Err(_) => return,
        };
        let Some(tm) = tm_opt else {
            return;
        };
        if acquire_focus_document_mgr(&tm).is_none() {
            return;
        }
        if let Ok(mut st) = self.inner.try_borrow_mut() {
            st.reload_config_readonly(false);
        }
    }

    fn flush_voice_events_to_focused(&self) {
        let (tm_opt, client_id, tracker) = {
            let Ok(st) = self.inner.try_borrow() else {
                return;
            };
            (st.thread_mgr.clone(), st.client_id, Rc::clone(&st.tracker))
        };

        // Resolve focus context BEFORE advancing `voice_sub.last_seq` so transient focus
        // gaps in UWP/Electron hosts never silently drop committed voice utterances.
        let Some(tm) = tm_opt else {
            return;
        };
        let Some(doc) = acquire_focus_document_mgr(&tm) else {
            return;
        };
        let Ok(context) = (unsafe { doc.GetTop() }) else {
            return;
        };

        let (events, focus_epoch) = {
            let Ok(mut st) = self.inner.try_borrow_mut() else {
                return;
            };
            let evs = st.voice_sub.poll_events();
            if evs.is_empty() {
                return;
            }
            (evs, st.focus_epoch)
        };

        let comp_sink = self.to_interface::<ITfCompositionSink>();
        let mut idx = 0usize;
        while idx < events.len() {
            let frame = &events[idx];
            match frame.op {
                VoiceIpcOp::UndoLast => {
                    let expected = self
                        .inner
                        .try_borrow_mut()
                        .ok()
                        .and_then(|mut st| {
                            if st.last_voice_focus_epoch == focus_epoch
                                && !st.last_voice_text.is_empty()
                            {
                                Some(core::mem::take(&mut st.last_voice_text))
                            } else {
                                None
                            }
                        });
                    if let Some(txt) = expected {
                        let exp_u16: Vec<u16> = txt.encode_utf16().collect();
                        let session: ITfEditSession = UndoLastVoiceEditSession::new(
                            context.clone(),
                            exp_u16,
                            Rc::clone(&tracker),
                        )
                        .into();
                        request_edit_session(&context, client_id, &session);
                    }
                    idx += 1;
                    continue;
                }
                VoiceIpcOp::DeletePrevWord => {
                    if let Ok(mut st) = self.inner.try_borrow_mut() {
                        st.last_voice_text.clear();
                    }
                    let session: ITfEditSession =
                        UndoLastVoiceEditSession::new_prev_word(context.clone(), Rc::clone(&tracker))
                            .into();
                    request_edit_session(&context, client_id, &session);
                    idx += 1;
                    continue;
                }
                VoiceIpcOp::DeleteLine => {
                    if let Ok(mut st) = self.inner.try_borrow_mut() {
                        st.last_voice_text.clear();
                    }
                    let session: ITfEditSession = UndoLastVoiceEditSession::new_current_line(
                        context.clone(),
                        Rc::clone(&tracker),
                    )
                    .into();
                    request_edit_session(&context, client_id, &session);
                    idx += 1;
                    continue;
                }
                VoiceIpcOp::Commit => {
                    if let Ok(mut st) = self.inner.try_borrow_mut() {
                        st.last_voice_text = frame.text.clone();
                        st.last_voice_focus_epoch = focus_epoch;
                    }
                    // Coalesce Commit + immediately following Preedit into one atomic edit session.
                    if let Some(next) = events.get(idx + 1) {
                        if next.op == VoiceIpcOp::Preedit && !next.text.is_empty() {
                            let cursor_chars = next.text.chars().count();
                            let action = EngineAction {
                                consume: true,
                                commit: frame.text.clone(),
                                preedit: next.text.clone(),
                                cursor_chars,
                                candidates: Vec::new(),
                                selected_candidate: 0,
                            };
                            let session: ITfEditSession = ApplyActionEditSession::new(
                                context.clone(),
                                comp_sink.clone(),
                                action,
                                Rc::clone(&tracker),
                            )
                            .into();
                            request_edit_session(&context, client_id, &session);
                            idx += 2;
                            continue;
                        }
                    }
                }
                VoiceIpcOp::Preedit | VoiceIpcOp::ClearPreedit => {}
            }
            let action = voice_frame_to_engine_action(frame.op, frame.text.clone());
            let session: ITfEditSession = ApplyActionEditSession::new(
                context.clone(),
                comp_sink.clone(),
                action,
                Rc::clone(&tracker),
            )
            .into();
            request_edit_session(&context, client_id, &session);
            idx += 1;
        }
    }
    fn activate_internal(&self, thread_mgr: Option<&ITfThreadMgr>, tid: u32) -> Result<()> {
        let Some(tm) = thread_mgr else {
            return Err(E_INVALIDARG.into());
        };

        let mut st = self
            .inner
            .try_borrow_mut()
            .map_err(|_| windows::core::Error::from(E_FAIL))?;
        st.thread_mgr = Some(tm.clone());
        st.client_id = tid;
        st.focus_epoch = st.focus_epoch.saturating_add(1);
        st.reload_config_readonly(true);

        // Register display attribute GUID atom cleanly; non-fatal if unavailable in restricted hosts.
        if let Ok(cat_mgr) = unsafe {
            CoCreateInstance::<_, ITfCategoryMgr>(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)
        } {
            if let Ok(atom) = unsafe { cat_mgr.RegisterGUID(&GUID_BANGLA_DISPLAY_ATTR) } {
                if let Ok(mut t) = st.tracker.try_borrow_mut() {
                    t.attr_atom = atom;
                }
            }
        }

        // Single COM identity cast across TIP, ThreadMgrEventSink, and KeyEventSink.
        if let Ok(source) = tm.cast::<ITfSource>() {
            let unknown_sink = self.as_interface::<windows::core::IUnknown>();
            if let Ok(cookie) =
                unsafe { source.AdviseSink(&ITfThreadMgrEventSink::IID, unknown_sink) }
            {
                st.thread_mgr_cookie = cookie;
            }
        }

        let keystroke_mgr: ITfKeystrokeMgr = tm.cast()?;
        let key_sink = self.as_interface::<ITfKeyEventSink>();
        unsafe { keystroke_mgr.AdviseKeyEventSink(tid, key_sink, true)? };

        if st.popup.is_none() {
            if let Ok(win) = CandidateWindow::create(st.hinstance) {
                st.popup = Some(win);
            }
        }

        // Warm focus lookup for Win11 UWP/CoreWindow startup timing.
        let _ = acquire_focus_document_mgr(tm);
        st.voice_sub.sync_baseline();
        st.voice_alive.set(true);
        if st.voice_timer_id == 0 {
            let tid = unsafe { SetTimer(None, 0, 25, Some(voice_poll_timer_proc)) };
            if tid != 0 {
                st.voice_timer_id = tid;
                let addr = self as *const Self as usize;
                let alive = Rc::clone(&st.voice_alive);
                ACTIVE_VOICE_POLLER.with(|slot| {
                    let mut list = slot.borrow_mut();
                    list.retain(|(_, a, _)| a.get());
                    list.push((tid, alive, addr));
                });
            }
        }
        Ok(())
    }

    fn clear_composition_on_focus_change(&self) {
        if let Ok(mut st) = self.inner.try_borrow_mut() {
            st.engine.reset();
            st.last_voice_text.clear();
            st.last_voice_focus_epoch = st.focus_epoch;
            if let Ok(mut t) = st.tracker.try_borrow_mut() {
                t.active = None;
                t.inline_preedit_u16.clear();
            }
            if let Some(popup) = &st.popup {
                popup.hide();
            }
        }
    }
}

impl ITfTextInputProcessor_Impl for BanglaTextService_Impl {
    fn Activate(&self, ptim: Ref<ITfThreadMgr>, tid: u32) -> Result<()> {
        self.activate_internal(ptim.as_ref(), tid)
    }

    fn Deactivate(&self) -> Result<()> {
        let mut st = self
            .inner
            .try_borrow_mut()
            .map_err(|_| windows::core::Error::from(E_FAIL))?;

        st.engine.reset();
        st.voice_alive.set(false);
        if st.voice_timer_id != 0 {
            unsafe {
                let _ = KillTimer(None, st.voice_timer_id);
            }
            let tid = st.voice_timer_id;
            ACTIVE_VOICE_POLLER.with(|slot| {
                slot.borrow_mut()
                    .retain(|(id, alive, _)| *id != tid && alive.get());
            });
            st.voice_timer_id = 0;
        }
        if let Ok(mut t) = st.tracker.try_borrow_mut() {
            t.active = None;
            t.inline_preedit_u16.clear();
        }
        st.popup = None;

        if let Some(tm) = st.thread_mgr.take() {
            if st.thread_mgr_cookie != 0 {
                if let Ok(source) = tm.cast::<ITfSource>() {
                    let _ = unsafe { source.UnadviseSink(st.thread_mgr_cookie) };
                }
                st.thread_mgr_cookie = 0;
            }
            if st.client_id != 0 {
                if let Ok(keystroke_mgr) = tm.cast::<ITfKeystrokeMgr>() {
                    let _ = unsafe { keystroke_mgr.UnadviseKeyEventSink(st.client_id) };
                }
                st.client_id = 0;
            }
        }
        Ok(())
    }
}

impl ITfTextInputProcessorEx_Impl for BanglaTextService_Impl {
    fn ActivateEx(&self, ptim: Ref<ITfThreadMgr>, tid: u32, _dwflags: u32) -> Result<()> {
        self.activate_internal(ptim.as_ref(), tid)
    }
}

impl ITfKeyEventSink_Impl for BanglaTextService_Impl {
    fn OnSetFocus(&self, fforeground: BOOL) -> Result<()> {
        if fforeground.as_bool() {
            if let Ok(mut st) = self.inner.try_borrow_mut() {
                st.focus_epoch = st.focus_epoch.saturating_add(1);
                st.reload_config_readonly(true);
                st.voice_sub.sync_baseline();
            }
        } else {
            self.clear_composition_on_focus_change();
        }
        Ok(())
    }

    fn OnTestKeyDown(&self, pic: Ref<ITfContext>, wparam: WPARAM, _lparam: LPARAM) -> Result<BOOL> {
        if is_context_disabled_or_empty(pic.as_ref()) {
            return Ok(BOOL(0));
        }
        let Ok(mut st) = self.inner.try_borrow_mut() else {
            return Ok(BOOL(0));
        };
        st.reload_config_readonly(false);
        st.engine.sync_live_mode_if_changed();
        let vk = wparam.0 as u32;
        let (shift, ctrl, alt, win, caps) = TextServiceState::key_modifiers_snapshot();
        if let Some(ev_hk) = vk_to_key_event(vk, shift, ctrl, alt, win, caps, true) {
            let cfg = st.engine.config();
            if st
                .engine
                .match_host_command(ev_hk.code, ev_hk.ascii, ev_hk.modifiers)
                .is_some()
                || (cfg.enable_mode_hotkey
                    && cfg
                        .mode_hotkey
                        .matches_key_event(ev_hk.code, ev_hk.ascii, ev_hk.modifiers))
                || cfg.cycle_layout_hotkey.matches_key_event(
                    ev_hk.code,
                    ev_hk.ascii,
                    ev_hk.modifiers,
                )
            {
                return Ok(BOOL(1));
            }
        }
        if !st.engine.bangla_mode() {
            return Ok(BOOL(0));
        }
        if is_non_intercepted_modifier_combo(
            shift,
            ctrl,
            alt,
            win,
            st.engine.is_composing() || st.engine.has_candidates(),
            vk,
        ) {
            return Ok(BOOL(0));
        }
        let Some(ev) = vk_to_key_event(vk, shift, ctrl, alt, win, caps, true) else {
            return Ok(BOOL(0));
        };
        // In inline RichEdit mode, moving the caret with Left/Right commits the already-shaped
        // word cleanly without swallowing the navigation key or leaving stale preedit offsets.
        if matches!(
            ev.code,
            bangla_core::KeyCode::Left | bangla_core::KeyCode::Right
        ) {
            let has_inline = st
                .tracker
                .try_borrow()
                .map(|t| !t.inline_preedit_u16.is_empty())
                .unwrap_or(false);
            if has_inline {
                st.engine.reset();
                if let Ok(mut t) = st.tracker.try_borrow_mut() {
                    t.inline_preedit_u16.clear();
                }
                if let Some(popup) = &st.popup {
                    popup.hide();
                }
            }
            return Ok(BOOL(0));
        }
        // Avoid consuming navigation/Enter/Backspace/Space or non-composition punctuation when idle.
        let might_consume = match ev.code {
            bangla_core::KeyCode::Char => {
                let ch = ev.ascii as char;
                if st.engine.is_composing() || !st.engine.layout().is_phonetic() {
                    true
                } else {
                    ch.is_ascii_alphanumeric()
                        || matches!(ch, '.' | ',' | '$' | '`' | '^' | ':' | '\'')
                        || (ch == '|' && st.engine.config().phonetic.pipe_to_dot)
                }
            }
            bangla_core::KeyCode::Enter => st.engine.is_composing(),
            bangla_core::KeyCode::Backspace | bangla_core::KeyCode::Space => {
                st.engine.is_composing() || st.engine.has_pending_fixed_word()
            }
            bangla_core::KeyCode::Escape
            | bangla_core::KeyCode::Up
            | bangla_core::KeyCode::Down
            | bangla_core::KeyCode::PageUp
            | bangla_core::KeyCode::PageDown => {
                st.engine.is_composing() || st.engine.has_candidates()
            }
            bangla_core::KeyCode::Tab => {
                (st.engine.is_composing() || st.engine.has_candidates())
                    && st.engine.config().phonetic.tab_browses_candidates
            }
            _ => false,
        };
        Ok(BOOL(if might_consume { 1 } else { 0 }))
    }

    fn OnTestKeyUp(&self, _pic: Ref<ITfContext>, _wparam: WPARAM, _lparam: LPARAM) -> Result<BOOL> {
        Ok(BOOL(0))
    }

    fn OnKeyDown(&self, pic: Ref<ITfContext>, wparam: WPARAM, _lparam: LPARAM) -> Result<BOOL> {
        let Some(context) = pic.as_ref() else {
            return Ok(BOOL(0));
        };
        if is_context_disabled_or_empty(Some(context)) {
            self.clear_composition_on_focus_change();
            return Ok(BOOL(0));
        }
        let vk = wparam.0 as u32;
        let (shift, ctrl, alt, win, caps) = TextServiceState::key_modifiers_snapshot();
        let Some(ev) = vk_to_key_event(vk, shift, ctrl, alt, win, caps, true) else {
            return Ok(BOOL(0));
        };
        if let Ok(mut st) = self.inner.try_borrow_mut() {
            st.last_voice_text.clear();
            if let Some(cmd) = st
                .engine
                .match_host_command(ev.code, ev.ascii, ev.modifiers)
            {
                st.voice_sub.request_command(cmd);
                return Ok(BOOL(1));
            }
        }

        let (action, client_id, tracker, needs_edit_session) = {
            let Ok(mut st) = self.inner.try_borrow_mut() else {
                return Ok(BOOL(0));
            };
            let action = st.engine.process_key(ev);
            if !action.consume {
                if let Some(popup) = &st.popup {
                    if action.candidates.is_empty() {
                        popup.hide();
                    } else {
                        let rect = st
                            .tracker
                            .try_borrow()
                            .map(|t| t.last_rect)
                            .unwrap_or_default();
                        popup.update_and_position_with_raw(
                            &action.candidates,
                            action.selected_candidate,
                            st.engine.raw_buffer(),
                            rect,
                        );
                    }
                }
                return Ok(BOOL(0));
            }
            let has_active_comp = st
                .tracker
                .try_borrow()
                .map(|t| t.active.is_some() || !t.inline_preedit_u16.is_empty())
                .unwrap_or(false);
            let needs_edit_session =
                !action.commit.is_empty() || !action.preedit.is_empty() || has_active_comp;
            (
                action,
                st.client_id,
                Rc::clone(&st.tracker),
                needs_edit_session,
            )
        };
        if needs_edit_session {
            // RefMut<TextServiceState> is intentionally released before RequestEditSession
            // so synchronous reentrant callbacks (e.g. OnCompositionTerminated) never fail to borrow.
            let comp_sink = self.to_interface::<ITfCompositionSink>();

            let session: ITfEditSession = ApplyActionEditSession::new(
                context.clone(),
                comp_sink,
                action.clone(),
                Rc::clone(&tracker),
            )
            .into();
            request_edit_session(context, client_id, &session);
        }

        let rect = tracker
            .try_borrow()
            .map(|t| t.last_rect)
            .unwrap_or_default();
        if let Ok(st) = self.inner.try_borrow() {
            if let Some(popup) = &st.popup {
                if action.candidates.is_empty() {
                    popup.hide();
                } else {
                    popup.update_and_position_with_raw(
                        &action.candidates,
                        action.selected_candidate,
                        st.engine.raw_buffer(),
                        rect,
                    );
                }
            }
        }

        Ok(BOOL(1))
    }

    fn OnKeyUp(&self, _pic: Ref<ITfContext>, _wparam: WPARAM, _lparam: LPARAM) -> Result<BOOL> {
        Ok(BOOL(0))
    }

    fn OnPreservedKey(&self, _pic: Ref<ITfContext>, _rguid: *const GUID) -> Result<BOOL> {
        Ok(BOOL(0))
    }
}

impl ITfThreadMgrEventSink_Impl for BanglaTextService_Impl {
    fn OnInitDocumentMgr(&self, _pdim: Ref<ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }

    fn OnUninitDocumentMgr(&self, _pdim: Ref<ITfDocumentMgr>) -> Result<()> {
        self.clear_composition_on_focus_change();
        Ok(())
    }

    fn OnSetFocus(
        &self,
        _pdimfocus: Ref<ITfDocumentMgr>,
        _pdimprevfocus: Ref<ITfDocumentMgr>,
    ) -> Result<()> {
        self.clear_composition_on_focus_change();
        if let Ok(mut st) = self.inner.try_borrow_mut() {
            st.voice_sub.sync_baseline();
        }
        Ok(())
    }

    fn OnPushContext(&self, _pic: Ref<ITfContext>) -> Result<()> {
        Ok(())
    }

    fn OnPopContext(&self, _pic: Ref<ITfContext>) -> Result<()> {
        self.clear_composition_on_focus_change();
        Ok(())
    }
}

impl ITfCompositionSink_Impl for BanglaTextService_Impl {
    fn OnCompositionTerminated(
        &self,
        _ecwrite: u32,
        _pcomposition: Ref<ITfComposition>,
    ) -> Result<()> {
        let suppressed = self
            .inner
            .try_borrow()
            .ok()
            .and_then(|st| {
                st.tracker
                    .try_borrow()
                    .ok()
                    .map(|t| t.suppress_terminated_reset)
            })
            .unwrap_or(false);
        if !suppressed {
            self.clear_composition_on_focus_change();
        }
        Ok(())
    }
}

impl ITfDisplayAttributeProvider_Impl for BanglaTextService_Impl {
    fn EnumDisplayAttributeInfo(&self) -> Result<IEnumTfDisplayAttributeInfo> {
        Ok(BanglaDisplayAttributeEnum::new().into())
    }

    fn GetDisplayAttributeInfo(&self, guid: *const GUID) -> Result<ITfDisplayAttributeInfo> {
        let Some(g) = (unsafe { guid.as_ref() }) else {
            return Err(E_POINTER.into());
        };
        if *g == GUID_BANGLA_DISPLAY_ATTR {
            Ok(BanglaDisplayAttributeInfo.into())
        } else {
            Err(E_INVALIDARG.into())
        }
    }
}

#[implement(ITfDisplayAttributeInfo)]
struct BanglaDisplayAttributeInfo;

impl ITfDisplayAttributeInfo_Impl for BanglaDisplayAttributeInfo_Impl {
    fn GetGUID(&self) -> Result<GUID> {
        Ok(GUID_BANGLA_DISPLAY_ATTR)
    }

    fn GetDescription(&self) -> Result<BSTR> {
        Ok(BSTR::from("Bangla Preedit Dotted Underline"))
    }

    fn GetAttributeInfo(&self, pda: *mut TF_DISPLAYATTRIBUTE) -> Result<()> {
        let Some(out) = (unsafe { pda.as_mut() }) else {
            return Err(E_POINTER.into());
        };
        out.crText.r#type = TF_CT_NONE;
        out.crBk.r#type = TF_CT_NONE;
        out.lsStyle = TF_LS_DOT;
        out.fBoldLine = BOOL(0);
        out.crLine.r#type = TF_CT_NONE;
        out.bAttr = TF_ATTR_INPUT;
        Ok(())
    }

    fn SetAttributeInfo(&self, _pda: *const TF_DISPLAYATTRIBUTE) -> Result<()> {
        Ok(())
    }

    fn Reset(&self) -> Result<()> {
        Ok(())
    }
}

#[implement(IEnumTfDisplayAttributeInfo)]
struct BanglaDisplayAttributeEnum {
    done: RefCell<bool>,
}

impl BanglaDisplayAttributeEnum {
    fn new() -> Self {
        Self {
            done: RefCell::new(false),
        }
    }
}

impl IEnumTfDisplayAttributeInfo_Impl for BanglaDisplayAttributeEnum_Impl {
    fn Clone(&self) -> Result<IEnumTfDisplayAttributeInfo> {
        let done = self.done.try_borrow().map(|d| *d).unwrap_or(false);
        Ok(BanglaDisplayAttributeEnum {
            done: RefCell::new(done),
        }
        .into())
    }

    fn Next(
        &self,
        ulcount: u32,
        rginfo: *mut Option<ITfDisplayAttributeInfo>,
        pcfetched: *mut u32,
    ) -> Result<()> {
        if ulcount > 0 && rginfo.is_null() {
            return Err(E_POINTER.into());
        }
        let mut fetched = 0u32;
        if let Ok(mut done) = self.done.try_borrow_mut() {
            if !*done && ulcount > 0 {
                unsafe {
                    rginfo.write(Some(BanglaDisplayAttributeInfo.into()));
                }
                *done = true;
                fetched = 1;
            }
        }
        if !pcfetched.is_null() {
            unsafe { *pcfetched = fetched };
        }
        if fetched == ulcount {
            Ok(())
        } else {
            Err(S_FALSE.into())
        }
    }

    fn Reset(&self) -> Result<()> {
        if let Ok(mut done) = self.done.try_borrow_mut() {
            *done = false;
        }
        Ok(())
    }

    fn Skip(&self, ulcount: u32) -> Result<()> {
        if ulcount > 0 {
            if let Ok(mut done) = self.done.try_borrow_mut() {
                if !*done {
                    *done = true;
                    return if ulcount == 1 {
                        Ok(())
                    } else {
                        Err(S_FALSE.into())
                    };
                }
            }
            return Err(S_FALSE.into());
        }
        Ok(())
    }
}

/// COM Class Factory creating `BanglaTextService` instances cleanly.
#[implement(IClassFactory)]
pub struct BanglaClassFactory {
    hinstance: HINSTANCE,
}

impl BanglaClassFactory {
    pub fn new(hinstance: HINSTANCE) -> Self {
        ACTIVE_COM_OBJECTS.fetch_add(1, Ordering::Relaxed);
        Self { hinstance }
    }
}

impl Drop for BanglaClassFactory {
    fn drop(&mut self) {
        ACTIVE_COM_OBJECTS.fetch_sub(1, Ordering::Relaxed);
    }
}

impl IClassFactory_Impl for BanglaClassFactory_Impl {
    fn CreateInstance(
        &self,
        punkouter: Ref<windows::core::IUnknown>,
        riid: *const GUID,
        ppvobject: *mut *mut core::ffi::c_void,
    ) -> Result<()> {
        if ppvobject.is_null() || riid.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { *ppvobject = core::ptr::null_mut() };
        if punkouter.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }

        let service: ITfTextInputProcessorEx = BanglaTextService::new(self.hinstance).into();
        let hr = unsafe { service.query(&*riid, ppvobject) };
        if hr.is_ok() {
            Ok(())
        } else {
            Err(E_NOINTERFACE.into())
        }
    }

    fn LockServer(&self, flock: BOOL) -> Result<()> {
        if flock.as_bool() {
            ACTIVE_COM_OBJECTS.fetch_add(1, Ordering::Relaxed);
        } else {
            ACTIVE_COM_OBJECTS.fetch_sub(1, Ordering::Relaxed);
        }
        Ok(())
    }
}

/// Converts a `VoiceIpcOp` frame into an `EngineAction` with the caret placed at the
/// **end** of live preedit text (`frame.text.chars().count()`), keeping RichEdit/Notepad
/// inline replacement (`select_matching_inline_range`) and user cursor position aligned.
pub(crate) fn voice_frame_to_engine_action(op: VoiceIpcOp, text: String) -> EngineAction {
    match op {
        VoiceIpcOp::Preedit => {
            let cursor_chars = text.chars().count();
            EngineAction {
                consume: true,
                preedit: text,
                commit: String::new(),
                cursor_chars,
                candidates: Vec::new(),
                selected_candidate: 0,
            }
        }
        VoiceIpcOp::ClearPreedit
        | VoiceIpcOp::UndoLast
        | VoiceIpcOp::DeletePrevWord
        | VoiceIpcOp::DeleteLine => EngineAction {
            consume: true,
            preedit: String::new(),
            commit: String::new(),
            cursor_chars: 0,
            candidates: Vec::new(),
            selected_candidate: 0,
        },
        VoiceIpcOp::Commit => EngineAction {
            consume: true,
            preedit: String::new(),
            commit: text,
            cursor_chars: 0,
            candidates: Vec::new(),
            selected_candidate: 0,
        },
    }
}

#[cfg(test)]
mod voice_cursor_tests {
    use super::*;

    #[test]
    fn voice_preedit_places_cursor_at_end_of_text() {
        let sample = "আমার সোনার বাংলা";
        let pre = voice_frame_to_engine_action(VoiceIpcOp::Preedit, sample.to_owned());
        assert_eq!(pre.preedit, sample);
        assert_eq!(pre.cursor_chars, sample.chars().count());
        assert!(pre.commit.is_empty());

        let com = voice_frame_to_engine_action(VoiceIpcOp::Commit, sample.to_owned());
        assert_eq!(com.commit, sample);
        assert!(com.preedit.is_empty());
        assert_eq!(com.cursor_chars, 0);

        let clr = voice_frame_to_engine_action(VoiceIpcOp::ClearPreedit, String::new());
        assert!(clr.preedit.is_empty());
        assert!(clr.commit.is_empty());
        assert_eq!(clr.cursor_chars, 0);
    }
}

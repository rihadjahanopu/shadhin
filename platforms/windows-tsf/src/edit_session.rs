//! Synchronous `ITfEditSession` execution (`TF_ES_SYNC | TF_ES_READWRITE`) and UWP focus fallback.

use std::cell::RefCell;
use std::mem::ManuallyDrop;
use std::rc::Rc;

use bangla_core::EngineAction;
use windows::core::{implement, Interface, Result};
use windows::Win32::Foundation::RECT;
use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_I4};
use windows::Win32::UI::TextServices::{
    ITfComposition, ITfCompositionSink, ITfContext, ITfContextComposition, ITfDocumentMgr,
    ITfEditSession, ITfEditSession_Impl, ITfInsertAtSelection, ITfRange, ITfThreadMgr,
    GUID_PROP_ATTRIBUTE, GUID_PROP_LANGID, TF_AE_NONE, TF_ANCHOR_END, TF_ANCHOR_START,
    TF_IAS_QUERYONLY, TF_SELECTION, TF_SELECTIONSTYLE,
};
use windows::Win32::UI::WindowsAndMessaging::GetClassNameW;

use crate::keymap::{utf16_offset_for_char, utf8_to_utf16_vec, LANGID_BN_BD};

/// Safely resolves the active `ITfDocumentMgr` with Windows 11 UWP / CoreWindow fallback.
///
/// On Win11 UWP startup transitions, `GetFocus()` can temporarily return empty/failure;
/// probing `CreateDocumentMgr()` and re-querying `GetFocus()` safely resolves focus
/// without leaking COM document-manager references.
pub fn acquire_focus_document_mgr(thread_mgr: &ITfThreadMgr) -> Option<ITfDocumentMgr> {
    if let Ok(doc) = unsafe { thread_mgr.GetFocus() } {
        return Some(doc);
    }
    if let Ok(probe_doc) = unsafe { thread_mgr.CreateDocumentMgr() } {
        drop(probe_doc);
        if let Ok(doc) = unsafe { thread_mgr.GetFocus() } {
            return Some(doc);
        }
    }
    None
}

/// Shared mutable state holding the active `ITfComposition` range (or pure-data UTF-16
/// inline preedit buffer on `RichEdit*` hosts where Office `riched20.dll` disables Indic
/// OpenType shaping inside active compositions).
pub struct CompositionTracker {
    pub active: Option<ITfComposition>,
    pub inline_preedit_u16: Vec<u16>,
    pub attr_atom: u32,
    pub last_rect: RECT,
    pub suppress_terminated_reset: bool,
}

impl Default for CompositionTracker {
    fn default() -> Self {
        Self {
            active: None,
            inline_preedit_u16: Vec::new(),
            attr_atom: 0,
            last_rect: RECT {
                left: 100,
                top: 100,
                right: 100,
                bottom: 124,
            },
            suppress_terminated_reset: false,
        }
    }
}

/// Pure helper checking whether a Win32 window class name belongs to the RichEdit family
/// (including Windows 11 Notepad's `RichEditD2DPT` / `NotepadTextBox` wrapper).
pub fn is_richedit_class_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("richedit") || lower == "notepadtextbox"
}

/// Transiently queries the active context view's window class name on the stack without
/// ever storing an `HWND` in Rust state.
fn is_richedit_context(context: &ITfContext) -> bool {
    let Ok(view) = (unsafe { context.GetActiveView() }) else {
        return false;
    };
    let Ok(hwnd) = (unsafe { view.GetWnd() }) else {
        return false;
    };
    if hwnd.0.is_null() {
        return false;
    }
    let mut class_buf = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, &mut class_buf) };
    if len <= 0 {
        return false;
    }
    let end = (len as usize).min(class_buf.len());
    let name = String::from_utf16_lossy(&class_buf[..end]);
    is_richedit_class_name(&name)
}

/// Guarded deletion mode for Voice Undo / Delete commands inside `UndoLastVoiceEditSession`.
pub enum VoiceDeleteMode {
    ExactMatch(Vec<u16>),
    PrevWord,
    CurrentLine,
}

/// Synchronous edit session performing guarded text deletion immediately preceding the caret.
#[implement(ITfEditSession)]
pub struct UndoLastVoiceEditSession {
    context: ITfContext,
    mode: VoiceDeleteMode,
    tracker: Rc<RefCell<CompositionTracker>>,
}

impl UndoLastVoiceEditSession {
    pub fn new(
        context: ITfContext,
        expected_utf16: Vec<u16>,
        tracker: Rc<RefCell<CompositionTracker>>,
    ) -> Self {
        Self {
            context,
            mode: VoiceDeleteMode::ExactMatch(expected_utf16),
            tracker,
        }
    }

    pub fn new_prev_word(context: ITfContext, tracker: Rc<RefCell<CompositionTracker>>) -> Self {
        Self {
            context,
            mode: VoiceDeleteMode::PrevWord,
            tracker,
        }
    }

    pub fn new_current_line(context: ITfContext, tracker: Rc<RefCell<CompositionTracker>>) -> Self {
        Self {
            context,
            mode: VoiceDeleteMode::CurrentLine,
            tracker,
        }
    }
}

impl ITfEditSession_Impl for UndoLastVoiceEditSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        unsafe {
            let mut sel = [TF_SELECTION::default(); 1];
            let mut fetched = 0u32;
            if self
                .context
                .GetSelection(ec, 0, &mut sel, &mut fetched)
                .is_ok()
                && fetched > 0
            {
                if let Some(range) = ManuallyDrop::into_inner(core::ptr::read(&sel[0].range)) {
                    let _ = range.Collapse(ec, TF_ANCHOR_END);
                    let max_lookback: usize = match &self.mode {
                        VoiceDeleteMode::ExactMatch(exp) => exp.len(),
                        VoiceDeleteMode::PrevWord => 128,
                        VoiceDeleteMode::CurrentLine => 512,
                    };
                    if max_lookback > 0 {
                        let mut shifted = 0i32;
                        let shift_delta = -(max_lookback.min(i32::MAX as usize) as i32);
                        let _ = range.ShiftStart(ec, shift_delta, &mut shifted, core::ptr::null());
                        let avail = (-shifted).max(0) as usize;
                        if avail > 0 {
                            let mut buf = vec![0u16; avail];
                            let mut cch = 0u32;
                            let got = range.GetText(ec, 0, &mut buf, &mut cch).is_ok()
                                && cch as usize <= avail;
                            let slice = if got { &buf[..cch as usize] } else { &[] };
                            let delete_len = match &self.mode {
                                VoiceDeleteMode::ExactMatch(exp) => {
                                    if slice == exp.as_slice() {
                                        exp.len()
                                    } else {
                                        0
                                    }
                                }
                                VoiceDeleteMode::PrevWord => prev_word_utf16_len(slice),
                                VoiceDeleteMode::CurrentLine => current_line_utf16_len(slice),
                            };
                            if delete_len > 0 && delete_len <= avail {
                                let keep = avail - delete_len;
                                if keep > 0 {
                                    let mut fwd = 0i32;
                                    let _ = range.ShiftStart(
                                        ec,
                                        keep as i32,
                                        &mut fwd,
                                        core::ptr::null(),
                                    );
                                }
                                let _ = range.SetText(ec, 0, &[]);
                                let _ = range.Collapse(ec, TF_ANCHOR_END);
                                set_caret(&self.context, ec, &range);
                            }
                        }
                    }
                }
            }
            if let Ok(mut t) = self.tracker.try_borrow_mut() {
                t.active = None;
                t.inline_preedit_u16.clear();
            }
        }
        Ok(())
    }
}

fn prev_word_utf16_len(buf: &[u16]) -> usize {
    if buf.is_empty() {
        return 0;
    }
    let mut end = buf.len();
    while end > 0 && (buf[end - 1] == b' ' as u16 || buf[end - 1] == b'\t' as u16) {
        end -= 1;
    }
    if end == 0 {
        return buf.len();
    }
    let mut start = end;
    while start > 0 {
        let ch = buf[start - 1];
        if ch == b' ' as u16
            || ch == b'\t' as u16
            || ch == b'\n' as u16
            || ch == b'\r' as u16
        {
            break;
        }
        start -= 1;
    }
    buf.len() - start
}

fn current_line_utf16_len(buf: &[u16]) -> usize {
    let mut start = buf.len();
    while start > 0 {
        let ch = buf[start - 1];
        if ch == b'\n' as u16 || ch == b'\r' as u16 {
            break;
        }
        start -= 1;
    }
    buf.len() - start
}

/// Synchronous edit session updating `ITfComposition`, display attributes, cursor, and text rect.
#[implement(ITfEditSession)]
pub struct ApplyActionEditSession {
    context: ITfContext,
    composition_sink: ITfCompositionSink,
    action: EngineAction,
    tracker: Rc<RefCell<CompositionTracker>>,
}

impl ApplyActionEditSession {
    pub fn new(
        context: ITfContext,
        composition_sink: ITfCompositionSink,
        action: EngineAction,
        tracker: Rc<RefCell<CompositionTracker>>,
    ) -> Self {
        Self {
            context,
            composition_sink,
            action,
            tracker,
        }
    }
}

impl ITfEditSession_Impl for ApplyActionEditSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        unsafe {
            let has_inline = self
                .tracker
                .try_borrow()
                .map(|t| !t.inline_preedit_u16.is_empty())
                .unwrap_or(false);
            let use_inline = has_inline || is_richedit_context(&self.context);
            if use_inline {
                self.apply_inline_session(ec);
                return Ok(());
            }

            // 1. Handle any finalized commit string first.
            if !self.action.commit.is_empty() {
                let commit_u16 = utf8_to_utf16_vec(&self.action.commit);
                let taken_comp = self
                    .tracker
                    .try_borrow_mut()
                    .ok()
                    .and_then(|mut t| t.active.take());
                if let Some(comp) = taken_comp {
                    if let Ok(range) = comp.GetRange() {
                        clear_attr_property(&self.context, ec, &range);
                        let _ = range.SetText(ec, 0, &commit_u16);
                        apply_langid_property(&self.context, ec, &range);
                        let _ = range.Collapse(ec, TF_ANCHOR_END);
                        set_caret(&self.context, ec, &range);
                    }
                    if let Ok(mut t) = self.tracker.try_borrow_mut() {
                        t.suppress_terminated_reset = true;
                    }
                    let _ = comp.EndComposition(ec);
                    if let Ok(mut t) = self.tracker.try_borrow_mut() {
                        t.suppress_terminated_reset = false;
                    }
                } else if let Ok(ins) = self.context.cast::<ITfInsertAtSelection>() {
                    if let Ok(range) =
                        ins.InsertTextAtSelection(ec, Default::default(), &commit_u16)
                    {
                        apply_langid_property(&self.context, ec, &range);
                        let _ = range.Collapse(ec, TF_ANCHOR_END);
                        set_caret(&self.context, ec, &range);
                    }
                }
            }

            // 2. Clear composition cleanly when preedit becomes empty.
            if self.action.preedit.is_empty() {
                let taken_comp = self
                    .tracker
                    .try_borrow_mut()
                    .ok()
                    .and_then(|mut t| t.active.take());
                if let Some(comp) = taken_comp {
                    if let Ok(range) = comp.GetRange() {
                        clear_attr_property(&self.context, ec, &range);
                        let _ = range.SetText(ec, 0, &[]);
                        let _ = range.Collapse(ec, TF_ANCHOR_END);
                        set_caret(&self.context, ec, &range);
                    }
                    if let Ok(mut t) = self.tracker.try_borrow_mut() {
                        t.suppress_terminated_reset = true;
                    }
                    let _ = comp.EndComposition(ec);
                    if let Ok(mut t) = self.tracker.try_borrow_mut() {
                        t.suppress_terminated_reset = false;
                    }
                }
                return Ok(());
            }

            // 3. Ensure active ITfComposition exists before applying preedit.
            let need_start = self
                .tracker
                .try_borrow()
                .map(|t| t.active.is_none())
                .unwrap_or(false);
            if need_start {
                if let (Ok(ins), Ok(ctx_comp)) = (
                    self.context.cast::<ITfInsertAtSelection>(),
                    self.context.cast::<ITfContextComposition>(),
                ) {
                    if let Ok(anchor_range) = ins.InsertTextAtSelection(ec, TF_IAS_QUERYONLY, &[]) {
                        if let Ok(comp) =
                            ctx_comp.StartComposition(ec, &anchor_range, &self.composition_sink)
                        {
                            if let Ok(mut t) = self.tracker.try_borrow_mut() {
                                t.active = Some(comp);
                            }
                        }
                    }
                }
            }

            let preedit_u16 = utf8_to_utf16_vec(&self.action.preedit);
            let (active_comp, attr_atom) = self
                .tracker
                .try_borrow()
                .map(|t| (t.active.clone(), t.attr_atom))
                .unwrap_or((None, 0));

            if let Some(comp) = active_comp {
                if let Ok(range) = comp.GetRange() {
                    // Clear stale display-attribute runs before replacing text so hosts like
                    // Win11 Notepad (RichEditD2DPT) never fragment a Bengali cluster (দ + ে).
                    clear_attr_property(&self.context, ec, &range);
                    let _ = range.SetText(ec, 0, &preedit_u16);
                    apply_preedit_properties(&self.context, ec, &range, attr_atom);

                    // Position caret using UTF-16 surrogate-aware code-unit offset.
                    // ShiftEnd from a collapsed start avoids hosts (e.g. Win11 Notepad RichEdit)
                    // clamping or rejecting ShiftStart past the range end.
                    update_caret_and_rect(
                        &self.context,
                        ec,
                        &range,
                        &self.action.preedit,
                        self.action.cursor_chars,
                        &self.tracker,
                    );
                }
            }
        }
        Ok(())
    }
}

impl ApplyActionEditSession_Impl {
    /// Composition-free inline range replacement used on `RichEdit*` hosts (including Windows 11
    /// Notepad's `RichEditD2DPT` / Office `riched20.dll`), where active `ITfComposition` suppresses
    /// Indic OpenType shaping (`pres`, `blws`, `akhn`, `half`, `pstf`) until `EndComposition`.
    unsafe fn apply_inline_session(&self, ec: u32) {
        // Safety cleanup if a composition existed before switching to inline mode.
        let leftover_comp = self
            .tracker
            .try_borrow_mut()
            .ok()
            .and_then(|mut t| t.active.take());
        if let Some(comp) = leftover_comp {
            if let Ok(range) = comp.GetRange() {
                clear_attr_property(&self.context, ec, &range);
            }
            if let Ok(mut t) = self.tracker.try_borrow_mut() {
                t.suppress_terminated_reset = true;
            }
            let _ = comp.EndComposition(ec);
            if let Ok(mut t) = self.tracker.try_borrow_mut() {
                t.suppress_terminated_reset = false;
            }
        }

        let prev_u16 = self
            .tracker
            .try_borrow()
            .map(|t| t.inline_preedit_u16.clone())
            .unwrap_or_default();

        // 1. Handle finalized commit text first.
        if !self.action.commit.is_empty() {
            let commit_u16 = utf8_to_utf16_vec(&self.action.commit);
            if let Some(range) = select_matching_inline_range(&self.context, ec, &prev_u16) {
                let _ = range.SetText(ec, 0, &commit_u16);
                apply_langid_property(&self.context, ec, &range);
                let _ = range.Collapse(ec, TF_ANCHOR_END);
                set_caret(&self.context, ec, &range);
            } else if let Ok(ins) = self.context.cast::<ITfInsertAtSelection>() {
                if let Ok(range) = ins.InsertTextAtSelection(ec, Default::default(), &commit_u16) {
                    apply_langid_property(&self.context, ec, &range);
                    let _ = range.Collapse(ec, TF_ANCHOR_END);
                    set_caret(&self.context, ec, &range);
                }
            }
            if let Ok(mut t) = self.tracker.try_borrow_mut() {
                t.inline_preedit_u16.clear();
            }
            if self.action.preedit.is_empty() {
                return;
            }
        }

        // 2. Clear active inline preedit cleanly when preedit becomes empty.
        if self.action.preedit.is_empty() {
            if !prev_u16.is_empty() {
                if let Some(range) = select_matching_inline_range(&self.context, ec, &prev_u16) {
                    let _ = range.SetText(ec, 0, &[]);
                    let _ = range.Collapse(ec, TF_ANCHOR_END);
                    set_caret(&self.context, ec, &range);
                }
            }
            if let Ok(mut t) = self.tracker.try_borrow_mut() {
                t.inline_preedit_u16.clear();
            }
            return;
        }

        // 3. Replace exact previous inline preedit range (or insert fresh at selection).
        let active_prev = if !self.action.commit.is_empty() {
            &[][..]
        } else {
            prev_u16.as_slice()
        };
        let preedit_u16 = utf8_to_utf16_vec(&self.action.preedit);
        let written_range =
            if let Some(range) = select_matching_inline_range(&self.context, ec, active_prev) {
                let _ = range.SetText(ec, 0, &preedit_u16);
                Some(range)
            } else if let Ok(ins) = self.context.cast::<ITfInsertAtSelection>() {
                ins.InsertTextAtSelection(ec, Default::default(), &preedit_u16)
                    .ok()
            } else {
                None
            };

        if let Some(range) = written_range {
            apply_langid_property(&self.context, ec, &range);
            if let Ok(mut t) = self.tracker.try_borrow_mut() {
                t.inline_preedit_u16 = preedit_u16;
            }
            update_caret_and_rect(
                &self.context,
                ec,
                &range,
                &self.action.preedit,
                self.action.cursor_chars,
                &self.tracker,
            );
        } else if let Ok(mut t) = self.tracker.try_borrow_mut() {
            t.inline_preedit_u16.clear();
        }
    }
}

/// Returns the range covering `expected` immediately before the caret if it matches byte-for-byte,
/// or the current selection range when `expected` is empty. Returns `None` if the caret moved or
/// document text changed externally, guaranteeing we never overwrite unrelated text.
unsafe fn select_matching_inline_range(
    context: &ITfContext,
    ec: u32,
    expected: &[u16],
) -> Option<ITfRange> {
    let mut sel = [TF_SELECTION::default(); 1];
    let mut fetched = 0u32;
    if context.GetSelection(ec, 0, &mut sel, &mut fetched).is_err() || fetched == 0 {
        return None;
    }
    let range = ManuallyDrop::into_inner(core::ptr::read(&sel[0].range))?;
    if expected.is_empty() {
        return Some(range);
    }
    let probe = range.Clone().ok()?;
    let _ = probe.Collapse(ec, TF_ANCHOR_END);
    let mut shifted = 0i32;
    let delta = -(expected.len().min(i32::MAX as usize) as i32);
    let _ = probe.ShiftStart(ec, delta, &mut shifted, core::ptr::null());
    if (-shifted) as usize != expected.len() {
        return None;
    }
    let mut buf = vec![0u16; expected.len()];
    let mut cch = 0u32;
    if probe.GetText(ec, 0, &mut buf, &mut cch).is_ok()
        && cch as usize == expected.len()
        && buf == expected
    {
        Some(probe)
    } else {
        None
    }
}

unsafe fn update_caret_and_rect(
    context: &ITfContext,
    ec: u32,
    range: &ITfRange,
    preedit_text: &str,
    cursor_chars: usize,
    tracker: &Rc<RefCell<CompositionTracker>>,
) {
    let caret_range_opt = range.Clone().ok();
    if let Some(ref caret_range) = caret_range_opt {
        let _ = caret_range.Collapse(ec, TF_ANCHOR_START);
        let u16_off = utf16_offset_for_char(preedit_text, cursor_chars) as i32;
        if u16_off > 0 {
            let mut moved = 0;
            let _ = caret_range.ShiftEnd(ec, u16_off, &mut moved, core::ptr::null());
            let _ = caret_range.Collapse(ec, TF_ANCHOR_END);
        }
        set_caret(context, ec, caret_range);
    }

    if let Ok(view) = context.GetActiveView() {
        let mut rc = RECT::default();
        let mut clipped = windows::core::BOOL(0);
        let has_rect = |r: &RECT| r.right > r.left || r.bottom > r.top;
        let mut ok = view.GetTextExt(ec, range, &mut rc, &mut clipped).is_ok() && has_rect(&rc);
        if !ok {
            if let Some(ref caret_range) = caret_range_opt {
                rc = RECT::default();
                clipped = windows::core::BOOL(0);
                ok = view
                    .GetTextExt(ec, caret_range, &mut rc, &mut clipped)
                    .is_ok()
                    && has_rect(&rc);
            }
        }
        if ok {
            if let Ok(mut t) = tracker.try_borrow_mut() {
                t.last_rect = rc;
            }
        }
    }
}

unsafe fn make_i4_variant(value: i32) -> VARIANT {
    VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_I4,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: VARIANT_0_0_0 { lVal: value },
            }),
        },
    }
}

unsafe fn clear_attr_property(context: &ITfContext, ec: u32, range: &ITfRange) {
    if let Ok(prop) = context.GetProperty(&GUID_PROP_ATTRIBUTE) {
        let _ = prop.Clear(ec, range);
    }
}

unsafe fn apply_langid_property(context: &ITfContext, ec: u32, range: &ITfRange) {
    if let Ok(prop) = context.GetProperty(&GUID_PROP_LANGID) {
        let val = make_i4_variant(i32::from(LANGID_BN_BD));
        let _ = prop.SetValue(ec, range, &val);
    }
}

unsafe fn apply_preedit_properties(
    context: &ITfContext,
    ec: u32,
    range: &ITfRange,
    attr_atom: u32,
) {
    // Tag the entire syllable cluster with bn-BD (matching Microsoft SampleIME) so
    // DirectWrite/RichEdit shapers keep Indic reordering intact across the whole run.
    apply_langid_property(context, ec, range);
    if attr_atom != 0 {
        if let Ok(prop) = context.GetProperty(&GUID_PROP_ATTRIBUTE) {
            let val = make_i4_variant(attr_atom as i32);
            let _ = prop.SetValue(ec, range, &val);
        }
    }
}

unsafe fn set_caret(context: &ITfContext, ec: u32, range: &ITfRange) {
    let mut sel = TF_SELECTION {
        range: ManuallyDrop::new(Some(range.clone())),
        style: TF_SELECTIONSTYLE {
            ase: TF_AE_NONE,
            fInterimChar: windows::core::BOOL(0),
        },
    };
    let _ = context.SetSelection(ec, core::slice::from_ref(&sel));
    // Explicitly drop the ManuallyDrop inner cloned COM reference now that TSF copied it.
    let _ = ManuallyDrop::take(&mut sel.range);
}

#[cfg(test)]
mod tests {
    use super::{current_line_utf16_len, is_richedit_class_name, prev_word_utf16_len};

    #[test]
    fn matches_richedit_and_notepad_classes_only() {
        assert!(is_richedit_class_name("RichEditD2DPT"));
        assert!(is_richedit_class_name("RichEditD2D"));
        assert!(is_richedit_class_name("RICHEDIT50W"));
        assert!(is_richedit_class_name("RichEdit20W"));
        assert!(is_richedit_class_name("NotepadTextBox"));
        assert!(!is_richedit_class_name("Chrome_WidgetWin_1"));
        assert!(!is_richedit_class_name("Edit"));
        assert!(!is_richedit_class_name(""));
    }

    #[test]
    fn voice_delete_helpers_bound_to_word_and_current_line() {
        let sample: Vec<u16> = "প্রথম লাইন\nদ্বিতীয় বাক্য ".encode_utf16().collect();
        let word_len = prev_word_utf16_len(&sample);
        let word_expected = "বাক্য ".encode_utf16().count();
        assert_eq!(word_len, word_expected);

        let line_len = current_line_utf16_len(&sample);
        let line_expected = "দ্বিতীয় বাক্য ".encode_utf16().count();
        assert_eq!(line_len, line_expected);
    }
}

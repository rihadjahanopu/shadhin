//! Synchronous `ITfEditSession` execution (`TF_ES_SYNC | TF_ES_READWRITE`) and UWP focus fallback.

use std::cell::RefCell;
use std::mem::ManuallyDrop;

use bangla_core::EngineAction;
use windows::core::{implement, Interface, Result};
use windows::Win32::Foundation::RECT;
use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_I4};
use windows::Win32::UI::TextServices::{
    ITfComposition, ITfCompositionSink, ITfContext, ITfContextComposition, ITfDocumentMgr,
    ITfEditSession, ITfEditSession_Impl, ITfInsertAtSelection, ITfRange, ITfThreadMgr,
    GUID_PROP_ATTRIBUTE, TF_ANCHOR_END, TF_ANCHOR_START, TF_IAS_QUERYONLY, TF_SELECTION,
    TF_SELECTIONSTYLE, TF_AE_NONE,
};

use crate::keymap::{utf16_offset_for_char, utf8_to_utf16_vec};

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

/// Shared mutable state holding the active `ITfComposition` range across keystrokes.
pub struct CompositionTracker {
    pub active: Option<ITfComposition>,
    pub attr_atom: u32,
    pub last_rect: RECT,
}

impl Default for CompositionTracker {
    fn default() -> Self {
        Self {
            active: None,
            attr_atom: 0,
            last_rect: RECT {
                left: 100,
                top: 100,
                right: 100,
                bottom: 124,
            },
        }
    }
}

/// Synchronous edit session updating `ITfComposition`, display attributes, cursor, and text rect.
#[implement(ITfEditSession)]
pub struct ApplyActionEditSession {
    context: ITfContext,
    composition_sink: ITfCompositionSink,
    action: EngineAction,
    tracker: RefCell<*mut CompositionTracker>,
}

impl ApplyActionEditSession {
    /// # Safety
    /// `tracker` must point to live `TextServiceState` storage for the duration of the synchronous
    /// `RequestEditSession(..., TF_ES_SYNC | TF_ES_READWRITE)` call.
    pub unsafe fn new(
        context: ITfContext,
        composition_sink: ITfCompositionSink,
        action: EngineAction,
        tracker: *mut CompositionTracker,
    ) -> Self {
        Self {
            context,
            composition_sink,
            action,
            tracker: RefCell::new(tracker),
        }
    }
}

impl ITfEditSession_Impl for ApplyActionEditSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        let tracker_ptr = *self.tracker.borrow();
        let tracker = unsafe { &mut *tracker_ptr };

        unsafe {
            // 1. Handle any finalized commit string first.
            if !self.action.commit.is_empty() {
                let commit_u16 = utf8_to_utf16_vec(&self.action.commit);
                if let Some(comp) = tracker.active.take() {
                    if let Ok(range) = comp.GetRange() {
                        let _ = range.SetText(ec, 0, &commit_u16);
                        let _ = range.Collapse(ec, TF_ANCHOR_END);
                        set_caret(&self.context, ec, &range);
                    }
                    let _ = comp.EndComposition(ec);
                } else if let Ok(ins) = self.context.cast::<ITfInsertAtSelection>() {
                    if let Ok(range) = ins.InsertTextAtSelection(ec, Default::default(), &commit_u16) {
                        let _ = range.Collapse(ec, TF_ANCHOR_END);
                        set_caret(&self.context, ec, &range);
                    }
                }
            }

            // 2. Update or clear preedit composition.
            if self.action.preedit.is_empty() {
                if let Some(comp) = tracker.active.take() {
                    if let Ok(range) = comp.GetRange() {
                        let _ = range.SetText(ec, 0, &[]);
                        let _ = range.Collapse(ec, TF_ANCHOR_END);
                        set_caret(&self.context, ec, &range);
                    }
                    let _ = comp.EndComposition(ec);
                }
                return Ok(());
            }

            let preedit_u16 = utf8_to_utf16_vec(&self.action.preedit);
            if tracker.active.is_none() {
                if let (Ok(ins), Ok(ctx_comp)) = (
                    self.context.cast::<ITfInsertAtSelection>(),
                    self.context.cast::<ITfContextComposition>(),
                ) {
                    if let Ok(anchor_range) = ins.InsertTextAtSelection(ec, TF_IAS_QUERYONLY, &[]) {
                        if let Ok(comp) =
                            ctx_comp.StartComposition(ec, &anchor_range, &self.composition_sink)
                        {
                            tracker.active = Some(comp);
                        }
                    }
                }
            }

            if let Some(comp) = &tracker.active {
                if let Ok(range) = comp.GetRange() {
                    let _ = range.SetText(ec, 0, &preedit_u16);

                    if tracker.attr_atom != 0 {
                        if let Ok(prop) = self.context.GetProperty(&GUID_PROP_ATTRIBUTE) {
                            let val = VARIANT {
                                Anonymous: VARIANT_0 {
                                    Anonymous: ManuallyDrop::new(VARIANT_0_0 {
                                        vt: VT_I4,
                                        wReserved1: 0,
                                        wReserved2: 0,
                                        wReserved3: 0,
                                        Anonymous: VARIANT_0_0_0 {
                                            lVal: tracker.attr_atom as i32,
                                        },
                                    }),
                                },
                            };
                            let _ = prop.SetValue(ec, &range, &val);
                        }
                    }

                    // Position caret using UTF-16 surrogate-aware code-unit offset.
                    if let Ok(caret_range) = range.Clone() {
                        let _ = caret_range.Collapse(ec, TF_ANCHOR_START);
                        let u16_off =
                            utf16_offset_for_char(&self.action.preedit, self.action.cursor_chars)
                                as i32;
                        let mut moved = 0;
                        let _ = caret_range.ShiftStart(ec, u16_off, &mut moved, core::ptr::null());
                        let _ = caret_range.Collapse(ec, TF_ANCHOR_END);
                        set_caret(&self.context, ec, &caret_range);
                    }

                    if let Ok(view) = self.context.GetActiveView() {
                        let mut rc = RECT::default();
                        let mut clipped = windows::core::BOOL(0);
                        if view.GetTextExt(ec, &range, &mut rc, &mut clipped).is_ok() {
                            tracker.last_rect = rc;
                        }
                    }
                }
            }
        }
        Ok(())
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

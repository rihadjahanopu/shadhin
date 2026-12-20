//! Per-Monitor DPI v2 non-activating popup window (`WS_EX_NOACTIVATE`) for candidates.
//!
//! AppContainer safe (`S-1-16-4096`): uses only in-process Win32 GDI + user32 APIs,
//! performing zero disk writes or HKLM registry access at runtime.

use std::cell::RefCell;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect,
    GetMonitorInfoW, InvalidateRect, MonitorFromPoint, SelectObject, SetBkMode, SetTextColor,
    DT_LEFT, DT_NOCLIP, DT_SINGLELINE, FW_NORMAL, HBRUSH, HFONT, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, PAINTSTRUCT, TRANSPARENT,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, RegisterClassW,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, GWLP_USERDATA, HWND_TOPMOST, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, WM_DPICHANGED, WM_NCCREATE, WM_PAINT, WNDCLASSW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

struct PopupState {
    candidates: Vec<String>,
    selected: usize,
    dpi: u32,
    last_anchor: RECT,
}

pub struct CandidateWindow {
    hwnd: HWND,
    state: Box<RefCell<PopupState>>,
}

impl CandidateWindow {
    /// Creates a hidden top-most non-activating popup candidate window.
    pub fn create(hinstance: HINSTANCE) -> windows::core::Result<Self> {
        let class_name = w!("BanglaTsfCandidatePopup");
        unsafe {
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinstance,
                lpszClassName: class_name,
                ..Default::default()
            };
            // Ignore ERROR_CLASS_ALREADY_EXISTS across multiple TSF sessions in one process.
            let _ = RegisterClassW(&wc);
        }

        let state = Box::new(RefCell::new(PopupState {
            candidates: Vec::new(),
            selected: 0,
            dpi: 96,
            last_anchor: RECT {
                left: 100,
                top: 100,
                right: 100,
                bottom: 124,
            },
        }));
        let state_ptr = &*state as *const RefCell<PopupState> as *const core::ffi::c_void;

        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class_name,
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                220,
                32,
                None,
                None,
                Some(hinstance),
                Some(state_ptr),
            )?
        };

        let dpi = unsafe {
            let d = GetDpiForWindow(hwnd);
            if d == 0 {
                96
            } else {
                d
            }
        };
        if let Ok(mut guard) = state.try_borrow_mut() {
            guard.dpi = dpi;
        }

        Ok(Self { hwnd, state })
    }

    pub fn update_and_position(&self, candidates: &[String], selected: usize, anchor: RECT) {
        if candidates.is_empty() {
            self.hide();
            return;
        }

        let dpi = unsafe {
            let d = GetDpiForWindow(self.hwnd);
            if d == 0 {
                96
            } else {
                d
            }
        };

        let anchor_valid = anchor.left != 0
            || anchor.top != 0
            || anchor.right != 0
            || anchor.bottom != 0;
        let effective_anchor = if let Ok(mut guard) = self.state.try_borrow_mut() {
            guard.candidates = candidates.to_vec();
            guard.selected = selected;
            guard.dpi = dpi;
            if anchor_valid {
                guard.last_anchor = anchor;
            }
            guard.last_anchor
        } else if anchor_valid {
            anchor
        } else {
            RECT {
                left: 100,
                top: 100,
                right: 100,
                bottom: 124,
            }
        };

        let row_h = ((26 * dpi) / 96) as i32;
        let width = ((240 * dpi) / 96) as i32;
        let height = (candidates.len() as i32 * row_h) + ((8 * dpi) / 96) as i32;
        let gap = ((4 * dpi) / 96) as i32;

        let mut x = effective_anchor.left;
        let mut y = effective_anchor.bottom + gap;

        unsafe {
            let monitor = MonitorFromPoint(
                POINT {
                    x: effective_anchor.left,
                    y: effective_anchor.bottom,
                },
                MONITOR_DEFAULTTONEAREST,
            );
            let mut mi = MONITORINFO {
                cbSize: core::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut mi).as_bool() {
                let work = mi.rcWork;
                if y + height > work.bottom && effective_anchor.top - height - gap >= work.top {
                    y = effective_anchor.top - height - gap;
                }
                let max_x = (work.right - width).max(work.left);
                let max_y = (work.bottom - height).max(work.top);
                x = x.clamp(work.left, max_x);
                y = y.clamp(work.top, max_y);
            }

            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            let _ = InvalidateRect(Some(self.hwnd), None, true);
        }
    }

    pub fn hide(&self) {
        if !self.hwnd.is_invalid() {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }
}

impl Drop for CandidateWindow {
    fn drop(&mut self) {
        if !self.hwnd.is_invalid() {
            unsafe {
                let _ = SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW;
        if let Some(cs) = cs.as_ref() {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        }
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<PopupState>;
    if state_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    match msg {
        WM_DPICHANGED => {
            let new_dpi = (wparam.0 & 0xFFFF) as u32;
            if let Ok(mut guard) = (*state_ptr).try_borrow_mut() {
                guard.dpi = if new_dpi == 0 { 96 } else { new_dpi };
            }
            let suggested = lparam.0 as *const RECT;
            if let Some(rc) = suggested.as_ref() {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    rc.left,
                    rc.top,
                    rc.right - rc.left,
                    rc.bottom - rc.top,
                    SWP_NOACTIVATE,
                );
            }
            let _ = InvalidateRect(Some(hwnd), None, true);
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if let Ok(guard) = (*state_ptr).try_borrow() {
                let bg: HBRUSH = CreateSolidBrush(COLORREF(0x0024_201E));
                let sel_bg: HBRUSH = CreateSolidBrush(COLORREF(0x004E_6A00));
                let _ = FillRect(hdc, &ps.rcPaint, bg);

                let dpi = guard.dpi.max(96) as i32;
                let row_h = (26 * dpi) / 96;
                let pad_x = (10 * dpi) / 96;
                let font_h = -((15 * dpi) / 96);
                let font: HFONT = CreateFontW(
                    font_h,
                    0,
                    0,
                    0,
                    FW_NORMAL.0 as i32,
                    0,
                    0,
                    0,
                    Default::default(),
                    Default::default(),
                    Default::default(),
                    Default::default(),
                    Default::default(),
                    w!("Nirmala UI"),
                );
                let old_font = SelectObject(hdc, font.into());
                let _ = SetBkMode(hdc, TRANSPARENT);

                for (idx, item) in guard.candidates.iter().enumerate() {
                    let top = 4 + (idx as i32) * row_h;
                    let mut rc = RECT {
                        left: pad_x,
                        top,
                        right: ps.rcPaint.right - pad_x,
                        bottom: top + row_h,
                    };
                    if idx == guard.selected {
                        let highlight_rc = RECT {
                            left: 2,
                            top,
                            right: ps.rcPaint.right - 2,
                            bottom: top + row_h,
                        };
                        let _ = FillRect(hdc, &highlight_rc, sel_bg);
                        SetTextColor(hdc, COLORREF(0x00FF_FFFF));
                    } else {
                        SetTextColor(hdc, COLORREF(0x00EC_ECEC));
                    }
                    let mut label: Vec<u16> =
                        format!("{}. {}", idx + 1, item).encode_utf16().collect();
                    let _ = DrawTextW(
                        hdc,
                        &mut label,
                        &mut rc,
                        DT_LEFT | DT_SINGLELINE | DT_NOCLIP,
                    );
                }

                SelectObject(hdc, old_font);
                let _ = DeleteObject(font.into());
                let _ = DeleteObject(bg.into());
                let _ = DeleteObject(sel_bg.into());
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

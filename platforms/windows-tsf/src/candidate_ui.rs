//! Per-Monitor DPI v2 non-activating popup window (`WS_EX_NOACTIVATE`) for candidates.
//!
//! AppContainer safe (`S-1-16-4096`): uses only in-process Win32 GDI + user32 APIs,
//! performing zero disk writes or HKLM registry access at runtime.
//! Supports all 5 `ThemeKind` palettes (including `Custom` hex), `CandidateScale`,
//! horizontal chip bar vs vertical stack, dynamic Bengali text measurement, rounded corners,
//! subtle `raw_buffer` Roman header, and mouse hover highlight.

use std::cell::RefCell;

use bangla_core::{AppConfig, CandidateScale, ThemeKind};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreatePen, CreateRoundRectRgn, CreateSolidBrush, DeleteObject,
    DrawTextW, EndPaint, FillRect, GetDC, GetMonitorInfoW, GetTextExtentPoint32W, InvalidateRect,
    MonitorFromPoint, ReleaseDC, RoundRect, SelectObject, SetBkMode, SetTextColor, SetWindowRgn,
    DT_CENTER, DT_LEFT, DT_NOCLIP, DT_SINGLELINE, DT_VCENTER, FW_NORMAL, FW_SEMIBOLD, HBRUSH,
    HFONT, HPEN, MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT, PS_SOLID, TRANSPARENT,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, RegisterClassW,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, GWLP_USERDATA, HWND_TOPMOST, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, WM_DPICHANGED, WM_MOUSEMOVE, WM_NCCREATE, WM_PAINT,
    WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

/// Visual styling snapshot pushed from `AppConfig` (zero disk I/O inside `WM_PAINT`).
#[derive(Debug, Clone, Copy)]
pub struct CandidateStyle {
    pub bg: u32,
    pub border: u32,
    pub text: u32,
    pub muted: u32,
    pub sel_bg: u32,
    pub sel_text: u32,
    pub hover_bg: u32,
    pub horizontal: bool,
    pub scale_pct: u32,
}

impl Default for CandidateStyle {
    fn default() -> Self {
        Self {
            bg: rgb_to_colorref(0x1B, 0x1E, 0x26),
            border: rgb_to_colorref(0x10, 0xB9, 0x81),
            text: rgb_to_colorref(0xF3, 0xF4, 0xF6),
            muted: rgb_to_colorref(0x9C, 0xA3, 0xAF),
            sel_bg: rgb_to_colorref(0x10, 0xB9, 0x81),
            sel_text: rgb_to_colorref(0x04, 0x2F, 0x2E),
            hover_bg: rgb_to_colorref(0x28, 0x2E, 0x3A),
            horizontal: true,
            scale_pct: 100,
        }
    }
}

impl CandidateStyle {
    pub fn from_config(cfg: &AppConfig) -> Self {
        let scale_pct = match cfg.candidate_scale {
            CandidateScale::Compact => 88,
            CandidateScale::Standard => 100,
            CandidateScale::Comfortable => 118,
        };
        let (bg, border, text, muted, sel_bg, sel_text, hover_bg) = match cfg.theme {
            ThemeKind::AvroClassicBlue => (
                rgb_to_colorref(0x13, 0x22, 0x3A),
                rgb_to_colorref(0x3B, 0x82, 0xF6),
                rgb_to_colorref(0xF1, 0xF5, 0xF9),
                rgb_to_colorref(0x94, 0xA3, 0xB8),
                rgb_to_colorref(0x3B, 0x82, 0xF6),
                rgb_to_colorref(0xFF, 0xFF, 0xFF),
                rgb_to_colorref(0x1D, 0x35, 0x5A),
            ),
            ThemeKind::GraphiteDark => (
                rgb_to_colorref(0x1B, 0x1E, 0x26),
                rgb_to_colorref(0x10, 0xB9, 0x81),
                rgb_to_colorref(0xF3, 0xF4, 0xF6),
                rgb_to_colorref(0x9C, 0xA3, 0xAF),
                rgb_to_colorref(0x10, 0xB9, 0x81),
                rgb_to_colorref(0x04, 0x2F, 0x2E),
                rgb_to_colorref(0x28, 0x2E, 0x3A),
            ),
            ThemeKind::EmeraldBangla => (
                rgb_to_colorref(0x10, 0x2A, 0x23),
                rgb_to_colorref(0x14, 0xB8, 0xA6),
                rgb_to_colorref(0xEC, 0xFD, 0xF5),
                rgb_to_colorref(0x86, 0xEF, 0xAC),
                rgb_to_colorref(0x10, 0xB9, 0x81),
                rgb_to_colorref(0x02, 0x2C, 0x22),
                rgb_to_colorref(0x18, 0x3F, 0x33),
            ),
            ThemeKind::DaylightPaper => (
                rgb_to_colorref(0xFF, 0xFF, 0xFF),
                rgb_to_colorref(0x25, 0x63, 0xEB),
                rgb_to_colorref(0x0F, 0x17, 0x2A),
                rgb_to_colorref(0x47, 0x55, 0x69),
                rgb_to_colorref(0x25, 0x63, 0xEB),
                rgb_to_colorref(0xFF, 0xFF, 0xFF),
                rgb_to_colorref(0xE2, 0xE8, 0xF0),
            ),
            ThemeKind::Custom => {
                let acc = parse_hex_rgb(&cfg.custom_accent_hex, (0x14, 0xB8, 0xA6));
                let bgc = parse_hex_rgb(&cfg.custom_bg_hex, (0x18, 0x1A, 0x20));
                let light_bg = is_light(bgc);
                let light_acc = is_light(acc);
                let hov = if light_bg {
                    (
                        bgc.0.saturating_sub(18),
                        bgc.1.saturating_sub(18),
                        bgc.2.saturating_sub(18),
                    )
                } else {
                    (
                        bgc.0.saturating_add(20),
                        bgc.1.saturating_add(20),
                        bgc.2.saturating_add(20),
                    )
                };
                (
                    rgb_to_colorref(bgc.0, bgc.1, bgc.2),
                    rgb_to_colorref(acc.0, acc.1, acc.2),
                    if light_bg {
                        rgb_to_colorref(0x0F, 0x17, 0x2A)
                    } else {
                        rgb_to_colorref(0xF3, 0xF4, 0xF6)
                    },
                    if light_bg {
                        rgb_to_colorref(0x47, 0x55, 0x69)
                    } else {
                        rgb_to_colorref(0x9C, 0xA3, 0xAF)
                    },
                    rgb_to_colorref(acc.0, acc.1, acc.2),
                    if light_acc {
                        rgb_to_colorref(0x0A, 0x10, 0x16)
                    } else {
                        rgb_to_colorref(0xFF, 0xFF, 0xFF)
                    },
                    rgb_to_colorref(hov.0, hov.1, hov.2),
                )
            }
        };
        Self {
            bg,
            border,
            text,
            muted,
            sel_bg,
            sel_text,
            hover_bg,
            horizontal: cfg.phonetic.horizontal_candidates,
            scale_pct,
        }
    }
}

struct PopupState {
    candidates: Vec<String>,
    selected: usize,
    hovered: Option<usize>,
    raw_buffer: String,
    style: CandidateStyle,
    dpi: u32,
    last_anchor: RECT,
    item_rects: Vec<RECT>,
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
            let _ = RegisterClassW(&wc);
        }

        let state = Box::new(RefCell::new(PopupState {
            candidates: Vec::new(),
            selected: 0,
            hovered: None,
            raw_buffer: String::new(),
            style: CandidateStyle::default(),
            dpi: 96,
            last_anchor: RECT {
                left: 100,
                top: 100,
                right: 100,
                bottom: 124,
            },
            item_rects: Vec::new(),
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

    pub fn set_style(&self, style: CandidateStyle) {
        if let Ok(mut guard) = self.state.try_borrow_mut() {
            guard.style = style;
        }
    }

    pub fn update_and_position_with_raw(
        &self,
        candidates: &[String],
        selected: usize,
        raw_buffer: &str,
        anchor: RECT,
    ) {
        if let Ok(mut guard) = self.state.try_borrow_mut() {
            guard.raw_buffer = raw_buffer.to_owned();
        }
        self.update_and_position(candidates, selected, anchor);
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

        let anchor_valid =
            anchor.left != 0 || anchor.top != 0 || anchor.right != 0 || anchor.bottom != 0;
        let (style, raw_buf, effective_anchor) = if let Ok(mut guard) = self.state.try_borrow_mut()
        {
            guard.candidates = candidates.to_vec();
            guard.selected = selected;
            guard.hovered = None;
            guard.dpi = dpi;
            if anchor_valid {
                guard.last_anchor = anchor;
            }
            (guard.style, guard.raw_buffer.clone(), guard.last_anchor)
        } else {
            (CandidateStyle::default(), String::new(), anchor)
        };

        let eff_dpi = (dpi * style.scale_pct) / 100;
        let pad = ((6 * eff_dpi) / 96) as i32;
        let row_h = ((26 * eff_dpi) / 96) as i32;
        let header_h = if raw_buf.is_empty() {
            0
        } else {
            ((18 * eff_dpi) / 96) as i32
        };
        let gap = ((4 * dpi) / 96) as i32;

        let (width, height, item_rects) = measure_layout(
            self.hwnd, candidates, &raw_buf, style, eff_dpi, pad, row_h, header_h,
        );
        if let Ok(mut guard) = self.state.try_borrow_mut() {
            guard.item_rects = item_rects;
        }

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

            let radius = ((12 * eff_dpi) / 96) as i32;
            let rgn = CreateRoundRectRgn(0, 0, width + 1, height + 1, radius, radius);
            if !rgn.is_invalid() {
                let _ = SetWindowRgn(self.hwnd, Some(rgn), true);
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

#[allow(clippy::too_many_arguments)]
fn measure_layout(
    hwnd: HWND,
    candidates: &[String],
    raw_buf: &str,
    style: CandidateStyle,
    eff_dpi: u32,
    pad: i32,
    row_h: i32,
    header_h: i32,
) -> (i32, i32, Vec<RECT>) {
    let mut rects = Vec::with_capacity(candidates.len());
    let chip_pad_x = ((10 * eff_dpi) / 96) as i32;
    let chip_gap = ((4 * eff_dpi) / 96) as i32;
    let font_h = -(((15 * eff_dpi) / 96) as i32);

    unsafe {
        let hdc = GetDC(Some(hwnd));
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

        let measure_u16 = |s: &str| -> i32 {
            let u16s: Vec<u16> = s.encode_utf16().collect();
            let mut sz = SIZE::default();
            let _ = GetTextExtentPoint32W(hdc, &u16s, &mut sz);
            sz.cx
        };

        let header_w = if raw_buf.is_empty() {
            0
        } else {
            measure_u16(raw_buf) + chip_pad_x * 2
        };

        let (total_w, total_h) = if style.horizontal {
            let mut x = pad;
            let top = pad + header_h;
            for (idx, item) in candidates.iter().enumerate() {
                let label = format!("{}. {item}", idx + 1);
                let w = measure_u16(&label) + chip_pad_x * 2;
                rects.push(RECT {
                    left: x,
                    top,
                    right: x + w,
                    bottom: top + row_h,
                });
                x += w + chip_gap;
            }
            let w = (x - chip_gap + pad).max(header_w + pad * 2).max(120);
            let h = top + row_h + pad;
            (w, h)
        } else {
            let mut max_w = header_w.max(((180 * eff_dpi) / 96) as i32);
            for (idx, item) in candidates.iter().enumerate() {
                let label = format!("{}. {item}", idx + 1);
                max_w = max_w.max(measure_u16(&label) + chip_pad_x * 2);
            }
            let w = max_w + pad * 2;
            let top = pad + header_h;
            for idx in 0..candidates.len() {
                let y = top + (idx as i32) * row_h;
                rects.push(RECT {
                    left: pad,
                    top: y,
                    right: w - pad,
                    bottom: y + row_h,
                });
            }
            let h = top + (candidates.len() as i32) * row_h + pad;
            (w, h)
        };

        SelectObject(hdc, old_font);
        let _ = DeleteObject(font.into());
        ReleaseDC(Some(hwnd), hdc);
        (total_w, total_h, rects)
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
            let _ = InvalidateRect(Some(hwnd), None, true);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let mx = (lparam.0 & 0xFFFF) as i16 as i32;
            let my = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut dirty = false;
            if let Ok(mut guard) = (*state_ptr).try_borrow_mut() {
                let hit = guard
                    .item_rects
                    .iter()
                    .position(|r| mx >= r.left && mx < r.right && my >= r.top && my < r.bottom);
                if hit != guard.hovered {
                    guard.hovered = hit;
                    dirty = true;
                }
            }
            if dirty {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if let Ok(guard) = (*state_ptr).try_borrow() {
                let st = guard.style;
                let bg: HBRUSH = CreateSolidBrush(COLORREF(st.bg));
                let border_pen: HPEN = CreatePen(PS_SOLID, 1, COLORREF(st.border));
                let sel_bg: HBRUSH = CreateSolidBrush(COLORREF(st.sel_bg));
                let hov_bg: HBRUSH = CreateSolidBrush(COLORREF(st.hover_bg));
                let _ = FillRect(hdc, &ps.rcPaint, bg);

                let eff_dpi = ((guard.dpi.max(96) * st.scale_pct) / 100) as i32;
                let font_h = -((15 * eff_dpi) / 96);
                let hdr_h_font = -((11 * eff_dpi) / 96);
                let pad = (6 * eff_dpi) / 96;
                let radius = (8 * eff_dpi) / 96;

                let old_pen = SelectObject(hdc, border_pen.into());
                let old_brush = SelectObject(hdc, bg.into());
                let _ = RoundRect(
                    hdc,
                    0,
                    0,
                    ps.rcPaint.right,
                    ps.rcPaint.bottom,
                    (12 * eff_dpi) / 96,
                    (12 * eff_dpi) / 96,
                );
                SelectObject(hdc, old_brush);
                SelectObject(hdc, old_pen);

                let _ = SetBkMode(hdc, TRANSPARENT);

                if !guard.raw_buffer.is_empty() {
                    let hfont: HFONT = CreateFontW(
                        hdr_h_font,
                        0,
                        0,
                        0,
                        FW_SEMIBOLD.0 as i32,
                        0,
                        0,
                        0,
                        Default::default(),
                        Default::default(),
                        Default::default(),
                        Default::default(),
                        Default::default(),
                        w!("Segoe UI"),
                    );
                    let old_hf = SelectObject(hdc, hfont.into());
                    SetTextColor(hdc, COLORREF(st.muted));
                    let mut hrc = RECT {
                        left: pad + 4,
                        top: pad,
                        right: ps.rcPaint.right - pad,
                        bottom: pad + (18 * eff_dpi) / 96,
                    };
                    let mut raw_u16: Vec<u16> = guard.raw_buffer.encode_utf16().collect();
                    let _ = DrawTextW(
                        hdc,
                        &mut raw_u16,
                        &mut hrc,
                        DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOCLIP,
                    );
                    SelectObject(hdc, old_hf);
                    let _ = DeleteObject(hfont.into());
                }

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

                for (idx, item) in guard.candidates.iter().enumerate() {
                    let Some(&rc) = guard.item_rects.get(idx) else {
                        continue;
                    };
                    if idx == guard.selected {
                        let op = SelectObject(hdc, border_pen.into());
                        let ob = SelectObject(hdc, sel_bg.into());
                        let _ =
                            RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, radius, radius);
                        SelectObject(hdc, ob);
                        SelectObject(hdc, op);
                        SetTextColor(hdc, COLORREF(st.sel_text));
                    } else if guard.hovered == Some(idx) {
                        let ob = SelectObject(hdc, hov_bg.into());
                        let _ = FillRect(hdc, &rc, hov_bg);
                        SelectObject(hdc, ob);
                        SetTextColor(hdc, COLORREF(st.text));
                    } else {
                        SetTextColor(hdc, COLORREF(st.text));
                    }

                    let mut text_rc = RECT {
                        left: rc.left + 8,
                        top: rc.top,
                        right: rc.right - 8,
                        bottom: rc.bottom,
                    };
                    let mut label: Vec<u16> =
                        format!("{}. {item}", idx + 1).encode_utf16().collect();
                    let flags = if st.horizontal {
                        DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOCLIP
                    } else {
                        DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOCLIP
                    };
                    let _ = DrawTextW(hdc, &mut label, &mut text_rc, flags);
                }

                SelectObject(hdc, old_font);
                let _ = DeleteObject(font.into());
                let _ = DeleteObject(hov_bg.into());
                let _ = DeleteObject(sel_bg.into());
                let _ = DeleteObject(border_pen.into());
                let _ = DeleteObject(bg.into());
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn rgb_to_colorref(r: u8, g: u8, b: u8) -> u32 {
    u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16)
}

fn parse_hex_rgb(hex: &str, fallback: (u8, u8, u8)) -> (u8, u8, u8) {
    let s = hex.trim().trim_start_matches('#');
    if s.len() != 6 {
        return fallback;
    }
    let Ok(r) = u8::from_str_radix(&s[0..2], 16) else {
        return fallback;
    };
    let Ok(g) = u8::from_str_radix(&s[2..4], 16) else {
        return fallback;
    };
    let Ok(b) = u8::from_str_radix(&s[4..6], 16) else {
        return fallback;
    };
    (r, g, b)
}

fn is_light(rgb: (u8, u8, u8)) -> bool {
    let luma = 0.2126 * f32::from(rgb.0) + 0.7152 * f32::from(rgb.1) + 0.0722 * f32::from(rgb.2);
    luma > 135.0
}

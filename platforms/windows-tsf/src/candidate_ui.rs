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
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_METRICS,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreatePen, CreateRoundRectRgn, CreateSolidBrush, DeleteObject,
    DrawTextW, EndPaint, FillRect, GetDC, GetMonitorInfoW, GetTextExtentPoint32W, InvalidateRect,
    MonitorFromPoint, ReleaseDC, RoundRect, SelectObject, SetBkMode, SetTextColor, SetWindowRgn,
    DT_CENTER, DT_LEFT, DT_NOCLIP, DT_SINGLELINE, DT_VCENTER, FW_NORMAL, FW_SEMIBOLD, HBRUSH, HDC,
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
        let pad = ((7 * eff_dpi) / 96) as i32;
        // Generous row height keeps Bengali vowel signs (ু/ূ/ৃ/্য/ঁ) unclipped across 100–150% DPI.
        let row_h = ((30 * eff_dpi) / 96) as i32;
        let header_h = if raw_buf.is_empty() {
            0
        } else {
            ((20 * eff_dpi) / 96) as i32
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

fn colorref_to_d2d(c: u32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: (c & 0xFF) as f32 / 255.0,
        g: ((c >> 8) & 0xFF) as f32 / 255.0,
        b: ((c >> 16) & 0xFF) as f32 / 255.0,
        a: 1.0,
    }
}

/// Returns `true` when `text` contains any Syloti Nagri Unicode code point (`U+A800..=U+A82F`).
pub(crate) fn has_syloti_nagri(text: &str) -> bool {
    text.chars().any(|c| ('\u{A800}'..='\u{A82F}').contains(&c))
}

fn measure_with_dwrite(labels: &[String], raw_buf: &str, font_px: f32) -> Option<(Vec<i32>, i32)> {
    unsafe {
        let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok()?;
        let use_syloti = labels.iter().any(|l| has_syloti_nagri(l));
        let font_family = if use_syloti {
            w!("Noto Sans Syloti Nagri")
        } else {
            w!("Nirmala UI")
        };
        let fmt: IDWriteTextFormat = dwrite
            .CreateTextFormat(
                font_family,
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                font_px.max(10.0),
                if use_syloti { w!("syl") } else { w!("bn-BD") },
            )
            .ok()?;
        let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);

        let measure_one = |s: &str| -> Option<i32> {
            let u16s: Vec<u16> = s.encode_utf16().collect();
            let layout = dwrite.CreateTextLayout(&u16s, &fmt, 2000.0, 200.0).ok()?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics).ok()?;
            Some(metrics.widthIncludingTrailingWhitespace.ceil() as i32)
        };

        let mut widths = Vec::with_capacity(labels.len());
        for lbl in labels {
            widths.push(measure_one(lbl)?);
        }
        let header_text_w = if raw_buf.is_empty() {
            0
        } else {
            let hdr_fmt: IDWriteTextFormat = dwrite
                .CreateTextFormat(
                    w!("Segoe UI"),
                    None,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    (font_px * 11.0 / 15.0).max(9.0),
                    w!("en-US"),
                )
                .ok()?;
            let _ = hdr_fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            let u16s: Vec<u16> = raw_buf.encode_utf16().collect();
            let layout = dwrite
                .CreateTextLayout(&u16s, &hdr_fmt, 2000.0, 100.0)
                .ok()?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics).ok()?;
            metrics.widthIncludingTrailingWhitespace.ceil() as i32
        };
        Some((widths, header_text_w))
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
    let font_px = (15.0 * eff_dpi as f32) / 96.0;
    let labels: Vec<String> = candidates
        .iter()
        .enumerate()
        .map(|(idx, item)| format!("{}. {item}", idx + 1))
        .collect();

    let (item_widths, header_text_w) =
        if let Some((dw_widths, dw_hdr)) = measure_with_dwrite(&labels, raw_buf, font_px) {
            (dw_widths, dw_hdr)
        } else {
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
                let widths = labels.iter().map(|lbl| measure_u16(lbl)).collect();
                let hdr_w = if raw_buf.is_empty() {
                    0
                } else {
                    measure_u16(raw_buf)
                };
                SelectObject(hdc, old_font);
                let _ = DeleteObject(font.into());
                ReleaseDC(Some(hwnd), hdc);
                (widths, hdr_w)
            }
        };

    let header_w = if raw_buf.is_empty() {
        0
    } else {
        header_text_w + chip_pad_x * 2
    };

    let (total_w, total_h) = if style.horizontal {
        let mut x = pad;
        let top = pad + header_h;
        for item_w in item_widths {
            let w = item_w + chip_pad_x * 2;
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
        for item_w in item_widths {
            max_w = max_w.max(item_w + chip_pad_x * 2);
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
    (total_w, total_h, rects)
}

/// Renders the candidate popup with Direct2D + DirectWrite (`ENABLE_COLOR_FONT`) so
/// Windows `COLR`/`CPAL` emojis (`❤️`, `😊`, `🌙`, `🕌`, skin tones) display in full color
/// alongside crisp Bengali shaping.
fn paint_popup_d2d(hdc: HDC, client_rc: &RECT, guard: &PopupState) -> bool {
    let width = client_rc.right - client_rc.left;
    let height = client_rc.bottom - client_rc.top;
    if width <= 0 || height <= 0 {
        return true;
    }
    unsafe {
        let Ok(d2d_factory): Result<ID2D1Factory, _> =
            D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
        else {
            return false;
        };
        let Ok(dwrite): Result<IDWriteFactory, _> = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
        else {
            return false;
        };
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_IGNORE,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };
        let Ok(rt) = d2d_factory.CreateDCRenderTarget(&props) else {
            return false;
        };
        let bind_rc = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        if rt.BindDC(hdc, &bind_rc).is_err() {
            return false;
        }

        let st = guard.style;
        let eff_dpi = ((guard.dpi.max(96) * st.scale_pct) / 100) as f32;
        let font_px = (15.0 * eff_dpi) / 96.0;
        let hdr_px = (11.0 * eff_dpi) / 96.0;
        let pad = (6.0 * eff_dpi) / 96.0;
        let radius = (8.0 * eff_dpi) / 96.0;
        let outer_radius = (10.0 * eff_dpi) / 96.0;

        let Ok(bg_brush) = rt.CreateSolidColorBrush(&colorref_to_d2d(st.bg), None) else {
            return false;
        };
        let Ok(border_brush) = rt.CreateSolidColorBrush(&colorref_to_d2d(st.border), None) else {
            return false;
        };
        let Ok(sel_brush) = rt.CreateSolidColorBrush(&colorref_to_d2d(st.sel_bg), None) else {
            return false;
        };
        let Ok(hov_brush) = rt.CreateSolidColorBrush(&colorref_to_d2d(st.hover_bg), None) else {
            return false;
        };
        let Ok(text_brush) = rt.CreateSolidColorBrush(&colorref_to_d2d(st.text), None) else {
            return false;
        };
        let Ok(sel_text_brush) = rt.CreateSolidColorBrush(&colorref_to_d2d(st.sel_text), None)
        else {
            return false;
        };
        let Ok(muted_brush) = rt.CreateSolidColorBrush(&colorref_to_d2d(st.muted), None) else {
            return false;
        };

        let use_syloti = guard.candidates.iter().any(|l| has_syloti_nagri(l));
        let font_family = if use_syloti {
            w!("Noto Sans Syloti Nagri")
        } else {
            w!("Nirmala UI")
        };
        let Ok(body_fmt): Result<IDWriteTextFormat, _> = dwrite.CreateTextFormat(
            font_family,
            None,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            font_px.max(10.0),
            if use_syloti { w!("syl") } else { w!("bn-BD") },
        ) else {
            return false;
        };
        let _ = body_fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        let _ = body_fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
        let _ = body_fmt.SetTextAlignment(if st.horizontal {
            DWRITE_TEXT_ALIGNMENT_CENTER
        } else {
            DWRITE_TEXT_ALIGNMENT_LEADING
        });

        rt.BeginDraw();
        rt.Clear(Some(&colorref_to_d2d(st.bg)));

        let outer_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: 0.5,
                top: 0.5,
                right: width as f32 - 0.5,
                bottom: height as f32 - 0.5,
            },
            radiusX: outer_radius,
            radiusY: outer_radius,
        };
        rt.FillRoundedRectangle(&outer_rr, &bg_brush);
        rt.DrawRoundedRectangle(&outer_rr, &border_brush, 1.0, None);

        if !guard.raw_buffer.is_empty() {
            if let Ok(hdr_fmt) = dwrite.CreateTextFormat(
                w!("Segoe UI"),
                None,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                hdr_px.max(9.0),
                w!("en-US"),
            ) {
                let _ = hdr_fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                let _ = hdr_fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                let _ = hdr_fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                let raw_u16: Vec<u16> = guard.raw_buffer.encode_utf16().collect();
                let hrc = D2D_RECT_F {
                    left: pad + 4.0,
                    top: pad,
                    right: (width as f32 - pad).max(pad + 4.0),
                    bottom: pad + (18.0 * eff_dpi) / 96.0,
                };
                rt.DrawText(
                    &raw_u16,
                    &hdr_fmt,
                    &hrc,
                    &muted_brush,
                    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
        }

        for (idx, item) in guard.candidates.iter().enumerate() {
            let Some(&rc) = guard.item_rects.get(idx) else {
                continue;
            };
            let chip_rr = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: rc.left as f32,
                    top: rc.top as f32,
                    right: rc.right as f32,
                    bottom: rc.bottom as f32,
                },
                radiusX: radius,
                radiusY: radius,
            };
            let brush = if idx == guard.selected {
                rt.FillRoundedRectangle(&chip_rr, &sel_brush);
                rt.DrawRoundedRectangle(&chip_rr, &border_brush, 1.0, None);
                &sel_text_brush
            } else {
                if guard.hovered == Some(idx) {
                    rt.FillRoundedRectangle(&chip_rr, &hov_brush);
                }
                &text_brush
            };
            let text_rc = D2D_RECT_F {
                left: rc.left as f32 + 4.0,
                top: rc.top as f32,
                right: (rc.right as f32 - 4.0).max(rc.left as f32 + 4.0),
                bottom: rc.bottom as f32,
            };
            let label: Vec<u16> = format!("{}. {item}", idx + 1).encode_utf16().collect();
            rt.DrawText(
                &label,
                &body_fmt,
                &text_rc,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }

        rt.EndDraw(None, None).is_ok()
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
                let mut client_rc = RECT::default();
                let _ =
                    windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut client_rc);
                if paint_popup_d2d(hdc, &client_rc, &guard) {
                    let _ = EndPaint(hwnd, &ps);
                    return LRESULT(0);
                }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_syloti_nagri_codepoints_accurately() {
        assert!(has_syloti_nagri("ꠍꠤꠟꠐꠤ"));
        assert!(has_syloti_nagri("1. ꠀꠝꠣꠞ"));
        assert!(!has_syloti_nagri("আমার সোনার বাংলা"));
        assert!(!has_syloti_nagri("google.com"));
    }
}

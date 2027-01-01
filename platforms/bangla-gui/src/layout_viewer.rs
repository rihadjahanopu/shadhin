use std::fs;
use std::path::PathBuf;

use bangla_core::{KeycapSpec, LayoutKind, layout_keycaps, search_syloti_conjuncts};
use gpui::{
    ClipboardItem, Context, Entity, Focusable, Rgba, SharedString, Window, div, prelude::*, px,
    relative, rgba,
};
use xgpui_shader::painted;

use crate::app_state::{AppState, SylotiFontInstallState};
use crate::icons;
use crate::text_field::{TextField, render_text_field};
use crate::ui_widgets::{action_button, pill_chip, section_card, shadhin_svg_logo, ui_icon};
use bangla_gui_support::font_installer::FontId;
use bangla_gui_support::gpu_surface::make_gpu_paint_dynamic;
use bangla_gui_support::theme::ThemePalette;

const SYLOTI_NUMBER_FORMS: &[(&str, &str)] = &[
    ("꠰", "¼"),
    ("꠱", "½"),
    ("꠲", "¾"),
    ("꠳", "¹⁄₁₆"),
    ("꠴", "⅛"),
    ("꠵", "³⁄₁₆"),
    ("꠶", "qtr"),
    ("꠷", "ph"),
    ("꠸", "₹"),
    ("꠹", "qty"),
    ("꠨", "p1"),
    ("꠩", "p2"),
    ("꠪", "p3"),
    ("꠫", "p4"),
];

const AVRO_MULTIKEY_CHEATS: &[(&str, &str, &str)] = &[
    ("rri", "ঋ / ৃ", "ঋ"),
    ("I / ee", "ঈ / ী", "ঈ"),
    ("U", "ঊ / ূ", "ঊ"),
    ("OI", "ঐ / ৈ", "ঐ"),
    ("OU", "ঔ / ৌ", "ঔ"),
    ("bh / v", "ভ", "ভ"),
    ("Ng", "ঙ", "ঙ"),
    ("NG", "ঞ", "ঞ"),
    ("t``", "ৎ", "ৎ"),
    ("J", "জ়", "জ়"),
    (",,", "্ (Hasanta)", "্"),
    ("`o .. `", "Force Vowel / Kar", ""),
];

const AVRO_MOUSE_VOWELS: &[(&str, &str)] = &[
    ("অ", "অ"),
    ("আ", "া"),
    ("ই", "ি"),
    ("ঈ", "ী"),
    ("উ", "ু"),
    ("ঊ", "ূ"),
    ("ঋ", "ৃ"),
    ("এ", "ে"),
    ("ঐ", "ৈ"),
    ("ও", "ো"),
    ("ঔ", "ৌ"),
    ("্", "Hasanta"),
    ("ং", "ং"),
    ("ঃ", "ঃ"),
    ("ঁ", "ঁ"),
    ("ৎ", "ৎ"),
    ("।", "।"),
    ("৳", "৳"),
];

/// Derived two-tone PBT keycap + anodized chassis material colors adapting cleanly to both
/// dark themes and `DaylightPaper` light theme.
#[derive(Debug, Clone, Copy)]
struct KeycapPalette {
    chassis_outer: Rgba,
    chassis_bezel: Rgba,
    key_well: Rgba,
    alpha_face: Rgba,
    alpha_skirt: Rgba,
    alpha_lip: Rgba,
    mod_face: Rgba,
    mod_skirt: Rgba,
    mod_lip: Rgba,
    accent_face: Rgba,
    accent_skirt: Rgba,
    accent_lip: Rgba,
    homing_bar: Rgba,
    legend_primary: Rgba,
    legend_ascii: Rgba,
    legend_shift: Rgba,
    legend_dim: Rgba,
}

fn scale_rgb(c: Rgba, factor: f32) -> Rgba {
    Rgba {
        r: (c.r * factor).clamp(0.0, 1.0),
        g: (c.g * factor).clamp(0.0, 1.0),
        b: (c.b * factor).clamp(0.0, 1.0),
        a: c.a,
    }
}

fn mix_rgb(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let u = t.clamp(0.0, 1.0);
    Rgba {
        r: (a.r * (1.0 - u) + b.r * u).clamp(0.0, 1.0),
        g: (a.g * (1.0 - u) + b.g * u).clamp(0.0, 1.0),
        b: (a.b * (1.0 - u) + b.b * u).clamp(0.0, 1.0),
        a: 1.0,
    }
}

fn is_light_palette(p: &ThemePalette) -> bool {
    0.2126 * p.bg_window.r + 0.7152 * p.bg_window.g + 0.0722 * p.bg_window.b > 0.45
}

/// Selectable PBT keycap finish independent of window theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum KeycapMaterial {
    #[default]
    AutoTheme,
    ObsidianDark,
    ClassicLight,
}

impl KeycapMaterial {
    const ALL: &'static [Self] = &[Self::AutoTheme, Self::ObsidianDark, Self::ClassicLight];

    fn label(self) -> &'static str {
        match self {
            Self::AutoTheme => "Auto",
            Self::ObsidianDark => "Obsidian",
            Self::ClassicLight => "Light PBT",
        }
    }
}

/// Guided typing drill entry pairing target Bengali/Syloti word with exact ASCII keystrokes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PracticeDrill {
    display: &'static str,
    keys: &'static str,
}

fn practice_drills(layout: LayoutKind) -> &'static [PracticeDrill] {
    match layout {
        LayoutKind::SylhetiPhonetic => &[
            PracticeDrill {
                display: "ꠍꠤꠟꠐ",
                keys: "silot",
            },
            PracticeDrill {
                display: "ꠛꠣꠋꠟꠣ",
                keys: "bangla",
            },
            PracticeDrill {
                display: "ꠀꠝꠣꠞ",
                keys: "amar",
            },
        ],
        LayoutKind::Probhat => &[
            PracticeDrill {
                display: "কক",
                keys: "kk",
            },
            PracticeDrill {
                display: "কম",
                keys: "km",
            },
            PracticeDrill {
                display: "কর",
                keys: "kr",
            },
        ],
        LayoutKind::Jatiya => &[
            PracticeDrill {
                display: "কল",
                keys: "jV",
            },
            PracticeDrill {
                display: "বর",
                keys: "hv",
            },
            PracticeDrill {
                display: "মন",
                keys: "mb",
            },
        ],
        _ => &[
            PracticeDrill {
                display: "আমার",
                keys: "amar",
            },
            PracticeDrill {
                display: "বাংলা",
                keys: "bangla",
            },
            PracticeDrill {
                display: "সোনার",
                keys: "sOnar",
            },
            PracticeDrill {
                display: "স্বাধীন",
                keys: "swadhin",
            },
        ],
    }
}

/// Maps any standard ANSI 60% alpha/digit/punctuation key to its touch-typing finger zone tint.
fn finger_zone_color(ascii: char) -> Option<Rgba> {
    match ascii.to_ascii_lowercase() {
        '`' | '1' | 'q' | 'a' | 'z' => Some(rgba(0xf43f5eff)),
        '2' | 'w' | 's' | 'x' => Some(rgba(0xf97316ff)),
        '3' | 'e' | 'd' | 'c' => Some(rgba(0xeab308ff)),
        '4' | '5' | 'r' | 't' | 'f' | 'g' | 'v' | 'b' => Some(rgba(0x22c55eff)),
        '6' | '7' | 'y' | 'u' | 'h' | 'j' | 'n' | 'm' => Some(rgba(0x06b6d4ff)),
        '8' | 'i' | 'k' | ',' => Some(rgba(0x3b82f6ff)),
        '9' | 'o' | 'l' | '.' => Some(rgba(0x8b5cf6ff)),
        '0' | '-' | '=' | 'p' | '[' | ']' | '\\' | ';' | '\'' | '/' => Some(rgba(0xec4899ff)),
        _ => None,
    }
}

fn keycap_palette_for(palette: &ThemePalette, material: KeycapMaterial) -> KeycapPalette {
    let use_light = match material {
        KeycapMaterial::AutoTheme => is_light_palette(palette),
        KeycapMaterial::ObsidianDark => false,
        KeycapMaterial::ClassicLight => true,
    };
    if use_light {
        KeycapPalette {
            chassis_outer: rgba(0xd7dde6ff),
            chassis_bezel: rgba(0xbcc5d3ff),
            key_well: rgba(0x8e99aaff),
            alpha_face: rgba(0xf9fafcff),
            alpha_skirt: rgba(0xcbd3e0ff),
            alpha_lip: rgba(0xffffffff),
            mod_face: rgba(0xe2e8f0ff),
            mod_skirt: rgba(0xadb7c7ff),
            mod_lip: rgba(0xf4f7fbff),
            accent_face: palette.accent,
            accent_skirt: scale_rgb(palette.accent, 0.72),
            accent_lip: mix_rgb(palette.accent, rgba(0xffffffff), 0.32),
            homing_bar: rgba(0x64748bff),
            legend_primary: rgba(0x0f172aff),
            legend_ascii: rgba(0x64748bff),
            legend_shift: palette.accent,
            legend_dim: rgba(0x94a3b8ff),
        }
    } else {
        let base_face = if material == KeycapMaterial::ObsidianDark {
            rgba(0x20232aff)
        } else {
            mix_rgb(palette.bg_keycap, rgba(0xe2e8f0ff), 0.06)
        };
        let mod_face = if material == KeycapMaterial::ObsidianDark {
            rgba(0x16181eff)
        } else {
            scale_rgb(palette.bg_sidebar, 1.15)
        };
        KeycapPalette {
            chassis_outer: mix_rgb(palette.bg_sidebar, rgba(0x07080cff), 0.55),
            chassis_bezel: mix_rgb(palette.border, rgba(0xffffff18), 0.14),
            key_well: rgba(0x07080dff),
            alpha_face: base_face,
            alpha_skirt: scale_rgb(base_face, 0.54),
            alpha_lip: mix_rgb(base_face, rgba(0xffffffff), 0.16),
            mod_face,
            mod_skirt: scale_rgb(mod_face, 0.52),
            mod_lip: mix_rgb(mod_face, rgba(0xffffffff), 0.11),
            accent_face: palette.accent,
            accent_skirt: scale_rgb(palette.accent, 0.60),
            accent_lip: mix_rgb(palette.accent, rgba(0xffffffff), 0.25),
            homing_bar: mix_rgb(palette.text_secondary, rgba(0xffffffff), 0.25),
            legend_primary: rgba(0xf1f5f9ff),
            legend_ascii: rgba(0x94a3b8ff),
            legend_shift: mix_rgb(palette.accent_secondary, rgba(0xffffffff), 0.28),
            legend_dim: rgba(0x525866ff),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct DeckMetrics {
    outer_pad: f32,
    chassis_pad: f32,
    well_pad: f32,
    avail_inner_w: f32,
    scale: f32,
    unit_1u: f32,
    gap_px: f32,
    key_h: f32,
    key_pad: f32,
    skirt_px: f32,
    row_content_w: f32,
}

/// Computes exact **ANSI 60% 15.00u** geometry so all 5 rows (`0..=4`) align flush on both
/// left and right edges inside the recessed switch well cavity across any viewport width and zoom.
fn compute_ansi_deck_metrics(viewport_w: f32, zoom_pct: u8) -> DeckMetrics {
    let vp_w = if viewport_w.is_finite() {
        viewport_w.max(380.0)
    } else {
        980.0
    };
    let outer_pad = if vp_w < 700.0 { 12.0 } else { 16.0 };
    let chassis_pad = if vp_w < 700.0 { 10.0 } else { 14.0 };
    let well_pad = 6.0;
    // Reserve border + scrollbar headroom.
    let avail_inner_w =
        (vp_w - 2.0 * outer_pad - 2.0 * chassis_pad - 2.0 * well_pad - 16.0).max(320.0);

    // Base 15u ANSI width @ 1.0x: 15 * 56.0 + 14 * 5.0 = 910.0px.
    const BASE_15U_W: f32 = 910.0;
    let fit_scale = (avail_inner_w / BASE_15U_W).clamp(0.45, 1.12);
    let zoom = f32::from(zoom_pct.clamp(80, 125)) / 100.0;
    let scale = fit_scale * zoom;

    let unit_1u = (56.0 * scale).max(24.0).floor();
    let gap_px = (5.0 * scale).clamp(2.0, 6.0).round();
    let key_h = (56.0 * scale).clamp(38.0, 68.0).round();
    let key_pad = (5.0 * scale).clamp(2.5, 6.0);
    let skirt_px = (5.0 * scale).clamp(3.0, 6.0).round();
    let row_content_w = 15.0 * unit_1u + 14.0 * gap_px;

    DeckMetrics {
        outer_pad,
        chassis_pad,
        well_pad,
        avail_inner_w,
        scale,
        unit_1u,
        gap_px,
        key_h,
        key_pad,
        skirt_px,
        row_content_w,
    }
}

/// Computes exact keycap width for the trailing edge key on any row so
/// `sum(widths) + (key_count - 1) * gap_px == metrics.row_content_w` down to `0.0px`.
fn trailing_key_width(metrics: DeckMetrics, used_w: f32, key_count: usize) -> f32 {
    let gaps = key_count.saturating_sub(1) as f32 * metrics.gap_px;
    (metrics.row_content_w - gaps - used_w).max(metrics.unit_1u * 0.8)
}

fn format_keycap_glyph(raw: &str, key_w: f32) -> &'static str {
    let trimmed = raw.trim_start_matches('\u{200C}');
    if raw == "\u{200D}" {
        "ZWJ"
    } else if raw == "\u{200C}" {
        "ZWNJ"
    } else if trimmed == "্/Break" {
        if key_w < 54.0 { "্/Brk" } else { "্/Break" }
    } else {
        ""
    }
}

#[derive(Debug, Clone)]
struct HoverKeyInfo {
    ascii: String,
    normal: String,
    shift: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModAction {
    None,
    Backspace,
    Space,
    Enter,
    ShiftToggle,
    CapsToggle,
}

pub struct LayoutViewerWindow {
    state: Entity<AppState>,
    viewer_layout: LayoutKind,
    shift_active: bool,
    caps_active: bool,
    finger_zones: bool,
    practice_mode: bool,
    practice_word_idx: usize,
    practice_char_idx: usize,
    practice_completed: u32,
    practice_hits: u32,
    practice_misses: u32,
    practice_started_at: Option<std::time::Instant>,
    material: KeycapMaterial,
    pressed_key: Option<String>,
    hovered_info: Option<HoverKeyInfo>,
    zoom_pct: u8,
    search_field: Entity<TextField>,
    composer_field: Entity<TextField>,
    hover_glow: [f32; 2],
    export_status: Option<String>,
}

impl LayoutViewerWindow {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        let layout = state.read(cx).draft.layout;
        let search_field =
            cx.new(|cx| TextField::new("", "Filter Bengali glyph or key (e.g. ক, ক্ষ, া, k)…", cx));
        let composer_field = cx.new(|cx| {
            TextField::new(
                "",
                "Click keycaps or Shadhin Virtual Keypad to compose Bangla…",
                cx,
            )
        });

        Self {
            state,
            viewer_layout: layout,
            shift_active: false,
            caps_active: false,
            finger_zones: false,
            practice_mode: false,
            practice_word_idx: 0,
            practice_char_idx: 0,
            practice_completed: 0,
            practice_hits: 0,
            practice_misses: 0,
            practice_started_at: None,
            material: KeycapMaterial::AutoTheme,
            pressed_key: None,
            hovered_info: None,
            zoom_pct: 100,
            search_field,
            composer_field,
            hover_glow: [0.5, 0.4],
            export_status: None,
        }
    }

    fn current_practice_target(&self) -> Option<(PracticeDrill, char)> {
        if !self.practice_mode {
            return None;
        }
        let drills = practice_drills(self.viewer_layout);
        if drills.is_empty() {
            return None;
        }
        let drill = drills[self.practice_word_idx % drills.len()];
        let ch = drill.keys.chars().nth(self.practice_char_idx)?;
        Some((drill, ch))
    }

    fn reset_practice_stats(&mut self) {
        self.practice_char_idx = 0;
        self.practice_completed = 0;
        self.practice_hits = 0;
        self.practice_misses = 0;
        self.practice_started_at = None;
    }

    fn advance_practice_with_key(&mut self, typed_ascii: char) {
        let Some((drill, expected)) = self.current_practice_target() else {
            return;
        };
        if self.practice_started_at.is_none() {
            self.practice_started_at = Some(std::time::Instant::now());
        }
        if typed_ascii == expected || typed_ascii.eq_ignore_ascii_case(&expected) {
            self.practice_hits = self.practice_hits.saturating_add(1);
            let next_idx = self.practice_char_idx + 1;
            if next_idx >= drill.keys.chars().count() {
                self.practice_completed = self.practice_completed.saturating_add(1);
                let drills = practice_drills(self.viewer_layout);
                self.practice_word_idx = (self.practice_word_idx + 1) % drills.len().max(1);
                self.practice_char_idx = 0;
            } else {
                self.practice_char_idx = next_idx;
            }
        } else if typed_ascii.is_ascii_graphic() {
            self.practice_misses = self.practice_misses.saturating_add(1);
        }
    }

    fn push_glyph(&mut self, glyph: &str, cx: &mut Context<Self>) {
        if glyph.is_empty() {
            return;
        }
        self.composer_field.update(cx, |f, cx| {
            let mut next = f.text().to_owned();
            next.push_str(glyph);
            f.set_text(next, cx);
        });
        cx.notify();
    }

    fn backspace_composer(&mut self, cx: &mut Context<Self>) {
        self.composer_field.update(cx, |f, cx| {
            let mut next = f.text().to_owned();
            next.pop();
            f.set_text(next, cx);
        });
        cx.notify();
    }

    fn trigger_mod_action(&mut self, action: ModAction, cx: &mut Context<Self>) {
        match action {
            ModAction::None => {}
            ModAction::Backspace => self.backspace_composer(cx),
            ModAction::Space => self.push_glyph(" ", cx),
            ModAction::Enter => self.push_glyph("\n", cx),
            ModAction::ShiftToggle => {
                self.shift_active = !self.shift_active;
                cx.notify();
            }
            ModAction::CapsToggle => {
                self.caps_active = !self.caps_active;
                cx.notify();
            }
        }
    }

    fn export_printable_chart(&mut self) -> Result<PathBuf, String> {
        let caps = layout_keycaps(self.viewer_layout);
        let dir = bangla_core::default_config_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("exports");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
        }
        let file =
            dir.join(format!("shadhin_layout_{:?}.html", self.viewer_layout).to_ascii_lowercase());
        let title_esc = escape_html(self.viewer_layout.display_name());
        let mut html = format!(
            "<!doctype html><html><head><meta charset='utf-8'><title>Shadhin — {title_esc} Layout Chart</title>\
             <style>body{{font-family:'Noto Sans Bengali',sans-serif;padding:24px;background:#0f172a;color:#f8fafc}}\
             .row{{display:flex;gap:8px;margin-bottom:8px}}.key{{border:1px solid #334155;border-radius:8px;padding:8px 10px;min-width:52px;background:#1e293b}}\
             .top{{display:flex;justify-content:space-between;font-size:12px;color:#94a3b8}}.bn{{font-size:18px;font-weight:700;color:#34d399;margin-top:4px}}</style></head><body>\
             <h2>Shadhin — {title_esc} Reference</h2>"
        );
        for row_id in 0u8..4 {
            html.push_str("<div class='row'>");
            for cap in caps.iter().filter(|k| k.row == row_id) {
                let ascii_n = escape_html(&cap.ascii_normal.to_string());
                let ascii_s = escape_html(&cap.ascii_shift.unwrap_or(' ').to_string());
                let bn_n = escape_html(cap.bengali_normal);
                let bn_s = escape_html(cap.bengali_shift);
                html.push_str(&format!(
                    "<div class='key'><div class='top'><span>{ascii_n}</span><span>{ascii_s}</span></div><div class='bn'>{bn_n} <small>{bn_s}</small></div></div>",
                ));
            }
            html.push_str("</div>");
        }
        html.push_str("</body></html>");
        fs::write(&file, html).map_err(|e| e.to_string())?;
        Ok(file)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_3d_alpha_keycap(
        &self,
        cap: &KeycapSpec,
        width_px: f32,
        metrics: DeckMetrics,
        query: &str,
        ui_font: &SharedString,
        kp: KeycapPalette,
        palette: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let shift_on = self.shift_active ^ self.caps_active;
        let primary_bn = if shift_on {
            cap.bengali_shift
        } else {
            cap.bengali_normal
        };
        let secondary_bn = if shift_on {
            cap.bengali_normal
        } else {
            cap.bengali_shift
        };
        let is_unmapped = primary_bn.is_empty();
        let matches = !query.is_empty()
            && (cap.bengali_normal.contains(query)
                || cap.bengali_shift.contains(query)
                || cap.ascii_normal.to_string().eq_ignore_ascii_case(query));

        let ascii_str = cap.ascii_normal.to_string().to_ascii_lowercase();
        let is_pressed = self
            .pressed_key
            .as_deref()
            .is_some_and(|pk| pk.eq_ignore_ascii_case(&ascii_str));
        let is_target = self
            .current_practice_target()
            .is_some_and(|(_, exp)| exp == cap.ascii_normal || cap.ascii_shift == Some(exp));
        let zone_color = if self.finger_zones {
            finger_zone_color(cap.ascii_normal)
        } else {
            None
        };
        let is_homing = matches!(cap.ascii_normal, 'f' | 'j');

        let ascii_badge = if shift_on {
            cap.ascii_shift.unwrap_or(cap.ascii_normal)
        } else {
            cap.ascii_normal
        };
        let click_val = primary_bn
            .split('/')
            .next()
            .unwrap_or(primary_bn)
            .to_owned();
        let display_primary = if is_unmapped {
            "·"
        } else {
            let mapped = format_keycap_glyph(primary_bn, width_px);
            if mapped.is_empty() {
                primary_bn
            } else {
                mapped
            }
        };
        let display_secondary = if secondary_bn.is_empty() {
            ""
        } else {
            let mapped = format_keycap_glyph(secondary_bn, width_px);
            if mapped.is_empty() {
                secondary_bn
            } else {
                mapped
            }
        };
        let hover_info = HoverKeyInfo {
            ascii: if let Some(sh) = cap.ascii_shift {
                format!("{} / {}", cap.ascii_normal, sh)
            } else {
                cap.ascii_normal.to_string()
            },
            normal: if cap.bengali_normal.is_empty() {
                "—".to_owned()
            } else {
                cap.bengali_normal.to_owned()
            },
            shift: if cap.bengali_shift.is_empty() {
                "—".to_owned()
            } else {
                cap.bengali_shift.to_owned()
            },
        };

        let top_font_px = (10.5 * metrics.scale).clamp(8.5, 12.0);
        let sec_font_px = if display_secondary.chars().count() > 2 {
            (9.0 * metrics.scale).clamp(7.5, 10.5)
        } else {
            (10.5 * metrics.scale).clamp(8.5, 12.0)
        };
        let char_count = display_primary.chars().count();
        let main_font_px = if char_count > 4 {
            (10.5 * metrics.scale).clamp(8.0, 12.0)
        } else if char_count > 2 {
            (12.5 * metrics.scale).clamp(9.0, 14.5)
        } else {
            (15.0 * metrics.scale).clamp(11.0, 18.0)
        };

        let skirt = if is_pressed {
            (metrics.skirt_px - 3.0).max(1.5)
        } else {
            metrics.skirt_px
        };
        let top_drop = if is_pressed { 2.5 } else { 0.0 };
        let row_norm = (cap.row as f32 + 0.5) / 5.0;
        let col_norm = (cap.col as f32 + 0.5) / 15.0;

        let face_bg = if matches || is_pressed || is_target {
            palette.accent_soft
        } else {
            kp.alpha_face
        };
        let skirt_bg = if matches || is_pressed || is_target {
            kp.accent_skirt
        } else {
            kp.alpha_skirt
        };
        let border_col = if matches || is_pressed || is_target {
            palette.accent
        } else {
            kp.alpha_lip
        };
        let clicked_ascii = cap.ascii_normal;

        div()
            .id(format!("key-{}-{}", cap.row, cap.col))
            .w(px(width_px))
            .h(px(metrics.key_h))
            .flex_shrink_0()
            .pt(px(top_drop))
            .pb(px(skirt))
            .px(px(1.0))
            .rounded_md()
            .bg(skirt_bg)
            .border_1()
            .border_color(if matches || is_pressed || is_target {
                palette.accent
            } else {
                kp.key_well
            })
            .cursor_pointer()
            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                this.hover_glow = [col_norm, row_norm];
                this.hovered_info = Some(hover_info.clone());
                cx.notify();
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.push_glyph(&click_val, cx);
                this.advance_practice_with_key(clicked_ascii);
            }))
            .child(
                div()
                    .w_full()
                    .h_full()
                    .overflow_hidden()
                    .px(px(metrics.key_pad))
                    .py(px((metrics.key_pad - 1.0).max(2.0)))
                    .rounded_sm()
                    .bg(face_bg)
                    .border_t_1()
                    .border_color(border_col)
                    .flex()
                    .flex_col()
                    .justify_between()
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_size(px(top_font_px))
                                    .line_height(relative(1.0))
                                    .whitespace_nowrap()
                                    .text_color(kp.legend_ascii)
                                    .child(ascii_badge.to_string()),
                            )
                            .when(!display_secondary.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_size(px(sec_font_px))
                                        .line_height(relative(1.0))
                                        .whitespace_nowrap()
                                        .font_family(ui_font.clone())
                                        .text_color(kp.legend_shift)
                                        .child(display_secondary),
                                )
                            }),
                    )
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_size(px(main_font_px))
                                    .line_height(relative(1.0))
                                    .font_family(ui_font.clone())
                                    .font_weight(if is_unmapped {
                                        gpui::FontWeight::NORMAL
                                    } else {
                                        gpui::FontWeight::BOLD
                                    })
                                    .text_color(if matches || is_pressed {
                                        palette.accent
                                    } else if is_unmapped {
                                        kp.legend_dim
                                    } else {
                                        kp.legend_primary
                                    })
                                    .child(display_primary),
                            )
                            .when_some(zone_color, |el, zc| {
                                el.child(div().w_full().h(px(2.5)).rounded_full().bg(zc))
                            })
                            .when(is_homing, |el| {
                                el.child(
                                    div().w_full().flex().justify_center().child(
                                        div()
                                            .w(px((14.0 * metrics.scale).clamp(9.0, 16.0)))
                                            .h(px(2.0))
                                            .rounded_full()
                                            .bg(kp.homing_bar),
                                    ),
                                )
                            }),
                    ),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn render_modifier_keycap(
        &self,
        id: &'static str,
        label: impl Into<SharedString>,
        width_px: f32,
        metrics: DeckMetrics,
        kp: KeycapPalette,
        palette: &ThemePalette,
        is_accent: bool,
        led_on: bool,
        action: ModAction,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let label: SharedString = label.into();
        let skirt = if led_on {
            (metrics.skirt_px - 2.0).max(2.0)
        } else {
            metrics.skirt_px
        };
        let top_drop = if led_on { 1.5 } else { 0.0 };
        let face_bg = if is_accent {
            kp.accent_face
        } else if led_on {
            palette.accent_soft
        } else {
            kp.mod_face
        };
        let skirt_bg = if is_accent || led_on {
            kp.accent_skirt
        } else {
            kp.mod_skirt
        };
        let lip = if is_accent {
            kp.accent_lip
        } else if led_on {
            palette.accent
        } else {
            kp.mod_lip
        };
        let text_col = if is_accent {
            palette.text_on_accent
        } else if led_on {
            palette.accent
        } else {
            kp.legend_ascii
        };
        let font_px = (10.5 * metrics.scale).clamp(8.5, 12.0);
        let clickable = action != ModAction::None;

        div()
            .id(id)
            .w(px(width_px))
            .h(px(metrics.key_h))
            .flex_shrink_0()
            .pt(px(top_drop))
            .pb(px(skirt))
            .px(px(1.0))
            .rounded_md()
            .bg(skirt_bg)
            .border_1()
            .border_color(if is_accent || led_on {
                palette.accent
            } else {
                kp.key_well
            })
            .when(clickable, |d| d.cursor_pointer())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.trigger_mod_action(action, cx);
            }))
            .child(
                div()
                    .w_full()
                    .h_full()
                    .px(px(metrics.key_pad + 1.0))
                    .rounded_sm()
                    .bg(face_bg)
                    .border_t_1()
                    .border_color(lip)
                    .flex()
                    .flex_col()
                    .justify_between()
                    .child(div().w_full().flex().justify_end().when(led_on, |d| {
                        d.child(div().w(px(5.0)).h(px(5.0)).rounded_full().bg(if is_accent {
                            palette.text_on_accent
                        } else {
                            palette.success
                        }))
                    }))
                    .child(
                        div()
                            .w_full()
                            .pb(px(1.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(font_px))
                            .line_height(relative(1.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(text_col)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(label),
                    ),
            )
    }

    fn build_ansi_chassis(
        &self,
        metrics: DeckMetrics,
        query: &str,
        bangla_mode: bool,
        ui_font: &SharedString,
        kp: KeycapPalette,
        palette: &ThemePalette,
        shader: Option<&bangla_gui_support::gpu_surface::ShadhinShaderSurface>,
        ui_phase: f32,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let caps = layout_keycaps(self.viewer_layout);
        let u = |tenths: u16| -> f32 { (metrics.unit_1u * (f32::from(tenths) / 10.0)).round() };

        // Row 0: ` .. = (13 × 1u) + Backspace (2u) => 15 keys, 14 gaps.
        let r0_caps: Vec<&KeycapSpec> = caps.iter().filter(|k| k.row == 0).collect();
        let mut row0 = div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(metrics.gap_px));
        let mut used0 = 0.0f32;
        for cap in &r0_caps {
            let w = u(10);
            used0 += w;
            row0 = row0.child(
                self.render_3d_alpha_keycap(cap, w, metrics, query, ui_font, kp, palette, cx),
            );
        }
        let bs_w = trailing_key_width(metrics, used0, r0_caps.len() + 1);
        row0 = row0.child(self.render_modifier_keycap(
            "mod-backspace",
            "⌫ Backspace",
            bs_w,
            metrics,
            kp,
            palette,
            false,
            false,
            ModAction::Backspace,
            cx,
        ));

        // Row 1: Tab (1.5u) + Q..] (12 × 1u) + \ (1.5u) => 14 keys, 13 gaps.
        let r1_caps: Vec<&KeycapSpec> = caps.iter().filter(|k| k.row == 1).collect();
        let mut row1 = div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(metrics.gap_px));
        let tab_w = u(15);
        let mut used1 = tab_w;
        row1 = row1.child(self.render_modifier_keycap(
            "mod-tab",
            "Tab ⇥",
            tab_w,
            metrics,
            kp,
            palette,
            false,
            false,
            ModAction::None,
            cx,
        ));
        for (idx, cap) in r1_caps.iter().enumerate() {
            let is_last = idx + 1 == r1_caps.len();
            let w = if is_last {
                trailing_key_width(metrics, used1, r1_caps.len() + 1)
            } else {
                u(10)
            };
            used1 += w;
            row1 = row1.child(
                self.render_3d_alpha_keycap(cap, w, metrics, query, ui_font, kp, palette, cx),
            );
        }

        // Row 2: Caps (1.75u) + A..' (11 × 1u) + Enter (2.25u) => 13 keys, 12 gaps.
        let r2_caps: Vec<&KeycapSpec> = caps.iter().filter(|k| k.row == 2).collect();
        let mut row2 = div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(metrics.gap_px));
        let caps_w = u(17);
        let mut used2 = caps_w;
        row2 = row2.child(self.render_modifier_keycap(
            "mod-caps",
            "Caps Lock",
            caps_w,
            metrics,
            kp,
            palette,
            false,
            self.caps_active,
            ModAction::CapsToggle,
            cx,
        ));
        for cap in &r2_caps {
            let w = u(10);
            used2 += w;
            row2 = row2.child(
                self.render_3d_alpha_keycap(cap, w, metrics, query, ui_font, kp, palette, cx),
            );
        }
        let enter_w = trailing_key_width(metrics, used2, r2_caps.len() + 2);
        row2 = row2.child(self.render_modifier_keycap(
            "mod-enter",
            "↵ Enter",
            enter_w,
            metrics,
            kp,
            palette,
            true,
            false,
            ModAction::Enter,
            cx,
        ));

        // Row 3: LShift (2.25u) + Z../ (10 × 1u) + RShift (2.75u) => 12 keys, 11 gaps.
        let r3_caps: Vec<&KeycapSpec> = caps.iter().filter(|k| k.row == 3).collect();
        let mut row3 = div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(metrics.gap_px));
        let lshift_w = u(22);
        let mut used3 = lshift_w;
        row3 = row3.child(self.render_modifier_keycap(
            "mod-lshift",
            "⇧ Shift",
            lshift_w,
            metrics,
            kp,
            palette,
            false,
            self.shift_active,
            ModAction::ShiftToggle,
            cx,
        ));
        for cap in &r3_caps {
            let w = u(10);
            used3 += w;
            row3 = row3.child(
                self.render_3d_alpha_keycap(cap, w, metrics, query, ui_font, kp, palette, cx),
            );
        }
        let rshift_w = trailing_key_width(metrics, used3, r3_caps.len() + 2);
        row3 = row3.child(self.render_modifier_keycap(
            "mod-rshift",
            "⇧ Shift",
            rshift_w,
            metrics,
            kp,
            palette,
            false,
            self.shift_active,
            ModAction::ShiftToggle,
            cx,
        ));

        // Row 4: Ctrl + Win + Alt + Space (6.25u) + Alt + Fn + Menu + Ctrl => 8 keys, 7 gaps.
        let m125 = (metrics.unit_1u * 1.25).round();
        let space_w = (metrics.unit_1u * 6.25).round();
        let used4 = m125 * 6.0 + space_w;
        let last_ctrl_w = trailing_key_width(metrics, used4, 8);
        let space_label = self.viewer_layout.display_name().to_owned();
        let row4 = div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(metrics.gap_px))
            .child(self.render_modifier_keycap(
                "mod-lctrl",
                "Ctrl",
                m125,
                metrics,
                kp,
                palette,
                false,
                false,
                ModAction::None,
                cx,
            ))
            .child(self.render_modifier_keycap(
                "mod-win",
                "Win",
                m125,
                metrics,
                kp,
                palette,
                false,
                false,
                ModAction::None,
                cx,
            ))
            .child(self.render_modifier_keycap(
                "mod-lalt",
                "Alt",
                m125,
                metrics,
                kp,
                palette,
                false,
                false,
                ModAction::None,
                cx,
            ))
            .child(self.render_modifier_keycap(
                "mod-space",
                space_label,
                space_w,
                metrics,
                kp,
                palette,
                false,
                false,
                ModAction::Space,
                cx,
            ))
            .child(self.render_modifier_keycap(
                "mod-ralt",
                "Alt",
                m125,
                metrics,
                kp,
                palette,
                false,
                false,
                ModAction::None,
                cx,
            ))
            .child(self.render_modifier_keycap(
                "mod-fn",
                "Fn",
                m125,
                metrics,
                kp,
                palette,
                false,
                false,
                ModAction::None,
                cx,
            ))
            .child(self.render_modifier_keycap(
                "mod-menu",
                "Menu",
                m125,
                metrics,
                kp,
                palette,
                false,
                false,
                ModAction::None,
                cx,
            ))
            .child(self.render_modifier_keycap(
                "mod-rctrl",
                "Ctrl",
                last_ctrl_w,
                metrics,
                kp,
                palette,
                false,
                false,
                ModAction::None,
                cx,
            ));

        let rows_col = div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(metrics.gap_px))
            .child(row0)
            .child(row1)
            .child(row2)
            .child(row3)
            .child(row4);

        let fits_width = metrics.row_content_w <= metrics.avail_inner_w;
        let well_inner = div()
            .id("lv-deck-hscroll")
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .p(px(metrics.well_pad))
            .rounded_lg()
            .bg(kp.key_well)
            .border_1()
            .border_color(kp.chassis_bezel);

        let key_well = if fits_width {
            well_inner.flex().flex_col().items_center().child(rows_col)
        } else {
            well_inner.overflow_x_scroll().child(rows_col)
        };

        let led_dot = |label: &'static str, on: bool, on_col: Rgba| {
            div()
                .flex()
                .items_center()
                .gap_1()
                .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(if on {
                    on_col
                } else {
                    kp.legend_dim
                }))
                .child(
                    div()
                        .text_size(px(9.5))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(if on {
                            palette.text_primary
                        } else {
                            kp.legend_dim
                        })
                        .child(label),
                )
        };

        let bezel_bar = div()
            .w_full()
            .px_1()
            .pb_1p5()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(10.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(kp.legend_ascii)
                    .child("SHADHIN 60%")
                    .child(
                        div()
                            .text_color(kp.legend_dim)
                            .child(self.viewer_layout.display_name()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(led_dot("CAPS", self.caps_active, palette.warning))
                    .child(led_dot("SHIFT", self.shift_active, palette.accent))
                    .child(led_dot("বাংলা", bangla_mode, palette.success)),
            );

        let deck_border = shader.and_then(|s| s.border_layer(palette, self.hover_glow[0]).ok());
        let deck_shadow = shader.and_then(|s| s.shadow_layer(palette, true).ok());

        // Matte anodized chassis outer frame with very subtle ambient rim glow.
        painted()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .overflow_hidden()
            .p(px(metrics.chassis_pad))
            .pb(px(metrics.chassis_pad + 3.0))
            .rounded_xl()
            .bg(kp.chassis_outer)
            .border_1()
            .border_color(kp.chassis_bezel)
            .when_some(deck_shadow, |el, sh| el.shadow_paint(sh))
            .bg_paint(make_gpu_paint_dynamic(
                shader,
                palette,
                self.hover_glow,
                if self.pressed_key.is_some() {
                    0.44
                } else {
                    0.30
                },
                14.0,
                None,
                ui_phase,
                if self.pressed_key.is_some() || self.hovered_info.is_some() {
                    0.34
                } else {
                    0.10
                },
            ))
            .when_some(deck_border, |el, border| el.animated_border(border))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(bezel_bar)
                    .child(key_well),
            )
            .into_any_element()
    }
}

impl gpui::Render for LayoutViewerWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (palette, bangla_mode, avro_mouse_mode, shader, ui_font, ui_phase, syl_font_state) = {
            let st = self.state.read(cx);
            let active_font = if self.viewer_layout == LayoutKind::SylhetiPhonetic {
                st.draft.syloti_font.clone()
            } else {
                st.draft.ui_font.clone()
            };
            (
                st.palette(),
                st.bangla_mode,
                st.avro_mouse_mode,
                st.shader_surface.clone(),
                SharedString::from(active_font),
                st.ui_phase,
                st.font_state(FontId::SylotiNagri).clone(),
            )
        };
        let kp = keycap_palette_for(&palette, self.material);
        let vp_w = window.viewport_size().width / px(1.0);
        let metrics = compute_ansi_deck_metrics(vp_w, self.zoom_pct);
        let query = self.search_field.read(cx).text().trim().to_owned();

        let toolbar = div()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .px(px(metrics.outer_pad))
            .py_2()
            .bg(palette.bg_sidebar)
            .border_b_1()
            .border_color(palette.border)
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_x_3()
            .gap_y_2()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1p5()
                    .child(shadhin_svg_logo(22.0))
                    .children(LayoutKind::ALL.iter().map(|&kind| {
                        let active = self.viewer_layout == kind;
                        pill_chip(
                            format!("lv-layout-{}", kind.display_name()),
                            kind.display_name(),
                            active,
                            &palette,
                            cx.listener(move |this, _, _, cx| {
                                this.viewer_layout = kind;
                                this.practice_word_idx = 0;
                                this.reset_practice_stats();
                                this.hovered_info = None;
                                cx.notify();
                            }),
                        )
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1p5()
                    .child(pill_chip(
                        "lv-practice-toggle",
                        if self.practice_mode {
                            "Practice ON"
                        } else {
                            "Practice"
                        },
                        self.practice_mode,
                        &palette,
                        cx.listener(|this, _, _, cx| {
                            this.practice_mode = !this.practice_mode;
                            this.reset_practice_stats();
                            cx.notify();
                        }),
                    ))
                    .child(pill_chip(
                        "lv-fingers-toggle",
                        if self.finger_zones {
                            "Fingers ON"
                        } else {
                            "Fingers"
                        },
                        self.finger_zones,
                        &palette,
                        cx.listener(|this, _, _, cx| {
                            this.finger_zones = !this.finger_zones;
                            cx.notify();
                        }),
                    ))
                    .children(KeycapMaterial::ALL.iter().map(|&mat| {
                        let active = self.material == mat;
                        pill_chip(
                            format!("lv-mat-{}", mat.label()),
                            mat.label(),
                            active,
                            &palette,
                            cx.listener(move |this, _, _, cx| {
                                this.material = mat;
                                cx.notify();
                            }),
                        )
                    }))
                    .child(pill_chip(
                        "lv-shift-toggle",
                        if self.shift_active {
                            "Shift ON"
                        } else {
                            "Shift"
                        },
                        self.shift_active,
                        &palette,
                        cx.listener(|this, _, _, cx| {
                            this.shift_active = !this.shift_active;
                            cx.notify();
                        }),
                    ))
                    .child(pill_chip(
                        "lv-mouse-toggle",
                        if avro_mouse_mode {
                            "Pad ON"
                        } else {
                            "Virtual Pad"
                        },
                        avro_mouse_mode,
                        &palette,
                        cx.listener(|this, _, _, cx| {
                            this.state.update(cx, |s, cx| {
                                s.avro_mouse_mode = !s.avro_mouse_mode;
                                cx.notify();
                            });
                        }),
                    ))
                    .child(action_button(
                        "lv-zoom-out",
                        "-",
                        false,
                        &palette,
                        cx.listener(|this, _, _, cx| {
                            this.zoom_pct = this.zoom_pct.saturating_sub(10).max(80);
                            cx.notify();
                        }),
                    ))
                    .child(
                        div()
                            .min_w(px(36.))
                            .text_center()
                            .text_xs()
                            .text_color(palette.text_secondary)
                            .child(format!("{}%", self.zoom_pct)),
                    )
                    .child(action_button(
                        "lv-zoom-in",
                        "+",
                        false,
                        &palette,
                        cx.listener(|this, _, _, cx| {
                            this.zoom_pct = (this.zoom_pct + 10).min(125);
                            cx.notify();
                        }),
                    ))
                    .child(action_button(
                        "lv-export-html",
                        "Export",
                        false,
                        &palette,
                        cx.listener(|this, _, _, cx| {
                            match this.export_printable_chart() {
                                Ok(p) => {
                                    this.export_status = Some(format!("Saved {}", p.display()))
                                }
                                Err(e) => this.export_status = Some(format!("Export failed: {e}")),
                            }
                            cx.notify();
                        }),
                    )),
            );

        let chassis = self.build_ansi_chassis(
            metrics,
            &query,
            bangla_mode,
            &ui_font,
            kp,
            &palette,
            shader.as_ref(),
            ui_phase,
            cx,
        );

        let hover_strip = div()
            .w_full()
            .px_3()
            .py_1p5()
            .rounded_md()
            .bg(palette.bg_surface)
            .border_1()
            .border_color(palette.border)
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .text_xs()
            .child(if let Some(ref info) = self.hovered_info {
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(palette.text_secondary)
                            .child(format!("Key: {}", info.ascii)),
                    )
                    .child(
                        div()
                            .font_family(ui_font.clone())
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(palette.text_primary)
                            .child(format!("Normal: {}", info.normal)),
                    )
                    .child(
                        div()
                            .font_family(ui_font.clone())
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(kp.legend_shift)
                            .child(format!("Shift: {}", info.shift)),
                    )
            } else {
                div()
                    .text_color(palette.text_secondary)
                    .child("Hover any keycap to inspect Normal & Shift output — click to compose.")
            })
            .child(
                div()
                    .text_color(palette.text_secondary)
                    .child("ANSI 60% • 15.0u"),
            );

        let mut mouse_strip = div().w_full().min_w_0().flex().flex_wrap().gap_1p5().pt_1();
        for &(glyph, hint) in AVRO_MOUSE_VOWELS {
            let label = if glyph == hint {
                glyph.to_owned()
            } else {
                format!("{glyph} ({hint})")
            };
            let insert_str = glyph.to_owned();
            mouse_strip = mouse_strip.child(action_button(
                format!("am-{glyph}-{hint}"),
                label,
                false,
                &palette,
                cx.listener(move |this, _, _, cx| this.push_glyph(&insert_str, cx)),
            ));
        }

        let composer_card = section_card(
            "Virtual Keypad & Click-to-Compose Pad",
            Some(
                "Click keycaps above or Bengali vowel/kar buttons below to compose and copy text.",
            ),
            &palette,
        )
        .when(avro_mouse_mode, |el| el.child(mouse_strip))
        .child(
            div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(div().flex_1().min_w(px(160.)).child(render_text_field(
                    &self.composer_field,
                    "lv-composer-input",
                    &palette,
                    window,
                    cx,
                )))
                .child(action_button(
                    "lv-copy",
                    "Copy Text",
                    true,
                    &palette,
                    cx.listener(|this, _, _, cx| {
                        let txt = this.composer_field.read(cx).text().to_owned();
                        cx.write_to_clipboard(ClipboardItem::new_string(txt));
                        this.export_status =
                            Some("Copied composed Bangla text to clipboard.".to_owned());
                        cx.notify();
                    }),
                ))
                .child(action_button(
                    "lv-clear",
                    "Clear",
                    false,
                    &palette,
                    cx.listener(|this, _, _, cx| {
                        this.composer_field.update(cx, |f, cx| f.clear(cx));
                    }),
                )),
        );

        let mut cheat_chips = div().w_full().min_w_0().flex().flex_wrap().gap_1p5();
        if self.viewer_layout == LayoutKind::Phonetic {
            let q_lower = query.to_ascii_lowercase();
            for &(roman, label, click_glyph) in AVRO_MULTIKEY_CHEATS {
                let is_match = !query.is_empty()
                    && (roman.to_ascii_lowercase().contains(&q_lower) || label.contains(&query));
                let glyph_owned = click_glyph.to_owned();
                cheat_chips = cheat_chips.child(
                    div()
                        .id(format!("lv-cheat-{roman}"))
                        .px_2p5()
                        .py_1()
                        .rounded_md()
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .bg(if is_match {
                            palette.accent_soft
                        } else {
                            palette.bg_keycap
                        })
                        .border_1()
                        .border_color(if is_match {
                            palette.accent
                        } else {
                            palette.border
                        })
                        .hover(|s| s.bg(palette.bg_keycap_hover).border_color(palette.accent))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !glyph_owned.is_empty() {
                                this.push_glyph(&glyph_owned, cx);
                            }
                        }))
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette.text_secondary)
                                .child(roman),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_family(ui_font.clone())
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(if is_match {
                                    palette.accent
                                } else {
                                    palette.accent_secondary
                                })
                                .child(label),
                        ),
                );
            }
        }

        let is_syloti = self.viewer_layout == LayoutKind::SylhetiPhonetic;
        let mut syloti_conjunct_chips = div().w_full().min_w_0().flex().flex_wrap().gap_1p5();
        let mut syloti_num_chips = div().w_full().min_w_0().flex().flex_wrap().gap_1p5();
        if is_syloti {
            for entry in search_syloti_conjuncts(&query).into_iter().take(64) {
                let glyph_owned = entry.glyph.to_owned();
                syloti_conjunct_chips = syloti_conjunct_chips.child(
                    div()
                        .id(format!("lv-syl-conj-{}", entry.roman))
                        .px_2p5()
                        .py_1()
                        .rounded_md()
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .bg(palette.bg_keycap)
                        .border_1()
                        .border_color(palette.border)
                        .hover(|s| s.bg(palette.bg_keycap_hover).border_color(palette.accent))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.push_glyph(&glyph_owned, cx);
                        }))
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette.text_secondary)
                                .child(entry.roman),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_family(ui_font.clone())
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(palette.accent_secondary)
                                .child(entry.glyph),
                        ),
                );
            }
            for &(glyph, label) in SYLOTI_NUMBER_FORMS {
                let glyph_owned = glyph.to_owned();
                syloti_num_chips = syloti_num_chips.child(
                    div()
                        .id(format!("lv-syl-num-{label}"))
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .gap_1()
                        .bg(palette.bg_keycap)
                        .border_1()
                        .border_color(palette.border)
                        .hover(|s| s.bg(palette.bg_keycap_hover).border_color(palette.accent))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.push_glyph(&glyph_owned, cx);
                        }))
                        .child(
                            div()
                                .text_sm()
                                .text_color(palette.text_primary)
                                .child(glyph),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette.text_secondary)
                                .child(label),
                        ),
                );
            }
        }
        let st_lv_font = self.state.clone();

        let elapsed_secs = self
            .practice_started_at
            .map_or(0.0_f32, |t| t.elapsed().as_secs_f32());
        let (practice_wpm, practice_acc) =
            compute_practice_stats(self.practice_hits, self.practice_misses, elapsed_secs);

        let practice_strip = self.current_practice_target().map(|(drill, exp)| {
            let needs_shift = exp.is_ascii_uppercase();
            let mut dots = div().flex().items_center().gap_1();
            for (idx, _) in drill.keys.chars().enumerate() {
                dots = dots.child(div().w(px(8.)).h(px(8.)).rounded_full().bg(
                    if idx < self.practice_char_idx {
                        palette.success
                    } else if idx == self.practice_char_idx {
                        palette.accent
                    } else {
                        palette.bg_elevated
                    },
                ));
            }
            div()
                .w_full()
                .px_3()
                .py_2()
                .rounded_md()
                .bg(palette.accent_soft)
                .border_1()
                .border_color(palette.accent)
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .text_base()
                                .font_family(ui_font.clone())
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(palette.text_primary)
                                .child(drill.display),
                        )
                        .child(dots)
                        .child(div().text_xs().text_color(palette.text_secondary).child(
                            if needs_shift {
                                format!("Next key: Shift + '{}'", exp.to_ascii_lowercase())
                            } else {
                                format!("Next key: '{exp}'")
                            },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .px_2()
                                .py_0p5()
                                .rounded_full()
                                .bg(palette.bg_surface)
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(palette.text_primary)
                                .child(format!("WPM: {practice_wpm}")),
                        )
                        .child(
                            div()
                                .px_2()
                                .py_0p5()
                                .rounded_full()
                                .bg(palette.bg_surface)
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(if practice_acc >= 90 {
                                    palette.success
                                } else {
                                    palette.warning
                                })
                                .child(format!("Accuracy: {practice_acc}%")),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(palette.success)
                                .child(format!("Words: {}", self.practice_completed)),
                        )
                        .child(pill_chip(
                            "lv-practice-reset",
                            "Reset Stats",
                            false,
                            &palette,
                            cx.listener(|this, _, _, cx| {
                                this.reset_practice_stats();
                                cx.notify();
                            }),
                        )),
                )
        });

        let scroll_content = div()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .p(px(metrics.outer_pad))
            .flex()
            .flex_col()
            .gap_3()
            .when_some(practice_strip, |el, strip| el.child(strip))
            .child(
                div()
                    .w_full()
                    .max_w(px(420.))
                    .min_w_0()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(ui_icon(icons::SEARCH, 14.0, palette.text_secondary))
                    .child(div().flex_1().min_w_0().child(render_text_field(
                        &self.search_field,
                        "lv-search-input",
                        &palette,
                        window,
                        cx,
                    ))),
            )
            .child(chassis)
            .child(hover_strip)
            .when(self.viewer_layout == LayoutKind::Phonetic, |el| {
                el.child(
                    section_card(
                        "Avro Multi-Key Combinations & Case-Sensitive Essentials",
                        Some("Note: Shift+I gives `ঈ/ী`; type `rri` for `ঋ/ৃ`, `v`/`bh` for `ভ`, and `t``` for `ৎ`."),
                        &palette,
                    )
                    .child(cheat_chips),
                )
            })
            .when(
                is_syloti
                    && !matches!(
                        syl_font_state,
                        SylotiFontInstallState::Installed | SylotiFontInstallState::Checking
                    ),
                |el| {
                    el.child(
                        section_card(
                            "Noto Sans Syloti Nagri Font Missing",
                            Some("Install Google Noto Sans Syloti Nagri (67 KB, SIL OFL 1.1) so Syloti Nagri letters & conjuncts render cleanly."),
                            &palette,
                        )
                        .child(action_button(
                            "lv-syl-font-install",
                            if matches!(syl_font_state, SylotiFontInstallState::Installing) {
                                "Installing..."
                            } else {
                                "Install Font (One Click)"
                            },
                            true,
                            &palette,
                            move |_, _, cx| {
                                st_lv_font.update(cx, |s, cx| s.install_syloti_font(cx));
                            },
                        )),
                    )
                },
            )
            .when(is_syloti, |el| {
                el.child(
                    section_card(
                        "Syloti Nagri Conjuncts (Juktakhor) — Click to Type",
                        Some("Adjacent consonants join with U+A806 (`꠆`); use `,,` for manual Hasanta or `` ` `` for pure killer `꠬` (U+A82C)."),
                        &palette,
                    )
                    .child(syloti_conjunct_chips),
                )
                .child(
                    section_card(
                        "Common Indic Number Forms (U+A830..U+A839) & Poetry Marks (U+A828..U+A82B)",
                        Some("Unicode 16/17 uses Bengali digits ০–৯ or ASCII 0–9 for Syloti Nagri numerals; click below for historic fractions & poetry marks."),
                        &palette,
                    )
                    .child(syloti_num_chips),
                )
            })
            .child(composer_card)
            .when_some(self.export_status.clone(), |el, msg| {
                el.child(
                    div()
                        .flex_shrink_0()
                        .text_xs()
                        .text_color(palette.success)
                        .child(msg),
                )
            });

        div()
            .id("layout-viewer-root")
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .bg(palette.bg_window)
            .text_color(palette.text_primary)
            .font_family(ui_font)
            .flex()
            .flex_col()
            .on_modifiers_changed(
                cx.listener(|this, ev: &gpui::ModifiersChangedEvent, _, cx| {
                    this.shift_active = ev.modifiers.shift;
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, window, cx| {
                let search_focused = this
                    .search_field
                    .read(cx)
                    .focus_handle(cx)
                    .is_focused(window);
                let comp_focused = this
                    .composer_field
                    .read(cx)
                    .focus_handle(cx)
                    .is_focused(window);
                if !search_focused && !comp_focused {
                    let key_str = ev.keystroke.key.clone();
                    if let Some(ch) = key_str.chars().next()
                        && key_str.chars().count() == 1
                    {
                        this.advance_practice_with_key(ch);
                    }
                    this.pressed_key = Some(key_str);
                    cx.notify();
                }
            }))
            .on_key_up(cx.listener(|this, _, _, cx| {
                if this.pressed_key.take().is_some() {
                    cx.notify();
                }
            }))
            .child(toolbar)
            .child(
                div()
                    .id("layout-viewer-scroll")
                    .flex_1()
                    .w_full()
                    .min_w_0()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(scroll_content),
            )
    }
}

fn escape_html(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Computes bounded `(wpm, accuracy_pct)` cleanly without division-by-zero or `NaN`.
pub fn compute_practice_stats(hits: u32, misses: u32, elapsed_secs: f32) -> (u32, u32) {
    let total = hits.saturating_add(misses);
    let accuracy_pct = if total == 0 {
        100
    } else {
        ((f64::from(hits) * 100.0) / f64::from(total))
            .round()
            .clamp(0.0, 100.0) as u32
    };
    let wpm = if !elapsed_secs.is_finite() || elapsed_secs < 1.0 || hits == 0 {
        0
    } else {
        ((f64::from(hits) / 5.0) / (f64::from(elapsed_secs) / 60.0))
            .round()
            .clamp(0.0, 400.0) as u32
    };
    (wpm, accuracy_pct)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bangla_core::ThemeKind;

    #[test]
    fn ansi_60_rows_align_flush_across_viewports_and_zooms() {
        for vp_w in [640.0_f32, 820.0, 960.0, 1280.0] {
            for zoom in [80_u8, 100, 125] {
                let m = compute_ansi_deck_metrics(vp_w, zoom);
                let u = |t: u16| (m.unit_1u * (f32::from(t) / 10.0)).round();

                // Row 0: 13x1u + Backspace (14 keys)
                let used0 = 13.0 * u(10);
                let total0 = used0 + trailing_key_width(m, used0, 14) + 13.0 * m.gap_px;
                // Row 1: Tab + 11x1u + last alpha (14 keys)
                let used1 = u(15) + 12.0 * u(10);
                let total1 = used1 + trailing_key_width(m, used1, 14) + 13.0 * m.gap_px;
                // Row 2: Caps + 11x1u + Enter (13 keys)
                let used2 = u(17) + 11.0 * u(10);
                let total2 = used2 + trailing_key_width(m, used2, 13) + 12.0 * m.gap_px;
                // Row 3: LShift + 10x1u + RShift (12 keys)
                let used3 = u(22) + 10.0 * u(10);
                let total3 = used3 + trailing_key_width(m, used3, 12) + 11.0 * m.gap_px;
                // Row 4: 6x1.25u + Space + RCtrl (8 keys)
                let m125 = (m.unit_1u * 1.25).round();
                let sp = (m.unit_1u * 6.25).round();
                let used4 = m125 * 6.0 + sp;
                let total4 = used4 + trailing_key_width(m, used4, 8) + 7.0 * m.gap_px;

                for (row, tot) in [
                    (0, total0),
                    (1, total1),
                    (2, total2),
                    (3, total3),
                    (4, total4),
                ] {
                    assert!(
                        (tot - m.row_content_w).abs() < 0.01,
                        "row {row} ragged edge at vp={vp_w} zoom={zoom}: tot={tot} target={}",
                        m.row_content_w
                    );
                }
            }
        }
    }

    #[test]
    fn keycap_palette_separates_face_skirt_and_cavity_on_dark_and_light() {
        for kind in [ThemeKind::GraphiteDark, ThemeKind::DaylightPaper] {
            let kp = keycap_palette_for(&ThemePalette::from_kind(kind), KeycapMaterial::AutoTheme);
            assert_ne!(kp.alpha_face, kp.alpha_skirt);
            assert_ne!(kp.alpha_face, kp.key_well);
            assert_ne!(kp.mod_face, kp.alpha_face);
        }
        let obs = keycap_palette_for(
            &ThemePalette::from_kind(ThemeKind::DaylightPaper),
            KeycapMaterial::ObsidianDark,
        );
        let light = keycap_palette_for(
            &ThemePalette::from_kind(ThemeKind::GraphiteDark),
            KeycapMaterial::ClassicLight,
        );
        assert_ne!(obs.alpha_face, light.alpha_face);
    }

    #[test]
    fn finger_zones_and_practice_drills_cover_valid_keys() {
        for cap in layout_keycaps(LayoutKind::Phonetic) {
            assert!(
                finger_zone_color(cap.ascii_normal).is_some(),
                "missing finger zone for {:?}",
                cap.ascii_normal
            );
        }
        for layout in [
            LayoutKind::Phonetic,
            LayoutKind::SylhetiPhonetic,
            LayoutKind::Probhat,
            LayoutKind::Jatiya,
        ] {
            let drills = practice_drills(layout);
            assert!(!drills.is_empty());
            for d in drills {
                assert!(!d.display.is_empty());
                assert!(!d.keys.is_empty());
                assert!(d.keys.is_ascii());
                if matches!(layout, LayoutKind::Probhat | LayoutKind::Jatiya) {
                    let built: String = d
                        .keys
                        .chars()
                        .filter_map(|ch| bangla_core::map_fixed_ascii(layout, ch))
                        .collect();
                    assert_eq!(
                        built, d.display,
                        "drill mismatch for {layout:?}: keys={}",
                        d.keys
                    );
                }
            }
        }
    }

    #[test]
    fn computes_wpm_and_accuracy_safely_on_edge_inputs() {
        assert_eq!(compute_practice_stats(0, 0, 0.0), (0, 100));
        assert_eq!(compute_practice_stats(5, 0, 0.5), (0, 100));
        assert_eq!(compute_practice_stats(5, 0, f32::NAN), (0, 100));
        assert_eq!(compute_practice_stats(50, 0, 60.0), (10, 100));
        assert_eq!(compute_practice_stats(9, 1, 12.0), (9, 90));
        assert_eq!(compute_practice_stats(10_000, 0, 1.0), (400, 100));
    }
}

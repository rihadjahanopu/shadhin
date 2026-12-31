use std::fs;
use std::path::PathBuf;

use bangla_core::{KeycapSpec, LayoutKind, layout_keycaps, search_syloti_conjuncts};
use gpui::{ClipboardItem, Context, Entity, SharedString, Window, div, prelude::*, px, relative};
use xgpui_shader::painted;

use crate::app_state::{AppState, SylotiFontInstallState};
use crate::text_field::{TextField, render_text_field};
use crate::ui_widgets::{action_button, pill_chip, section_card, shadhin_svg_logo};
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

#[derive(Debug, Clone, Copy, PartialEq)]
struct DeckMetrics {
    outer_pad: f32,
    deck_pad: f32,
    avail_inner_w: f32,
    scale: f32,
    gap_px: f32,
    key_h: f32,
    indent_step: f32,
    unit_px: f32,
    key_pad: f32,
    deck_min_h: f32,
    content_w: f32,
}

/// Computes responsive geometry for the 4-row ANSI keyboard deck across any viewport width
/// and user zoom (`80..=125`).
///
/// Row 1 (`12 * 1u + 1 * 1.4u = 13.4u`, `12` gaps, `1` stagger indent) is always the widest row.
fn compute_deck_metrics(viewport_w: f32, zoom_pct: u8) -> DeckMetrics {
    let vp_w = if viewport_w.is_finite() {
        viewport_w.max(360.0)
    } else {
        960.0
    };
    let outer_pad = if vp_w < 680.0 { 12.0 } else { 16.0 };
    let deck_pad = if vp_w < 680.0 { 10.0 } else { 14.0 };
    // Reserve space for outer deck border (2px) + scrollbar/subpixel headroom.
    let avail_inner_w = (vp_w - 2.0 * outer_pad - 2.0 * deck_pad - 12.0).max(260.0);
    // Base Row 1 content width at 1.0x = 134 * 5.6 + 12 * 6.0 + 14.0 = 836.4px.
    const BASE_ROW1_W: f32 = 836.4;
    let fit_scale = (avail_inner_w / BASE_ROW1_W).clamp(0.42, 1.15);
    let zoom = (f32::from(zoom_pct.clamp(80, 125))) / 100.0;
    let scale = fit_scale * zoom;

    let unit_px = (5.6 * scale).max(2.2);
    let gap_px = (6.0 * scale).clamp(2.0, 8.0);
    let indent_step = (14.0 * scale).floor();
    let key_h = (58.0 * scale).clamp(38.0, 74.0).round();
    let key_pad = (5.0 * scale).clamp(2.5, 6.0);

    let key_w_1u = (10.0 * unit_px).floor();
    let key_w_14u = (14.0 * unit_px).floor();
    let row0_w = 13.0 * key_w_1u + 12.0 * gap_px;
    let row1_w = indent_step + 12.0 * key_w_1u + key_w_14u + 12.0 * gap_px;
    let content_w = row0_w.max(row1_w);
    let deck_min_h = 4.0 * key_h + 3.0 * gap_px + 2.0 * deck_pad + 2.0;

    DeckMetrics {
        outer_pad,
        deck_pad,
        avail_inner_w,
        scale,
        gap_px,
        key_h,
        indent_step,
        unit_px,
        key_pad,
        deck_min_h,
        content_w,
    }
}

/// Formats keycap text cleanly so invisible control codepoints (`ZWJ`/`ZWNJ`) and multi-word
/// labels stay readable inside narrow keycaps without multi-line overflow.
fn format_keycap_glyph(raw: &str, key_w: f32) -> &'static str {
    let trimmed = raw.trim_start_matches('\u{200C}');
    if raw == "\u{200D}" {
        "ZWJ"
    } else if raw == "\u{200C}" {
        "ZWNJ"
    } else if trimmed == "্/Break" {
        if key_w < 56.0 { "্/Brk" } else { "্/Break" }
    } else {
        ""
    }
}

pub struct LayoutViewerWindow {
    state: Entity<AppState>,
    viewer_layout: LayoutKind,
    shift_active: bool,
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
            cx.new(|cx| TextField::new("", "Filter Bengali glyph or key (e.g. ক, ক্ষ, া, k)...", cx));
        let composer_field = cx.new(|cx| {
            TextField::new(
                "",
                "Click keycaps or Shadhin Virtual Keypad to compose Bangla...",
                cx,
            )
        });

        Self {
            state,
            viewer_layout: layout,
            shift_active: false,
            zoom_pct: 100,
            search_field,
            composer_field,
            hover_glow: [0.5, 0.4],
            export_status: None,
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

    fn render_keycap(
        &self,
        cap: &KeycapSpec,
        metrics: DeckMetrics,
        query: &str,
        ui_font: &SharedString,
        palette: &ThemePalette,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let primary_bn = if self.shift_active {
            cap.bengali_shift
        } else {
            cap.bengali_normal
        };
        let secondary_bn = if self.shift_active {
            cap.bengali_normal
        } else {
            cap.bengali_shift
        };
        let matches = !query.is_empty()
            && (cap.bengali_normal.contains(query)
                || cap.bengali_shift.contains(query)
                || cap.ascii_normal.to_string().eq_ignore_ascii_case(query));

        let width_px = (cap.width_u10 as f32 * metrics.unit_px).floor();
        let height_px = metrics.key_h;
        let ascii_badge = if self.shift_active {
            cap.ascii_shift.unwrap_or(cap.ascii_normal)
        } else {
            cap.ascii_normal
        };
        let click_val = primary_bn
            .split('/')
            .next()
            .unwrap_or(primary_bn)
            .to_owned();
        let display_primary = if primary_bn.is_empty() {
            "-"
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
        let char_count = display_primary.chars().count();
        let top_font_px = (10.5 * metrics.scale).clamp(8.5, 12.5);
        let sec_font_px = if display_secondary.chars().count() > 2 {
            (9.0 * metrics.scale).clamp(7.5, 10.5)
        } else {
            top_font_px
        };
        let main_font_px = if char_count > 4 {
            (10.5 * metrics.scale).clamp(8.0, 12.5)
        } else if char_count > 2 {
            (12.5 * metrics.scale).clamp(9.0, 15.0)
        } else {
            (14.5 * metrics.scale).clamp(10.5, 18.0)
        };
        let row_norm = (cap.row as f32 + 0.5) / 4.0;
        let col_norm = (cap.col as f32 + 0.5) / 13.0;

        div()
            .id(format!("key-{}-{}", cap.row, cap.col))
            .w(px(width_px))
            .h(px(height_px))
            .flex_shrink_0()
            .p(px(metrics.key_pad))
            .overflow_hidden()
            .rounded_md()
            .cursor_pointer()
            .flex()
            .flex_col()
            .justify_between()
            .bg(if matches {
                palette.accent_soft
            } else {
                palette.bg_keycap
            })
            .border_1()
            .border_color(if matches {
                palette.accent
            } else {
                palette.border
            })
            .hover(|s| s.bg(palette.bg_keycap_hover).border_color(palette.accent))
            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                this.hover_glow = [col_norm, row_norm];
                cx.notify();
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.push_glyph(&click_val, cx);
            }))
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
                            .text_color(palette.text_secondary)
                            .child(ascii_badge.to_string()),
                    )
                    .when(!display_secondary.is_empty(), |el| {
                        el.child(
                            div()
                                .text_size(px(sec_font_px))
                                .line_height(relative(1.0))
                                .whitespace_nowrap()
                                .font_family(ui_font.clone())
                                .text_color(palette.accent_secondary)
                                .child(display_secondary),
                        )
                    }),
            )
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(main_font_px))
                    .line_height(relative(1.0))
                    .font_family(ui_font.clone())
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(if matches {
                        palette.accent
                    } else {
                        palette.text_primary
                    })
                    .child(display_primary),
            )
    }
}

impl gpui::Render for LayoutViewerWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (palette, avro_mouse_mode, shader, ui_font, ui_phase, syl_font_state) = {
            let st = self.state.read(cx);
            let active_font = if self.viewer_layout == LayoutKind::SylhetiPhonetic {
                st.draft.syloti_font.clone()
            } else {
                st.draft.ui_font.clone()
            };
            (
                st.palette(),
                st.avro_mouse_mode,
                st.shader_surface.clone(),
                SharedString::from(active_font),
                st.ui_phase,
                st.font_state(FontId::SylotiNagri).clone(),
            )
        };
        let deck_border = shader
            .as_ref()
            .and_then(|s| s.border_layer(&palette, self.hover_glow[0]).ok());
        let vp_w = window.viewport_size().width / px(1.0);
        let metrics = compute_deck_metrics(vp_w, self.zoom_pct);
        let query = self.search_field.read(cx).text().trim().to_owned();
        let caps = layout_keycaps(self.viewer_layout);

        let toolbar = div()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .px(px(metrics.outer_pad))
            .py_2p5()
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
                    .gap_2()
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
                    .gap_2()
                    .child(pill_chip(
                        "lv-shift-toggle",
                        if self.shift_active {
                            "Shift Layer: ON"
                        } else {
                            "Shift Layer: OFF"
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
                            "Virtual Keypad: ON"
                        } else {
                            "Virtual Keypad"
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
                        "Export Chart",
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

        let mut rows_col = div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(metrics.gap_px));
        for row_idx in 0u8..4 {
            let indent = px((row_idx as f32) * metrics.indent_step);
            let mut row_div = div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(metrics.gap_px))
                .pl(indent);
            for cap in caps.iter().filter(|k| k.row == row_idx) {
                row_div =
                    row_div.child(self.render_keycap(cap, metrics, &query, &ui_font, &palette, cx));
            }
            rows_col = rows_col.child(row_div);
        }

        let fits_width = metrics.content_w <= metrics.avail_inner_w;
        let hscroll = div()
            .id("lv-deck-hscroll")
            .w_full()
            .min_w_0()
            .flex_shrink_0();
        let deck_scroll = if fits_width {
            hscroll.flex().flex_col().items_center().child(rows_col)
        } else {
            // Block container + overflow_x_scroll ensures Taffy never shrinks zoomed rows below content width.
            hscroll.overflow_x_scroll().child(rows_col)
        };

        // WGSL shader canvas hosting interactive keyboard deck with soft dynamic glow & conic highlight.
        let deck_shadow = shader
            .as_ref()
            .and_then(|s| s.shadow_layer(&palette, true).ok());
        let gpu_deck = painted()
            .w_full()
            .min_w_0()
            .min_h(px(metrics.deck_min_h))
            .flex_shrink_0()
            .overflow_hidden()
            .p(px(metrics.deck_pad))
            .rounded_xl()
            .border_1()
            .border_color(palette.border)
            .when_some(deck_shadow, |el, sh| el.shadow_paint(sh))
            .bg_paint(make_gpu_paint_dynamic(
                shader.as_ref(),
                &palette,
                self.hover_glow,
                0.95,
                14.0,
                None,
                ui_phase,
                0.35,
            ))
            .when_some(deck_border, |el, border| el.animated_border(border))
            .child(deck_scroll);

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
            "Shadhin Virtual Keypad & Click-to-Compose Pad",
            Some("Click keycaps or Bengali vowel/kar buttons below to compose and copy Unicode NFC strings."),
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
                        this.export_status = Some("Copied composed Bangla text to clipboard.".to_owned());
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

        let scroll_content = div()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .p(px(metrics.outer_pad))
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .w_full()
                    .max_w(px(400.))
                    .min_w_0()
                    .flex_shrink_0()
                    .child(render_text_field(
                        &self.search_field,
                        "lv-search-input",
                        &palette,
                        window,
                        cx,
                    )),
            )
            .child(gpu_deck)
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
            })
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
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{compute_deck_metrics, escape_html, format_keycap_glyph};

    #[test]
    fn escape_html_neutralizes_tags_and_quotes() {
        assert_eq!(
            escape_html("<script>alert(\"x\" & 'y')</script>"),
            "&lt;script&gt;alert(&quot;x&quot; &amp; &#39;y&#39;)&lt;/script&gt;"
        );
    }

    #[test]
    fn responsive_deck_metrics_never_overflow_width_or_crush_height() {
        for vp_w in [480.0_f32, 600.0, 680.0, 800.0, 960.0, 1280.0, 1920.0] {
            let m = compute_deck_metrics(vp_w, 100);
            assert!(
                m.content_w <= m.avail_inner_w + 0.5,
                "vp_w={vp_w}: content_w={} > avail_inner_w={}",
                m.content_w,
                m.avail_inner_w
            );
            assert!(
                m.deck_min_h >= 4.0 * m.key_h,
                "deck_min_h={} must preserve all 4 keycap rows",
                m.deck_min_h
            );
            assert!(m.key_h >= 38.0);
        }

        let zoom_in = compute_deck_metrics(640.0, 125);
        assert!(zoom_in.key_h > compute_deck_metrics(640.0, 100).key_h);
    }

    #[test]
    fn keycap_labels_render_zwj_zwnj_and_compact_break() {
        assert_eq!(format_keycap_glyph("\u{200D}", 50.0), "ZWJ");
        assert_eq!(format_keycap_glyph("\u{200C}", 50.0), "ZWNJ");
        assert_eq!(format_keycap_glyph("\u{200C}্/Break", 44.0), "্/Brk");
        assert_eq!(format_keycap_glyph("\u{200C}্/Break", 60.0), "্/Break");
        assert_eq!(format_keycap_glyph("ক", 50.0), "");
    }
}

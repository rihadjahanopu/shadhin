use std::fs;
use std::path::PathBuf;

use bangla_core::{layout_keycaps, KeycapSpec, LayoutKind};
use gpui::{div, prelude::*, px, ClipboardItem, Context, Entity, SharedString, Window};
use xgpui_shader::painted;

use crate::app_state::AppState;
use bangla_gui_support::gpu_surface::make_gpu_paint_dynamic;
use crate::text_field::{render_text_field, TextField};
use bangla_gui_support::theme::ThemePalette;
use crate::ui_widgets::{action_button, pill_chip, section_card, shadhin_svg_logo};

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
        let search_field = cx.new(|cx| TextField::new("", "Filter Bengali glyph or key (e.g. ক, ক্ষ, া, k)...", cx));
        let composer_field = cx.new(|cx| TextField::new("", "Click keycaps or Shadhin Virtual Keypad to compose Bangla...", cx));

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
        let dir = std::env::temp_dir();
        let file = dir.join(format!("shadhin_layout_{:?}.html", self.viewer_layout).to_ascii_lowercase());
        let mut html = format!(
            "<!doctype html><html><head><meta charset='utf-8'><title>Shadhin — {} Layout Chart</title>\
             <style>body{{font-family:'Noto Sans Bengali',sans-serif;padding:24px;background:#0f172a;color:#f8fafc}}\
             .row{{display:flex;gap:8px;margin-bottom:8px}}.key{{border:1px solid #334155;border-radius:8px;padding:8px 10px;min-width:52px;background:#1e293b}}\
             .top{{display:flex;justify-content:space-between;font-size:12px;color:#94a3b8}}.bn{{font-size:18px;font-weight:700;color:#34d399;margin-top:4px}}</style></head><body>\
             <h2>Shadhin — {} Reference</h2>",
            self.viewer_layout.display_name(),
            self.viewer_layout.display_name()
        );
        for row_id in 0u8..4 {
            html.push_str("<div class='row'>");
            for cap in caps.iter().filter(|k| k.row == row_id) {
                html.push_str(&format!(
                    "<div class='key'><div class='top'><span>{}</span><span>{}</span></div><div class='bn'>{} <small>{}</small></div></div>",
                    cap.ascii_normal,
                    cap.ascii_shift.unwrap_or(' '),
                    cap.bengali_normal,
                    cap.bengali_shift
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
        scale: f32,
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

        let width_px = (cap.width_u10 as f32 * 5.6 * scale).round();
        let height_px = (54.0 * scale).round();
        let ascii_badge = if self.shift_active {
            cap.ascii_shift.unwrap_or(cap.ascii_normal)
        } else {
            cap.ascii_normal
        };
        let click_val = primary_bn.split('/').next().unwrap_or(primary_bn).to_owned();
        let row_norm = (cap.row as f32 + 0.5) / 4.0;
        let col_norm = (cap.col as f32 + 0.5) / 13.0;

        div()
            .id(format!("key-{}-{}", cap.row, cap.col))
            .w(px(width_px))
            .h(px(height_px))
            .p_1p5()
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
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_secondary)
                            .child(ascii_badge.to_string()),
                    )
                    .when(!secondary_bn.is_empty(), |el| {
                        el.child(
                            div()
                                .text_xs()
                                .font_family(ui_font.clone())
                                .text_color(palette.accent_secondary)
                                .child(secondary_bn),
                        )
                    }),
            )
            .child(
                div()
                    .text_sm()
                    .font_family(ui_font.clone())
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(if matches { palette.accent } else { palette.text_primary })
                    .child(if primary_bn.is_empty() { "-" } else { primary_bn }),
            )
    }
}

impl gpui::Render for LayoutViewerWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (palette, avro_mouse_mode, shader, ui_font, ui_phase) = {
            let st = self.state.read(cx);
            (
                st.palette(),
                st.avro_mouse_mode,
                st.shader_surface.clone(),
                SharedString::from(st.draft.ui_font.clone()),
                st.ui_phase,
            )
        };
        let deck_border = shader
            .as_ref()
            .and_then(|s| s.border_layer(&palette, self.hover_glow[0]).ok());
        let vp_w = window.viewport_size().width / px(1.0);
        let auto_fit = ((vp_w - 64.0) / 840.0).clamp(0.70, 1.15);
        let scale = (f32::from(self.zoom_pct) / 100.0) * auto_fit;
        let query = self.search_field.read(cx).text().trim().to_owned();
        let caps = layout_keycaps(self.viewer_layout);

        let toolbar = div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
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
                        if self.shift_active { "Shift Layer: ON" } else { "Shift Layer: OFF" },
                        self.shift_active,
                        &palette,
                        cx.listener(|this, _, _, cx| {
                            this.shift_active = !this.shift_active;
                            cx.notify();
                        }),
                    ))
                    .child(pill_chip(
                        "lv-mouse-toggle",
                        if avro_mouse_mode { "Virtual Keypad: ON" } else { "Virtual Keypad" },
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
                                Ok(p) => this.export_status = Some(format!("Saved {}", p.display())),
                                Err(e) => this.export_status = Some(format!("Export failed: {e}")),
                            }
                            cx.notify();
                        }),
                    )),
            );

        let mut rows_col = div().flex().flex_col().gap_1p5();
        for row_idx in 0u8..4 {
            let indent = px((row_idx as f32) * 14.0 * scale);
            let mut row_div = div().flex().gap_1p5().pl(indent);
            for cap in caps.iter().filter(|k| k.row == row_idx) {
                row_div = row_div.child(self.render_keycap(cap, scale, &query, &ui_font, &palette, cx));
            }
            rows_col = rows_col.child(row_div);
        }

        // WGSL shader canvas hosting interactive keyboard deck with soft dynamic glow & conic highlight.
        let deck_shadow = shader
            .as_ref()
            .and_then(|s| s.shadow_layer(&palette, true).ok());
        let gpu_deck = painted()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .p_4()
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
            .child(rows_col);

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
                .child(div().flex_1().min_w(px(200.)).child(render_text_field(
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

        div()
            .id("layout-viewer-root")
            .size_full()
            .min_w_0()
            .overflow_y_scroll()
            .p_4()
            .bg(palette.bg_window)
            .text_color(palette.text_primary)
            .font_family(ui_font)
            .flex()
            .flex_col()
            .gap_3()
            .on_modifiers_changed(cx.listener(|this, ev: &gpui::ModifiersChangedEvent, _, cx| {
                this.shift_active = ev.modifiers.shift;
                cx.notify();
            }))
            .child(toolbar)
            .child(div().w_full().max_w(px(360.)).child(render_text_field(
                &self.search_field,
                "lv-search-input",
                &palette,
                window,
                cx,
            )))
            .child(gpu_deck)
            .child(composer_card)
            .when_some(self.export_status.clone(), |el, msg| {
                el.child(div().text_xs().text_color(palette.success).child(msg))
            })
    }
}

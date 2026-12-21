use bangla_core::{EmojiCategory, SkinTone, search_emojis};
use gpui::{
    Context, Entity, Focusable, KeyDownEvent, MouseButton, SharedString, Window, div, prelude::*,
    px,
};

use crate::app_state::AppState;
use crate::text_field::{TextChanged, TextField, render_text_field};
use crate::ui_widgets::{action_button, pill_chip};
use crate::utility_window::start_floating_window_move;
use bangla_gui_support::theme::ThemePalette;

const GRID_COLUMNS: usize = 8;
const MAX_DISPLAY_RESULTS: usize = 128;

/// Searchable bilingual (English + Bengali + Banglish) floating Emoji Picker popup.
pub struct EmojiPickerWindow {
    state: Entity<AppState>,
    search_field: Entity<TextField>,
    category: EmojiCategory,
    selected_index: usize,
    hovered_index: Option<usize>,
    keep_open: bool,
    picker_status: Option<String>,
}

impl EmojiPickerWindow {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        let search_field = cx.new(|cx| {
            TextField::new(
                "",
                "Search emoji (English, বাংলা, or Banglish e.g. hasi, bd, ভালোবাসা)...",
                cx,
            )
        });
        cx.subscribe(&search_field, |this, _, _: &TextChanged, cx| {
            this.selected_index = 0;
            this.hovered_index = None;
            this.picker_status = None;
            cx.notify();
        })
        .detach();

        let fh = search_field.read(cx).focus_handle(cx);
        window.focus(&fh, cx);

        Self {
            state,
            search_field,
            category: EmojiCategory::Recent,
            selected_index: 0,
            hovered_index: None,
            keep_open: false,
            picker_status: None,
        }
    }

    /// Refocuses the search input cleanly when an already-open picker is re-activated.
    pub fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fh = self.search_field.read(cx).focus_handle(cx);
        window.focus(&fh, cx);
        cx.notify();
    }

    fn current_matches(&self, cx: &gpui::App) -> Vec<bangla_core::EmojiMatch> {
        let query = self.search_field.read(cx).text().trim().to_owned();
        let cat = if query.is_empty() {
            Some(self.category)
        } else {
            None
        };
        let prefs = &self.state.read(cx).emoji_prefs;
        search_emojis(&query, cat, prefs, MAX_DISPLAY_RESULTS)
    }

    fn pick_glyph(&mut self, glyph: &str, window: &mut Window, cx: &mut Context<Self>) {
        if glyph.is_empty() {
            return;
        }
        let keep_open = self.keep_open;
        let glyph_owned = glyph.to_owned();
        self.state.update(cx, |st, cx| {
            st.pick_emoji_from_picker(&glyph_owned, !keep_open, cx);
        });
        if keep_open {
            self.picker_status = Some(format!("Copied {glyph_owned} (pinned open)"));
            cx.notify();
        } else {
            window.remove_window();
        }
    }

    fn on_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        match key {
            "escape" => {
                window.remove_window();
            }
            "enter" => {
                let items = self.current_matches(cx);
                if let Some(m) = items.get(self.selected_index).or_else(|| items.first()) {
                    let g = m.rendered.clone();
                    self.pick_glyph(&g, window, cx);
                }
            }
            "down" => {
                let len = self.current_matches(cx).len();
                if len > 0 {
                    self.selected_index = (self.selected_index + GRID_COLUMNS).min(len - 1);
                    cx.notify();
                }
            }
            "up" => {
                let len = self.current_matches(cx).len();
                if len > 0 {
                    self.selected_index = self.selected_index.saturating_sub(GRID_COLUMNS);
                    cx.notify();
                }
            }
            "right" if self.search_field.read(cx).text().is_empty() => {
                let len = self.current_matches(cx).len();
                if len > 0 {
                    self.selected_index = (self.selected_index + 1).min(len - 1);
                    cx.notify();
                }
            }
            "left" if self.search_field.read(cx).text().is_empty() => {
                self.selected_index = self.selected_index.saturating_sub(1);
                cx.notify();
            }
            _ => {}
        }
    }
}

impl gpui::Render for EmojiPickerWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette: ThemePalette;
        let ui_font: SharedString;
        let active_tone: SkinTone;
        {
            let st = self.state.read(cx);
            palette = st.palette();
            ui_font = st.draft.ui_font.clone().into();
            active_tone = st.emoji_prefs.skin_tone;
        }

        let query = self.search_field.read(cx).text().trim().to_owned();
        let matches = self.current_matches(cx);
        let selected_idx = if matches.is_empty() {
            0
        } else {
            self.selected_index.min(matches.len() - 1)
        };
        self.selected_index = selected_idx;

        let active_preview = self
            .hovered_index
            .and_then(|i| matches.get(i))
            .or_else(|| matches.get(selected_idx));

        let mut cat_strip = div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1();
        for &cat in EmojiCategory::ALL_TABS {
            let active = query.is_empty() && self.category == cat;
            cat_strip = cat_strip.child(pill_chip(
                format!("ep-cat-{}", cat.short_label()),
                format!("{} {}", cat.icon_glyph(), cat.short_label()),
                active,
                &palette,
                cx.listener(move |this, _, _, cx| {
                    this.category = cat;
                    this.selected_index = 0;
                    this.hovered_index = None;
                    if !this.search_field.read(cx).text().is_empty() {
                        this.search_field.update(cx, |f, cx| f.clear(cx));
                    }
                    cx.notify();
                }),
            ));
        }

        let mut tone_strip = div().flex().items_center().gap_1();
        for &tone in SkinTone::ALL {
            let is_tone = active_tone == tone;
            let st = self.state.clone();
            tone_strip = tone_strip.child(
                div()
                    .id(format!("ep-tone-{}", tone.as_str()))
                    .w(px(24.))
                    .h(px(24.))
                    .rounded_md()
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_sm()
                    .bg(if is_tone {
                        palette.accent_soft
                    } else {
                        palette.bg_elevated
                    })
                    .border_1()
                    .border_color(if is_tone {
                        palette.accent
                    } else {
                        palette.border
                    })
                    .hover(|s| s.border_color(palette.accent))
                    .on_click(move |_, _, cx| {
                        st.update(cx, |s, cx| s.set_emoji_skin_tone(tone, cx));
                    })
                    .child(tone.preview_swatch()),
            );
        }

        let mut grid = div()
            .id("ep-grid-wrap")
            .w_full()
            .flex()
            .flex_wrap()
            .items_start()
            .gap(px(4.));

        for (idx, item) in matches.iter().enumerate() {
            let is_sel = idx == selected_idx;
            let glyph = item.rendered.clone();
            grid = grid.child(
                div()
                    .id(format!("ep-cell-{idx}-{}", item.entry.shortcode))
                    .w(px(41.))
                    .h(px(40.))
                    .rounded_md()
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xl()
                    .bg(if is_sel {
                        palette.accent_soft
                    } else {
                        palette.bg_surface
                    })
                    .border_1()
                    .border_color(if is_sel {
                        palette.accent
                    } else {
                        gpui::rgba(0x00000000)
                    })
                    .hover(|s| s.bg(palette.bg_keycap_hover).border_color(palette.accent))
                    .on_hover(cx.listener(move |this, entered, _, cx| {
                        if *entered {
                            this.hovered_index = Some(idx);
                        } else if this.hovered_index == Some(idx) {
                            this.hovered_index = None;
                        }
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.pick_glyph(&glyph, window, cx);
                    }))
                    .child(item.rendered.clone()),
            );
        }

        let preview_text: SharedString = if let Some(ref status) = self.picker_status {
            status.clone().into()
        } else if let Some(m) = active_preview {
            format!(
                "{}  {} ({})  :{}",
                m.rendered, m.entry.name_bn, m.entry.name_en, m.entry.shortcode
            )
            .into()
        } else {
            "No matching emojis — try `smile`, `hasi`, `bd`, or `ভালোবাসা`".into()
        };

        div()
            .id("emoji-picker-root")
            .size_full()
            .p_3()
            .bg(palette.bg_window)
            .border_1()
            .border_color(palette.border_strong)
            .rounded_xl()
            .text_color(palette.text_primary)
            .font_family(ui_font)
            .flex()
            .flex_col()
            .gap_2p5()
            .on_key_down(cx.listener(Self::on_key_down))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .id("ep-drag-title")
                            .flex_1()
                            .h_full()
                            .cursor_grab()
                            .window_control_area(gpui::WindowControlArea::Drag)
                            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                                cx.stop_propagation();
                                start_floating_window_move(window);
                            })
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(palette.text_primary)
                            .child("Shadhin Emoji Picker"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(action_button(
                                "ep-pin-toggle",
                                if self.keep_open { "Pinned" } else { "Pin Open" },
                                self.keep_open,
                                &palette,
                                cx.listener(|this, _, _, cx| {
                                    this.keep_open = !this.keep_open;
                                    this.picker_status = None;
                                    cx.notify();
                                }),
                            ))
                            .child(action_button(
                                "ep-close-btn",
                                "Esc",
                                false,
                                &palette,
                                |_, window, _| window.remove_window(),
                            )),
                    ),
            )
            .child(render_text_field(
                &self.search_field,
                "ep-search-input",
                &palette,
                window,
                cx,
            ))
            .child(cat_strip)
            .child(
                div()
                    .id("ep-grid-scroll")
                    .flex_1()
                    .min_w_0()
                    .min_h(px(0.))
                    .w_full()
                    .p_1p5()
                    .rounded_lg()
                    .bg(palette.bg_surface)
                    .border_1()
                    .border_color(palette.border)
                    .overflow_y_scroll()
                    .child(grid),
            )
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(tone_strip)
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(120.))
                            .text_right()
                            .text_xs()
                            .text_color(palette.text_secondary)
                            .truncate()
                            .child(preview_text),
                    ),
            )
    }
}

//! Unified Smart Tools tab:
//! - Offline Bengali Spell Checker (reuses `bangla-core` `Dict` + `rescore_asr_sentence`)
//! - Interactive Conjunct (`যুক্তাক্ষর`) Finder
//! - Crore/Lakh Bengali Number-to-Words converter
//! - Local RAM-only Clipboard Manager with Pinning & Unicode <-> Bijoy convert

use bangla_core::{
    bengali_to_syloti, parse_and_spell_bengali_number, rescore_asr_sentence, search_conjuncts,
    to_bengali_digits,
};
use gpui::{AnyElement, ClipboardItem, Entity, SharedString, Window, div, prelude::*};

use crate::app_state::AppState;
use crate::text_field::{TextField, render_text_field};
use crate::ui_widgets::{action_button, section_card};
use bangla_gui_support::ansi_converter::auto_convert_bengali;
use bangla_gui_support::theme::ThemePalette;

pub struct ToolsFields<'a> {
    pub spell_input: &'a Entity<TextField>,
    pub conjunct_query: &'a Entity<TextField>,
    pub num_input: &'a Entity<TextField>,
}

pub fn render_tools_tab(
    state: &Entity<AppState>,
    fields: ToolsFields<'_>,
    palette: &ThemePalette,
    window: &Window,
    cx: &gpui::App,
) -> AnyElement {
    let st = state.read(cx);
    let ui_font: SharedString = st.draft.ui_font.clone().into();
    let syloti_font: SharedString = st.draft.syloti_font.clone().into();
    let dict = st.cached_dict.clone();

    // 1. Offline Spell Checker
    let spell_src = fields.spell_input.read(cx).text().to_owned();
    let user_words = st.draft.user_words.clone();
    let autocorrect = st.draft.autocorrect_rules.clone();
    let checked = rescore_asr_sentence(&spell_src, &dict, &user_words, &autocorrect, None);
    let fixed_text = checked.text.clone();
    let syloti_converted = bengali_to_syloti(&fixed_text);
    let syloti_copy = syloti_converted.clone();
    let spell_summary = format!(
        "Verified {}/{} words ({:.0}%) · {} suggested fix(es)",
        checked.verified_words,
        checked.total_words,
        checked.verified_ratio * 100.0,
        checked.corrections
    );

    let spell_card = section_card(
        "Offline Bengali Spell Checker",
        Some("Highlights common Bengali errors (র/ড়/ঢ়, ন/ণ, শ/ষ/স, ি/ী, missing হসন্ত) completely offline."),
        palette,
    )
    .child(render_text_field(fields.spell_input, "tool-spell-in", palette, window, cx))
    .child(
        div()
            .p_3()
            .rounded_md()
            .bg(palette.bg_input)
            .border_1()
            .border_color(palette.border)
            .flex()
            .flex_col()
            .gap_2()
            .child(div().text_xs().text_color(palette.text_secondary).child(spell_summary))
            .child(
                div()
                    .text_base()
                    .font_family(ui_font.clone())
                    .text_color(palette.text_primary)
                    .child(if fixed_text.is_empty() {
                        "—".to_owned()
                    } else {
                        fixed_text.clone()
                    }),
            )
            .child(action_button(
                "tool-spell-copy",
                "Copy Corrected Text",
                true,
                palette,
                move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(fixed_text.clone()));
                },
            )),
    );

    // 2. Conjunct Finder
    let cq = fields.conjunct_query.read(cx).text().to_owned();
    let hits = search_conjuncts(&cq, 16);
    let mut grid = div().w_full().flex().flex_wrap().gap_2();
    for (idx, entry) in hits.into_iter().enumerate() {
        let glyph = entry.glyph;
        let st_copy = state.clone();
        grid = grid.child(
            div()
                .id(format!("conj-{idx}"))
                .px_2p5()
                .py_1p5()
                .rounded_md()
                .bg(palette.bg_elevated)
                .border_1()
                .border_color(palette.border)
                .cursor_pointer()
                .hover(|s| s.border_color(palette.accent))
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(glyph.to_owned()));
                    st_copy.update(cx, |s, cx| {
                        s.status_message = Some(format!("Copied conjunct `{glyph}` to clipboard."));
                        cx.notify();
                    });
                })
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_lg()
                        .font_family(ui_font.clone())
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(palette.text_primary)
                        .child(entry.glyph),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_xs()
                                .font_family(ui_font.clone())
                                .text_color(palette.text_secondary)
                                .child(entry.breakdown),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette.accent)
                                .child(entry.phonetic),
                        ),
                ),
        );
    }

    let conjunct_card = section_card(
        "Conjunct Finder (যুক্তাক্ষর)",
        Some("Search by Bengali glyph, constituent letters, or Roman code (e.g. `kkh`, `gg`, `rZ`, `ক্ষ`). Click any tile to copy."),
        palette,
    )
    .child(render_text_field(fields.conjunct_query, "tool-conj-in", palette, window, cx))
    .child(grid);

    // 3. Number-to-Words
    let raw_num = fields.num_input.read(cx).text().to_owned();
    let bn_digits = to_bengali_digits(&raw_num);
    let words_out = parse_and_spell_bengali_number(&raw_num)
        .unwrap_or_else(|| "Enter digits (e.g. 1250 or ১,২৫,০০০)".to_owned());
    let words_copy = words_out.clone();
    let num_card = section_card(
        "Bengali Number-to-Words (কোটি / লক্ষ / হাজার)",
        Some("Instant offline converter for invoices, cheques, and official Bengali documents."),
        palette,
    )
    .child(render_text_field(
        fields.num_input,
        "tool-num-in",
        palette,
        window,
        cx,
    ))
    .child(
        div()
            .p_3()
            .rounded_md()
            .bg(palette.bg_input)
            .border_1()
            .border_color(palette.border)
            .flex()
            .flex_col()
            .gap_1p5()
            .child(
                div()
                    .text_sm()
                    .font_family(ui_font.clone())
                    .text_color(palette.accent)
                    .child(format!("বাংলা সংখ্যা: {bn_digits}")),
            )
            .child(
                div()
                    .text_base()
                    .font_family(ui_font.clone())
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(palette.text_primary)
                    .child(words_out),
            )
            .child(action_button(
                "tool-num-copy",
                "Copy Bengali Words",
                false,
                palette,
                move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(words_copy.clone()));
                },
            )),
    );

    // 4. Local RAM-Only Clipboard History with Pinning + Auto-Convert
    let clip_entries: Vec<(usize, String, bool)> = st
        .clipboard_history
        .entries()
        .into_iter()
        .enumerate()
        .map(|(i, e)| (i, e.text.clone(), e.pinned))
        .collect();
    let mut clip_list = div().w_full().flex().flex_col().gap_1p5();
    if clip_entries.is_empty() {
        clip_list = clip_list.child(
            div()
                .text_xs()
                .text_color(palette.text_secondary)
                .child("No captured snippets yet. Click 'Capture Current Clipboard' to store locally in RAM (never uploaded)."),
        );
    } else {
        for (idx, text, pinned) in clip_entries {
            let preview: String = text.chars().take(64).collect();
            let text_copy = text.clone();
            let text_conv = text.clone();
            let st_pin = state.clone();
            let st_conv = state.clone();
            clip_list = clip_list.child(
                div()
                    .w_full()
                    .px_2p5()
                    .py_1p5()
                    .rounded_md()
                    .bg(palette.bg_elevated)
                    .border_1()
                    .border_color(if pinned {
                        palette.accent
                    } else {
                        palette.border
                    })
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .min_w_0()
                            .text_xs()
                            .font_family(ui_font.clone())
                            .text_color(palette.text_primary)
                            .child(if pinned {
                                format!("📌 {preview}")
                            } else {
                                preview
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_1p5()
                            .child(action_button(
                                format!("clip-copy-{idx}"),
                                "Copy",
                                false,
                                palette,
                                move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        text_copy.clone(),
                                    ));
                                },
                            ))
                            .child(action_button(
                                format!("clip-conv-{idx}"),
                                "U↔B",
                                false,
                                palette,
                                move |_, _, cx| {
                                    let (det, out) = auto_convert_bengali(&text_conv);
                                    cx.write_to_clipboard(ClipboardItem::new_string(out));
                                    st_conv.update(cx, |s, cx| {
                                        s.status_message = Some(format!(
                                            "Auto-converted clipboard snippet ({det:?}) & copied."
                                        ));
                                        cx.notify();
                                    });
                                },
                            ))
                            .child(action_button(
                                format!("clip-pin-{idx}"),
                                if pinned { "Unpin" } else { "Pin" },
                                pinned,
                                palette,
                                move |_, _, cx| {
                                    st_pin.update(cx, |s, cx| {
                                        s.clipboard_history.toggle_pin(idx);
                                        cx.notify();
                                    });
                                },
                            )),
                    ),
            );
        }
    }

    let st_cap = state.clone();
    let st_clr = state.clone();
    let clip_card = section_card(
        "Smart Local Clipboard Manager (RAM-Only)",
        Some("Up to 20 local text snippets with pinning and one-click Unicode <-> Bijoy conversion. Clears unpinned items on exit."),
        palette,
    )
    .child(
        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(action_button(
                "clip-capture-btn",
                "Capture Current Clipboard",
                true,
                palette,
                move |_, _, cx| {
                    if let Some(item) = cx.read_from_clipboard()
                        && let Some(txt) = item.text()
                    {
                        st_cap.update(cx, |s, cx| {
                            if s.clipboard_history.record(&txt) {
                                s.status_message = Some("Saved clipboard snippet in RAM.".to_owned());
                            }
                            cx.notify();
                        });
                    }
                },
            ))
            .child(action_button(
                "clip-clear-btn",
                "Clear Unpinned",
                false,
                palette,
                move |_, _, cx| {
                    st_clr.update(cx, |s, cx| {
                        s.clipboard_history.clear_unpinned();
                        cx.notify();
                    });
                },
            )),
    )
    .child(clip_list);

    let syloti_card = section_card(
        "Bengali -> Syloti Nagri Converter (Live)",
        Some("Converts the Bengali text from the Spell Checker box above into NFC Syloti Nagri (U+A800..U+A82C)."),
        palette,
    )
    .child(
        div()
            .w_full()
            .p_2p5()
            .rounded_md()
            .bg(palette.bg_input)
            .border_1()
            .border_color(palette.border)
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .min_w_0()
                    .text_base()
                    .font_family(syloti_font)
                    .text_color(palette.text_primary)
                    .child(syloti_converted),
            )
            .child(action_button(
                "tool-syloti-copy",
                "Copy Syloti",
                false,
                palette,
                move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(syloti_copy.clone()));
                },
            )),
    );

    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_4()
        .child(spell_card)
        .child(syloti_card)
        .child(conjunct_card)
        .child(num_card)
        .child(clip_card)
        .into_any_element()
}

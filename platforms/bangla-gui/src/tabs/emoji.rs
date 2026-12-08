use bangla_core::{HotkeyBinding, SkinTone};
use gpui::{AnyElement, Entity, div, prelude::*, px};

use crate::app_state::{AppState, open_emoji_picker};
use crate::ui_widgets::{action_button, pill_chip, section_card, toggle_row};
use bangla_gui_support::theme::ThemePalette;

/// Shared Smart Emoji Suggestions card reused cleanly across Emoji, Phonetic, and General tabs.
pub fn render_smart_emoji_card(
    state: &Entity<AppState>,
    id_prefix: &'static str,
    palette: &ThemePalette,
    cx: &gpui::App,
) -> AnyElement {
    let ph = state.read(cx).draft.phonetic;

    section_card(
        "Smart Emoji Suggestions",
        Some("Bilingual offline emoji hints while typing. Turn OFF anytime to disable all emoji suggestions."),
        palette,
    )
    .child(toggle_row(
        format!("{id_prefix}-emoji-master"),
        "Enable Smart Emoji Suggestions",
        "Master switch: disabling turns off inline emoji candidates, post-word suggestions, and :shortcode completely.",
        ph.smart_emoji_enabled,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.phonetic.smart_emoji_enabled = !s.draft.phonetic.smart_emoji_enabled;
                    cx.notify();
                })
            }
        },
    ))
    .when(ph.smart_emoji_enabled, |card| {
        card.child(toggle_row(
            format!("{id_prefix}-emoji-inline"),
            "Suggest matching emoji inline while typing (`ভালোবাসা` -> `❤️`)",
            "Appends 1 matching emoji at the end of the candidate bar while keeping candidate #1 strictly Bengali.",
            ph.smart_emoji_inline,
            palette,
            {
                let st = state.clone();
                move |_, _, cx| {
                    st.update(cx, |s, cx| {
                        s.draft.phonetic.smart_emoji_inline = !s.draft.phonetic.smart_emoji_inline;
                        cx.notify();
                    })
                }
            },
        ))
        .child(toggle_row(
            format!("{id_prefix}-emoji-standby"),
            "Show contextual emoji hints after Space (`ঈদ ` -> `🌙`)",
            "Appears after trigger words without hijacking Enter or Space.",
            ph.smart_emoji_standby,
            palette,
            {
                let st = state.clone();
                move |_, _, cx| {
                    st.update(cx, |s, cx| {
                        s.draft.phonetic.smart_emoji_standby =
                            !s.draft.phonetic.smart_emoji_standby;
                        cx.notify();
                    })
                }
            },
        ))
        .child(toggle_row(
            format!("{id_prefix}-emoji-shortcode"),
            "Suggest emojis on leading `:shortcode` (`:smile`, `:bd`, `:valo`)",
            "Mid-word Visarga colons (`du:kho` -> `দুঃখ`) remain completely unchanged.",
            ph.smart_emoji_shortcode,
            palette,
            {
                let st = state.clone();
                move |_, _, cx| {
                    st.update(cx, |s, cx| {
                        s.draft.phonetic.smart_emoji_shortcode =
                            !s.draft.phonetic.smart_emoji_shortcode;
                        cx.notify();
                    })
                }
            },
        ))
    })
    .into_any_element()
}

pub fn render_emoji_tab(
    state: &Entity<AppState>,
    palette: &ThemePalette,
    cx: &gpui::App,
) -> AnyElement {
    let st_read = state.read(cx);
    let draft = &st_read.draft;
    let active_tone = st_read.emoji_prefs.skin_tone;
    let recent_count = st_read.emoji_prefs.recent_glyphs(0).len();

    let mut hotkey_chips = div().flex().flex_wrap().gap_1p5().pt_1();
    for &hk in HotkeyBinding::EMOJI_PRESETS {
        let active = draft.emoji_picker_hotkey == hk;
        let st = state.clone();
        hotkey_chips = hotkey_chips.child(pill_chip(
            format!("emj-hk-{}", hk.as_str()),
            hk.as_str(),
            active,
            palette,
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.emoji_picker_hotkey = hk;
                    cx.notify();
                });
            },
        ));
    }

    let mut tone_row = div().flex().flex_wrap().items_center().gap_1p5().pt_1();
    for &tone in SkinTone::ALL {
        let active = active_tone == tone;
        let st = state.clone();
        tone_row = tone_row.child(pill_chip(
            format!("emj-tone-{}", tone.as_str()),
            format!("{} {}", tone.preview_swatch(), tone.label()),
            active,
            palette,
            move |_, _, cx| {
                st.update(cx, |s, cx| s.set_emoji_skin_tone(tone, cx));
            },
        ));
    }

    let picker_card = section_card(
        "Emoji Picker Window & Insertion",
        Some("Search offline emojis in English, বাংলা, or Banglish without global keyboard hooks."),
        palette,
    )
    .child(
        div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .px_2p5()
            .py_1()
            .child(
                div()
                    .text_xs()
                    .text_color(palette.text_secondary)
                    .child(format!("Saved recent picks: {recent_count} emojis")),
            )
            .child(action_button(
                "emj-open-picker-now",
                "Open Emoji Picker",
                true,
                palette,
                {
                    let st = state.clone();
                    move |_, _, cx| open_emoji_picker(&st, cx)
                },
            )),
    )
    .child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .px_2p5()
            .py_1()
            .child(
                div()
                    .text_xs()
                    .text_color(palette.text_secondary)
                    .child("Emoji Picker Shortcut (Focused App)"),
            )
            .child(hotkey_chips),
    )
    .child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .px_2p5()
            .py_1()
            .child(
                div()
                    .text_xs()
                    .text_color(palette.text_secondary)
                    .child("Preferred Skin Tone"),
            )
            .child(tone_row),
    )
    .child(toggle_row(
        "emj-copy-fallback",
        "Copy picked emoji to clipboard as fallback",
        "Also copies selected emojis to clipboard alongside direct IME insertion.",
        draft.emoji_copy_fallback,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.emoji_copy_fallback = !s.draft.emoji_copy_fallback;
                    cx.notify();
                });
            }
        },
    ));

    div()
        .w_full()
        .min_w_0()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .gap_4()
        .child(render_smart_emoji_card(state, "emj", palette, cx))
        .child(picker_card)
        .into_any_element()
}

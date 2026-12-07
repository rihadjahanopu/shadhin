use bangla_core::{Engine, KeyCode, KeyEvent, LayoutKind, Modifiers};
use gpui::{div, prelude::*, AnyElement, Entity, SharedString, Window};

use crate::app_state::AppState;
use crate::text_field::{render_text_field, TextField};
use bangla_gui_support::theme::ThemePalette;
use crate::ui_widgets::{pill_chip, radio_row, section_card, toggle_row};

pub fn render_fixed_tab(
    state: &Entity<AppState>,
    fixed_test_input: &Entity<TextField>,
    palette: &ThemePalette,
    window: &Window,
    cx: &gpui::App,
) -> AnyElement {
    let draft = &state.read(cx).draft;
    let fx = draft.fixed;
    let ui_font: SharedString = draft.ui_font.clone().into();
    let preview_layout = if draft.layout == LayoutKind::Jatiya {
        LayoutKind::Jatiya
    } else {
        LayoutKind::Probhat
    };

    // Live fixed-layout keystroke simulator cleanly demonstrating Modern vs Classic kar swap.
    let raw_keys = fixed_test_input.read(cx).text().to_owned();
    let mut sim = Engine::new();
    sim.apply_config(draft);
    sim.set_layout(preview_layout);
    let mut out = String::new();
    for ch in raw_keys.chars() {
        let act = if ch == ' ' {
            sim.process_key(KeyEvent {
                code: KeyCode::Space,
                ascii: b' ',
                modifiers: Modifiers::empty(),
                is_press: true,
            })
        } else if ch.is_ascii() {
            sim.process_key(KeyEvent {
                code: KeyCode::Char,
                ascii: ch as u8,
                modifiers: Modifiers::empty(),
                is_press: true,
            })
        } else {
            continue;
        };
        if !act.commit.is_empty() {
            out.push_str(&act.commit);
        }
    }
    let tail = sim.preedit().to_owned();

    let style_card = section_card(
        "Fixed Keyboard Layout Typing Style",
        Some("Configure Probhat and National (Jatiya) fixed keyboard behavior."),
        palette,
    )
    .child(radio_row(
        "fx-style-modern",
        "Modern Style (Automatic Unicode Logical Ordering)",
        "Type consonant first followed by vowel sign (e.g. `k` + `i` = `কি`).",
        fx.modern_kar_reorder,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.fixed.modern_kar_reorder = true; cx.notify(); })
        },
    ))
    .child(radio_row(
        "fx-style-classic",
        "Classic / Old Style (Pre-base Kar Before Consonant Swap)",
        "Allows pressing pre-base `ি`, `ে`, `ৈ` first and reorders automatically after next consonant (`ি` + `ক` -> `কি`).",
        !fx.modern_kar_reorder,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.fixed.modern_kar_reorder = false; cx.notify(); })
        },
    ));

    let options_card = section_card(
        "Fixed Layout Composition & Numpad Options",
        Some("Fine-grained rules for vowel forming, Chandrabindu placement, Reph, and Bengali numerals."),
        palette,
    )
    .child(toggle_row(
        "fx-auto-vowel",
        "Automatic Vowel Forming",
        "Resolves dependent vowel combinations consistently in fixed layouts.",
        fx.auto_vowel_forming,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.fixed.auto_vowel_forming = !s.draft.fixed.auto_vowel_forming; cx.notify(); })
        },
    ))
    .child(toggle_row(
        "fx-chandrabindu",
        "Automatically fix Chandrabindu (`ঁ`) placement",
        "Ensures canonical Unicode order after base consonant + vowel kar.",
        fx.fix_chandrabindu,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.fixed.fix_chandrabindu = !s.draft.fixed.fix_chandrabindu; cx.notify(); })
        },
    ))
    .child(toggle_row(
        "fx-old-reph",
        "Use Old Style Reph",
        "Applies post-consonant Reph shortcut handling in fixed layouts.",
        fx.old_style_reph,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.fixed.old_style_reph = !s.draft.fixed.old_style_reph; cx.notify(); })
        },
    ))
    .child(toggle_row(
        "fx-numpad",
        "Numeric Keypad & Number Row type Bengali digits (`০–৯`)",
        "Disable to pass ASCII digits `0–9` through unchanged while typing Bangla.",
        fx.bengali_numpad,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.fixed.bengali_numpad = !s.draft.fixed.bengali_numpad; cx.notify(); })
        },
    ));

    let test_card = section_card(
        "Fixed Layout Keystroke Tester",
        Some("Switch active fixed layout below and type keystrokes (e.g. `ik` in Classic vs `ki` in Modern on Probhat)."),
        palette,
    )
    .child(
        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(pill_chip(
                "fx-pick-probhat",
                "Probhat",
                preview_layout == LayoutKind::Probhat,
                palette,
                {
                    let st = state.clone();
                    move |_, _, cx| st.update(cx, |s, cx| { s.draft.layout = LayoutKind::Probhat; cx.notify(); })
                },
            ))
            .child(pill_chip(
                "fx-pick-jatiya",
                "National (Jatiya)",
                preview_layout == LayoutKind::Jatiya,
                palette,
                {
                    let st = state.clone();
                    move |_, _, cx| st.update(cx, |s, cx| { s.draft.layout = LayoutKind::Jatiya; cx.notify(); })
                },
            )),
    )
    .child(render_text_field(
        fixed_test_input,
        "fx-tester-input",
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
            .text_base()
            .font_family(ui_font)
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(palette.text_primary)
            .child(format!("{out}{tail}")),
    );

    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_4()
        .child(style_card)
        .child(options_card)
        .child(test_card)
        .into_any_element()
}

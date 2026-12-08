use bangla_core::HotkeyBinding;
use gpui::{AnyElement, Entity, div, prelude::*};

use crate::app_state::AppState;
use crate::ui_widgets::{info_banner, pill_chip, section_card, toggle_row};
use bangla_gui_support::theme::ThemePalette;

pub fn render_hotkeys_tab(
    state: &Entity<AppState>,
    palette: &ThemePalette,
    cx: &gpui::App,
) -> AnyElement {
    let draft = &state.read(cx).draft;

    let mut mode_chips = div().flex().flex_wrap().gap_1p5().pt_1();
    for &hk in HotkeyBinding::MODE_SWITCH_PRESETS {
        let active = draft.mode_hotkey == hk;
        let st = state.clone();
        mode_chips = mode_chips.child(pill_chip(
            format!("hk-mode-{}", hk.as_str()),
            hk.as_str(),
            active,
            palette,
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.mode_hotkey = hk;
                    cx.notify();
                });
            },
        ));
    }

    let mut cycle_chips = div().flex().flex_wrap().gap_1p5().pt_1();
    for &hk in HotkeyBinding::ACTION_PRESETS {
        let active = draft.cycle_layout_hotkey == hk;
        let st = state.clone();
        cycle_chips = cycle_chips.child(pill_chip(
            format!("hk-cycle-{}", hk.as_str()),
            hk.as_str(),
            active,
            palette,
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.cycle_layout_hotkey = hk;
                    cx.notify();
                });
            },
        ));
    }

    let mut topbar_chips = div().flex().flex_wrap().gap_1p5().pt_1();
    for &hk in HotkeyBinding::ACTION_PRESETS {
        let active = draft.toggle_topbar_hotkey == hk;
        let st = state.clone();
        topbar_chips = topbar_chips.child(pill_chip(
            format!("hk-topbar-{}", hk.as_str()),
            hk.as_str(),
            active,
            palette,
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.toggle_topbar_hotkey = hk;
                    cx.notify();
                });
            },
        ));
    }

    let mut viewer_chips = div().flex().flex_wrap().gap_1p5().pt_1();
    for &hk in HotkeyBinding::ACTION_PRESETS {
        let active = draft.layout_viewer_hotkey == hk;
        let st = state.clone();
        viewer_chips = viewer_chips.child(pill_chip(
            format!("hk-viewer-{}", hk.as_str()),
            hk.as_str(),
            active,
            palette,
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.layout_viewer_hotkey = hk;
                    cx.notify();
                });
            },
        ));
    }

    let mut voice_chips = div().flex().flex_wrap().gap_1p5().pt_1();
    for &hk in HotkeyBinding::VOICE_PRESETS {
        let active = draft.voice.voice_hotkey == hk;
        let st = state.clone();
        voice_chips = voice_chips.child(pill_chip(
            format!("hk-voice-{}", hk.as_str()),
            hk.as_str(),
            active,
            palette,
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.voice.voice_hotkey = hk;
                    cx.notify();
                });
            },
        ));
    }

    let mut emoji_chips = div().flex().flex_wrap().gap_1p5().pt_1();
    for &hk in HotkeyBinding::EMOJI_PRESETS {
        let active = draft.emoji_picker_hotkey == hk;
        let st = state.clone();
        emoji_chips = emoji_chips.child(pill_chip(
            format!("hk-emoji-{}", hk.as_str()),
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

    let mode_card = section_card(
        "Keyboard Mode Switch Key (English <-> Bangla)",
        Some("Configure Keyboard Mode switch hotkey (default F12 or Ctrl+Space). Stored for OS IME & input switcher profiles."),
        palette,
    )
    .child(toggle_row(
        "hk-enable-switch",
        "Enable Keyboard Mode switching hotkey",
        "Uncheck to rely solely on OS Input Method Switcher / Tray icon clicks.",
        draft.enable_mode_hotkey,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.enable_mode_hotkey = !s.draft.enable_mode_hotkey; cx.notify(); })
        },
    ))
    .child(mode_chips);

    let secondary_card = section_card(
        "Secondary Tool & Layout Hotkeys",
        Some("Configure layout cycle, Floating Top Bar toggle, and Keyboard Layout Viewer shortcuts."),
        palette,
    )
    .child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(div().text_xs().text_color(palette.text_secondary).child("Cycle Active Layout"))
            .child(cycle_chips),
    )
    .child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .pt_2()
            .child(div().text_xs().text_color(palette.text_secondary).child("Show / Hide Floating Top Bar"))
            .child(topbar_chips),
    )
    .child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .pt_2()
            .child(div().text_xs().text_color(palette.text_secondary).child("Open Active Keyboard Layout Viewer"))
            .child(viewer_chips),
    )
    .child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .pt_2()
            .child(div().text_xs().text_color(palette.text_secondary).child("Toggle Offline Bengali Voice Typing (Mic)"))
            .child(voice_chips),
    )
    .child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .pt_2()
            .child(div().text_xs().text_color(palette.text_secondary).child("Open Bilingual Emoji Picker"))
            .child(emoji_chips),
    )
    .child(toggle_row(
        "hk-emoji-copy-fallback",
        "Copy picked emoji to clipboard as fallback",
        "Keeps picked emojis in the clipboard alongside direct cursor insertion (handy for non-IME fields).",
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

    let conflict_banner = if draft.mode_hotkey == HotkeyBinding::SuperSpaceHint {
        info_banner(
            "Super+Space is managed by GNOME/macOS OS desktop settings; configure your OS Input Source shortcut if overridden.",
            true,
            palette,
        )
    } else {
        info_banner(
            "Zero global keyboard hooks: hotkeys bind cleanly through OS IME frameworks (IBus, Wayland input-method-v2, Windows TSF, macOS InputMethodKit).",
            false,
            palette,
        )
    };

    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_4()
        .child(conflict_banner)
        .child(mode_card)
        .child(secondary_card)
        .into_any_element()
}

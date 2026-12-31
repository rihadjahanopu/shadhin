use bangla_core::{CandidateScale, CloseAction, ThemeKind};
use gpui::{AnyElement, Entity, Window, div, prelude::*, px};

use crate::app_state::{AppState, SylotiFontInstallState};
use crate::text_field::{TextField, render_text_field};
use crate::ui_widgets::{
    action_button, numeric_stepper, pill_chip, radio_row, section_card, toggle_row,
};
use bangla_gui_support::theme::ThemePalette;

pub fn render_interface_tab(
    state: &Entity<AppState>,
    ui_font_field: &Entity<TextField>,
    palette: &ThemePalette,
    window: &Window,
    cx: &gpui::App,
) -> AnyElement {
    let draft = &state.read(cx).draft;

    let mut skin_chips = div().flex().flex_wrap().gap_2().pt_1();
    for &kind in ThemeKind::ALL {
        let active = draft.theme == kind;
        let st = state.clone();
        skin_chips = skin_chips.child(pill_chip(
            format!("theme-{}", kind.as_str()),
            kind.label(),
            active,
            palette,
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.theme = kind;
                    cx.notify();
                });
            },
        ));
    }

    let theme_card = section_card(
        "Modern Interface Skin, Custom Color Builder & Transparency",
        Some("GPU-accelerated frosted themes, custom accent/background colors, and Top Bar opacity controls."),
        palette,
    )
    .child(
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(div().text_xs().text_color(palette.text_secondary).child("Active Skin / Palette Preset"))
            .child(skin_chips),
    )
    .child({
        let accent_swatches = [
            ("#14B8A6", "Teal"),
            ("#3B82F6", "Blue"),
            ("#10B981", "Emerald"),
            ("#F43F5E", "Crimson"),
            ("#F59E0B", "Amber"),
            ("#8B5CF6", "Violet"),
        ];
        let bg_swatches = [
            ("#181A20", "Graphite"),
            ("#0B1220", "Midnight"),
            ("#071713", "Forest"),
            ("#1A1216", "Plum"),
            ("#F4F6F9", "Paper Light"),
        ];
        let mut a_row = div().flex().flex_wrap().items_center().gap_1p5();
        for (hex, name) in accent_swatches {
            let active = draft.theme == ThemeKind::Custom && draft.custom_accent_hex.eq_ignore_ascii_case(hex);
            let st = state.clone();
            a_row = a_row.child(pill_chip(
                format!("cust-acc-{name}"),
                format!("● {name}"),
                active,
                palette,
                move |_, _, cx| {
                    st.update(cx, |s, cx| {
                        s.draft.theme = ThemeKind::Custom;
                        s.draft.custom_accent_hex = hex.to_owned();
                        cx.notify();
                    });
                },
            ));
        }
        let mut b_row = div().flex().flex_wrap().items_center().gap_1p5();
        for (hex, name) in bg_swatches {
            let active = draft.theme == ThemeKind::Custom && draft.custom_bg_hex.eq_ignore_ascii_case(hex);
            let st = state.clone();
            b_row = b_row.child(pill_chip(
                format!("cust-bg-{name}"),
                name,
                active,
                palette,
                move |_, _, cx| {
                    st.update(cx, |s, cx| {
                        s.draft.theme = ThemeKind::Custom;
                        s.draft.custom_bg_hex = hex.to_owned();
                        cx.notify();
                    });
                },
            ));
        }
        div()
            .w_full()
            .p_2p5()
            .rounded_md()
            .bg(palette.bg_input)
            .border_1()
            .border_color(palette.border)
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .text_color(palette.text_secondary)
                    .child(format!(
                        "Custom Theme Builder (Accent: {} · Surface: {} · auto WCAG >= 4.5:1 text contrast)",
                        draft.custom_accent_hex, draft.custom_bg_hex
                    )),
            )
            .child(a_row)
            .child(b_row)
    })
    .child(numeric_stepper(
        "ui-opacity",
        "Top Bar Opacity (when inactive)",
        format!("{}%", draft.top_bar_opacity_pct),
        palette,
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.top_bar_opacity_pct = s.draft.top_bar_opacity_pct.saturating_sub(5).max(25);
                    cx.notify();
                });
            }
        },
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.top_bar_opacity_pct = (s.draft.top_bar_opacity_pct + 5).min(100);
                    cx.notify();
                });
            }
        },
    ))
    .child(toggle_row(
        "ui-fade-inactive",
        "Fade Floating Top Bar when mouse leaves / unfocused",
        "Smoothly drops opacity to configured transparency so underlying documents remain readable.",
        draft.fade_when_inactive,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.fade_when_inactive = !s.draft.fade_when_inactive; cx.notify(); })
        },
    ))
    .child(toggle_row(
        "ui-always-on-top",
        "Keep Floating Top Bar always on top",
        "Opens Floating Top Bar as a floating non-activating popup above normal application windows.",
        draft.always_on_top,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.always_on_top = !s.draft.always_on_top; cx.notify(); })
        },
    ))
    .child(toggle_row(
        "ui-remember-pos",
        "Remember Top Bar screen position",
        "Persists top-bar coordinates across launches.",
        draft.remember_top_bar_pos,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.remember_top_bar_pos = !s.draft.remember_top_bar_pos; cx.notify(); })
        },
    ));

    let close_card = section_card(
        "Closing Top Bar & Exit Confirmation",
        Some("Choose what happens when you close or minimize the Floating Top Bar."),
        palette,
    )
    .child(radio_row(
        "ui-close-tray",
        "Jump to System Tray on close",
        "Keeps Shadhin running cleanly in the notification tray.",
        draft.close_action == CloseAction::JumpToTray,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.close_action = CloseAction::JumpToTray;
                    cx.notify();
                })
            }
        },
    ))
    .child(radio_row(
        "ui-close-exit",
        "Exit application completely",
        "Closes Floating Top Bar, Settings UI, and System Tray icon.",
        draft.close_action == CloseAction::Exit,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.close_action = CloseAction::Exit;
                    cx.notify();
                })
            }
        },
    ))
    .child(toggle_row(
        "ui-confirm-exit",
        "Confirm before exiting Shadhin",
        "Shows a safeguard prompt when Exit is triggered from the Top Bar.",
        draft.confirm_on_exit,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.confirm_on_exit = !s.draft.confirm_on_exit;
                    cx.notify();
                })
            }
        },
    ));

    let mut scale_chips = div().w_full().min_w_0().flex().flex_wrap().gap_2().pt_1();
    for &sc in CandidateScale::ALL {
        let active = draft.candidate_scale == sc;
        let st = state.clone();
        scale_chips = scale_chips.child(pill_chip(
            format!("scale-{}", sc.as_str()),
            sc.label(),
            active,
            palette,
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.candidate_scale = sc;
                    cx.notify();
                });
            },
        ));
    }

    let typo_card = section_card(
        "Candidate Bar Typography & Shaping",
        Some("Parley + HarfRust pure-Rust Bengali complex-script conjunct shaping."),
        palette,
    )
    .child(
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(
                div()
                    .text_xs()
                    .text_color(palette.text_secondary)
                    .child("Candidate UI Density"),
            )
            .child(scale_chips),
    )
    .child(
        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_1()
            .pt_1()
            .child(
                div()
                    .text_xs()
                    .text_color(palette.text_secondary)
                    .child("Preferred Bengali UI Font Family"),
            )
            .child(div().w_full().max_w(px(320.)).child(render_text_field(
                ui_font_field,
                "ui-font-input",
                palette,
                window,
                cx,
            ))),
    );

    let syl_font_state = state.read(cx).syloti_font_state.clone();
    let syl_font_family: gpui::SharedString = draft.syloti_font.clone().into();
    let (syl_btn_label, syl_btn_primary, syl_status_line) = match &syl_font_state {
        SylotiFontInstallState::Checking => (
            "Checking...",
            false,
            "Status: Checking Noto Sans Syloti Nagri availability...",
        ),
        SylotiFontInstallState::Installed => (
            "Repair Font",
            false,
            "Status: Installed ✓ (Noto Sans Syloti Nagri, SIL OFL 1.1)",
        ),
        SylotiFontInstallState::Installing => (
            "Installing...",
            false,
            "Status: Installing font per-user (no admin required)...",
        ),
        SylotiFontInstallState::Error(_) => (
            "Retry Install",
            true,
            "Status: Last install failed — click Retry Install.",
        ),
        SylotiFontInstallState::Missing => (
            "Install Font (One Click)",
            true,
            "Status: Not installed — click to install offline bundle or download (67 KB, SHA-256 verified).",
        ),
    };
    let st_syl_install = state.clone();

    let syloti_font_card = section_card(
        "Syloti Nagri Font (Google Noto Sans Syloti Nagri)",
        Some("Auto-installed by Shadhin setup packages. Use this button to install or repair on Portable/Flatpak builds."),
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
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .text_base()
                            .font_family(syl_font_family)
                            .text_color(palette.text_primary)
                            .child("ꠍꠤꠟꠐꠤ ꠘꠣꠉꠞꠤ · ꠀꠝꠣꠞ ꠡꠧꠘꠣꠞ ꠛꠣꠋꠟꠣ · ২০২৬"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_secondary)
                            .child(syl_status_line),
                    ),
            )
            .child(action_button(
                "ui-syl-font-install",
                syl_btn_label,
                syl_btn_primary,
                palette,
                move |_, _, cx| {
                    st_syl_install.update(cx, |s, cx| s.install_syloti_font(cx));
                },
            )),
    );

    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_4()
        .child(theme_card)
        .child(close_card)
        .child(typo_card)
        .child(syloti_font_card)
        .into_any_element()
}

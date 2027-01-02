use bangla_core::{CandidateScale, LinuxPreeditMode};
use gpui::{AnyElement, ClipboardItem, Entity, Window, div, prelude::*, px};

use crate::app_state::{AppState, SylotiFontInstallState};
use crate::text_field::{TextField, render_text_field};
use crate::ui_widgets::{action_button, info_banner, pill_chip, section_card};
use bangla_gui_support::font_installer::{
    FontId, LINUX_FONTCONFIG_VERSION, flatpak_fontconfig_fix_command,
};
use bangla_gui_support::theme::ThemePalette;

pub fn render_fonts_tab(
    state: &Entity<AppState>,
    ui_font_field: &Entity<TextField>,
    palette: &ThemePalette,
    window: &Window,
    cx: &gpui::App,
) -> AnyElement {
    let draft = &state.read(cx).draft;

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

    let mut preedit_chips = div().w_full().min_w_0().flex().flex_wrap().gap_2().pt_1();
    for &mode in LinuxPreeditMode::ALL {
        let active = draft.linux_preedit_mode == mode;
        let st = state.clone();
        preedit_chips = preedit_chips.child(pill_chip(
            format!("linux-preedit-{}", mode.as_str()),
            mode.label(),
            active,
            palette,
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.linux_preedit_mode = mode;
                    s.status_message = Some(format!("Linux preedit mode set to {}.", mode.label()));
                    cx.notify();
                });
            },
        ));
    }

    let linux_report = state.read(cx).linux_shaping_report.clone();
    let linux_issue_msg: Option<String> = linux_report.as_ref().and_then(|rep| {
        if rep.bengali_font_conflict {
            Some(format!(
                "Broken Bengali fallback font detected ({} / {}). Click Fix Linux Shaping to install v{} 99-shadhin-bengali.conf and rebuild fc-cache.",
                if rep.bengali_mono_font.is_empty() {
                    "fallback"
                } else {
                    rep.bengali_mono_font.as_str()
                },
                rep.bengali_sans_font,
                LINUX_FONTCONFIG_VERSION
            ))
        } else if rep
            .fontconfig_policy_version
            .is_some_and(|v| v < LINUX_FONTCONFIG_VERSION)
        {
            Some(format!(
                "Outdated 99-shadhin-bengali.conf (v{} -> v{} available). Click Fix Linux Shaping to upgrade safely.",
                rep.fontconfig_policy_version.unwrap_or(1),
                LINUX_FONTCONFIG_VERSION
            ))
        } else if rep.fcitx5_qt_plugin_present == Some(false) {
            Some(
                "Fcitx5 Qt platform plugin missing; install fcitx5-frontend-qt5/qt6 (Debian/Deepin) or fcitx5-qt5/qt6 (Fedora/openSUSE)."
                    .to_owned(),
            )
        } else {
            None
        }
    });

    let st_fix_linux = state.clone();
    let st_copy_flatpak = state.clone();
    let linux_card = section_card(
        "Linux Conjunct Shaping & Preedit Mode (Fcitx5 / IBus)",
        Some(
            "Auto uses Plain (no underline) on Qt/DTK editors (deepin-editor, Kate, Konsole) to stop HarfBuzz conjunct splits while typing. Applies immediately via settings.ini.",
        ),
        palette,
    )
    .when_some(linux_issue_msg, |el, msg| {
        el.child(info_banner(msg, true, palette)).child(
            div().flex().flex_wrap().gap_2().child(action_button(
                "ui-linux-fix-shaping",
                "Fix Linux Shaping",
                true,
                palette,
                move |_, _, cx| {
                    st_fix_linux.update(cx, |s, cx| s.install_or_repair_all_fonts(cx));
                },
            )),
        )
    })
    .child(
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(
                div()
                    .text_xs()
                    .text_color(palette.text_secondary)
                    .child("Linux Preedit Mode"),
            )
            .child(preedit_chips),
    )
    .when(cfg!(all(unix, not(target_os = "macos"))), |el| {
        el.child(
            div().flex().flex_wrap().items_center().gap_2().child(
                action_button(
                    "ui-copy-flatpak-font-fix",
                    "Copy Flatpak Font Fix",
                    false,
                    palette,
                    move |_, _, cx| {
                        let cmd = flatpak_fontconfig_fix_command();
                        cx.write_to_clipboard(ClipboardItem::new_string(cmd.to_owned()));
                        st_copy_flatpak.update(cx, |s, cx| {
                            s.status_message = Some(
                                "Copied Flatpak Fontconfig fix command to clipboard.".to_owned(),
                            );
                            cx.notify();
                        });
                    },
                ),
            ),
        )
    });

    let (noto_state, kalp_state, syl_font_state, missing_count, active_ui_font) = {
        let s = state.read(cx);
        (
            s.bengali_noto_font_state(),
            s.font_state(FontId::Kalpurush).clone(),
            s.font_state(FontId::SylotiNagri).clone(),
            s.missing_font_ids().len(),
            s.draft.ui_font.clone(),
        )
    };
    let syl_font_family: gpui::SharedString = draft.syloti_font.clone().into();
    let any_installing = [&noto_state, &kalp_state, &syl_font_state]
        .iter()
        .any(|st| matches!(st, SylotiFontInstallState::Installing));

    let badge_for = |st: &SylotiFontInstallState| -> (&'static str, &'static str, bool) {
        match st {
            SylotiFontInstallState::Checking => ("Checking...", "Checking...", false),
            SylotiFontInstallState::Installed => ("Installed ✓", "Repair", false),
            SylotiFontInstallState::Installing => ("Installing...", "Installing...", false),
            SylotiFontInstallState::Error(_) => ("Install failed", "Retry", true),
            SylotiFontInstallState::Missing => ("Not installed", "Install", true),
        }
    };

    let (noto_status, noto_btn, noto_primary) = badge_for(&noto_state);
    let (kalp_status, kalp_btn, kalp_primary) = badge_for(&kalp_state);
    let (syl_status, syl_btn, syl_primary) = badge_for(&syl_font_state);

    let (batch_label, batch_primary) = if any_installing {
        ("Installing...".to_owned(), false)
    } else if missing_count > 0 {
        (format!("Install Missing ({missing_count})"), true)
    } else {
        ("Repair All".to_owned(), false)
    };

    let make_font_row = |id_prefix: &'static str,
                         title: &'static str,
                         subtitle: &'static str,
                         preview_family: gpui::SharedString,
                         preview_text: &'static str,
                         bold_preview: bool,
                         status_text: &'static str,
                         btn_label: &'static str,
                         btn_primary: bool,
                         install_ids: Vec<FontId>,
                         use_ui_family: Option<&'static str>| {
        let st_install = state.clone();
        let st_use = state.clone();
        let ui_field_clone = ui_font_field.clone();
        let is_active_ui = use_ui_family.is_some_and(|fam| active_ui_font == fam);

        let mut actions = div().flex().flex_wrap().items_center().gap_2();
        if let Some(fam) = use_ui_family {
            actions = actions.child(action_button(
                format!("{id_prefix}-use"),
                if is_active_ui {
                    "Active UI"
                } else {
                    "Use as UI"
                },
                is_active_ui,
                palette,
                move |_, _, cx| {
                    ui_field_clone.update(cx, |f, cx| f.set_text(fam, cx));
                    st_use.update(cx, |s, cx| {
                        s.draft.ui_font = fam.to_owned();
                        s.status_message = Some(format!("UI font switched to {fam}."));
                        cx.notify();
                    });
                },
            ));
        }
        actions = actions.child(action_button(
            format!("{id_prefix}-install"),
            btn_label,
            btn_primary,
            palette,
            move |_, _, cx| {
                let ids = install_ids.clone();
                st_install.update(cx, |s, cx| s.install_fonts(ids, cx));
            },
        ));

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
                    .min_w_0()
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_secondary)
                            .child(format!("{title} · {subtitle} · {status_text}")),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .text_base()
                                    .font_family(preview_family.clone())
                                    .text_color(palette.text_primary)
                                    .child(preview_text),
                            )
                            .when(bold_preview, |el| {
                                el.child(
                                    div()
                                        .text_base()
                                        .font_family(preview_family)
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(palette.text_primary)
                                        .child(preview_text),
                                )
                            }),
                    ),
            )
            .child(actions)
    };

    let st_batch = state.clone();
    let fonts_pack_card = section_card(
        "Bengali & Syloti Fonts (Ready-to-Use SIL OFL Pack)",
        Some(
            "Auto-installed offline by Shadhin setup packages without overwriting existing user fonts or increasing core binary size.",
        ),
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
            .child(
                div()
                    .text_xs()
                    .text_color(palette.text_secondary)
                    .child(
                        "Use Repair All on Portable/Flatpak builds or to fix missing Linux/Deepin shaping (installs v2 99-shadhin-bengali.conf + global fc-cache -f).",
                    ),
            )
            .child(action_button(
                "ui-fonts-repair-all",
                batch_label,
                batch_primary,
                palette,
                move |_, _, cx| {
                    st_batch.update(cx, |s, cx| s.install_or_repair_all_fonts(cx));
                },
            )),
    )
    .child(make_font_row(
        "ui-font-noto-bn",
        "Noto Sans Bengali",
        "Regular + Bold · Recommended UI/Editor · 399 KB · SIL OFL 1.1",
        "Noto Sans Bengali".into(),
        "আমার সোনার বাংলা — যুক্তাক্ষর, ক্ষ, জ্ঞ, রাব্বি · ১২৩৪",
        true,
        noto_status,
        noto_btn,
        noto_primary,
        vec![FontId::BengaliSansRegular, FontId::BengaliSansBold],
        Some("Noto Sans Bengali"),
    ))
    .child(make_font_row(
        "ui-font-kalpurush",
        "Kalpurush",
        "Classic Serif · Documents · 307 KB · SIL OFL 1.0/1.1",
        "Kalpurush".into(),
        "আমার সোনার বাংলা — যুক্তাক্ষর, ক্ষ, জ্ঞ, রাব্বি · ১২৩৪",
        false,
        kalp_status,
        kalp_btn,
        kalp_primary,
        vec![FontId::Kalpurush],
        Some("Kalpurush"),
    ))
    .child(make_font_row(
        "ui-font-syloti",
        "Noto Sans Syloti Nagri",
        "Syloti Nagri · U+A800-A82C · 66 KB · SIL OFL 1.1",
        syl_font_family,
        "ꠍꠤꠟꠐꠤ ꠘꠣꠉꠞꠤ · ꠇꠈꠉꠊ · ০১২৩",
        false,
        syl_status,
        syl_btn,
        syl_primary,
        vec![FontId::SylotiNagri],
        None,
    ));

    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_4()
        .child(fonts_pack_card)
        .child(linux_card)
        .child(typo_card)
        .into_any_element()
}

use bangla_core::{CandidateScale, CloseAction, ThemeKind, sanitize_hex_color};
use gpui::{AnyElement, ClipboardItem, Entity, Window, div, prelude::*, px};

use crate::app_state::{AppState, SylotiFontInstallState};
use crate::text_field::{TextField, render_text_field};
use crate::ui_widgets::{
    action_button, numeric_stepper, pill_chip, radio_row, section_card, toggle_row,
};
use bangla_gui_support::font_installer::FontId;
use bangla_gui_support::theme::ThemePalette;

pub fn render_interface_tab(
    state: &Entity<AppState>,
    ui_font_field: &Entity<TextField>,
    palette: &ThemePalette,
    window: &Window,
    cx: &gpui::App,
) -> AnyElement {
    let draft = &state.read(cx).draft;

    let mut skin_grid = div().w_full().flex().flex_wrap().gap_2().pt_1();
    for &kind in ThemeKind::ALL {
        let active = draft.theme == kind;
        let preview = if kind == ThemeKind::Custom {
            ThemePalette::from_custom_hex(&draft.custom_accent_hex, &draft.custom_bg_hex)
        } else {
            ThemePalette::from_kind(kind)
        };
        let st = state.clone();
        skin_grid = skin_grid.child(
            div()
                .id(format!("theme-{}", kind.as_str()))
                .w(px(142.))
                .p_2()
                .rounded_lg()
                .cursor_pointer()
                .flex()
                .flex_col()
                .gap_1p5()
                .bg(preview.bg_window)
                .border_1()
                .border_color(if active {
                    palette.accent
                } else {
                    palette.border
                })
                .hover(|s| s.border_color(palette.accent))
                .on_click(move |_, _, cx| {
                    st.update(cx, |s, cx| {
                        s.draft.theme = kind;
                        cx.notify();
                    });
                })
                .child(
                    div()
                        .w_full()
                        .h(px(40.))
                        .rounded_md()
                        .bg(preview.bg_surface)
                        .border_1()
                        .border_color(preview.border)
                        .overflow_hidden()
                        .flex()
                        .child(
                            div()
                                .w(px(28.))
                                .h_full()
                                .bg(preview.bg_sidebar)
                                .border_r_1()
                                .border_color(preview.border)
                                .flex()
                                .flex_col()
                                .gap_1()
                                .p_1()
                                .child(div().w_full().h(px(5.)).rounded_sm().bg(preview.accent))
                                .child(
                                    div()
                                        .w_full()
                                        .h(px(4.))
                                        .rounded_sm()
                                        .bg(preview.bg_elevated),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .h(px(4.))
                                        .rounded_sm()
                                        .bg(preview.bg_elevated),
                                ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .h_full()
                                .p_1p5()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .w(px(24.))
                                        .h(px(11.))
                                        .rounded_full()
                                        .bg(preview.accent)
                                        .flex()
                                        .items_center()
                                        .justify_end()
                                        .px(px(2.))
                                        .child(
                                            div()
                                                .w(px(7.))
                                                .h(px(7.))
                                                .rounded_full()
                                                .bg(preview.text_on_accent),
                                        ),
                                )
                                .child(
                                    div()
                                        .w(px(22.))
                                        .h(px(22.))
                                        .rounded_sm()
                                        .bg(preview.bg_keycap)
                                        .border_1()
                                        .border_color(preview.border)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(preview.text_primary)
                                        .child("ক"),
                                ),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(if active {
                                    gpui::FontWeight::SEMIBOLD
                                } else {
                                    gpui::FontWeight::NORMAL
                                })
                                .text_color(preview.text_primary)
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .child(kind.label()),
                        )
                        .when(active, |d| {
                            d.child(
                                div()
                                    .w(px(7.))
                                    .h(px(7.))
                                    .rounded_full()
                                    .bg(palette.accent)
                                    .flex_shrink_0(),
                            )
                        }),
                ),
        );
    }

    let theme_card = section_card(
        "Appearance, Theme Previews & Transparency",
        Some("Compare live miniature theme previews, customize colors, and adjust Top Bar opacity."),
        palette,
    )
    .child(
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(div().text_xs().text_color(palette.text_secondary).child("Visual Theme Presets"))
            .child(skin_grid),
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
        let community_presets = [
            ("Nord", "#88C0D0", "#2E3440"),
            ("Dracula", "#BD93F9", "#282A36"),
            ("Catppuccin", "#CBA6F7", "#1E1E2E"),
            ("Solarized Dark", "#2AA198", "#002B36"),
            ("AMOLED Black", "#10B981", "#000000"),
        ];
        let mut preset_row = div().flex().flex_wrap().items_center().gap_1p5();
        for (name, acc, bg) in community_presets {
            let active = draft.theme == ThemeKind::Custom
                && draft.custom_accent_hex.eq_ignore_ascii_case(acc)
                && draft.custom_bg_hex.eq_ignore_ascii_case(bg);
            let st = state.clone();
            preset_row = preset_row.child(pill_chip(
                format!("cust-preset-{name}"),
                name,
                active,
                palette,
                move |_, _, cx| {
                    st.update(cx, |s, cx| {
                        s.draft.theme = ThemeKind::Custom;
                        s.draft.custom_accent_hex = acc.to_owned();
                        s.draft.custom_bg_hex = bg.to_owned();
                        s.status_message = Some(format!("Applied {name} theme preset."));
                        cx.notify();
                    });
                },
            ));
        }
        let st_copy = state.clone();
        let copy_json = format_theme_json("Custom", &draft.custom_accent_hex, &draft.custom_bg_hex);
        let st_paste = state.clone();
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
            .child(preset_row)
            .child(a_row)
            .child(b_row)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .pt_1()
                    .child(action_button(
                        "ui-theme-copy-json",
                        "Copy Theme JSON",
                        false,
                        palette,
                        move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy_json.clone()));
                            st_copy.update(cx, |s, cx| {
                                s.status_message = Some("Copied theme JSON to clipboard.".to_owned());
                                cx.notify();
                            });
                        },
                    ))
                    .child(action_button(
                        "ui-theme-paste-json",
                        "Paste Theme JSON",
                        false,
                        palette,
                        move |_, _, cx| {
                            let raw = cx.read_from_clipboard().and_then(|c| c.text());
                            st_paste.update(cx, |s, cx| {
                                if let Some((acc, bg)) = raw.as_deref().and_then(parse_theme_json_pair)
                                {
                                    s.draft.theme = ThemeKind::Custom;
                                    s.draft.custom_accent_hex = acc;
                                    s.draft.custom_bg_hex = bg;
                                    s.status_message =
                                        Some("Imported custom theme from clipboard JSON.".to_owned());
                                } else {
                                    s.status_message = Some(
                                        "Clipboard does not contain valid {\"accent\":\"#RRGGBB\",\"bg\":\"#RRGGBB\"} JSON."
                                            .to_owned(),
                                    );
                                }
                                cx.notify();
                            });
                        },
                    )),
            )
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
        Some("Auto-installed offline by Shadhin setup packages without overwriting existing user fonts or increasing core binary size."),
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
                    .child("Use Repair All on Portable/Flatpak builds or to fix missing Linux/Deepin shaping."),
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
        .child(theme_card)
        .child(close_card)
        .child(typo_card)
        .child(fonts_pack_card)
        .into_any_element()
}

/// Formats a minimal shareable theme JSON object without external serialization crates.
pub fn format_theme_json(name: &str, accent_hex: &str, bg_hex: &str) -> String {
    let clean_name: String = name
        .chars()
        .filter(|&c| !c.is_control() && c != '"' && c != '\\')
        .take(32)
        .collect();
    let acc = sanitize_hex_color(accent_hex, "#14B8A6");
    let bg = sanitize_hex_color(bg_hex, "#181A20");
    format!(r#"{{"name":"{clean_name}","accent":"{acc}","bg":"{bg}"}}"#)
}

/// Parses `{"accent":"#RRGGBB","bg":"#RRGGBB"}` safely within a 512-byte bound.
pub fn parse_theme_json_pair(raw: &str) -> Option<(String, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 512 {
        return None;
    }
    let acc = extract_json_hex_field(trimmed, "accent")?;
    let bg = extract_json_hex_field(trimmed, "bg")?;
    Some((acc, bg))
}

fn extract_json_hex_field(json: &str, field: &str) -> Option<String> {
    let key = format!(r#""{field}""#);
    let pos = json.find(&key)?;
    let after_key = json[pos + key.len()..].trim_start();
    let after_colon = after_key.strip_prefix(':')?.trim_start();
    let inner = after_colon.strip_prefix('"')?;
    let end = inner.find('"')?;
    let candidate = inner[..end].trim();
    if candidate.len() != 7
        || !candidate.starts_with('#')
        || !candidate.bytes().skip(1).all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    Some(sanitize_hex_color(candidate, "#14B8A6"))
}

#[cfg(test)]
mod tests {
    use super::{format_theme_json, parse_theme_json_pair};

    #[test]
    fn parses_valid_theme_json_and_rejects_garbage() {
        let json = format_theme_json("Nord", "#88C0D0", "#2E3440");
        assert_eq!(
            parse_theme_json_pair(&json),
            Some(("#88C0D0".to_owned(), "#2E3440".to_owned()))
        );
        assert_eq!(
            parse_theme_json_pair(r##"{ "bg": "#1e1e2e", "accent": "#cba6f7" }"##),
            Some(("#CBA6F7".to_owned(), "#1E1E2E".to_owned()))
        );
        assert_eq!(parse_theme_json_pair(""), None);
        assert_eq!(
            parse_theme_json_pair(r##"{"accent":"red","bg":"#000000"}"##),
            None
        );
        assert_eq!(
            parse_theme_json_pair(r##"{"accent":"#12345","bg":"#000000"}"##),
            None
        );
        let huge = "x".repeat(600);
        assert_eq!(parse_theme_json_pair(&huge), None);
    }
}

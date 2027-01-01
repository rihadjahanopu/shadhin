use bangla_core::LayoutKind;
use gpui::{AnyElement, Entity, div, prelude::*, px};

use crate::app_state::{
    AppState, SettingsTab, SylotiFontInstallState, active_starter_preset, open_emoji_picker,
};
use crate::self_update::UpdateState;
use crate::ui_widgets::{
    action_button, pill_chip, radio_row, section_card, segmented_toggle, toggle_row,
};
use bangla_gui_support::font_installer::FontId;
use bangla_gui_support::theme::ThemePalette;

pub fn render_general_tab(
    state: &Entity<AppState>,
    palette: &ThemePalette,
    cx: &gpui::App,
) -> AnyElement {
    let draft = &state.read(cx).draft;

    let update_state = state.read(cx).update_state.clone();
    let (upd_btn_label, upd_btn_primary, upd_status_text) = match &update_state {
        UpdateState::Checking { .. } => (
            "Checking...".to_owned(),
            false,
            "Checking GitHub releases...".to_owned(),
        ),
        UpdateState::UpToDate {
            checked_version, ..
        } => (
            "Check for Updates".to_owned(),
            false,
            format!("Up to date (v{checked_version})"),
        ),
        UpdateState::Available(u) => (
            format!("Download v{}", u.version),
            true,
            format!("Update v{} available!", u.version),
        ),
        UpdateState::Downloading { update } => (
            "Downloading...".to_owned(),
            false,
            format!("Verifying {} (SHA-256)...", update.asset_name),
        ),
        UpdateState::ReadyToRestart { update, .. } => (
            update.install_kind.action_button_label().to_owned(),
            true,
            format!("v{} verified — ready to install", update.version),
        ),
        UpdateState::Error { .. } => (
            "Retry Update Check".to_owned(),
            false,
            "Last check failed — retry when online".to_owned(),
        ),
        UpdateState::Idle => (
            "Check for Updates".to_owned(),
            false,
            format!("Current version: v{}", env!("CARGO_PKG_VERSION")),
        ),
    };
    let st_upd = state.clone();
    let upd_kind = update_state.clone();

    let startup_card = section_card(
        "Startup & System Integration",
        Some("Controls live settings sync, startup, tray minimization, and background update preferences."),
        palette,
    )
    .child(toggle_row(
        "gen-auto-apply",
        "Instant Auto-Apply (live across all apps)",
        "Changes apply immediately across open apps without restarting.",
        draft.auto_apply_settings,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.auto_apply_settings = !s.draft.auto_apply_settings;
                    cx.notify();
                })
            }
        },
    ))
    .child(toggle_row(
        "gen-run-startup",
        "Run Shadhin at OS startup",
        "Starts automatically when you sign in (zero delay, works offline).",
        draft.run_at_startup,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.run_at_startup = !s.draft.run_at_startup;
                    cx.notify();
                })
            }
        },
    ))
    .child(toggle_row(
        "gen-start-in-tray",
        "Start minimized to System Tray",
        "Keep the floating Shadhin Top Bar hidden on launch and run quietly in the system tray.",
        draft.start_in_tray,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.start_in_tray = !s.draft.start_in_tray;
                    cx.notify();
                })
            }
        },
    ))
    .child(toggle_row(
        "gen-splash",
        "Show startup splash banner",
        "Briefly display initialization status when launching Settings & Tray companion.",
        draft.show_splash,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.show_splash = !s.draft.show_splash;
                    cx.notify();
                })
            }
        },
    ))
    .child(toggle_row(
        "gen-updates",
        "Check for updates automatically",
        "Opt-in only (disabled by default to preserve strictly offline-first operation).",
        draft.check_for_updates,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.check_for_updates = !s.draft.check_for_updates;
                    cx.notify();
                })
            }
        },
    ))
    .child(
        div()
            .w_full()
            .pt_1()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .text_color(palette.text_secondary)
                    .child(upd_status_text),
            )
            .child(action_button(
                "gen-check-update-btn",
                upd_btn_label,
                upd_btn_primary,
                palette,
                move |_, _, cx| {
                    st_upd.update(cx, |s, cx| match upd_kind {
                        UpdateState::Available(_) => s.download_available_update(cx),
                        UpdateState::ReadyToRestart { .. } => s.restart_to_apply_update(cx),
                        UpdateState::Checking { .. } | UpdateState::Downloading { .. } => {}
                        _ => s.check_for_updates(true, cx),
                    });
                },
            )),
    );

    let mode_card = section_card(
        "Default Keyboard Mode & Application Tracking",
        Some("Choose default state on launch for Shadhin General Options."),
        palette,
    )
    .child(radio_row(
        "gen-mode-en",
        "English (System Default) on startup",
        "Requires toggling with your mode hotkey or tray icon before typing Bangla.",
        !draft.start_bangla_mode,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.start_bangla_mode = false; cx.notify(); })
        },
    ))
    .child(radio_row(
        "gen-mode-bn",
        "Bangla Mode active on startup",
        "Enables Bengali transliteration immediately when sessions initialize.",
        draft.start_bangla_mode,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.start_bangla_mode = true; cx.notify(); })
        },
    ))
    .child(toggle_row(
        "gen-track-window",
        "Automatically track Keyboard Mode per window",
        "Remembers English/Bangla state independently across windows on supported IME hosts (Win32 TSF / IBus).",
        draft.track_mode_per_window,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.track_mode_per_window = !s.draft.track_mode_per_window; cx.notify(); })
        },
    ));

    let mut default_layout_chips = div().flex().flex_wrap().gap_2().pt_1();
    for &kind in LayoutKind::ALL {
        let active = draft.layout == kind;
        let st = state.clone();
        default_layout_chips = default_layout_chips.child(pill_chip(
            format!("gen-def-layout-{}", kind.display_name()),
            kind.display_name(),
            active,
            palette,
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.layout = kind;
                    cx.notify();
                });
            },
        ));
    }

    let syl_font_state = state.read(cx).font_state(FontId::SylotiNagri).clone();
    let (syl_font_btn, syl_font_primary, syl_font_desc) = match &syl_font_state {
        SylotiFontInstallState::Checking => (
            "Checking...",
            false,
            "Checking Noto Sans Syloti Nagri availability in the background...",
        ),
        SylotiFontInstallState::Installed => (
            "Repair Font",
            false,
            "Noto Sans Syloti Nagri installed — Syloti Nagri glyphs render crisply.",
        ),
        SylotiFontInstallState::Installing => (
            "Installing...",
            false,
            "Installing Noto Sans Syloti Nagri (SIL OFL 1.1) per-user...",
        ),
        SylotiFontInstallState::Error(_) => (
            "Retry Font Install",
            true,
            "Font install failed — retry to copy offline or download with SHA-256 verification.",
        ),
        SylotiFontInstallState::Missing => (
            "Install Font",
            true,
            "Install Google Noto Sans Syloti Nagri (67 KB, SIL OFL 1.1) so Syloti Nagri never breaks.",
        ),
    };
    let st_syl_font = state.clone();
    let (fonts_missing, fonts_checking, fonts_installing) = {
        let s = state.read(cx);
        let missing = s.missing_font_ids().len();
        let checking = s
            .font_states
            .iter()
            .any(|st| matches!(st, SylotiFontInstallState::Checking));
        let installing = s
            .font_states
            .iter()
            .any(|st| matches!(st, SylotiFontInstallState::Installing));
        (missing, checking, installing)
    };
    let (all_fonts_status, all_fonts_btn, all_fonts_primary) = if fonts_installing {
        (
            "Installing Bengali & Syloti fonts...",
            "Installing...",
            false,
        )
    } else if fonts_checking {
        (
            "Checking Bengali & Syloti fonts...",
            "Repair All Fonts",
            false,
        )
    } else if fonts_missing > 0 {
        (
            "Some recommended Bengali/Syloti fonts are missing.",
            "Install Missing Fonts",
            true,
        )
    } else {
        (
            "All 3 font families ready ✓ (Noto Bengali, Kalpurush, Syloti)",
            "Repair All Fonts",
            false,
        )
    };
    let st_repair_all = state.clone();
    let st_open_fonts = state.clone();

    let layouts_card = section_card(
        "Active Keyboard Layouts in Switcher",
        Some("Choose default active layout and which layouts appear in Tray and Top Bar menus."),
        palette,
    )
    .child(
        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .text_color(palette.text_secondary)
                    .child("Default Active Layout"),
            )
            .child(default_layout_chips),
    )
    .child(toggle_row(
        "gen-en-phonetic",
        "Shadhin Phonetic (English -> Bangla)",
        "Contextual transliteration + 99k offline dictionary + inflectional suffix synthesis.",
        draft.enabled_phonetic,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.enabled_phonetic = !s.draft.enabled_phonetic;
                    cx.notify();
                })
            }
        },
    ))
    .child(toggle_row(
        "gen-en-sylheti",
        "Sylheti Phonetic (Syloti Nagri)",
        "Avro-aligned Syloti Nagri (U+A800..U+A82C), conjuncts, and 95k converted Syloti dictionary.",
        draft.enabled_sylheti_phonetic,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.enabled_sylheti_phonetic = !s.draft.enabled_sylheti_phonetic;
                    cx.notify();
                })
            }
        },
    ))
    .child(
        div()
            .w_full()
            .pt_1()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .text_color(palette.text_secondary)
                    .child(syl_font_desc),
            )
            .child(action_button(
                "gen-syl-font-btn",
                syl_font_btn,
                syl_font_primary,
                palette,
                move |_, _, cx| {
                    st_syl_font.update(cx, |s, cx| s.install_syloti_font(cx));
                },
            )),
    )
    .child(toggle_row(
        "gen-en-probhat",
        "Probhat Fixed Layout",
        "Standard Unicode fixed touch-typing overlay.",
        draft.enabled_probhat,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.enabled_probhat = !s.draft.enabled_probhat;
                    cx.notify();
                })
            }
        },
    ))
    .child(toggle_row(
        "gen-en-jatiya",
        "National (Jatiya) Fixed Layout",
        "Bangladesh Computer Council standard mechanical keyboard mapping.",
        draft.enabled_jatiya,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.enabled_jatiya = !s.draft.enabled_jatiya;
                    cx.notify();
                })
            }
        },
    ))
    .child(
        div()
            .w_full()
            .pt_2()
            .mt_1()
            .border_t_1()
            .border_color(palette.border)
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .text_color(if fonts_missing > 0 {
                        palette.warning
                    } else {
                        palette.text_secondary
                    })
                    .child(if fonts_missing > 0 && !fonts_installing {
                        format!("{fonts_missing} font file(s) missing — {all_fonts_status}")
                    } else {
                        all_fonts_status.to_owned()
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(action_button(
                        "gen-repair-all-fonts",
                        all_fonts_btn,
                        all_fonts_primary,
                        palette,
                        move |_, _, cx| {
                            st_repair_all.update(cx, |s, cx| s.install_or_repair_all_fonts(cx));
                        },
                    ))
                    .child(action_button(
                        "gen-open-font-studio",
                        "Open Font Studio",
                        false,
                        palette,
                        move |_, _, cx| {
                            st_open_fonts.update(cx, |s, cx| {
                                s.active_tab = SettingsTab::Interface;
                                cx.notify();
                            });
                        },
                    )),
            ),
    );

    let emoji_quick_card = section_card(
        "Emoji Picker & Smart Suggestions",
        Some("Quick toggle to enable/disable emoji hints while typing (`ভালোবাসা` -> `❤️`, `:smile`)."),
        palette,
    )
    .child(toggle_row(
        "gen-smart-emoji",
        "Enable Smart Emoji Suggestions",
        "Turn OFF to hide all emoji suggestions completely (or customize modes in the `Emoji & Suggest` tab).",
        draft.phonetic.smart_emoji_enabled,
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
    .child(
        div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .px_2p5()
            .pt_1()
            .child(action_button(
                "gen-open-emoji-picker",
                "Open Emoji Picker",
                true,
                palette,
                {
                    let st = state.clone();
                    move |_, _, cx| open_emoji_picker(&st, cx)
                },
            ))
            .child(action_button(
                "gen-config-emoji",
                "More Emoji Options...",
                false,
                palette,
                {
                    let st = state.clone();
                    move |_, _, cx| {
                        st.update(cx, |s, cx| {
                            s.active_tab = SettingsTab::Emoji;
                            cx.notify();
                        })
                    }
                },
            )),
    );

    let st = state.clone();
    let active_preset = active_starter_preset(draft);
    let preset_card = |id: &'static str,
                       key: &'static str,
                       title: &'static str,
                       desc: &'static str,
                       badge: Option<&'static str>| {
        let selected = active_preset == Some(key);
        let st_p = st.clone();
        div()
            .id(id)
            .flex_1()
            .min_w(px(160.))
            .p_2p5()
            .rounded_md()
            .cursor_pointer()
            .flex()
            .flex_col()
            .gap_1()
            .bg(if selected {
                palette.accent_soft
            } else {
                palette.bg_elevated
            })
            .border_1()
            .border_color(if selected {
                palette.accent
            } else {
                palette.border
            })
            .hover(|s| s.border_color(palette.accent))
            .on_click(move |_, _, cx| st_p.update(cx, |s, cx| s.apply_starter_preset(key, cx)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(if selected {
                                palette.accent
                            } else {
                                palette.text_primary
                            })
                            .child(title),
                    )
                    .when_some(badge, |d, b| {
                        d.child(
                            div()
                                .px_1p5()
                                .py_0p5()
                                .rounded_full()
                                .bg(palette.bg_input)
                                .text_xs()
                                .text_color(palette.text_secondary)
                                .child(b),
                        )
                    }),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(palette.text_secondary)
                    .child(desc),
            )
    };

    let presets_card = section_card(
        "Starter Presets & Quick Preferences",
        Some("One-click typing profiles, Settings language, and default numerals."),
        palette,
    )
    .child(
        div()
            .w_full()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(preset_card(
                "preset-smart",
                "smart",
                "Smart Assistant",
                "Emoji hints, English pass-through, smart ranking & learning.",
                Some("Best"),
            ))
            .child(preset_card(
                "preset-avro",
                "avro",
                "Avro Classic",
                "Pure classic Avro transliteration without emoji or predictions.",
                None,
            ))
            .child(preset_card(
                "preset-writer",
                "writer",
                "Writer / Focus",
                "Calm writing with smart suggestions, no emoji & auto-fade bar.",
                None,
            )),
    )
    .child(
        div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .pt_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_secondary)
                            .child("Language"),
                    )
                    .child(segmented_toggle(
                        "gen-lang-seg",
                        "English",
                        "বাংলা",
                        draft.ui_language == bangla_core::UiLanguage::English,
                        palette,
                        {
                            let st = st.clone();
                            move |_, _, cx| {
                                st.update(cx, |s, cx| {
                                    s.draft.ui_language = bangla_core::UiLanguage::English;
                                    cx.notify();
                                })
                            }
                        },
                        {
                            let st = st.clone();
                            move |_, _, cx| {
                                st.update(cx, |s, cx| {
                                    s.draft.ui_language = bangla_core::UiLanguage::Bengali;
                                    cx.notify();
                                })
                            }
                        },
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_secondary)
                            .child("Numerals"),
                    )
                    .child(segmented_toggle(
                        "gen-num-seg",
                        "০-৯",
                        "0-9",
                        draft.numeral_mode != bangla_core::NumeralMode::Ascii,
                        palette,
                        {
                            let st = st.clone();
                            move |_, _, cx| {
                                st.update(cx, |s, cx| {
                                    if s.draft.numeral_mode == bangla_core::NumeralMode::Ascii {
                                        s.toggle_numeral_mode(cx);
                                    }
                                })
                            }
                        },
                        {
                            let st = st.clone();
                            move |_, _, cx| {
                                st.update(cx, |s, cx| {
                                    if s.draft.numeral_mode != bangla_core::NumeralMode::Ascii {
                                        s.toggle_numeral_mode(cx);
                                    }
                                })
                            }
                        },
                    )),
            )
            .when(active_preset.is_none(), |d| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(palette.text_secondary)
                        .child("Profile: Custom"),
                )
            }),
    );

    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_3()
        .child(presets_card)
        .child(startup_card)
        .child(emoji_quick_card)
        .child(mode_card)
        .child(layouts_card)
        .into_any_element()
}

use gpui::{AnyElement, Context, Entity, SharedString, Window, div, prelude::*, px};
use xgpui_shader::painted;

use crate::app_state::{
    AppState, SettingsTab, open_about_dialog, open_layout_viewer, toggle_top_bar_window,
};
use crate::self_update::{UpdateState, open_url_in_browser};
use crate::tabs;
use crate::text_field::{TextChanged, TextField};
use crate::ui_widgets::{action_button, info_banner, shadhin_svg_logo};
use bangla_gui_support::gpu_surface::make_gpu_paint_dynamic;

/// Main GPUI Settings Window for Shadhin (cross-platform Bengali IME & Voice).
pub struct SettingsWindow {
    state: Entity<AppState>,
    ui_font_field: Entity<TextField>,
    phonetic_test_input: Entity<TextField>,
    guide_search: Entity<TextField>,
    guide_playground: Entity<TextField>,
    guide_subtab: tabs::avro_guide::AvroGuideSubTab,
    guide_conjunct_filter: tabs::avro_guide::ConjunctFilter,
    guide_conjunct_limit: usize,
    fixed_test_input: Entity<TextField>,
    ac_roman: Entity<TextField>,
    ac_bangla: Entity<TextField>,
    ac_filter: Entity<TextField>,
    uw_word: Entity<TextField>,
    uw_freq: Entity<TextField>,
    overlay_paths: Entity<TextField>,
    spell_input: Entity<TextField>,
    conjunct_query: Entity<TextField>,
    num_input: Entity<TextField>,
    ansi_source: Entity<TextField>,
    voice_test_input: Entity<TextField>,
    ansi_to_bijoy: bool,
    splash_visible: bool,
}

impl SettingsWindow {
    pub fn new(state: Entity<AppState>, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        let initial_font = state.read(cx).draft.ui_font.clone();
        let ui_font_field =
            cx.new(|cx| TextField::new(initial_font, "Font family (e.g. Noto Sans Bengali)", cx));
        let phonetic_test_input =
            cx.new(|cx| TextField::new("amar sOnar bangla", "Type Roman Bangla to test...", cx));
        let guide_search = cx.new(|cx| {
            TextField::new(
                "",
                "Search keys, rules, shortcuts, or conjuncts (kkh, ক্ষ, rZ, Omor)...",
                cx,
            )
        });
        let guide_playground = cx
            .new(|cx| TextField::new("amar sOnar bangla.", "Type Roman Bangla to practice...", cx));
        let fixed_test_input = cx.new(|cx| TextField::new("ik", "Type Probhat/Jatiya keys...", cx));
        let ac_roman = cx.new(|cx| TextField::new("", "e.g. brb", cx));
        let ac_bangla = cx.new(|cx| TextField::new("", "e.g. এখনি আসছি", cx));
        let ac_filter = cx.new(|cx| TextField::new("", "Search AutoCorrect shortcuts...", cx));
        let uw_word = cx.new(|cx| TextField::new("", "e.g. বাংলাইএমই", cx));
        let uw_freq = cx.new(|cx| TextField::new("50000", "50000", cx));
        let overlay_paths = cx.new(|cx| {
            TextField::new(
                "",
                "Local wordlist path(s), comma-separated (.txt / .tsv)...",
                cx,
            )
        });
        let ansi_source =
            cx.new(|cx| TextField::new("আমার সোনার বাংলা।", "Paste Unicode or Bijoy ANSI text...", cx));
        let spell_input = cx.new(|cx| {
            TextField::new(
                "আমার শবদ এবং মানুশ",
                "Paste Bengali sentence to spell-check offline...",
                cx,
            )
        });
        let conjunct_query =
            cx.new(|cx| TextField::new("", "Search conjuncts (e.g. kkh, gg, rZ, ক্ষ)...", cx));
        let num_input =
            cx.new(|cx| TextField::new("1250", "Enter number (e.g. 1250 or ১,২৫,০০০)...", cx));
        let voice_test_input = cx.new(|cx| {
            TextField::new(
                "আমার সোনার বাংলা দাঁড়ি",
                "Enter Bengali text to test 99% Guard & FST...",
                cx,
            )
        });

        let st_font = state.clone();
        cx.subscribe(&ui_font_field, move |_, _, ev: &TextChanged, cx| {
            let v = ev.0.trim().to_owned();
            if !v.is_empty() {
                st_font.update(cx, |s, _| {
                    s.draft.ui_font = v;
                });
            }
        })
        .detach();

        for watched in [
            &phonetic_test_input,
            &guide_search,
            &guide_playground,
            &fixed_test_input,
            &ac_filter,
            &spell_input,
            &conjunct_query,
            &num_input,
            &ansi_source,
            &voice_test_input,
        ] {
            cx.subscribe(watched, |_, _, _: &TextChanged, cx| {
                cx.notify();
            })
            .detach();
        }

        let show_splash = state.read(cx).saved.show_splash;
        Self {
            state,
            ui_font_field,
            phonetic_test_input,
            guide_search,
            guide_playground,
            guide_subtab: tabs::avro_guide::AvroGuideSubTab::QuickStart,
            guide_conjunct_filter: tabs::avro_guide::ConjunctFilter::All,
            guide_conjunct_limit: 48,
            fixed_test_input,
            ac_roman,
            ac_bangla,
            ac_filter,
            uw_word,
            uw_freq,
            overlay_paths,
            spell_input,
            conjunct_query,
            num_input,
            ansi_source,
            voice_test_input,
            ansi_to_bijoy: true,
            splash_visible: show_splash,
        }
    }

    fn render_active_tab(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let (tab, palette) = {
            let st = self.state.read(cx);
            (st.active_tab, st.palette())
        };
        match tab {
            SettingsTab::General => tabs::general::render_general_tab(&self.state, &palette, cx),
            SettingsTab::Interface => tabs::interface::render_interface_tab(
                &self.state,
                &self.ui_font_field,
                &palette,
                window,
                cx,
            ),
            SettingsTab::Hotkeys => tabs::hotkeys::render_hotkeys_tab(&self.state, &palette, cx),
            SettingsTab::Phonetic => tabs::phonetic::render_phonetic_tab(
                &self.state,
                &self.phonetic_test_input,
                &palette,
                window,
                cx,
            ),
            SettingsTab::AvroGuide => {
                let win_sub = cx.entity();
                let win_cat = cx.entity();
                let win_lim = cx.entity();
                tabs::avro_guide::render_avro_guide_tab(
                    &self.state,
                    tabs::avro_guide::AvroGuideFields {
                        search: &self.guide_search,
                        playground: &self.guide_playground,
                        subtab: self.guide_subtab,
                        conjunct_filter: self.guide_conjunct_filter,
                        conjunct_limit: self.guide_conjunct_limit,
                    },
                    tabs::avro_guide::AvroGuideCallbacks {
                        on_subtab: move |sub: tabs::avro_guide::AvroGuideSubTab,
                                         cx: &mut gpui::App| {
                            win_sub.update(cx, |this, cx| {
                                this.guide_subtab = sub;
                                cx.notify();
                            });
                        },
                        on_conjunct_filter:
                            move |cat: tabs::avro_guide::ConjunctFilter, cx: &mut gpui::App| {
                                win_cat.update(cx, |this, cx| {
                                    this.guide_conjunct_filter = cat;
                                    this.guide_conjunct_limit = 48;
                                    cx.notify();
                                });
                            },
                        on_conjunct_limit: move |lim: usize, cx: &mut gpui::App| {
                            win_lim.update(cx, |this, cx| {
                                this.guide_conjunct_limit = lim;
                                cx.notify();
                            });
                        },
                    },
                    &palette,
                    window,
                    cx,
                )
            }
            SettingsTab::Emoji => tabs::emoji::render_emoji_tab(&self.state, &palette, cx),
            SettingsTab::FixedLayouts => tabs::fixed::render_fixed_tab(
                &self.state,
                &self.fixed_test_input,
                &palette,
                window,
                cx,
            ),
            SettingsTab::AutoCorrect => tabs::autocorrect::render_autocorrect_tab(
                &self.state,
                tabs::autocorrect::AutocorrectFields {
                    roman: &self.ac_roman,
                    bangla: &self.ac_bangla,
                    filter: &self.ac_filter,
                    word: &self.uw_word,
                    freq: &self.uw_freq,
                    overlay_paths: &self.overlay_paths,
                },
                &palette,
                window,
                cx,
            ),
            SettingsTab::Tools => tabs::tools::render_tools_tab(
                &self.state,
                tabs::tools::ToolsFields {
                    spell_input: &self.spell_input,
                    conjunct_query: &self.conjunct_query,
                    num_input: &self.num_input,
                },
                &palette,
                window,
                cx,
            ),
            SettingsTab::Voice => tabs::voice::render_voice_tab(
                &self.state,
                &self.voice_test_input,
                &palette,
                window,
                cx,
            ),
            SettingsTab::GlobalOutput => {
                let win_entity = cx.entity();
                tabs::output::render_output_tab(
                    &self.state,
                    &self.ansi_source,
                    self.ansi_to_bijoy,
                    move |dir, cx| {
                        win_entity.update(cx, |this, cx| {
                            this.ansi_to_bijoy = dir;
                            cx.notify();
                        });
                    },
                    &palette,
                    window,
                    cx,
                )
            }
        }
    }
}

impl gpui::Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (
            palette,
            active_tab,
            is_dirty,
            bangla_mode,
            layout,
            top_bar_visible,
            status_msg,
            shader,
            ui_font,
            gpu_summary,
        ) = {
            let st = self.state.read(cx);
            (
                st.palette(),
                st.active_tab,
                st.is_dirty(),
                st.bangla_mode,
                st.draft.layout,
                st.top_bar_visible,
                st.status_message.clone(),
                st.shader_surface.clone(),
                SharedString::from(st.draft.ui_font.clone()),
                format!("{} ({})", st.gpu_info.name, st.gpu_info.backend),
            )
        };

        let ui_phase = self.state.read(cx).ui_phase;
        let ui_lang = self.state.read(cx).draft.ui_language;
        let (update_state, update_dismissed) = {
            let st = self.state.read(cx);
            (st.update_state.clone(), st.update_banner_dismissed)
        };
        let update_banner: Option<AnyElement> = match update_state {
            UpdateState::Available(u) if !update_dismissed => {
                let st_dl = self.state.clone();
                let st_later = self.state.clone();
                let rel_url = u.release_url.clone();
                Some(
                    div()
                        .w_full()
                        .px_4()
                        .py_2()
                        .bg(palette.accent_soft)
                        .border_b_1()
                        .border_color(palette.accent)
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(palette.text_primary)
                                .child(format!(
                                    "Shadhin v{} is available (you have v{}).",
                                    u.version,
                                    env!("CARGO_PKG_VERSION")
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(action_button(
                                    "upd-banner-download",
                                    "Download & Update",
                                    true,
                                    &palette,
                                    move |_, _, cx| {
                                        st_dl.update(cx, |s, cx| s.download_available_update(cx));
                                    },
                                ))
                                .child(action_button(
                                    "upd-banner-notes",
                                    "Release Notes",
                                    false,
                                    &palette,
                                    move |_, _, _| open_url_in_browser(&rel_url),
                                ))
                                .child(action_button(
                                    "upd-banner-later",
                                    "Later",
                                    false,
                                    &palette,
                                    move |_, _, cx| {
                                        st_later.update(cx, |s, cx| s.dismiss_update_banner(cx));
                                    },
                                )),
                        )
                        .into_any_element(),
                )
            }
            UpdateState::Downloading { update } => Some(
                div()
                    .w_full()
                    .px_4()
                    .py_2()
                    .bg(palette.accent_soft)
                    .border_b_1()
                    .border_color(palette.accent)
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(palette.text_primary)
                    .child(format!(
                        "Downloading & verifying {} (SHA-256)...",
                        update.asset_name
                    ))
                    .into_any_element(),
            ),
            UpdateState::ReadyToRestart { update, .. } => {
                let st_apply = self.state.clone();
                let btn_label = update.install_kind.action_button_label();
                Some(
                    div()
                        .w_full()
                        .px_4()
                        .py_2()
                        .bg(palette.bg_elevated)
                        .border_b_1()
                        .border_color(palette.success)
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(palette.text_primary)
                                .child(format!(
                                    "Shadhin v{} passed SHA-256 verification and is ready to install.",
                                    update.version
                                )),
                        )
                        .child(action_button(
                            "upd-banner-restart",
                            btn_label,
                            true,
                            &palette,
                            move |_, _, cx| {
                                st_apply.update(cx, |s, cx| s.restart_to_apply_update(cx));
                            },
                        ))
                        .into_any_element(),
                )
            }
            UpdateState::Checking { manual: true } => Some(
                div()
                    .w_full()
                    .px_4()
                    .py_2()
                    .bg(palette.bg_elevated)
                    .border_b_1()
                    .border_color(palette.border)
                    .text_xs()
                    .text_color(palette.text_secondary)
                    .child("Checking GitHub for the latest Shadhin release...")
                    .into_any_element(),
            ),
            UpdateState::Error {
                message,
                manual: true,
            } if !update_dismissed => {
                let st_retry = self.state.clone();
                let st_dismiss = self.state.clone();
                Some(
                    div()
                        .w_full()
                        .px_4()
                        .py_2()
                        .bg(palette.bg_elevated)
                        .border_b_1()
                        .border_color(palette.warning)
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(180.))
                                .text_xs()
                                .text_color(palette.warning)
                                .child(message),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(action_button(
                                    "upd-banner-retry",
                                    "Retry",
                                    false,
                                    &palette,
                                    move |_, _, cx| {
                                        st_retry.update(cx, |s, cx| s.check_for_updates(true, cx));
                                    },
                                ))
                                .child(action_button(
                                    "upd-banner-dismiss",
                                    "Dismiss",
                                    false,
                                    &palette,
                                    move |_, _, cx| {
                                        st_dismiss.update(cx, |s, cx| s.dismiss_update_banner(cx));
                                    },
                                )),
                        )
                        .into_any_element(),
                )
            }
            _ => None,
        };
        let vp_w = window.viewport_size().width / px(1.0);
        let sidebar_w = if vp_w < 840.0 { 196.0 } else { 232.0 };
        let header_border = shader.as_ref().and_then(|s| {
            s.border_layer(&palette, if bangla_mode { 0.85 } else { 0.25 })
                .ok()
        });

        let mut nav_items = div()
            .id("nav-items-scroll")
            .flex()
            .flex_col()
            .gap_1()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        for &tab in SettingsTab::ALL {
            let selected = active_tab == tab;
            let st = self.state.clone();
            nav_items = nav_items.child(
                div()
                    .id(format!("nav-tab-{}", tab.short_badge()))
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .cursor_pointer()
                    .bg(if selected {
                        palette.accent_soft
                    } else {
                        gpui::rgba(0x00000000)
                    })
                    .border_1()
                    .border_color(if selected {
                        palette.accent
                    } else {
                        gpui::rgba(0x00000000)
                    })
                    .hover(|s| s.bg(palette.bg_elevated))
                    .on_click(move |_, _, cx| {
                        st.update(cx, |s, cx| {
                            s.active_tab = tab;
                            if tab == SettingsTab::Voice {
                                s.on_voice_tab_opened();
                            }
                            cx.notify();
                        });
                    })
                    .child(
                        div()
                            .px_1p5()
                            .py_0p5()
                            .rounded_sm()
                            .bg(if selected {
                                palette.accent
                            } else {
                                palette.bg_elevated
                            })
                            .text_xs()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(if selected {
                                palette.text_on_accent
                            } else {
                                palette.text_secondary
                            })
                            .child(tab.short_badge()),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(if selected {
                                gpui::FontWeight::SEMIBOLD
                            } else {
                                gpui::FontWeight::NORMAL
                            })
                            .text_color(if selected {
                                palette.text_primary
                            } else {
                                palette.text_secondary
                            })
                            .child(crate::i18n::tab_label(tab, ui_lang)),
                    ),
            );
        }

        let st_top = self.state.clone();
        let st_view = self.state.clone();
        let st_about = self.state.clone();
        let sidebar = div()
            .w(px(sidebar_w))
            .flex_shrink_0()
            .h_full()
            .p_3()
            .bg(palette.bg_sidebar)
            .border_r_1()
            .border_color(palette.border)
            .flex()
            .flex_col()
            .gap_3()
            .child(
                painted()
                    .p_3()
                    .rounded_lg()
                    .border_1()
                    .border_color(palette.border)
                    .bg_paint(make_gpu_paint_dynamic(
                        shader.as_ref(),
                        &palette,
                        [0.3, 0.25],
                        0.9,
                        10.0,
                        None,
                        ui_phase,
                        if bangla_mode { 0.65 } else { 0.20 },
                    ))
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .child(shadhin_svg_logo(28.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(palette.text_primary)
                                    .child("Shadhin"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(palette.text_secondary)
                                    .child("Bengali IME & Voice"),
                            ),
                    ),
            )
            .child(nav_items)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .pt_2()
                    .border_t_1()
                    .border_color(palette.border)
                    .flex_shrink_0()
                    .child(action_button(
                        "sb-toggle-topbar",
                        if top_bar_visible {
                            "Hide Floating Top Bar"
                        } else {
                            "Show Floating Top Bar"
                        },
                        false,
                        &palette,
                        move |_, _, cx| toggle_top_bar_window(&st_top, false, cx),
                    ))
                    .child(action_button(
                        "sb-open-viewer",
                        "Open Layout Viewer (wgpu)",
                        false,
                        &palette,
                        move |_, _, cx| open_layout_viewer(&st_view, false, cx),
                    ))
                    .child(action_button(
                        "sb-open-about",
                        "About Shadhin",
                        false,
                        &palette,
                        move |_, _, cx| open_about_dialog(&st_about, cx),
                    )),
            );

        let st_mode_btn = self.state.clone();
        let header_hero = painted()
            .w_full()
            .min_w_0()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(palette.border)
            .bg_paint(make_gpu_paint_dynamic(
                shader.as_ref(),
                &palette,
                if bangla_mode {
                    [0.85, 0.35]
                } else {
                    [0.2, 0.6]
                },
                0.75,
                0.0,
                None,
                ui_phase,
                if bangla_mode { 0.7 } else { 0.25 },
            ))
            .when_some(header_border, |el, border| el.animated_border(border))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w(px(180.))
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(palette.text_primary)
                            .child(crate::i18n::tab_label(active_tab, ui_lang)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_secondary)
                            .child(format!(
                                "Active Layout: {} | Pending changes: {}",
                                layout.display_name(),
                                if is_dirty { "Yes" } else { "Saved" }
                            )),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .font_family(ui_font)
                    .child(action_button(
                        "hdr-mode-btn",
                        if bangla_mode {
                            "Mode: বাংলা"
                        } else {
                            "Mode: English"
                        },
                        bangla_mode,
                        &palette,
                        move |_, _, cx| st_mode_btn.update(cx, |s, cx| s.toggle_mode(cx)),
                    )),
            );

        let tab_body = div()
            .id("settings-scroll-body")
            .flex_1()
            .min_w_0()
            .w_full()
            .p_4()
            .overflow_y_scroll()
            .when(self.splash_visible, |el| {
                el.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .mb_4()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(div().flex_1().min_w(px(220.)).child(info_banner(
                            format!("Shadhin Ready — Offline FST + GPUI / wgpu ({gpu_summary})"),
                            false,
                            &palette,
                        )))
                        .child(div().flex_shrink_0().child(action_button(
                            "splash-dismiss",
                            "Dismiss",
                            false,
                            &palette,
                            cx.listener(|this, _, _, cx| {
                                this.splash_visible = false;
                                cx.notify();
                            }),
                        ))),
                )
            })
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .child(self.render_active_tab(window, cx)),
            );

        let st_def = self.state.clone();
        let st_reload = self.state.clone();
        let st_cancel = self.state.clone();
        let st_apply = self.state.clone();
        let st_ok = self.state.clone();
        let auto_apply_on = self.state.read(cx).saved.auto_apply_settings;
        let syncing_now =
            self.state.read(cx).auto_apply_due.is_some() || (auto_apply_on && is_dirty);

        let footer = div()
            .w_full()
            .min_w_0()
            .px_4()
            .py_3()
            .bg(palette.bg_sidebar)
            .border_t_1()
            .border_color(palette.border)
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2p5()
            .child(
                div()
                    .flex_1()
                    .min_w(px(180.))
                    .text_xs()
                    .text_color(if syncing_now || is_dirty {
                        palette.warning
                    } else if auto_apply_on {
                        palette.success
                    } else {
                        palette.text_secondary
                    })
                    .child(if syncing_now {
                        "Syncing live across Shadhin...".to_owned()
                    } else {
                        status_msg.unwrap_or_else(|| {
                            if is_dirty {
                                "Unsaved changes — click Apply or OK to save across OS IME adapters."
                                    .to_owned()
                            } else if auto_apply_on {
                                "Synced live across all apps.".to_owned()
                            } else {
                                "All settings synced cleanly.".to_owned()
                            }
                        })
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .flex_shrink_0()
                    .child(action_button(
                        "btn-reload",
                        "Reload",
                        false,
                        &palette,
                        move |_, _, cx| {
                            st_reload.update(cx, |s, cx| {
                                let _ = s.reload_config_from_disk(true, cx);
                            });
                        },
                    ))
                    .child(action_button(
                        "btn-defaults",
                        "Defaults",
                        false,
                        &palette,
                        move |_, _, cx| st_def.update(cx, |s, cx| s.restore_defaults(cx)),
                    ))
                    .child(action_button(
                        "btn-cancel",
                        "Cancel",
                        false,
                        &palette,
                        move |_, window, cx| {
                            st_cancel.update(cx, |s, cx| s.revert_draft(cx));
                            window.remove_window();
                        },
                    ))
                    .child(action_button(
                        "btn-apply",
                        "Apply",
                        is_dirty,
                        &palette,
                        move |_, _, cx| st_apply.update(cx, |s, cx| s.apply_changes(cx)),
                    ))
                    .child(action_button(
                        "btn-ok",
                        "OK",
                        true,
                        &palette,
                        move |_, window, cx| {
                            st_ok.update(cx, |s, cx| {
                                s.session_backup = None;
                                s.apply_changes(cx);
                            });
                            window.remove_window();
                        },
                    )),
            );

        div()
            .size_full()
            .bg(palette.bg_window)
            .text_color(palette.text_primary)
            .flex()
            .overflow_hidden()
            .child(sidebar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(header_hero)
                    .when_some(update_banner, |el, banner| el.child(banner))
                    .child(tab_body)
                    .child(footer),
            )
    }
}

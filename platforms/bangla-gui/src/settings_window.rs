use gpui::{AnyElement, Context, Entity, Focusable, SharedString, Window, div, prelude::*, px};
use xgpui_shader::painted;

use crate::app_state::{
    AppState, SettingsTab, open_about_dialog, open_emoji_picker, open_layout_viewer,
    toggle_top_bar_window,
};
use crate::command_palette::{
    PaletteAction, filter_palette_items, render_command_palette_overlay, wrap_selection_index,
};
use crate::i18n::{
    SettingsGroup, command_placeholder, command_trigger_label, footer_confirm_reset_label,
    footer_done_label, footer_keep_label, footer_live_synced_label, footer_reset_label,
    footer_revert_label, group_label, quick_test_label, tab_label,
};
use crate::icons;
use crate::self_update::{UpdateState, open_url_in_browser};
use crate::settings_search::search_settings;
use crate::tabs;
use crate::text_field::{TextChanged, TextField, render_text_field};
use crate::ui_widgets::{action_button, info_banner, shadhin_svg_logo, status_dot_pill, ui_icon};
use crate::welcome_wizard::render_welcome_wizard;
use bangla_gui_support::gpu_surface::make_gpu_paint_dynamic;

/// Footer action layout determined by `auto_apply_settings`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FooterMode {
    AutoApplyLive,
    ManualConfirm,
}

pub fn footer_layout_mode(auto_apply_on: bool) -> FooterMode {
    if auto_apply_on {
        FooterMode::AutoApplyLive
    } else {
        FooterMode::ManualConfirm
    }
}

/// Main GPUI Settings Window for Shadhin (cross-platform Bengali IME & Voice).
pub struct SettingsWindow {
    state: Entity<AppState>,
    settings_search: Entity<TextField>,
    palette_search: Entity<TextField>,
    palette_open: bool,
    palette_selected: usize,
    welcome_open: bool,
    welcome_step: u8,
    quick_test_input: Entity<TextField>,
    quick_test_open: bool,
    confirm_reset_defaults: bool,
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
        let (initial_font, initial_lang, show_welcome) = {
            let st = state.read(cx);
            (
                st.draft.ui_font.clone(),
                st.draft.ui_language,
                !st.saved.onboarding_done,
            )
        };
        let settings_search =
            cx.new(|cx| TextField::new("", command_trigger_label(initial_lang), cx));
        let palette_search = cx.new(|cx| TextField::new("", command_placeholder(initial_lang), cx));
        let quick_test_input =
            cx.new(|cx| TextField::new("amar sOnar bangla", "Try typing Roman Bangla here…", cx));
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
                "Enter Bengali text to test Accuracy Guard…",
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

        cx.subscribe(&palette_search, |this, _, _: &TextChanged, cx| {
            this.palette_selected = 0;
            cx.notify();
        })
        .detach();

        for watched in [
            &settings_search,
            &quick_test_input,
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
            settings_search,
            palette_search,
            palette_open: false,
            palette_selected: 0,
            welcome_open: show_welcome,
            welcome_step: 0,
            quick_test_input,
            quick_test_open: false,
            confirm_reset_defaults: false,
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
            SettingsTab::Interface => {
                tabs::interface::render_interface_tab(&self.state, &palette, cx)
            }
            SettingsTab::Fonts => tabs::fonts::render_fonts_tab(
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
            SettingsTab::Updates => tabs::updates::render_updates_tab(&self.state, &palette, cx),
        }
    }
}

impl gpui::Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (
            palette,
            active_tab,
            is_dirty,
            has_session_changes,
            bangla_mode,
            mode_hotkey,
            layout,
            top_bar_visible,
            status_msg,
            synced_recently,
            verifier_missing,
            shader,
            ui_font,
            gpu_summary,
        ) = {
            let st = self.state.read(cx);
            let synced_recently = st
                .last_synced_at
                .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(3));
            (
                st.palette(),
                st.active_tab,
                st.is_dirty(),
                st.has_session_changes(),
                st.bangla_mode,
                st.draft.mode_hotkey.as_str(),
                st.draft.layout,
                st.top_bar_visible,
                st.status_message.clone(),
                synced_recently,
                st.is_voice_verifier_missing(),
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
        let fonts_missing_count = self.state.read(cx).missing_font_ids().len();
        let (update_available_ver, update_badge_active) = match &update_state {
            UpdateState::Available(u) => (Some(u.version.clone()), true),
            UpdateState::Downloading { .. } | UpdateState::ReadyToRestart { .. } => (None, true),
            _ => (None, false),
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
            UpdateState::Downloading {
                update,
                progress,
                verifying,
            } => {
                let (dl, tot) = progress
                    .as_ref()
                    .map_or((0, None), |p| (p.downloaded, p.total));
                let pct = tabs::updates::compute_update_progress_pct(dl, tot, verifying, false);
                let label = if verifying {
                    format!("Verifying v{} (SHA-256)...", update.version)
                } else if let Some(p) = progress {
                    format!(
                        "Downloading v{} ({:.0}%) — {}",
                        update.version,
                        pct,
                        bangla_voice::pure_fetch::format_download_progress(
                            p.downloaded,
                            p.total,
                            p.started_at.elapsed().as_secs_f32(),
                        )
                    )
                } else {
                    format!("Downloading {}...", update.asset_name)
                };
                Some(
                    div()
                        .w_full()
                        .px_4()
                        .py_2()
                        .bg(palette.accent_soft)
                        .border_b_1()
                        .border_color(palette.accent)
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(palette.text_primary)
                                .child(label),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(4.))
                                .rounded_full()
                                .bg(palette.bg_elevated)
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(gpui::relative((pct / 100.0).clamp(0.04, 1.0)))
                                        .bg(palette.accent),
                                ),
                        )
                        .into_any_element(),
                )
            }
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
        let sidebar_w = if vp_w < 840.0 { 210.0 } else { 246.0 };
        let header_border = shader.as_ref().and_then(|s| {
            s.border_layer(&palette, if bangla_mode { 0.45 } else { 0.12 })
                .ok()
        });
        let search_query = self.settings_search.read(cx).text().trim().to_owned();
        let search_hits = search_settings(&search_query, 8);

        let mut nav_items = div()
            .id("nav-items-scroll")
            .flex()
            .flex_col()
            .gap_0p5()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();

        if !search_query.is_empty() {
            if search_hits.is_empty() {
                nav_items = nav_items.child(
                    div()
                        .px_2p5()
                        .py_3()
                        .text_xs()
                        .text_color(palette.text_secondary)
                        .child("No matching settings found."),
                );
            } else {
                for entry in search_hits {
                    let st = self.state.clone();
                    let tab = entry.tab;
                    let title = if ui_lang == bangla_core::UiLanguage::Bengali {
                        entry.label_bn
                    } else {
                        entry.label_en
                    };
                    let search_ent = self.settings_search.clone();
                    nav_items = nav_items.child(
                        div()
                            .id(format!("srch-hit-{}", entry.label_en))
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_2p5()
                            .py_1p5()
                            .rounded_md()
                            .cursor_pointer()
                            .hover(|s| s.bg(palette.bg_elevated))
                            .on_click(move |_, _, cx| {
                                search_ent.update(cx, |f, cx| f.clear(cx));
                                st.update(cx, |s, cx| {
                                    s.active_tab = tab;
                                    if tab == SettingsTab::Voice {
                                        s.on_voice_tab_opened();
                                    }
                                    s.status_message = Some(format!("Opened {title}."));
                                    cx.notify();
                                });
                            })
                            .child(ui_icon(icons::tab_icon(tab), 14.0, palette.accent))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(palette.text_primary)
                                            .child(title),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(palette.text_secondary)
                                            .child(tab_label(tab, ui_lang)),
                                    ),
                            ),
                    );
                }
            }
        } else {
            for &group in SettingsGroup::ALL {
                nav_items = nav_items.child(
                    div()
                        .px_2p5()
                        .pt_2()
                        .pb_0p5()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(palette.text_secondary)
                        .child(group_label(group, ui_lang)),
                );
                for &tab in group.tabs() {
                    let selected = active_tab == tab;
                    let st = self.state.clone();
                    let icon_color = if selected {
                        palette.accent
                    } else {
                        palette.text_secondary
                    };
                    nav_items = nav_items.child(
                        div()
                            .id(format!("nav-tab-{}", tab.short_badge()))
                            .relative()
                            .flex()
                            .items_center()
                            .gap_2p5()
                            .px_2p5()
                            .py_1p5()
                            .rounded_md()
                            .cursor_pointer()
                            .bg(if selected {
                                palette.accent_soft
                            } else {
                                gpui::rgba(0x00000000)
                            })
                            .hover(|s| {
                                if selected {
                                    s
                                } else {
                                    s.bg(palette.bg_elevated)
                                }
                            })
                            .on_click(move |_, _, cx| {
                                st.update(cx, |s, cx| {
                                    s.active_tab = tab;
                                    if tab == SettingsTab::Voice {
                                        s.on_voice_tab_opened();
                                    }
                                    cx.notify();
                                });
                            })
                            .when(selected, |d| {
                                d.child(
                                    div()
                                        .w(px(3.))
                                        .h(px(16.))
                                        .rounded_full()
                                        .bg(palette.accent)
                                        .flex_shrink_0(),
                                )
                            })
                            .child(ui_icon(icons::tab_icon(tab), 15.0, icon_color))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_sm()
                                    .whitespace_nowrap()
                                    .overflow_hidden()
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
                                    .child(tab_label(tab, ui_lang)),
                            )
                            .when(tab == SettingsTab::Voice, |d| {
                                d.child(
                                    div()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded_full()
                                        .bg(palette.bg_elevated)
                                        .text_xs()
                                        .text_color(palette.text_secondary)
                                        .child("Offline"),
                                )
                            })
                            .when(tab == SettingsTab::Fonts && fonts_missing_count > 0, |d| {
                                d.child(
                                    div()
                                        .w(px(7.))
                                        .h(px(7.))
                                        .rounded_full()
                                        .bg(palette.warning)
                                        .flex_shrink_0(),
                                )
                            })
                            .when(tab == SettingsTab::Updates && update_badge_active, |d| {
                                d.child(
                                    div()
                                        .w(px(7.))
                                        .h(px(7.))
                                        .rounded_full()
                                        .bg(palette.accent)
                                        .flex_shrink_0(),
                                )
                            }),
                    );
                }
            }
        }

        let health_pill: AnyElement = {
            let st_health = self.state.clone();
            if let Some(ver) = update_available_ver {
                div()
                    .id("sb-health-update")
                    .cursor_pointer()
                    .px_2p5()
                    .py_1()
                    .rounded_md()
                    .bg(palette.accent_soft)
                    .border_1()
                    .border_color(palette.accent)
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(palette.text_primary)
                    .on_click(move |_, _, cx| {
                        st_health.update(cx, |s, cx| {
                            s.active_tab = SettingsTab::Updates;
                            cx.notify();
                        });
                    })
                    .child(div().w(px(6.)).h(px(6.)).rounded_full().bg(palette.accent))
                    .child(format!("Update v{ver} ready"))
                    .into_any_element()
            } else if verifier_missing {
                div()
                    .id("sb-health-verifier")
                    .cursor_pointer()
                    .px_2p5()
                    .py_1()
                    .rounded_md()
                    .bg(gpui::rgba(0xf59e0b1a))
                    .border_1()
                    .border_color(palette.warning)
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .text_xs()
                    .text_color(palette.warning)
                    .on_click(move |_, _, cx| {
                        st_health.update(cx, |s, cx| {
                            s.active_tab = SettingsTab::Voice;
                            s.on_voice_tab_opened();
                            cx.notify();
                        });
                    })
                    .child(ui_icon(icons::ALERT_TRIANGLE, 13.0, palette.warning))
                    .child("Voice verifier missing")
                    .into_any_element()
            } else {
                div()
                    .id("sb-health-ok")
                    .px_2p5()
                    .py_1()
                    .rounded_md()
                    .bg(palette.bg_elevated)
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .text_xs()
                    .text_color(palette.text_secondary)
                    .child(ui_icon(icons::CHECK_CIRCLE, 13.0, palette.success))
                    .child(if ui_lang == bangla_core::UiLanguage::Bengali {
                        "সবকিছু ঠিক আছে"
                    } else {
                        "All good • Ready"
                    })
                    .into_any_element()
            }
        };

        let st_top = self.state.clone();
        let st_view = self.state.clone();
        let st_about = self.state.clone();
        let sidebar = div()
            .w(px(sidebar_w))
            .flex_shrink_0()
            .h_full()
            .p_2p5()
            .bg(palette.bg_sidebar)
            .border_r_1()
            .border_color(palette.border)
            .flex()
            .flex_col()
            .gap_2()
            .child(
                painted()
                    .p_2p5()
                    .rounded_lg()
                    .border_1()
                    .border_color(palette.border)
                    .bg_paint(make_gpu_paint_dynamic(
                        shader.as_ref(),
                        &palette,
                        [0.25, 0.2],
                        0.55,
                        10.0,
                        None,
                        ui_phase,
                        if bangla_mode { 0.32 } else { 0.14 },
                    ))
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .child(shadhin_svg_logo(26.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_1()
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
                                            .child(format!("v{}", env!("CARGO_PKG_VERSION"))),
                                    ),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(palette.text_secondary)
                                    .child("Bengali IME & Voice"),
                            ),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(ui_icon(icons::SEARCH, 13.0, palette.text_secondary))
                    .child(div().flex_1().min_w_0().child(render_text_field(
                        &self.settings_search,
                        "sb-settings-search",
                        &palette,
                        window,
                        cx,
                    ))),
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
                    .child(health_pill)
                    .child(
                        div()
                            .id("sb-toggle-topbar")
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_2p5()
                            .py_1p5()
                            .rounded_md()
                            .cursor_pointer()
                            .bg(palette.bg_elevated)
                            .border_1()
                            .border_color(palette.border)
                            .text_xs()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(palette.text_primary)
                            .hover(|s| s.bg(palette.bg_keycap_hover))
                            .on_click(move |_, _, cx| toggle_top_bar_window(&st_top, false, cx))
                            .child(ui_icon(icons::PANEL_TOP, 13.0, palette.text_secondary))
                            .child(if top_bar_visible {
                                "Hide Top Bar"
                            } else {
                                "Show Top Bar"
                            }),
                    )
                    .child(
                        div()
                            .id("sb-open-viewer")
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_2p5()
                            .py_1p5()
                            .rounded_md()
                            .cursor_pointer()
                            .bg(palette.bg_elevated)
                            .border_1()
                            .border_color(palette.border)
                            .text_xs()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(palette.text_primary)
                            .hover(|s| s.bg(palette.bg_keycap_hover))
                            .on_click(move |_, _, cx| open_layout_viewer(&st_view, false, cx))
                            .child(ui_icon(icons::KEYBOARD, 13.0, palette.text_secondary))
                            .child("Layout Viewer"),
                    )
                    .child(
                        div()
                            .id("sb-open-about")
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_2p5()
                            .py_1p5()
                            .rounded_md()
                            .cursor_pointer()
                            .bg(palette.bg_elevated)
                            .border_1()
                            .border_color(palette.border)
                            .text_xs()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(palette.text_primary)
                            .hover(|s| s.bg(palette.bg_keycap_hover))
                            .on_click(move |_, _, cx| open_about_dialog(&st_about, cx))
                            .child(ui_icon(icons::INFO, 13.0, palette.text_secondary))
                            .child("About Shadhin"),
                    ),
            );

        let st_mode_btn = self.state.clone();
        let header_hero = painted()
            .w_full()
            .min_w_0()
            .px_4()
            .py_2p5()
            .border_b_1()
            .border_color(palette.border)
            .bg_paint(make_gpu_paint_dynamic(
                shader.as_ref(),
                &palette,
                if bangla_mode {
                    [0.85, 0.35]
                } else {
                    [0.18, 0.5]
                },
                0.35,
                0.0,
                None,
                ui_phase,
                if bangla_mode { 0.28 } else { 0.12 },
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
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(palette.text_primary)
                                    .child(tab_label(active_tab, ui_lang)),
                            )
                            .child(status_dot_pill(
                                if is_dirty { "Unsaved" } else { "Saved" },
                                if is_dirty {
                                    palette.warning
                                } else {
                                    palette.success
                                },
                                &palette,
                            )),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_secondary)
                            .child(format!("Active Layout: {}", layout.display_name())),
                    ),
            )
            .child(
                div()
                    .id("hdr-mode-btn")
                    .flex_shrink_0()
                    .cursor_pointer()
                    .font_family(ui_font.clone())
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_1p5()
                    .rounded_full()
                    .bg(if bangla_mode {
                        palette.accent_soft
                    } else {
                        palette.bg_elevated
                    })
                    .border_1()
                    .border_color(if bangla_mode {
                        palette.accent
                    } else {
                        palette.border_strong
                    })
                    .hover(|s| s.border_color(palette.accent))
                    .on_click(move |_, _, cx| st_mode_btn.update(cx, |s, cx| s.toggle_mode(cx)))
                    .child(div().w(px(8.)).h(px(8.)).rounded_full().bg(if bangla_mode {
                        palette.success
                    } else {
                        palette.text_secondary
                    }))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(palette.text_primary)
                            .child(if bangla_mode { "বাংলা" } else { "EN" }),
                    )
                    .child(
                        div()
                            .px_1p5()
                            .py_0p5()
                            .rounded_sm()
                            .bg(palette.bg_input)
                            .text_xs()
                            .text_color(palette.text_secondary)
                            .child(mode_hotkey),
                    ),
            );

        let quick_test_preview = if self.quick_test_open {
            let txt = self.quick_test_input.read(cx).text().to_owned();
            let draft_cfg = self.state.read(cx).draft.clone();
            let mut eng = bangla_core::Engine::new();
            eng.apply_config(&draft_cfg);
            let mut out = String::new();
            let chars: Vec<char> = txt.chars().collect();
            for (idx, &ch) in chars.iter().enumerate() {
                let code = match ch {
                    ' ' => bangla_core::KeyCode::Space,
                    '\n' => bangla_core::KeyCode::Enter,
                    _ if ch.is_ascii() => bangla_core::KeyCode::Char,
                    _ => continue,
                };
                let act = eng.process_key(bangla_core::KeyEvent {
                    code,
                    ascii: ch as u8,
                    modifiers: bangla_core::Modifiers::empty(),
                    is_press: true,
                });
                out.push_str(&act.commit);
                if idx + 1 == chars.len() && !act.preedit.is_empty() {
                    out.push_str(&act.preedit);
                }
            }
            let tail = eng.commit_preedit().commit;
            if !tail.is_empty() && !out.ends_with(&tail) {
                out.push_str(&tail);
            }
            out
        } else {
            String::new()
        };

        let quick_test_drawer = div()
            .w_full()
            .flex_shrink_0()
            .border_t_1()
            .border_color(palette.border)
            .bg(palette.bg_surface)
            .child(
                div()
                    .id("quick-test-toggle")
                    .w_full()
                    .px_4()
                    .py_1p5()
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_between()
                    .hover(|s| s.bg(palette.bg_elevated))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.quick_test_open = !this.quick_test_open;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .text_xs()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(palette.text_secondary)
                            .child(ui_icon(
                                if self.quick_test_open {
                                    icons::CHEVRON_DOWN
                                } else {
                                    icons::CHEVRON_RIGHT
                                },
                                13.0,
                                palette.text_secondary,
                            ))
                            .child(quick_test_label(ui_lang)),
                    )
                    .when(self.quick_test_open, |d| {
                        d.child(
                            div()
                                .text_xs()
                                .font_family(ui_font.clone())
                                .text_color(palette.accent)
                                .child(quick_test_preview.clone()),
                        )
                    }),
            )
            .when(self.quick_test_open, |d| {
                d.child(
                    div()
                        .w_full()
                        .px_4()
                        .pb_2p5()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().min_w(px(180.)).child(render_text_field(
                            &self.quick_test_input,
                            "quick-test-input",
                            &palette,
                            window,
                            cx,
                        ))),
                )
            });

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
        let footer_mode = footer_layout_mode(auto_apply_on);
        let syncing_now =
            self.state.read(cx).auto_apply_due.is_some() || (auto_apply_on && is_dirty);

        let footer_status_text = if syncing_now {
            "Syncing live…".to_owned()
        } else if is_dirty {
            "Unsaved changes".to_owned()
        } else if let Some(msg) = status_msg.filter(|_| synced_recently) {
            msg
        } else if auto_apply_on {
            footer_live_synced_label(ui_lang).to_owned()
        } else {
            "Saved".to_owned()
        };
        let footer_status_dot = if syncing_now || is_dirty {
            palette.warning
        } else {
            palette.success
        };

        let left_controls = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .when(!self.confirm_reset_defaults, |d| {
                d.child(action_button(
                    "btn-defaults",
                    footer_reset_label(ui_lang),
                    false,
                    &palette,
                    cx.listener(|this, _, _, cx| {
                        this.confirm_reset_defaults = true;
                        cx.notify();
                    }),
                ))
            })
            .when(self.confirm_reset_defaults, |d| {
                d.child(action_button(
                    "btn-defaults-confirm",
                    footer_confirm_reset_label(ui_lang),
                    true,
                    &palette,
                    cx.listener(move |this, _, _, cx| {
                        this.confirm_reset_defaults = false;
                        st_def.update(cx, |s, cx| s.restore_defaults(cx));
                        cx.notify();
                    }),
                ))
                .child(action_button(
                    "btn-defaults-keep",
                    footer_keep_label(ui_lang),
                    false,
                    &palette,
                    cx.listener(|this, _, _, cx| {
                        this.confirm_reset_defaults = false;
                        cx.notify();
                    }),
                ))
            })
            .child(status_dot_pill(
                footer_status_text,
                footer_status_dot,
                &palette,
            ))
            .child(
                div()
                    .id("btn-reload-icon")
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .text_xs()
                    .text_color(palette.text_secondary)
                    .hover(|s| s.bg(palette.bg_elevated).text_color(palette.text_primary))
                    .on_click(move |_, _, cx| {
                        st_reload.update(cx, |s, cx| {
                            let _ = s.reload_config_from_disk(true, cx);
                        });
                    })
                    .child(ui_icon(icons::ROTATE_CCW, 13.0, palette.text_secondary))
                    .child("Reload"),
            );

        let right_controls = match footer_mode {
            FooterMode::AutoApplyLive => div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .flex_shrink_0()
                .when(has_session_changes, |d| {
                    d.child(action_button(
                        "btn-revert",
                        footer_revert_label(ui_lang),
                        false,
                        &palette,
                        move |_, _, cx| {
                            st_cancel.update(cx, |s, cx| s.revert_draft(cx));
                        },
                    ))
                })
                .child(action_button(
                    "btn-ok",
                    footer_done_label(ui_lang),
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
            FooterMode::ManualConfirm => div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .flex_shrink_0()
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
                    !is_dirty,
                    &palette,
                    move |_, window, cx| {
                        st_ok.update(cx, |s, cx| {
                            s.session_backup = None;
                            s.apply_changes(cx);
                        });
                        window.remove_window();
                    },
                )),
        };

        let footer = div()
            .w_full()
            .min_w_0()
            .px_4()
            .py_2p5()
            .bg(palette.bg_sidebar)
            .border_t_1()
            .border_color(palette.border)
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(left_controls)
            .child(right_controls);

        let palette_query = self.palette_search.read(cx).text().to_owned();
        let palette_items = if self.palette_open {
            filter_palette_items(&palette_query, ui_lang, 14)
        } else {
            Vec::new()
        };
        let palette_sel = if palette_items.is_empty() {
            0
        } else {
            self.palette_selected.min(palette_items.len() - 1)
        };
        let palette_overlay = if self.palette_open {
            let win_d = cx.entity();
            let win_s = cx.entity();
            let st_act = self.state.clone();
            Some(render_command_palette_overlay(
                &self.palette_search,
                &palette_items,
                palette_sel,
                ui_lang,
                &palette,
                window,
                cx,
                move |_, cx| {
                    win_d.update(cx, |this, cx| {
                        this.palette_open = false;
                        cx.notify();
                    });
                },
                move |action, _, cx| {
                    win_s.update(cx, |this, cx| {
                        this.execute_palette_action(action, &st_act, cx);
                    });
                },
            ))
        } else {
            None
        };

        let welcome_overlay = if self.welcome_open {
            let win_step = cx.entity();
            let win_fin = cx.entity();
            let st_fin = self.state.clone();
            Some(render_welcome_wizard(
                &self.state,
                self.welcome_step,
                &palette,
                window,
                cx,
                move |next_step, _, cx| {
                    win_step.update(cx, |this, cx| {
                        this.welcome_step = next_step.min(2);
                        cx.notify();
                    });
                },
                move |_, cx| {
                    st_fin.update(cx, |s, cx| {
                        s.draft.onboarding_done = true;
                        s.saved.onboarding_done = true;
                        s.apply_changes(cx);
                    });
                    win_fin.update(cx, |this, cx| {
                        this.welcome_open = false;
                        cx.notify();
                    });
                },
            ))
        } else {
            None
        };

        let st_key_exec = self.state.clone();
        let palette_items_for_enter = palette_items;
        let palette_len = palette_items_for_enter.len();
        div()
            .id("settings-window-root")
            .relative()
            .size_full()
            .bg(palette.bg_window)
            .text_color(palette.text_primary)
            .flex()
            .overflow_hidden()
            .on_key_down(
                cx.listener(move |this, ev: &gpui::KeyDownEvent, window, cx| {
                    let cmd = ev.keystroke.modifiers.control || ev.keystroke.modifiers.platform;
                    let key = ev.keystroke.key.as_str();
                    if this.palette_open {
                        match key {
                            "escape" => {
                                this.palette_open = false;
                                cx.notify();
                            }
                            "down" => {
                                this.palette_selected =
                                    wrap_selection_index(this.palette_selected, 1, palette_len);
                                cx.notify();
                            }
                            "up" => {
                                this.palette_selected =
                                    wrap_selection_index(this.palette_selected, -1, palette_len);
                                cx.notify();
                            }
                            "enter" => {
                                if let Some(item) = palette_items_for_enter.get(palette_sel) {
                                    this.execute_palette_action(item.action, &st_key_exec, cx);
                                }
                            }
                            _ => {}
                        }
                        return;
                    }
                    if cmd && key == "k" {
                        this.palette_open = true;
                        this.palette_selected = 0;
                        this.palette_search.update(cx, |f, cx| f.clear(cx));
                        let fh = this.palette_search.read(cx).focus_handle(cx);
                        window.focus(&fh, cx);
                        cx.notify();
                    } else if cmd && key == "f" {
                        let fh = this.settings_search.read(cx).focus_handle(cx);
                        window.focus(&fh, cx);
                        cx.notify();
                    } else if key == "escape" && this.welcome_open {
                        this.welcome_open = false;
                        cx.notify();
                    }
                }),
            )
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
                    .child(quick_test_drawer)
                    .child(footer),
            )
            .when_some(palette_overlay, |el, ov| el.child(ov))
            .when_some(welcome_overlay, |el, ov| el.child(ov))
    }
}

impl SettingsWindow {
    fn execute_palette_action(
        &mut self,
        action: PaletteAction,
        state: &Entity<AppState>,
        cx: &mut Context<Self>,
    ) {
        self.palette_open = false;
        self.palette_search.update(cx, |f, cx| f.clear(cx));
        match action {
            PaletteAction::JumpTab(tab) => state.update(cx, |s, cx| {
                s.active_tab = tab;
                if tab == SettingsTab::Voice {
                    s.on_voice_tab_opened();
                }
                cx.notify();
            }),
            PaletteAction::SetTheme(kind) => state.update(cx, |s, cx| {
                s.draft.theme = kind;
                cx.notify();
            }),
            PaletteAction::SetLayout(kind) => state.update(cx, |s, cx| {
                s.set_layout_immediate(kind, cx);
            }),
            PaletteAction::ToggleMode => state.update(cx, |s, cx| s.toggle_mode(cx)),
            PaletteAction::OpenLayoutViewer => open_layout_viewer(state, false, cx),
            PaletteAction::OpenEmojiPicker => open_emoji_picker(state, cx),
            PaletteAction::OpenAbout => open_about_dialog(state, cx),
            PaletteAction::ToggleTopBar => toggle_top_bar_window(state, false, cx),
            PaletteAction::ReplayWelcome => {
                self.welcome_step = 0;
                self.welcome_open = true;
            }
            PaletteAction::RunVoiceSelfEval => state.update(cx, |s, cx| {
                s.active_tab = SettingsTab::Voice;
                s.on_voice_tab_opened();
                s.run_voice_self_eval(cx);
            }),
            PaletteAction::SetLanguage(lang) => state.update(cx, |s, cx| {
                s.draft.ui_language = lang;
                cx.notify();
            }),
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{FooterMode, footer_layout_mode};
    use crate::app_state::active_starter_preset;
    use bangla_core::AppConfig;

    #[test]
    fn footer_mode_switches_cleanly_with_auto_apply() {
        assert_eq!(footer_layout_mode(true), FooterMode::AutoApplyLive);
        assert_eq!(footer_layout_mode(false), FooterMode::ManualConfirm);
    }

    #[test]
    fn active_starter_preset_detects_profiles_and_custom_tweaks() {
        let mut cfg = AppConfig::default();
        cfg.phonetic.smart_emoji_enabled = true;
        cfg.phonetic.smart_english_passthrough = true;
        cfg.phonetic.context_agreement_ranking = true;
        cfg.phonetic.next_word_prediction = true;
        cfg.phonetic.learn_roman_picks = true;
        cfg.phonetic.learn_corrections = true;
        assert_eq!(active_starter_preset(&cfg), Some("smart"));

        cfg.phonetic.smart_emoji_enabled = false;
        cfg.fade_when_inactive = true;
        assert_eq!(active_starter_preset(&cfg), Some("writer"));

        cfg.phonetic.smart_english_passthrough = false;
        cfg.phonetic.context_agreement_ranking = false;
        cfg.phonetic.next_word_prediction = false;
        assert_eq!(active_starter_preset(&cfg), Some("avro"));

        cfg.phonetic.next_word_prediction = true;
        assert_eq!(active_starter_preset(&cfg), None);
    }
}

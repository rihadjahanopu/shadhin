use bangla_voice::updater::DEFAULT_GITHUB_REPO;
use gpui::{
    AnyElement, ClipboardItem, Context, Entity, FocusHandle, Focusable, KeyDownEvent, MouseButton,
    SharedString, Window, div, prelude::*, px,
};

use crate::app_state::AppState;
use crate::self_update::open_url_in_browser;
use crate::ui_widgets::{action_button, shadhin_svg_logo};
use crate::utility_window::start_floating_window_move;
use bangla_gui_support::theme::ThemePalette;

/// Active underline tab inside the floating `About Shadhin` popup dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AboutTab {
    #[default]
    About,
    Contributors,
    Models,
}

impl AboutTab {
    const ALL: [AboutTab; 3] = [AboutTab::About, AboutTab::Contributors, AboutTab::Models];

    const fn label(self) -> &'static str {
        match self {
            AboutTab::About => "About",
            AboutTab::Contributors => "Contributors",
            AboutTab::Models => "Models & Fonts",
        }
    }
}

/// Compact floating `About Shadhin` modal popup mirroring a clean native Rust about card.
pub struct AboutWindow {
    state: Entity<AppState>,
    focus_handle: FocusHandle,
    active_tab: AboutTab,
    copied_hint: bool,
}

impl AboutWindow {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        Self {
            state,
            focus_handle,
            active_tab: AboutTab::About,
            copied_hint: false,
        }
    }

    pub fn focus_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn on_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, _cx: &mut Context<Self>) {
        if ev.keystroke.key.as_str() == "escape" || ev.keystroke.key.as_str() == "enter" {
            window.remove_window();
        }
    }

    fn render_about_tab(
        &self,
        palette: &ThemePalette,
        gpu_line: String,
        dict_words: usize,
    ) -> AnyElement {
        let repo_url = format!("https://github.com/{DEFAULT_GITHUB_REPO}");
        let releases_url = format!("https://github.com/{DEFAULT_GITHUB_REPO}/releases");
        let issues_url = format!("https://github.com/{DEFAULT_GITHUB_REPO}/issues");
        let repo_cta = repo_url.clone();
        let repo_link = repo_url.clone();

        let link_btn = |id: &'static str, label: &'static str, url: String| {
            div()
                .id(id)
                .cursor_pointer()
                .text_xs()
                .text_color(palette.accent)
                .border_b_1()
                .border_color(palette.accent)
                .hover(|s| s.text_color(palette.accent_hover))
                .on_click(move |_, _, _| open_url_in_browser(&url))
                .child(label)
        };

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap_3p5()
                    .child(shadhin_svg_logo(52.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(palette.text_primary)
                                    .child("Offline-first Bengali IME & Voice engine in pure Rust."),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(palette.text_secondary)
                                    .child(format_version_line(env!("CARGO_PKG_VERSION"))),
                            ),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .justify_center()
                    .pt_1()
                    .child(action_button(
                        "about-github-cta",
                        "View on GitHub",
                        true,
                        palette,
                        move |_, _, _| open_url_in_browser(&repo_cta),
                    )),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(link_btn("about-link-github", "GitHub repository", repo_link))
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_secondary)
                            .child("·"),
                    )
                    .child(link_btn("about-link-releases", "Latest releases", releases_url))
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_secondary)
                            .child("·"),
                    )
                    .child(link_btn("about-link-issues", "Report an issue", issues_url)),
            )
            .child(
                div()
                    .w_full()
                    .pt_1()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_secondary)
                            .child("MIT OR Apache-2.0. Fonts: Noto Sans Bengali, Kalpurush, Noto Sans Syloti Nagri (SIL OFL)."),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_secondary)
                            .child(format!(
                                "Core: bangla-core (#![deny(unsafe_code)]) · Dict: {dict_words} Bengali entries."
                            )),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_secondary)
                            .child(gpu_line),
                    ),
            )
            .into_any_element()
    }

    fn render_contributors_tab(&self, palette: &ThemePalette) -> AnyElement {
        let row = |title: &'static str, detail: &'static str| {
            div()
                .w_full()
                .p_2()
                .rounded_md()
                .bg(palette.bg_elevated)
                .border_1()
                .border_color(palette.border)
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(palette.text_primary)
                        .child(title),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(palette.text_secondary)
                        .child(detail),
                )
        };

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(row(
                "Author & Maintainers",
                "Rihad Jahan Opu & Shadhin Contributors (open-source, MIT OR Apache-2.0).",
            ))
            .child(row(
                "Bengali Linguistics & Datasets",
                "IndicCorpV2 (CC0-1.0, AI4Bharat), upodesh & krom (MIT), ipa.bangla.gov.bd.",
            ))
            .child(row(
                "Bundled Fonts (SIL OFL)",
                "Google Noto Sans Bengali & Noto Sans Syloti Nagri (OFL 1.1); Kalpurush (Tanbin Islam Siyam / OmicronLab).",
            ))
            .child(row(
                "Pure-Rust Foundations",
                "fst, memmap2, unicode-normalization, xgpui, wgpu, cosmic-text, nnnoiseless, rustls.",
            ))
            .into_any_element()
    }

    fn render_models_tab(&self, palette: &ThemePalette, dict_words: usize) -> AnyElement {
        let row = |name: &'static str, meta: String| {
            div()
                .w_full()
                .p_2()
                .rounded_md()
                .bg(palette.bg_elevated)
                .border_1()
                .border_color(palette.border)
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(palette.text_primary)
                        .child(name),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(palette.text_secondary)
                        .child(meta),
                )
        };

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(row(
                "Offline FST Dictionaries",
                format!("bn_seed.fst ({dict_words} Bengali words, CC0-1.0) · syloti_seed.fst (Syloti Nagri lexicon)."),
            ))
            .child(row(
                "Standalone SIL OFL Font Pack (0 B in binaries)",
                "Noto Sans Bengali (Regular + Bold), Kalpurush, Noto Sans Syloti Nagri.".to_owned(),
            ))
            .child(row(
                "Optional Local Voice Models (pure_nn, Zero Cloud)",
                "silero-vad-v5 (MIT) · zipformer-bn-int8 (Apache-2.0) · whisper-turbo-bn-q5 (Apache-2.0).".to_owned(),
            ))
            .child(row(
                "Zero-Hook Native Adapters",
                "Windows TSF COM DLL · macOS InputMethodKit · Linux IBus, Wayland v2 & Fcitx5.".to_owned(),
            ))
            .into_any_element()
    }
}

impl Focusable for AboutWindow {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl gpui::Render for AboutWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (palette, gpu_name, gpu_backend, gpu_type, dict_words, font_family) = {
            let st = self.state.read(cx);
            (
                st.palette(),
                st.gpu_info.name.clone(),
                st.gpu_info.backend.clone(),
                st.gpu_info.device_type.clone(),
                st.cached_dict.seed_len(),
                SharedString::from(st.draft.ui_font.clone()),
            )
        };
        let gpu_line = format!("Graphics: {gpu_name} ({gpu_backend}, {gpu_type})");
        let summary_for_copy = format_about_clipboard_summary(
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            &gpu_line,
            dict_words,
        );

        let mut tab_strip = div().w_full().flex().items_center().gap_5();
        for tab in AboutTab::ALL {
            let active = self.active_tab == tab;
            tab_strip = tab_strip.child(
                div()
                    .id(format!("about-tab-{}", tab.label()))
                    .pb_1p5()
                    .cursor_pointer()
                    .text_xs()
                    .font_weight(if active {
                        gpui::FontWeight::SEMIBOLD
                    } else {
                        gpui::FontWeight::NORMAL
                    })
                    .text_color(if active {
                        palette.text_primary
                    } else {
                        palette.text_secondary
                    })
                    .border_b_2()
                    .border_color(if active {
                        palette.text_primary
                    } else {
                        gpui::rgba(0x00000000)
                    })
                    .hover(|s| s.text_color(palette.text_primary))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.active_tab = tab;
                        cx.notify();
                    }))
                    .child(tab.label()),
            );
        }

        let body = match self.active_tab {
            AboutTab::About => self.render_about_tab(&palette, gpu_line, dict_words),
            AboutTab::Contributors => self.render_contributors_tab(&palette),
            AboutTab::Models => self.render_models_tab(&palette, dict_words),
        };

        let copied_label = if self.copied_hint {
            "Copied ✓"
        } else {
            "Copy Info"
        };

        div()
            .id("about-dialog-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .w_full()
            .h_full()
            .p_5()
            .rounded_xl()
            .bg(palette.bg_surface)
            .border_1()
            .border_color(palette.border_strong)
            .font_family(font_family)
            .flex()
            .flex_col()
            .gap_3p5()
            .child(
                div()
                    .id("about-drag-header")
                    .w_full()
                    .pb_2p5()
                    .border_b_1()
                    .border_color(palette.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .on_mouse_down(MouseButton::Left, |_, window, _| {
                        start_floating_window_move(window);
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(shadhin_svg_logo(22.0))
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(palette.text_primary)
                                    .child("About Shadhin"),
                            ),
                    )
                    .child(
                        div()
                            .id("about-close-x")
                            .w(px(26.))
                            .h(px(26.))
                            .rounded_md()
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_sm()
                            .text_color(palette.text_secondary)
                            .hover(|s| s.bg(palette.bg_elevated).text_color(palette.text_primary))
                            .on_click(|_, window, _| window.remove_window())
                            .child("×"),
                    ),
            )
            .child(tab_strip)
            .child(div().flex_1().min_h_0().w_full().child(body))
            .child(
                div()
                    .w_full()
                    .pt_2()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(action_button(
                        "about-copy-info",
                        copied_label,
                        false,
                        &palette,
                        cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(
                                summary_for_copy.clone(),
                            ));
                            this.copied_hint = true;
                            cx.notify();
                        }),
                    ))
                    .child(action_button(
                        "about-ok-btn",
                        "OK",
                        true,
                        &palette,
                        |_, window, _| window.remove_window(),
                    )),
            )
    }
}

fn format_version_line(version: &str) -> String {
    format!("Version {version}")
}

fn format_about_clipboard_summary(
    version: &str,
    os: &str,
    arch: &str,
    gpu_line: &str,
    dict_words: usize,
) -> String {
    format!(
        "Shadhin v{version} ({os}/{arch})\nCore: bangla-core (#![deny(unsafe_code)]) | Dict: {dict_words} entries\n{gpu_line}\nRepo: https://github.com/{DEFAULT_GITHUB_REPO}\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_version_and_clipboard_summary_cleanly() {
        assert_eq!(format_version_line("0.3.0"), "Version 0.3.0");
        let summary = format_about_clipboard_summary(
            "0.3.0",
            "windows",
            "x86_64",
            "Graphics: Mock GPU (Dx12, IntegratedGpu)",
            99_535,
        );
        assert!(summary.contains("Shadhin v0.3.0 (windows/x86_64)"));
        assert!(summary.contains("99535 entries"));
        assert!(summary.contains("https://github.com/rihadjahanopu/shadhin"));
    }
}

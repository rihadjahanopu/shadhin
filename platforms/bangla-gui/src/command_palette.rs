//! Floating Raycast/Linear-style `Ctrl+K` Command Palette for Shadhin Settings.

use bangla_core::{LayoutKind, ThemeKind, UiLanguage};
use gpui::{Entity, Window, div, prelude::*, px};

use crate::app_state::SettingsTab;
use crate::i18n::tab_label;
use crate::icons;
use crate::settings_search::SEARCH_INDEX;
use crate::text_field::{TextField, render_text_field};
use crate::ui_widgets::ui_icon;
use bangla_gui_support::theme::ThemePalette;

/// Executable action surfaced inside the `Ctrl+K` Command Palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteAction {
    JumpTab(SettingsTab),
    SetTheme(ThemeKind),
    SetLayout(LayoutKind),
    ToggleMode,
    OpenLayoutViewer,
    OpenEmojiPicker,
    OpenAbout,
    ToggleTopBar,
    ReplayWelcome,
    RunVoiceSelfEval,
    SetLanguage(UiLanguage),
}

/// Static or synthesized Command Palette entry matching English & Bengali keywords.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteItem {
    pub action: PaletteAction,
    pub label: String,
    pub subtitle: String,
    pub icon_svg: &'static str,
    pub keywords: String,
}

const MAX_QUERY_BYTES: usize = 128;

/// Builds the full bilingual command catalog dynamically for `lang`.
pub fn build_palette_catalog(lang: UiLanguage) -> Vec<PaletteItem> {
    let mut items = Vec::with_capacity(SEARCH_INDEX.len() + 20);

    // Quick global actions first for instant power-user access.
    items.push(PaletteItem {
        action: PaletteAction::ToggleMode,
        label: if lang == UiLanguage::Bengali {
            "বাংলা / English মোড বদলান".to_owned()
        } else {
            "Toggle বাংলা / English Mode".to_owned()
        },
        subtitle: "F12".to_owned(),
        icon_svg: icons::SPARKLES,
        keywords: "mode toggle bangla english f12 মোড বাংলা".to_owned(),
    });
    items.push(PaletteItem {
        action: PaletteAction::OpenLayoutViewer,
        label: if lang == UiLanguage::Bengali {
            "কিবোর্ড লেআউট ভিউয়ার খুলুন".to_owned()
        } else {
            "Open Layout Viewer".to_owned()
        },
        subtitle: "ANSI 60% Interactive".to_owned(),
        icon_svg: icons::KEYBOARD,
        keywords: "keyboard layout viewer practice keycap কিবোর্ড লেআউট".to_owned(),
    });
    items.push(PaletteItem {
        action: PaletteAction::OpenEmojiPicker,
        label: if lang == UiLanguage::Bengali {
            "ইমোজি পিকার খুলুন".to_owned()
        } else {
            "Open Emoji Picker".to_owned()
        },
        subtitle: "Search EN / বাংলা".to_owned(),
        icon_svg: icons::SMILE,
        keywords: "emoji picker smile ইমোজি".to_owned(),
    });
    items.push(PaletteItem {
        action: PaletteAction::ToggleTopBar,
        label: if lang == UiLanguage::Bengali {
            "ফ্লোটিং টপ বার দেখান / লুকান".to_owned()
        } else {
            "Toggle Floating Top Bar".to_owned()
        },
        subtitle: "Capsule Dock".to_owned(),
        icon_svg: icons::PANEL_TOP,
        keywords: "topbar dock bar hide show টপ বার".to_owned(),
    });
    items.push(PaletteItem {
        action: PaletteAction::RunVoiceSelfEval,
        label: if lang == UiLanguage::Bengali {
            "ভয়েস সেলফ-ইভাল টেস্ট চালান".to_owned()
        } else {
            "Run Voice Accuracy Self-Eval".to_owned()
        },
        subtitle: "Offline Benchmark".to_owned(),
        icon_svg: icons::MIC,
        keywords: "voice eval benchmark mic test ভয়েস টেস্ট".to_owned(),
    });
    items.push(PaletteItem {
        action: PaletteAction::ReplayWelcome,
        label: if lang == UiLanguage::Bengali {
            "ওয়েলকাম গাইড আবার দেখুন".to_owned()
        } else {
            "Replay Welcome Guide".to_owned()
        },
        subtitle: "3-Step Quick Setup".to_owned(),
        icon_svg: icons::BOOK_OPEN,
        keywords: "welcome onboarding setup wizard guide ওয়েলকাম গাইড".to_owned(),
    });
    items.push(PaletteItem {
        action: PaletteAction::OpenAbout,
        label: if lang == UiLanguage::Bengali {
            "স্বাধীন সম্পর্কে (About)".to_owned()
        } else {
            "About Shadhin".to_owned()
        },
        subtitle: format!("v{}", env!("CARGO_PKG_VERSION")),
        icon_svg: icons::INFO,
        keywords: "about version license credits সম্পর্কে".to_owned(),
    });
    items.push(PaletteItem {
        action: PaletteAction::SetLanguage(UiLanguage::English),
        label: "Switch UI Language → English".to_owned(),
        subtitle: "Language".to_owned(),
        icon_svg: icons::SLIDERS,
        keywords: "language english ui ভাষা".to_owned(),
    });
    items.push(PaletteItem {
        action: PaletteAction::SetLanguage(UiLanguage::Bengali),
        label: "ভাষা পরিবর্তন → বাংলা".to_owned(),
        subtitle: "Language".to_owned(),
        icon_svg: icons::SLIDERS,
        keywords: "language bangla bengali ভাষা বাংলা".to_owned(),
    });

    for &kind in ThemeKind::ALL {
        if kind == ThemeKind::Custom {
            continue;
        }
        items.push(PaletteItem {
            action: PaletteAction::SetTheme(kind),
            label: format!("Theme: {}", kind.label()),
            subtitle: "Appearance".to_owned(),
            icon_svg: icons::PALETTE,
            keywords: format!("theme skin color {} থিম রঙ", kind.label().to_lowercase()),
        });
    }

    for &layout in LayoutKind::ALL {
        items.push(PaletteItem {
            action: PaletteAction::SetLayout(layout),
            label: format!("Layout: {}", layout.display_name()),
            subtitle: "Switch Active Layout".to_owned(),
            icon_svg: icons::LAYOUT_GRID,
            keywords: format!(
                "layout switch {} লেআউট",
                layout.display_name().to_lowercase()
            ),
        });
    }

    for entry in SEARCH_INDEX {
        let label = if lang == UiLanguage::Bengali {
            entry.label_bn
        } else {
            entry.label_en
        };
        items.push(PaletteItem {
            action: PaletteAction::JumpTab(entry.tab),
            label: label.to_owned(),
            subtitle: tab_label(entry.tab, lang).to_owned(),
            icon_svg: icons::tab_icon(entry.tab),
            keywords: format!("{} {} {}", entry.label_en, entry.label_bn, entry.keywords),
        });
    }

    items
}

/// Filters `catalog` by space-separated terms (English or Bengali), returning at most `limit`.
pub fn filter_palette_items(query: &str, lang: UiLanguage, limit: usize) -> Vec<PaletteItem> {
    let catalog = build_palette_catalog(lang);
    if limit == 0 {
        return Vec::new();
    }
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return catalog.into_iter().take(limit).collect();
    }
    let bounded = if trimmed.len() > MAX_QUERY_BYTES {
        let mut end = MAX_QUERY_BYTES;
        while end > 0 && !trimmed.is_char_boundary(end) {
            end -= 1;
        }
        &trimmed[..end]
    } else {
        trimmed
    };
    let q_lower = bounded.to_lowercase();
    let terms: Vec<&str> = q_lower.split_whitespace().collect();
    let mut ranked: Vec<(u8, PaletteItem)> = Vec::new();
    for item in catalog {
        let l_low = item.label.to_lowercase();
        let s_low = item.subtitle.to_lowercase();
        let k_low = item.keywords.to_lowercase();
        let hit = terms
            .iter()
            .all(|t| l_low.contains(t) || s_low.contains(t) || k_low.contains(t));
        if hit {
            let score = if l_low.starts_with(&q_lower) {
                0
            } else if l_low.contains(&q_lower) {
                1
            } else {
                2
            };
            ranked.push((score, item));
        }
    }
    ranked.sort_by_key(|(s, _)| *s);
    ranked.into_iter().take(limit).map(|(_, it)| it).collect()
}

/// Wraps selection index cleanly inside `0..len` without underflow/overflow.
pub fn wrap_selection_index(current: usize, delta: isize, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    let cur = (current.min(len - 1)) as isize;
    let next = (cur + delta).rem_euclid(len as isize);
    next as usize
}

/// Renders the centered floating `Ctrl+K` Command Palette overlay.
pub fn render_command_palette_overlay(
    search_field: &Entity<TextField>,
    items: &[PaletteItem],
    selected_idx: usize,
    lang: UiLanguage,
    palette: &ThemePalette,
    window: &Window,
    cx: &gpui::App,
    on_dismiss: impl Fn(&mut Window, &mut gpui::App) + 'static,
    on_select: impl Fn(PaletteAction, &mut Window, &mut gpui::App) + 'static,
) -> gpui::AnyElement {
    let on_dismiss = std::rc::Rc::new(on_dismiss);
    let on_select = std::rc::Rc::new(on_select);
    let dismiss_bg = on_dismiss.clone();

    let mut list_div = div()
        .id("cmd-palette-list")
        .w_full()
        .max_h(px(320.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_0p5()
        .p_1p5();

    if items.is_empty() {
        list_div = list_div.child(
            div()
                .px_3()
                .py_6()
                .text_center()
                .text_xs()
                .text_color(palette.text_secondary)
                .child(if lang == UiLanguage::Bengali {
                    "কোনো কমান্ড পাওয়া যায়নি।"
                } else {
                    "No matching commands or settings."
                }),
        );
    } else {
        for (idx, item) in items.iter().enumerate() {
            let active = idx == selected_idx;
            let action = item.action;
            let cb = on_select.clone();
            list_div = list_div.child(
                div()
                    .id(format!("cp-row-{idx}"))
                    .w_full()
                    .px_2p5()
                    .py_2()
                    .rounded_md()
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2p5()
                    .bg(if active {
                        palette.accent_soft
                    } else {
                        gpui::rgba(0x00000000)
                    })
                    .border_1()
                    .border_color(if active {
                        palette.accent
                    } else {
                        gpui::rgba(0x00000000)
                    })
                    .hover(|s| s.bg(palette.bg_elevated))
                    .on_click(move |_, win, cx| cb(action, win, cx))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .flex_1()
                            .min_w_0()
                            .child(ui_icon(
                                item.icon_svg,
                                14.0,
                                if active {
                                    palette.accent
                                } else {
                                    palette.text_secondary
                                },
                            ))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(if active {
                                        gpui::FontWeight::SEMIBOLD
                                    } else {
                                        gpui::FontWeight::NORMAL
                                    })
                                    .text_color(palette.text_primary)
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .child(item.label.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .px_1p5()
                            .py_0p5()
                            .rounded_sm()
                            .bg(palette.bg_input)
                            .text_xs()
                            .text_color(palette.text_secondary)
                            .child(item.subtitle.clone()),
                    ),
            );
        }
    }

    let hint_chip = |k: &'static str, desc: &'static str| {
        div()
            .flex()
            .items_center()
            .gap_1()
            .child(
                div()
                    .px_1p5()
                    .py_0p5()
                    .rounded_sm()
                    .bg(palette.bg_elevated)
                    .border_1()
                    .border_color(palette.border)
                    .text_xs()
                    .text_color(palette.text_primary)
                    .child(k),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(palette.text_secondary)
                    .child(desc),
            )
    };

    div()
        .id("cmd-palette-backdrop")
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .bg(gpui::rgba(0x00000088))
        .flex()
        .flex_col()
        .items_center()
        .pt(px(72.))
        .px_4()
        .on_click(move |_, win, cx| dismiss_bg(win, cx))
        .child(
            div()
                .id("cmd-palette-card")
                .w_full()
                .max_w(px(520.))
                .rounded_xl()
                .bg(palette.bg_surface)
                .border_1()
                .border_color(palette.border_strong)
                .overflow_hidden()
                .flex()
                .flex_col()
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .w_full()
                        .px_3()
                        .py_2p5()
                        .border_b_1()
                        .border_color(palette.border)
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(ui_icon(icons::SEARCH, 15.0, palette.accent))
                        .child(div().flex_1().min_w_0().child(render_text_field(
                            search_field,
                            "cmd-palette-input",
                            palette,
                            window,
                            cx,
                        )))
                        .child(
                            div()
                                .id("cmd-palette-esc")
                                .px_1p5()
                                .py_0p5()
                                .rounded_sm()
                                .bg(palette.bg_elevated)
                                .border_1()
                                .border_color(palette.border)
                                .cursor_pointer()
                                .text_xs()
                                .text_color(palette.text_secondary)
                                .on_click(move |_, win, cx| on_dismiss(win, cx))
                                .child("ESC"),
                        ),
                )
                .child(list_div)
                .child(
                    div()
                        .w_full()
                        .px_3()
                        .py_2()
                        .bg(palette.bg_sidebar)
                        .border_t_1()
                        .border_color(palette.border)
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_3()
                        .child(hint_chip("↑↓", "Navigate"))
                        .child(hint_chip("↵", "Run"))
                        .child(hint_chip("ESC", "Close")),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_bilingual_commands_and_wraps_selection() {
        let all = filter_palette_items("", UiLanguage::English, 10);
        assert_eq!(all.len(), 10);

        let dark = filter_palette_items("graphite", UiLanguage::English, 5);
        assert!(
            dark.iter()
                .any(|i| i.action == PaletteAction::SetTheme(ThemeKind::GraphiteDark))
        );

        let bn_voice = filter_palette_items("ভয়েস", UiLanguage::Bengali, 5);
        assert!(
            bn_voice
                .iter()
                .any(|i| i.action == PaletteAction::JumpTab(SettingsTab::Voice))
        );

        let huge = "বাংলা ".repeat(64);
        let _ = filter_palette_items(&huge, UiLanguage::English, 5);

        assert_eq!(wrap_selection_index(0, -1, 5), 4);
        assert_eq!(wrap_selection_index(4, 1, 5), 0);
        assert_eq!(wrap_selection_index(0, 1, 0), 0);
    }
}

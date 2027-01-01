//! Compact 3-step skippable First-Run Welcome Wizard overlay inside Settings.

use bangla_core::{Engine, KeyCode, KeyEvent, Modifiers, ThemeKind, UiLanguage};
use gpui::{Entity, Window, div, prelude::*, px};

use crate::app_state::{AppState, active_starter_preset};
use crate::ui_widgets::{action_button, shadhin_svg_logo};
use bangla_gui_support::theme::ThemePalette;

/// Renders the 3-step Welcome Wizard modal (`Style -> Theme -> Quick Try`).
#[allow(clippy::too_many_arguments)]
pub fn render_welcome_wizard(
    state: &Entity<AppState>,
    step: u8,
    palette: &ThemePalette,
    _window: &Window,
    cx: &gpui::App,
    on_step: impl Fn(u8, &mut Window, &mut gpui::App) + 'static,
    on_finish: impl Fn(&mut Window, &mut gpui::App) + 'static,
) -> gpui::AnyElement {
    let on_step = std::rc::Rc::new(on_step);
    let on_finish = std::rc::Rc::new(on_finish);
    let (lang, active_preset, active_theme, mode_hk, font_missing) = {
        let s = state.read(cx);
        (
            s.draft.ui_language,
            active_starter_preset(&s.draft),
            s.draft.theme,
            s.draft.mode_hotkey.as_str(),
            s.missing_font_ids().len(),
        )
    };
    let is_bn = lang == UiLanguage::Bengali;

    let step_dot = |idx: u8, label: &'static str| {
        let active = step == idx;
        let done = step > idx;
        div()
            .flex()
            .items_center()
            .gap_1p5()
            .child(
                div()
                    .w(px(20.))
                    .h(px(20.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .font_weight(gpui::FontWeight::BOLD)
                    .bg(if active {
                        palette.accent
                    } else if done {
                        palette.success
                    } else {
                        palette.bg_elevated
                    })
                    .text_color(if active || done {
                        palette.text_on_accent
                    } else {
                        palette.text_secondary
                    })
                    .child(if done {
                        "✓".to_owned()
                    } else {
                        format!("{}", idx + 1)
                    }),
            )
            .child(
                div()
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
                    .child(label),
            )
    };

    let body: gpui::AnyElement = match step {
        0 => {
            let presets = [
                (
                    "smart",
                    if is_bn {
                        "স্মার্ট অ্যাসিস্ট্যান্ট"
                    } else {
                        "Smart Assistant"
                    },
                    if is_bn {
                        "ইমোজি, ইংরেজি পাস-থ্রু, স্মার্ট র‍্যাঙ্কিং ও অটো লার্নিং।"
                    } else {
                        "Emoji hints, English pass-through, smart ranking & learning."
                    },
                ),
                (
                    "avro",
                    if is_bn {
                        "অভ্র ক্লাসিক"
                    } else {
                        "Avro Classic"
                    },
                    if is_bn {
                        "সাদামাটা ক্লাসিক অভ্র টাইপিং (ইমোজি/প্রেডিকশন ছাড়া)।"
                    } else {
                        "Pure classic Avro transliteration without emoji or predictions."
                    },
                ),
                (
                    "writer",
                    if is_bn {
                        "রাইটার / ফোকাস"
                    } else {
                        "Writer / Focus"
                    },
                    if is_bn {
                        "শান্ত লেখালিখি: সাজেশন চালু, ইমোজি বন্ধ, অটো-ফেড বার।"
                    } else {
                        "Calm writing: suggestions on, no emoji, auto-fade bar."
                    },
                ),
            ];
            let mut row = div().w_full().flex().flex_col().gap_2();
            for (key, title, desc) in presets {
                let selected = active_preset == Some(key);
                let st_p = state.clone();
                row = row.child(
                    div()
                        .id(format!("wiz-preset-{key}"))
                        .w_full()
                        .p_3()
                        .rounded_lg()
                        .cursor_pointer()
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
                        .on_click(move |_, _, cx| {
                            st_p.update(cx, |s, cx| s.apply_starter_preset(key, cx));
                        })
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(if selected {
                                    palette.accent
                                } else {
                                    palette.text_primary
                                })
                                .child(title),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette.text_secondary)
                                .child(desc),
                        ),
                );
            }
            row.into_any_element()
        }
        1 => {
            let mut grid = div().w_full().flex().flex_wrap().gap_2();
            for &kind in ThemeKind::ALL {
                if kind == ThemeKind::Custom {
                    continue;
                }
                let p = ThemePalette::from_kind(kind);
                let selected = active_theme == kind;
                let st_t = state.clone();
                grid = grid.child(
                    div()
                        .id(format!("wiz-theme-{}", kind.as_str()))
                        .w(px(140.))
                        .p_2()
                        .rounded_lg()
                        .cursor_pointer()
                        .bg(p.bg_window)
                        .border_1()
                        .border_color(if selected { palette.accent } else { p.border })
                        .on_click(move |_, _, cx| {
                            st_t.update(cx, |s, cx| {
                                s.draft.theme = kind;
                                cx.notify();
                            });
                        })
                        .child(
                            div()
                                .w_full()
                                .h(px(28.))
                                .rounded_sm()
                                .bg(p.bg_surface)
                                .border_1()
                                .border_color(p.border)
                                .flex()
                                .items_center()
                                .justify_between()
                                .px_2()
                                .child(div().w(px(12.)).h(px(6.)).rounded_full().bg(p.accent))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(p.text_primary)
                                        .child("ক"),
                                ),
                        )
                        .child(
                            div()
                                .pt_1p5()
                                .text_xs()
                                .font_weight(if selected {
                                    gpui::FontWeight::SEMIBOLD
                                } else {
                                    gpui::FontWeight::NORMAL
                                })
                                .text_color(p.text_primary)
                                .child(kind.label()),
                        ),
                );
            }
            let st_fonts = state.clone();
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap_3()
                .child(grid)
                .when(font_missing > 0, |d| {
                    d.child(
                        div()
                            .w_full()
                            .p_2p5()
                            .rounded_md()
                            .bg(palette.bg_elevated)
                            .border_1()
                            .border_color(palette.border)
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(div().text_xs().text_color(palette.text_secondary).child(
                                format!(
                                    "{font_missing} recommended Bengali/Syloti font(s) missing."
                                ),
                            ))
                            .child(action_button(
                                "wiz-install-fonts",
                                "Install Fonts",
                                true,
                                palette,
                                move |_, _, cx| {
                                    st_fonts.update(cx, |s, cx| s.install_or_repair_all_fonts(cx));
                                },
                            )),
                    )
                })
                .into_any_element()
        }
        _ => {
            let mut eng = Engine::new();
            eng.apply_config(&state.read(cx).draft);
            let sample = "amar sonar bangla ";
            let mut preview = String::new();
            for ch in sample.chars() {
                let code = if ch == ' ' {
                    KeyCode::Space
                } else {
                    KeyCode::Char
                };
                preview.push_str(
                    &eng.process_key(KeyEvent {
                        code,
                        ascii: ch as u8,
                        modifiers: Modifiers::empty(),
                        is_press: true,
                    })
                    .commit,
                );
            }
            preview.push_str(&eng.commit_preedit().commit);
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .w_full()
                        .p_4()
                        .rounded_lg()
                        .bg(palette.bg_input)
                        .border_1()
                        .border_color(palette.border)
                        .flex()
                        .flex_col()
                        .gap_1p5()
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette.text_secondary)
                                .child("amar sonar bangla  →"),
                        )
                        .child(
                            div()
                                .text_lg()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(palette.accent)
                                .child(preview),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .p_3()
                        .rounded_md()
                        .bg(palette.bg_elevated)
                        .text_xs()
                        .text_color(palette.text_primary)
                        .child(if is_bn {
                            format!("যেকোনো অ্যাপে {mode_hk} চেপে বাংলা/English বদলান, আর F7 চেপে ভয়েস টাইপিং চালু করুন।")
                        } else {
                            format!("Press {mode_hk} in any app to switch বাংলা/English, and press F7 for offline Voice Typing.")
                        }),
                )
                .into_any_element()
        }
    };

    let skip_cb = on_finish.clone();
    let done_cb = on_finish;
    let back_cb = on_step.clone();
    let next_cb = on_step;

    div()
        .id("welcome-wizard-backdrop")
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .bg(gpui::rgba(0x00000099))
        .flex()
        .items_center()
        .justify_center()
        .p_4()
        .child(
            div()
                .id("welcome-wizard-card")
                .w_full()
                .max_w(px(510.))
                .rounded_xl()
                .bg(palette.bg_surface)
                .border_1()
                .border_color(palette.border_strong)
                .p_5()
                .flex()
                .flex_col()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2p5()
                                .child(shadhin_svg_logo(28.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .text_base()
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(palette.text_primary)
                                                .child(if is_bn {
                                                    "স্বাধীনে স্বাগতম"
                                                } else {
                                                    "Welcome to Shadhin"
                                                }),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(palette.text_secondary)
                                                .child(if is_bn {
                                                    "৩০ সেকেন্ডে আপনার পছন্দের সেটআপ নিন।"
                                                } else {
                                                    "Quick 30-second setup — 100% offline."
                                                }),
                                        ),
                                ),
                        )
                        .child(action_button(
                            "wiz-skip",
                            if is_bn {
                                "এড়িয়ে যান"
                            } else {
                                "Skip"
                            },
                            false,
                            palette,
                            move |_, win, cx| skip_cb(win, cx),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_4()
                        .pb_2()
                        .border_b_1()
                        .border_color(palette.border)
                        .child(step_dot(0, if is_bn { "স্টাইল" } else { "Style" }))
                        .child(step_dot(
                            1,
                            if is_bn {
                                "থিম ও ফন্ট"
                            } else {
                                "Theme"
                            },
                        ))
                        .child(step_dot(
                            2,
                            if is_bn {
                                "প্রস্তুত!"
                            } else {
                                "Ready"
                            },
                        )),
                )
                .child(body)
                .child(
                    div()
                        .w_full()
                        .pt_2()
                        .border_t_1()
                        .border_color(palette.border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(div().when(step > 0, |d| {
                            d.child(action_button(
                                "wiz-back",
                                if is_bn { "পিছনে" } else { "Back" },
                                false,
                                palette,
                                move |_, win, cx| back_cb(step.saturating_sub(1), win, cx),
                            ))
                        }))
                        .child(if step < 2 {
                            action_button(
                                "wiz-next",
                                if is_bn {
                                    "পরবর্তী"
                                } else {
                                    "Continue"
                                },
                                true,
                                palette,
                                move |_, win, cx| next_cb(step.saturating_add(1), win, cx),
                            )
                        } else {
                            action_button(
                                "wiz-done",
                                if is_bn {
                                    "টাইপিং শুরু করুন"
                                } else {
                                    "Start Typing"
                                },
                                true,
                                palette,
                                move |_, win, cx| done_cb(win, cx),
                            )
                        }),
                ),
        )
        .into_any_element()
}

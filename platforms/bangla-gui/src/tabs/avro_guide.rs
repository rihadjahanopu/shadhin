//! Modern interactive Avro Phonetic Learning Studio (`SettingsTab::AvroGuide`).
//!
//! Renders strictly from `bangla-core` single-source-of-truth catalogs (`STARTER_WORDS`,
//! `CASE_CONTRASTS`, `VOWEL_GUIDE`, `CONSONANT_GROUPS`, `SPECIAL_SIGNS`, `CONTEXT_RULES`,
//! `MISTAKE_TRICKS`, `PRACTICE_DRILLS`, `builtin_shortcuts()`, `productive_suffixes()`,
//! and all `238` entries in `CONJUNCT_CATALOG`) with zero startup overhead and 100% offline execution.

use bangla_core::{
    CASE_CONTRASTS, CONJUNCT_CATALOG, CONSONANT_GROUPS, CONTEXT_RULES, ConjunctEntry, Engine,
    KeyCode, KeyEvent, LayoutKind, MISTAKE_TRICKS, Modifiers, PRACTICE_DRILLS, SPECIAL_SIGNS,
    STARTER_WORDS, UiLanguage, VOWEL_GUIDE, builtin_shortcuts, current_unix_secs,
    expand_snippet_placeholders, fold_bengali_key, productive_suffixes,
};
use gpui::{AnyElement, ClipboardItem, Entity, SharedString, Window, div, prelude::*, px};

use crate::app_state::AppState;
use crate::text_field::{TextField, render_text_field};
use crate::ui_widgets::{action_button, pill_chip, section_card};
use bangla_gui_support::theme::ThemePalette;

const INITIAL_CONJUNCT_LIMIT: usize = 48;
const CONJUNCT_LOAD_STEP: usize = 60;

/// Active sub-view inside the Avro Phonetic Learning Studio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AvroGuideSubTab {
    #[default]
    QuickStart,
    Keys,
    Rules,
    Conjuncts,
}

/// Filter category pills for the full 238-conjunct browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConjunctFilter {
    #[default]
    All,
    Phala,
    Reph,
    Special,
    Triple,
    Rare,
}

impl ConjunctFilter {
    pub const ALL: &'static [Self] = &[
        Self::All,
        Self::Phala,
        Self::Reph,
        Self::Special,
        Self::Triple,
        Self::Rare,
    ];

    pub fn label(self, bn: bool) -> &'static str {
        match (self, bn) {
            (Self::All, false) => "All",
            (Self::All, true) => "সব",
            (Self::Phala, false) => "Phala (্য/্র/্ব)",
            (Self::Phala, true) => "ফলা (্য/্র/্ব)",
            (Self::Reph, false) => "Reph (র্)",
            (Self::Reph, true) => "রেফ (র্)",
            (Self::Special, false) => "ক্ষ / জ্ঞ / ঞ্জ",
            (Self::Special, true) => "ক্ষ / জ্ঞ / ঞ্জ",
            (Self::Triple, false) => "Triple (3+)",
            (Self::Triple, true) => "তিন+ অক্ষর",
            (Self::Rare, false) => "Nukta / Rare",
            (Self::Rare, true) => "বিরল / বিশেষ",
        }
    }
}

/// Classifies a conjunct entry deterministically for category filtering.
pub fn matches_conjunct_filter(entry: &ConjunctEntry, filter: ConjunctFilter) -> bool {
    let g = entry.glyph;
    let b = entry.breakdown;
    let plus_count = b.chars().filter(|&c| c == '+').count();
    match filter {
        ConjunctFilter::All => true,
        ConjunctFilter::Phala => {
            b.contains("ফলা")
                || g.contains("\u{09CD}য")
                || g.contains("\u{09CD}র")
                || g.contains("\u{09CD}ব")
        }
        ConjunctFilter::Reph => b.contains("রেফ") || g.starts_with("র\u{09CD}"),
        ConjunctFilter::Special => {
            g.contains("ক্ষ")
                || g.contains("জ্ঞ")
                || g.starts_with('ঞ')
                || g.starts_with('ঙ')
                || g.starts_with('হ')
        }
        ConjunctFilter::Triple => plus_count >= 2,
        ConjunctFilter::Rare => {
            entry.phonetic.contains(",,")
                || entry.phonetic.contains('`')
                || g.contains('\u{200D}')
                || entry.phonetic.contains('Z')
                || entry.phonetic.contains("Sh")
        }
    }
}

pub struct AvroGuideFields<'a> {
    pub search: &'a Entity<TextField>,
    pub playground: &'a Entity<TextField>,
    pub subtab: AvroGuideSubTab,
    pub conjunct_filter: ConjunctFilter,
    pub conjunct_limit: usize,
}

pub struct AvroGuideCallbacks<FSub, FCat, FLim> {
    pub on_subtab: FSub,
    pub on_conjunct_filter: FCat,
    pub on_conjunct_limit: FLim,
}

fn contains_ci(haystack: &str, needle: &str) -> bool {
    needle.is_empty() || haystack.contains(needle) || haystack.to_ascii_lowercase().contains(needle)
}

fn evaluate_try_it(state: &AppState, roman: &str) -> (String, String, Vec<String>) {
    let mut engine = Engine::with_dict(state.cached_dict.clone(), Default::default());
    engine.apply_config(&state.draft);
    engine.set_layout(LayoutKind::Phonetic);
    let mut committed = String::new();
    let mut cands = Vec::new();
    for ch in roman.chars() {
        let act = if ch == ' ' {
            engine.process_key(KeyEvent {
                code: KeyCode::Space,
                ascii: b' ',
                modifiers: Modifiers::empty(),
                is_press: true,
            })
        } else if ch.is_ascii() {
            engine.process_key(KeyEvent {
                code: KeyCode::Char,
                ascii: ch as u8,
                modifiers: Modifiers::empty(),
                is_press: true,
            })
        } else {
            continue;
        };
        if !act.commit.is_empty() {
            committed.push_str(&act.commit);
        }
        cands = act.candidates;
    }
    let preedit = engine.preedit().to_owned();
    (
        fold_bengali_key(&committed).into_owned(),
        fold_bengali_key(&preedit).into_owned(),
        cands,
    )
}

fn count_matches(query: &str) -> (usize, usize, usize, usize) {
    let q = query.trim().to_ascii_lowercase();
    let starter = STARTER_WORDS
        .iter()
        .filter(|e| {
            contains_ci(e.roman, &q)
                || contains_ci(e.output_bn, &q)
                || contains_ci(e.note_en, &q)
                || contains_ci(e.note_bn, &q)
        })
        .count()
        + CASE_CONTRASTS
            .iter()
            .filter(|e| {
                contains_ci(e.keys, &q)
                    || contains_ci(e.output, &q)
                    || contains_ci(e.sample_roman, &q)
                    || contains_ci(e.hint_en, &q)
                    || contains_ci(e.hint_bn, &q)
            })
            .count()
        + MISTAKE_TRICKS
            .iter()
            .filter(|e| {
                contains_ci(e.trap_roman, &q)
                    || contains_ci(e.trick_roman, &q)
                    || contains_ci(e.result_bn, &q)
                    || contains_ci(e.goal_en, &q)
                    || contains_ci(e.goal_bn, &q)
            })
            .count()
        + PRACTICE_DRILLS
            .iter()
            .filter(|e| {
                contains_ci(e.roman, &q)
                    || contains_ci(e.expected_bn, &q)
                    || contains_ci(e.skill_en, &q)
                    || contains_ci(e.skill_bn, &q)
            })
            .count();

    let keys = VOWEL_GUIDE
        .iter()
        .filter(|v| {
            contains_ci(v.keys, &q)
                || contains_ci(v.independent, &q)
                || contains_ci(v.kar, &q)
                || contains_ci(v.example_roman, &q)
                || contains_ci(v.example_bn, &q)
        })
        .count()
        + CONSONANT_GROUPS
            .iter()
            .map(|g| {
                g.items
                    .iter()
                    .filter(|c| {
                        contains_ci(c.keys, &q)
                            || contains_ci(c.output, &q)
                            || contains_ci(c.sample_roman, &q)
                    })
                    .count()
            })
            .sum::<usize>()
        + SPECIAL_SIGNS
            .iter()
            .filter(|s| {
                contains_ci(s.keys, &q)
                    || contains_ci(s.output, &q)
                    || contains_ci(s.label_en, &q)
                    || contains_ci(s.label_bn, &q)
                    || contains_ci(s.sample_roman, &q)
            })
            .count();

    let rules = CONTEXT_RULES
        .iter()
        .filter(|r| {
            contains_ci(r.pattern, &q)
                || contains_ci(r.title_en, &q)
                || contains_ci(r.title_bn, &q)
                || contains_ci(r.summary_en, &q)
                || contains_ci(r.summary_bn, &q)
                || r.examples
                    .iter()
                    .any(|(a, b)| contains_ci(a, &q) || contains_ci(b, &q))
        })
        .count()
        + builtin_shortcuts()
            .iter()
            .filter(|(k, vals)| contains_ci(k, &q) || vals.iter().any(|v| contains_ci(v, &q)))
            .count()
        + productive_suffixes()
            .iter()
            .filter(|(r, b)| contains_ci(r, &q) || contains_ci(b, &q))
            .count();

    let conjuncts = CONJUNCT_CATALOG
        .iter()
        .filter(|c| {
            contains_ci(c.glyph, &q)
                || contains_ci(c.breakdown, &q)
                || contains_ci(c.phonetic, &q)
                || contains_ci(c.example_bn, &q)
                || contains_ci(c.keywords, &q)
        })
        .count();

    (starter, keys, rules, conjuncts)
}

fn load_into_try_it(
    playground: &Entity<TextField>,
    state: &Entity<AppState>,
    roman: &'static str,
    note_bn: Option<&'static str>,
    cx: &mut gpui::App,
) {
    playground.update(cx, |tf, cx| tf.set_text(roman, cx));
    if let Some(glyph) = note_bn {
        cx.write_to_clipboard(ClipboardItem::new_string(glyph.to_owned()));
        state.update(cx, |s, cx| {
            s.status_message = Some(format!("Loaded `{roman}` · copied `{glyph}`."));
            cx.notify();
        });
    } else {
        state.update(cx, |s, cx| {
            s.status_message = Some(format!("Loaded `{roman}` into Live Try-It Bar."));
            cx.notify();
        });
    }
}

pub fn render_avro_guide_tab<FSub, FCat, FLim>(
    state: &Entity<AppState>,
    fields: AvroGuideFields<'_>,
    callbacks: AvroGuideCallbacks<FSub, FCat, FLim>,
    palette: &ThemePalette,
    window: &Window,
    cx: &gpui::App,
) -> AnyElement
where
    FSub: Fn(AvroGuideSubTab, &mut gpui::App) + Clone + 'static,
    FCat: Fn(ConjunctFilter, &mut gpui::App) + Clone + 'static,
    FLim: Fn(usize, &mut gpui::App) + Clone + 'static,
{
    let st = state.read(cx);
    let bn = st.draft.ui_language == UiLanguage::Bengali;
    let ui_font: SharedString = st.draft.ui_font.clone().into();
    let query = fields.search.read(cx).text().trim().to_ascii_lowercase();
    let try_roman = fields.playground.read(cx).text().to_owned();
    let (committed, preedit, cands) = evaluate_try_it(st, &try_roman);
    let combined_out = fold_bengali_key(&format!("{committed}{preedit}")).into_owned();
    let (c_quick, c_keys, c_rules, c_conj) = count_matches(&query);

    let header_card = div()
        .w_full()
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .rounded_xl()
        .bg(palette.bg_surface)
        .border_1()
        .border_color(palette.border_strong)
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
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .child(
                            div()
                                .text_base()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(palette.text_primary)
                                .font_family(ui_font.clone())
                                .child(if bn {
                                    "অভ্র ফোনেটিক লার্নিং স্টুডিও"
                                } else {
                                    "Avro Phonetic Learning Studio"
                                }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette.text_secondary)
                                .font_family(ui_font.clone())
                                .child(if bn {
                                    "যেকোনো কি, নিয়ম, শর্টকাট বা যুক্তবর্ণে ক্লিক করে সাথে সাথে নিচের প্র্যাকটিস বারে পরীক্ষা করুন।"
                                } else {
                                    "Click any keycap, rule, shortcut, or conjunct to try it live and copy instantly."
                                }),
                        ),
                )
                .child(
                    div()
                        .px_2p5()
                        .py_1()
                        .rounded_full()
                        .bg(palette.accent_soft)
                        .border_1()
                        .border_color(palette.accent)
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(palette.accent)
                        .child(if bn {
                            "১০০% অফলাইন · ২৩৮ যুক্তবর্ণ"
                        } else {
                            "100% Offline · 238 Conjuncts"
                        }),
                ),
        )
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div().flex_1().min_w_0().child(render_text_field(
                        fields.search,
                        "avro-guide-search",
                        palette,
                        window,
                        cx,
                    )),
                )
                .when(!query.is_empty(), |d| {
                    let s_clr = fields.search.clone();
                    d.child(action_button(
                        "avro-guide-clear-search",
                        if bn { "মুছুন" } else { "Clear" },
                        false,
                        palette,
                        move |_, _, cx| s_clr.update(cx, |tf, cx| tf.clear(cx)),
                    ))
                }),
        );

    let pg_copy = fields.playground.clone();
    let st_copy = state.clone();
    let out_for_copy = combined_out.clone();
    let pg_reset = fields.playground.clone();
    let pg_clear = fields.playground.clone();
    let try_bar = div()
        .w_full()
        .flex()
        .flex_col()
        .gap_2()
        .p_3p5()
        .rounded_lg()
        .bg(palette.bg_surface)
        .border_1()
        .border_color(palette.border)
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
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(palette.accent)
                        .font_family(ui_font.clone())
                        .child(if bn {
                            "লাইভ ট্রাই-ইট প্র্যাকটিস বার"
                        } else {
                            "Live Try-It Bar (Real bangla-core Output)"
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(action_button(
                            "avro-try-copy",
                            if bn {
                                "বাংলা কপি"
                            } else {
                                "Copy BN"
                            },
                            true,
                            palette,
                            move |_, _, cx| {
                                if !out_for_copy.is_empty() {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        out_for_copy.clone(),
                                    ));
                                    st_copy.update(cx, |s, cx| {
                                        s.status_message =
                                            Some(format!("Copied `{out_for_copy}`."));
                                        cx.notify();
                                    });
                                }
                            },
                        ))
                        .child(action_button(
                            "avro-try-demo",
                            if bn { "ডেমো" } else { "Demo" },
                            false,
                            palette,
                            move |_, _, cx| {
                                pg_reset.update(cx, |tf, cx| tf.set_text("amar sOnar bangla.", cx));
                            },
                        ))
                        .child(action_button(
                            "avro-try-clear",
                            if bn {
                                "খালি করুন"
                            } else {
                                "Clear"
                            },
                            false,
                            palette,
                            move |_, _, cx| pg_clear.update(cx, |tf, cx| tf.clear(cx)),
                        )),
                ),
        )
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_3()
                .child(div().flex_1().min_w(px(220.)).child(render_text_field(
                    fields.playground,
                    "avro-guide-try-input",
                    palette,
                    window,
                    cx,
                )))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(220.))
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .bg(palette.bg_input)
                        .border_1()
                        .border_color(palette.accent)
                        .text_base()
                        .font_weight(gpui::FontWeight::BOLD)
                        .font_family(ui_font.clone())
                        .text_color(palette.text_primary)
                        .child(if combined_out.is_empty() {
                            if bn {
                                "বাংলা আউটপুট এখানে দেখাবে..."
                            } else {
                                "Bengali output appears here..."
                            }
                            .to_owned()
                        } else {
                            combined_out.clone()
                        }),
                ),
        )
        .when(!cands.is_empty(), |d| {
            let mut row = div().w_full().flex().flex_wrap().items_center().gap_1p5();
            row = row.child(
                div()
                    .text_xs()
                    .text_color(palette.text_secondary)
                    .child(if bn {
                        "সাজেশন:"
                    } else {
                        "Suggestions:"
                    }),
            );
            for (idx, cand) in cands.iter().take(6).enumerate() {
                row = row.child(
                    div()
                        .px_2()
                        .py_0p5()
                        .rounded_full()
                        .bg(if idx == 0 {
                            palette.accent_soft
                        } else {
                            palette.bg_elevated
                        })
                        .border_1()
                        .border_color(if idx == 0 {
                            palette.accent
                        } else {
                            palette.border
                        })
                        .text_xs()
                        .font_family(ui_font.clone())
                        .text_color(if idx == 0 {
                            palette.accent
                        } else {
                            palette.text_primary
                        })
                        .child(format!("{}. {cand}", idx + 1)),
                );
            }
            d.child(row)
        });

    let tab_specs = [
        (
            AvroGuideSubTab::QuickStart,
            if bn {
                if query.is_empty() {
                    "শুরু ও ড্রিল".to_owned()
                } else {
                    format!("শুরু ({c_quick})")
                }
            } else if query.is_empty() {
                "Quick Start & Drills".to_owned()
            } else {
                format!("Quick Start ({c_quick})")
            },
        ),
        (
            AvroGuideSubTab::Keys,
            if bn {
                if query.is_empty() {
                    "স্বর, ব্যঞ্জন ও চিহ্ন".to_owned()
                } else {
                    format!("বর্ণ ({c_keys})")
                }
            } else if query.is_empty() {
                "Keys & Letters".to_owned()
            } else {
                format!("Keys ({c_keys})")
            },
        ),
        (
            AvroGuideSubTab::Rules,
            if bn {
                if query.is_empty() {
                    "নিয়ম, শর্টকাট ও সাফিক্স".to_owned()
                } else {
                    format!("নিয়ম ({c_rules})")
                }
            } else if query.is_empty() {
                "Rules & Shortcuts".to_owned()
            } else {
                format!("Rules ({c_rules})")
            },
        ),
        (
            AvroGuideSubTab::Conjuncts,
            if bn {
                format!("যুক্তবর্ণ ({c_conj})")
            } else {
                format!("Conjuncts ({c_conj})")
            },
        ),
    ];
    let mut subtab_row = div().w_full().flex().flex_wrap().gap_2();
    for (idx, (tab_id, label)) in tab_specs.into_iter().enumerate() {
        let on_sub = callbacks.on_subtab.clone();
        subtab_row = subtab_row.child(pill_chip(
            format!("avro-subtab-{idx}"),
            label,
            fields.subtab == tab_id,
            palette,
            move |_, _, cx| on_sub(tab_id, cx),
        ));
    }

    let body = match fields.subtab {
        AvroGuideSubTab::QuickStart => render_quick_start(
            state,
            &pg_copy,
            &query,
            &combined_out,
            bn,
            &ui_font,
            palette,
        ),
        AvroGuideSubTab::Keys => render_keys_view(state, &pg_copy, &query, bn, &ui_font, palette),
        AvroGuideSubTab::Rules => render_rules_view(state, &pg_copy, &query, bn, &ui_font, palette),
        AvroGuideSubTab::Conjuncts => render_conjuncts_view(
            state,
            &pg_copy,
            &query,
            fields.conjunct_filter,
            fields.conjunct_limit,
            callbacks.on_conjunct_filter,
            callbacks.on_conjunct_limit,
            bn,
            &ui_font,
            palette,
        ),
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap_4()
        .child(header_card)
        .child(try_bar)
        .child(subtab_row)
        .child(body)
        .into_any_element()
}

fn render_quick_start(
    state: &Entity<AppState>,
    playground: &Entity<TextField>,
    query: &str,
    live_out: &str,
    bn: bool,
    ui_font: &SharedString,
    palette: &ThemePalette,
) -> AnyElement {
    let mut starters_grid = div().w_full().flex().flex_wrap().gap_2();
    for (idx, item) in STARTER_WORDS
        .iter()
        .filter(|e| {
            contains_ci(e.roman, query)
                || contains_ci(e.output_bn, query)
                || contains_ci(e.note_en, query)
                || contains_ci(e.note_bn, query)
        })
        .enumerate()
    {
        let pg = playground.clone();
        let st = state.clone();
        starters_grid = starters_grid.child(
            div()
                .id(format!("avro-start-{idx}"))
                .min_w(px(195.))
                .flex_1()
                .p_3()
                .rounded_lg()
                .bg(palette.bg_elevated)
                .border_1()
                .border_color(palette.border)
                .cursor_pointer()
                .hover(|s| s.border_color(palette.border_strong))
                .on_click(move |_, _, cx| load_into_try_it(&pg, &st, item.roman, None, cx))
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(palette.accent)
                        .child(item.roman),
                )
                .child(
                    div()
                        .text_base()
                        .font_weight(gpui::FontWeight::BOLD)
                        .font_family(ui_font.clone())
                        .text_color(palette.text_primary)
                        .child(item.output_bn),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family(ui_font.clone())
                        .text_color(palette.text_secondary)
                        .child(if bn { item.note_bn } else { item.note_en }),
                ),
        );
    }

    let mut contrast_grid = div().w_full().flex().flex_wrap().gap_2();
    for (idx, item) in CASE_CONTRASTS
        .iter()
        .filter(|e| {
            contains_ci(e.keys, query)
                || contains_ci(e.output, query)
                || contains_ci(e.sample_roman, query)
                || contains_ci(e.hint_en, query)
                || contains_ci(e.hint_bn, query)
        })
        .enumerate()
    {
        let pg = playground.clone();
        let st = state.clone();
        contrast_grid = contrast_grid.child(
            div()
                .id(format!("avro-case-{idx}"))
                .w(px(210.))
                .p_2p5()
                .rounded_lg()
                .bg(palette.bg_elevated)
                .border_1()
                .border_color(palette.border)
                .cursor_pointer()
                .hover(|s| s.border_color(palette.border_strong))
                .on_click(move |_, _, cx| load_into_try_it(&pg, &st, item.sample_roman, None, cx))
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .px_2()
                                .py_0p5()
                                .rounded_md()
                                .bg(palette.bg_keycap)
                                .border_1()
                                .border_color(palette.border_strong)
                                .text_xs()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(palette.accent)
                                .child(item.keys),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::BOLD)
                                .font_family(ui_font.clone())
                                .text_color(palette.text_primary)
                                .child(item.output),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family(ui_font.clone())
                        .text_color(palette.text_secondary)
                        .child(if bn { item.hint_bn } else { item.hint_en }),
                ),
        );
    }

    let mut tricks_grid = div().w_full().flex().flex_wrap().gap_2();
    for (idx, item) in MISTAKE_TRICKS
        .iter()
        .filter(|e| {
            contains_ci(e.trap_roman, query)
                || contains_ci(e.trick_roman, query)
                || contains_ci(e.result_bn, query)
                || contains_ci(e.goal_en, query)
                || contains_ci(e.goal_bn, query)
        })
        .enumerate()
    {
        let pg = playground.clone();
        let st = state.clone();
        tricks_grid = tricks_grid.child(
            div()
                .id(format!("avro-trick-{idx}"))
                .min_w(px(260.))
                .flex_1()
                .p_2p5()
                .rounded_lg()
                .bg(palette.bg_elevated)
                .border_1()
                .border_color(palette.border)
                .cursor_pointer()
                .hover(|s| s.border_color(palette.border_strong))
                .on_click(move |_, _, cx| load_into_try_it(&pg, &st, item.trick_roman, None, cx))
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .font_family(ui_font.clone())
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(palette.text_primary)
                        .child(if bn { item.goal_bn } else { item.goal_en }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .child(
                            div()
                                .text_color(palette.text_secondary)
                                .child(format!("✗ {}", item.trap_roman)),
                        )
                        .child(
                            div()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(palette.accent)
                                .child(format!("✓ {} → {}", item.trick_roman, item.result_bn)),
                        ),
                ),
        );
    }

    let mut drills_list = div().w_full().flex().flex_col().gap_2();
    let norm_live = fold_bengali_key(live_out.trim()).into_owned();
    for (idx, drill) in PRACTICE_DRILLS
        .iter()
        .filter(|e| {
            contains_ci(e.roman, query)
                || contains_ci(e.expected_bn, query)
                || contains_ci(e.skill_en, query)
                || contains_ci(e.skill_bn, query)
        })
        .enumerate()
    {
        let matched = !norm_live.is_empty() && norm_live == drill.expected_bn;
        let pg = playground.clone();
        let st = state.clone();
        drills_list = drills_list.child(
            div()
                .w_full()
                .p_2p5()
                .rounded_lg()
                .bg(if matched {
                    palette.accent_soft
                } else {
                    palette.bg_elevated
                })
                .border_1()
                .border_color(if matched {
                    palette.success
                } else {
                    palette.border
                })
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .flex_1()
                        .min_w(px(220.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded_sm()
                                        .bg(palette.bg_keycap)
                                        .text_xs()
                                        .text_color(palette.accent)
                                        .child(if bn { drill.level_bn } else { drill.level_en }),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(palette.text_primary)
                                        .child(drill.roman),
                                )
                                .when(matched, |d| {
                                    d.child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(palette.success)
                                            .child(if bn {
                                                "✅ মিলেছে!"
                                            } else {
                                                "✅ Matched!"
                                            }),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_family(ui_font.clone())
                                .text_color(palette.text_secondary)
                                .child(format!(
                                    "{} · {}",
                                    drill.expected_bn,
                                    if bn { drill.skill_bn } else { drill.skill_en }
                                )),
                        ),
                )
                .child(action_button(
                    format!("avro-drill-{idx}"),
                    if bn { "লোড করুন" } else { "Load" },
                    matched,
                    palette,
                    move |_, _, cx| load_into_try_it(&pg, &st, drill.roman, None, cx),
                )),
        );
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            section_card(
                if bn {
                    "প্রথম ৫টি শব্দ (ক্লিক করে দেখুন)"
                } else {
                    "Your First 5 Words (Click to Try)"
                },
                None,
                palette,
            )
            .child(starters_grid),
        )
        .child(
            section_card(
                if bn {
                    "বড় ও ছোট হাতের অক্ষরের পার্থক্য (১২টি জরুরি কি)"
                } else {
                    "Case-Sensitive Key Contrasts (12 Must-Know Pairs)"
                },
                Some(if bn {
                    "অন্যান্য বড় হাতের অক্ষর নিজে থেকেই ছোট হয়ে যায়।"
                } else {
                    "All other uppercase letters fold to lowercase automatically."
                }),
                palette,
            )
            .child(contrast_grid),
        )
        .child(
            section_card(
                if bn {
                    "সাধারণ ভুল বনাম স্মার্ট টিপস"
                } else {
                    "Common Mistake vs. Pro Trick"
                },
                None,
                palette,
            )
            .child(tricks_grid),
        )
        .child(
            section_card(
                if bn {
                    "প্র্যাকটিস ড্রিল (শুরু → মাস্টার)"
                } else {
                    "Interactive Practice Drills (Beginner → Master)"
                },
                Some(if bn {
                    "ড্রিল লোড করুন অথবা নিজে ট্রাই-ইট বারে লিখে সবুজ ✅ দেখুন।"
                } else {
                    "Type any drill into the Live Try-It Bar (or click Load) to trigger the green match badge."
                }),
                palette,
            )
            .child(drills_list),
        )
        .into_any_element()
}

fn render_keys_view(
    state: &Entity<AppState>,
    playground: &Entity<TextField>,
    query: &str,
    bn: bool,
    ui_font: &SharedString,
    palette: &ThemePalette,
) -> AnyElement {
    let mut vowels_grid = div().w_full().flex().flex_wrap().gap_2();
    for (idx, v) in VOWEL_GUIDE
        .iter()
        .filter(|v| {
            contains_ci(v.keys, query)
                || contains_ci(v.independent, query)
                || contains_ci(v.kar, query)
                || contains_ci(v.example_roman, query)
                || contains_ci(v.example_bn, query)
        })
        .enumerate()
    {
        let pg = playground.clone();
        let st = state.clone();
        vowels_grid = vowels_grid.child(
            div()
                .id(format!("avro-vowel-{idx}"))
                .w(px(164.))
                .p_2p5()
                .rounded_lg()
                .bg(palette.bg_elevated)
                .border_1()
                .border_color(palette.border)
                .cursor_pointer()
                .hover(|s| s.border_color(palette.border_strong))
                .on_click(move |_, _, cx| {
                    load_into_try_it(&pg, &st, v.example_roman, Some(v.independent), cx)
                })
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .px_2()
                                .py_0p5()
                                .rounded_md()
                                .bg(palette.bg_keycap)
                                .text_xs()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(palette.accent)
                                .child(v.keys),
                        )
                        .child(
                            div()
                                .text_lg()
                                .font_weight(gpui::FontWeight::BOLD)
                                .font_family(ui_font.clone())
                                .text_color(palette.text_primary)
                                .child(format!("{} / {}", v.independent, v.kar)),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family(ui_font.clone())
                        .text_color(palette.text_secondary)
                        .child(format!(
                            "{} → {} ({})",
                            v.example_roman, v.example_bn, v.forced_kar
                        )),
                ),
        );
    }

    let mut out = div().w_full().flex().flex_col().gap_4().child(
        section_card(
            if bn {
                "স্বরবর্ণ ও কার (১১টি)"
            } else {
                "Vowels & Dependent Kars (11)"
            },
            Some(if bn {
                "ব্যাকটিক (`) দিয়ে যেকোনো জায়গায় জোর করে কার বসানো যায়।"
            } else {
                "Append backtick (`) to force the dependent kar form anywhere."
            }),
            palette,
        )
        .child(vowels_grid),
    );

    let mut cons_card = section_card(
        if bn {
            "ব্যঞ্জনবর্ণ কি-ম্যাপ (৭টি গ্রুপ)"
        } else {
            "Complete Consonant Grid (7 Groups)"
        },
        Some(if bn {
            "যেকোনো কি-ক্যাপে ক্লিক করলে উদাহরণ ট্রাই-ইট বারে বসবে এবং অক্ষর কপি হবে।"
        } else {
            "Click any keycap to load its example into the Try-It Bar and copy the glyph."
        }),
        palette,
    );
    let mut has_cons = false;
    for (g_idx, grp) in CONSONANT_GROUPS.iter().enumerate() {
        let matched: Vec<_> = grp
            .items
            .iter()
            .filter(|c| {
                contains_ci(c.keys, query)
                    || contains_ci(c.output, query)
                    || contains_ci(c.sample_roman, query)
            })
            .collect();
        if matched.is_empty() {
            continue;
        }
        has_cons = true;
        let mut row = div().w_full().flex().flex_wrap().gap_1p5();
        for (c_idx, item) in matched.into_iter().enumerate() {
            let pg = playground.clone();
            let st = state.clone();
            row = row.child(
                div()
                    .id(format!("avro-cons-{g_idx}-{c_idx}"))
                    .px_2p5()
                    .py_1p5()
                    .rounded_md()
                    .bg(palette.bg_keycap)
                    .border_1()
                    .border_color(palette.border)
                    .cursor_pointer()
                    .hover(|s| {
                        s.bg(palette.bg_keycap_hover)
                            .border_color(palette.border_strong)
                    })
                    .on_click(move |_, _, cx| {
                        load_into_try_it(&pg, &st, item.sample_roman, Some(item.output), cx)
                    })
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(palette.accent)
                            .child(item.keys),
                    )
                    .child(
                        div()
                            .text_base()
                            .font_weight(gpui::FontWeight::BOLD)
                            .font_family(ui_font.clone())
                            .text_color(palette.text_primary)
                            .child(item.output),
                    ),
            );
        }
        cons_card = cons_card.child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .font_family(ui_font.clone())
                        .text_color(palette.text_secondary)
                        .child(if bn { grp.title_bn } else { grp.title_en }),
                )
                .child(row),
        );
    }
    if has_cons {
        out = out.child(cons_card);
    }

    let mut signs_grid = div().w_full().flex().flex_wrap().gap_2();
    for (idx, item) in SPECIAL_SIGNS
        .iter()
        .filter(|s| {
            contains_ci(s.keys, query)
                || contains_ci(s.output, query)
                || contains_ci(s.label_en, query)
                || contains_ci(s.label_bn, query)
                || contains_ci(s.sample_roman, query)
        })
        .enumerate()
    {
        let pg = playground.clone();
        let st = state.clone();
        signs_grid = signs_grid.child(
            div()
                .id(format!("avro-sign-{idx}"))
                .w(px(210.))
                .p_2p5()
                .rounded_lg()
                .bg(palette.bg_elevated)
                .border_1()
                .border_color(palette.border)
                .cursor_pointer()
                .hover(|s| s.border_color(palette.border_strong))
                .on_click(move |_, _, cx| load_into_try_it(&pg, &st, item.sample_roman, None, cx))
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .px_1p5()
                                .py_0p5()
                                .rounded_sm()
                                .bg(palette.bg_keycap)
                                .text_xs()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(palette.accent)
                                .child(item.keys),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::BOLD)
                                .font_family(ui_font.clone())
                                .text_color(palette.text_primary)
                                .child(item.output),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family(ui_font.clone())
                        .text_color(palette.text_secondary)
                        .child(if bn { item.label_bn } else { item.label_en }),
                ),
        );
    }

    out.child(
        section_card(
            if bn {
                "বিশেষ চিহ্ন, সংখ্যা ও যতিচিহ্ন"
            } else {
                "Special Signs, Digits & Punctuation"
            },
            None,
            palette,
        )
        .child(signs_grid),
    )
    .into_any_element()
}

fn render_rules_view(
    state: &Entity<AppState>,
    playground: &Entity<TextField>,
    query: &str,
    bn: bool,
    ui_font: &SharedString,
    palette: &ThemePalette,
) -> AnyElement {
    let mut rules_grid = div().w_full().flex().flex_wrap().gap_2p5();
    for (r_idx, rule) in CONTEXT_RULES
        .iter()
        .filter(|r| {
            contains_ci(r.pattern, query)
                || contains_ci(r.title_en, query)
                || contains_ci(r.title_bn, query)
                || contains_ci(r.summary_en, query)
                || contains_ci(r.summary_bn, query)
                || r.examples
                    .iter()
                    .any(|(a, b)| contains_ci(a, query) || contains_ci(b, query))
        })
        .enumerate()
    {
        let mut ex_row = div().flex().flex_wrap().gap_1p5();
        for (e_idx, &(rom, out_bn)) in rule.examples.iter().enumerate() {
            let pg = playground.clone();
            let st = state.clone();
            ex_row = ex_row.child(pill_chip(
                format!("avro-rule-{r_idx}-{e_idx}"),
                format!("{rom} → {out_bn}"),
                false,
                palette,
                move |_, _, cx| load_into_try_it(&pg, &st, rom, Some(out_bn), cx),
            ));
        }
        rules_grid = rules_grid.child(
            div()
                .min_w(px(280.))
                .flex_1()
                .p_3()
                .rounded_lg()
                .bg(palette.bg_elevated)
                .border_1()
                .border_color(palette.border)
                .flex()
                .flex_col()
                .gap_1p5()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .px_2()
                                .py_0p5()
                                .rounded_md()
                                .bg(palette.accent_soft)
                                .text_xs()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(palette.accent)
                                .child(rule.pattern),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .font_family(ui_font.clone())
                                .text_color(palette.text_primary)
                                .child(if bn { rule.title_bn } else { rule.title_en }),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family(ui_font.clone())
                        .text_color(palette.text_secondary)
                        .child(if bn { rule.summary_bn } else { rule.summary_en }),
                )
                .child(ex_row),
        );
    }

    let mut sc_grid = div().w_full().flex().flex_wrap().gap_1p5();
    for (idx, &(rom, outs)) in builtin_shortcuts()
        .iter()
        .filter(|(k, vals)| contains_ci(k, query) || vals.iter().any(|v| contains_ci(v, query)))
        .enumerate()
    {
        let first_bn = outs.first().copied().unwrap_or("");
        let pg = playground.clone();
        let st = state.clone();
        sc_grid = sc_grid.child(pill_chip(
            format!("avro-sc-{idx}"),
            format!("{rom} → {first_bn}"),
            false,
            palette,
            move |_, _, cx| load_into_try_it(&pg, &st, rom, Some(first_bn), cx),
        ));
    }

    let mut suf_grid = div().w_full().flex().flex_wrap().gap_1p5();
    for &(rom, out_bn) in productive_suffixes()
        .iter()
        .filter(|(r, b)| contains_ci(r, query) || contains_ci(b, query))
    {
        suf_grid = suf_grid.child(
            div()
                .px_2()
                .py_0p5()
                .rounded_full()
                .bg(palette.bg_elevated)
                .border_1()
                .border_color(palette.border)
                .text_xs()
                .font_family(ui_font.clone())
                .text_color(palette.text_secondary)
                .child(format!("-{rom} → {out_bn}")),
        );
    }

    let now = current_unix_secs();
    let mut snip_grid = div().w_full().flex().flex_wrap().gap_2();
    for tok in ["{date}", "{date_bn}", "{time}", "{time_bn}", "{year}"] {
        let preview = expand_snippet_placeholders(tok, now);
        snip_grid = snip_grid.child(
            div()
                .px_2p5()
                .py_1()
                .rounded_md()
                .bg(palette.bg_elevated)
                .border_1()
                .border_color(palette.border)
                .text_xs()
                .font_family(ui_font.clone())
                .text_color(palette.text_primary)
                .child(format!("{tok}  →  {preview}")),
        );
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            section_card(
                if bn {
                    "৬টি সোনালি কনটেক্সটুয়াল নিয়ম"
                } else {
                    "6 Golden Contextual Rules"
                },
                None,
                palette,
            )
            .child(rules_grid),
        )
        .child(
            section_card(
                if bn {
                    "৩৮টি বিল্ট-ইন শর্টকাট (ক্লিক করে পরীক্ষা করুন)"
                } else {
                    "38 Built-In Irregular Shortcuts (Click to Try)"
                },
                None,
                palette,
            )
            .child(sc_grid),
        )
        .child(
            section_card(
                if bn {
                    "৫৮টি প্রোডাক্টিভ বাংলা সাফিক্স"
                } else {
                    "58 Productive Bengali Inflectional Suffixes"
                },
                None,
                palette,
            )
            .child(suf_grid),
        )
        .child(
            section_card(
                if bn {
                    "ডাইনামিক AutoCorrect স্নিপেট টোকেন (লোকাল টাইম)"
                } else {
                    "Dynamic AutoCorrect Snippet Placeholders (Local Time)"
                },
                None,
                palette,
            )
            .child(snip_grid),
        )
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn render_conjuncts_view<FCat, FLim>(
    state: &Entity<AppState>,
    playground: &Entity<TextField>,
    query: &str,
    filter: ConjunctFilter,
    limit: usize,
    on_filter: FCat,
    on_limit: FLim,
    bn: bool,
    ui_font: &SharedString,
    palette: &ThemePalette,
) -> AnyElement
where
    FCat: Fn(ConjunctFilter, &mut gpui::App) + Clone + 'static,
    FLim: Fn(usize, &mut gpui::App) + Clone + 'static,
{
    let mut filter_row = div().w_full().flex().flex_wrap().gap_1p5();
    for (idx, &cat) in ConjunctFilter::ALL.iter().enumerate() {
        let on_f = on_filter.clone();
        filter_row = filter_row.child(pill_chip(
            format!("avro-conj-cat-{idx}"),
            cat.label(bn),
            filter == cat,
            palette,
            move |_, _, cx| on_f(cat, cx),
        ));
    }

    let matched: Vec<&ConjunctEntry> = CONJUNCT_CATALOG
        .iter()
        .filter(|c| matches_conjunct_filter(c, filter))
        .filter(|c| {
            contains_ci(c.glyph, query)
                || contains_ci(c.breakdown, query)
                || contains_ci(c.phonetic, query)
                || contains_ci(c.example_bn, query)
                || contains_ci(c.keywords, query)
        })
        .collect();
    let total = matched.len();
    let shown = total.min(limit.max(INITIAL_CONJUNCT_LIMIT));

    let mut grid = div().w_full().flex().flex_wrap().gap_2();
    for (idx, entry) in matched.into_iter().take(shown).enumerate() {
        let glyph = entry.glyph;
        let first_roman = entry
            .phonetic
            .split('/')
            .next()
            .map(str::trim)
            .unwrap_or("");
        let st_copy = state.clone();
        let pg_try = playground.clone();
        let st_try = state.clone();
        grid = grid.child(
            div()
                .w(px(210.))
                .p_2p5()
                .rounded_lg()
                .bg(palette.bg_elevated)
                .border_1()
                .border_color(palette.border)
                .flex()
                .flex_col()
                .gap_1p5()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .id(format!("avro-cj-copy-{idx}"))
                                .px_2()
                                .py_0p5()
                                .rounded_md()
                                .bg(palette.bg_keycap)
                                .cursor_pointer()
                                .hover(|s| s.bg(palette.bg_keycap_hover))
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        glyph.to_owned(),
                                    ));
                                    st_copy.update(cx, |s, cx| {
                                        s.status_message =
                                            Some(format!("Copied conjunct `{glyph}`."));
                                        cx.notify();
                                    });
                                })
                                .text_xl()
                                .font_weight(gpui::FontWeight::BOLD)
                                .font_family(ui_font.clone())
                                .text_color(palette.text_primary)
                                .child(glyph),
                        )
                        .child(
                            div()
                                .id(format!("avro-cj-try-{idx}"))
                                .px_2()
                                .py_0p5()
                                .rounded_full()
                                .bg(palette.accent_soft)
                                .border_1()
                                .border_color(palette.accent)
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    load_into_try_it(&pg_try, &st_try, first_roman, None, cx)
                                })
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(palette.accent)
                                .child(if bn { "পরীক্ষা" } else { "Try" }),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family(ui_font.clone())
                        .text_color(palette.text_secondary)
                        .child(entry.breakdown),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(palette.accent)
                        .child(entry.phonetic),
                )
                .child(
                    div()
                        .text_xs()
                        .font_family(ui_font.clone())
                        .text_color(palette.text_secondary)
                        .child(entry.example_bn),
                ),
        );
    }

    let mut card = section_card(
        if bn {
            "সম্পূর্ণ যুক্তবর্ণ ব্রাউজার (২৩৮টি)"
        } else {
            "Complete Conjunct Browser (238 Entries)"
        },
        Some(if bn {
            "যুক্তবর্ণে ক্লিক করলে কপি হবে, আর 'পরীক্ষা' ক্লিক করলে লাইভ ট্রাই-ইট বারে লোড হবে।"
        } else {
            "Click a glyph to copy it, or click Try to load its phonetic sequence live."
        }),
        palette,
    )
    .child(filter_row)
    .child(
        div()
            .text_xs()
            .text_color(palette.text_secondary)
            .child(if bn {
                format!("দেখানো হচ্ছে {shown} / {total} টি যুক্তবর্ণ")
            } else {
                format!("Showing {shown} of {total} conjuncts")
            }),
    )
    .child(grid);

    if shown < total {
        let on_more = on_limit.clone();
        let next_lim = (shown + CONJUNCT_LOAD_STEP).min(total);
        let on_all = on_limit;
        card = card.child(
            div()
                .flex()
                .flex_wrap()
                .gap_2()
                .child(action_button(
                    "avro-cj-more",
                    if bn {
                        format!("আরো দেখান ({})", next_lim - shown)
                    } else {
                        format!("Load More (+{})", next_lim - shown)
                    },
                    false,
                    palette,
                    move |_, _, cx| on_more(next_lim, cx),
                ))
                .child(action_button(
                    "avro-cj-all",
                    if bn {
                        format!("সবগুলো দেখান ({total})")
                    } else {
                        format!("Show All ({total})")
                    },
                    true,
                    palette,
                    move |_, _, cx| on_all(total, cx),
                )),
        );
    }

    card.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conjunct_filters_cover_all_238_entries_and_search_counts_work() {
        assert!(CONJUNCT_CATALOG.len() >= 238);
        let all_count = CONJUNCT_CATALOG
            .iter()
            .filter(|c| matches_conjunct_filter(c, ConjunctFilter::All))
            .count();
        assert_eq!(all_count, CONJUNCT_CATALOG.len());
        assert!(
            CONJUNCT_CATALOG
                .iter()
                .any(|c| matches_conjunct_filter(c, ConjunctFilter::Phala))
        );
        assert!(
            CONJUNCT_CATALOG
                .iter()
                .any(|c| matches_conjunct_filter(c, ConjunctFilter::Reph))
        );
        assert!(
            CONJUNCT_CATALOG
                .iter()
                .any(|c| matches_conjunct_filter(c, ConjunctFilter::Special))
        );
        assert!(
            CONJUNCT_CATALOG
                .iter()
                .any(|c| matches_conjunct_filter(c, ConjunctFilter::Triple))
        );
        assert!(
            CONJUNCT_CATALOG
                .iter()
                .any(|c| matches_conjunct_filter(c, ConjunctFilter::Rare))
        );

        let (q, k, r, c) = count_matches("kkh");
        assert!(c >= 3, "expected ক্ষ family conjunct hits for `kkh`");
        assert!(q + k + r + c >= c);

        let (q_all, k_all, r_all, c_all) = count_matches("");
        assert_eq!(q_all, 5 + 12 + 6 + 10);
        assert_eq!(k_all, 11 + 40 + 12);
        assert_eq!(
            r_all,
            6 + builtin_shortcuts().len() + productive_suffixes().len()
        );
        assert_eq!(c_all, CONJUNCT_CATALOG.len());
    }
}

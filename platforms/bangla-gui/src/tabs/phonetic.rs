use bangla_core::{Engine, LayoutKind, MAX_CANDIDATES};
use gpui::{AnyElement, Entity, SharedString, Window, div, prelude::*};

use crate::app_state::{AppState, SettingsTab};
use crate::text_field::{TextField, render_text_field};
use crate::ui_widgets::{
    action_button, numeric_stepper, pill_chip, radio_row, section_card, toggle_row,
};
use bangla_gui_support::theme::ThemePalette;

pub fn render_phonetic_tab(
    state: &Entity<AppState>,
    phonetic_test_input: &Entity<TextField>,
    palette: &ThemePalette,
    window: &Window,
    cx: &gpui::App,
) -> AnyElement {
    let st_read = state.read(cx);
    let draft = &st_read.draft;
    let ph = draft.phonetic;
    let ui_font: SharedString = if draft.layout == LayoutKind::SylhetiPhonetic {
        draft.syloti_font.clone().into()
    } else {
        draft.ui_font.clone().into()
    };

    let cache_stats = st_read.playground_engine.cache_stats();
    let lm_badge = if st_read.playground_engine.has_bigram_model() {
        "Bigram LM: ON"
    } else {
        "Bigram LM: Starter Priors"
    };
    let cache_summary = format!(
        "Local Cache: {} words · {} pairs · {} habits · {lm_badge} · {:.1} KB",
        cache_stats.unigrams,
        cache_stats.bigrams + cache_stats.trigrams,
        cache_stats.roman_picks,
        (cache_stats.file_bytes as f64) / 1024.0
    );

    // Live phonetic evaluation using current draft rules on `bangla-core::Engine`!
    let sample_roman = phonetic_test_input.read(cx).text().to_owned();
    let active_phonetic_layout = if draft.layout == LayoutKind::SylhetiPhonetic {
        LayoutKind::SylhetiPhonetic
    } else {
        LayoutKind::Phonetic
    };
    let mut temp_engine = Engine::new();
    temp_engine.apply_config(draft);
    temp_engine.set_layout(active_phonetic_layout);
    let mut preview_cands = Vec::new();
    let mut committed = String::new();
    for ch in sample_roman.chars() {
        let act = if ch == ' ' {
            temp_engine.process_key(bangla_core::KeyEvent {
                code: bangla_core::KeyCode::Space,
                ascii: b' ',
                modifiers: bangla_core::Modifiers::empty(),
                is_press: true,
            })
        } else if ch.is_ascii() {
            temp_engine.process_key(bangla_core::KeyEvent {
                code: bangla_core::KeyCode::Char,
                ascii: ch as u8,
                modifiers: bangla_core::Modifiers::empty(),
                is_press: true,
            })
        } else {
            continue;
        };
        if !act.commit.is_empty() {
            committed.push_str(&act.commit);
        }
        preview_cands = act.candidates;
    }
    let active_preedit = temp_engine.preedit().to_owned();

    let (seed_words, overlay_words) = st_read.playground_engine.dict_stats();
    let dict_summary = if overlay_words > 0 {
        format!("Use FST dictionary prediction ({seed_words} seed + {overlay_words} local overlay)")
    } else {
        format!("Use FST dictionary prediction ({seed_words} seed entries)")
    };

    let mode_dict_first = ph.show_preview && ph.dictionary_prediction && !ph.character_mode_default;
    let mode_char_first = ph.show_preview && ph.character_mode_default;
    let mode_classic = !ph.show_preview;

    let preview_card = section_card(
        "Phonetic Preview & Candidate Window",
        Some("Controls Avro Phonetic candidate suggestion modes, layout, and Tab navigation."),
        palette,
    )
    .child(radio_row(
        "ph-mode-char",
        "Literal-First / Suggest Only (Recommended)",
        "Always keeps raw transliteration (e.g. সন্নি, ব্রিস্তি) at #1; all dictionary & typo suggestions appear safely at #2+ (pick with Tab or 2-9).",
        mode_char_first,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.phonetic.show_preview = true;
                    s.draft.phonetic.dictionary_prediction = true;
                    s.draft.phonetic.character_mode_default = true;
                    cx.notify();
                })
            }
        },
    ))
    .child(radio_row(
        "ph-mode-dict",
        "Smart Non-Forcing Dictionary Mode",
        "Normalizes unknown phonetic spellings (bristi -> বৃষ্টি, dhonnobad -> ধন্যবাদ); valid words, typos & prefixes never hijack #1.",
        mode_dict_first,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.phonetic.show_preview = true;
                    s.draft.phonetic.dictionary_prediction = true;
                    s.draft.phonetic.character_mode_default = false;
                    cx.notify();
                })
            }
        },
    ))
    .child(radio_row(
        "ph-mode-classic",
        "Classic Phonetic (No suggestion popup)",
        "Hides Preview Window and commits pure Avro rule output directly without rewrites.",
        mode_classic,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.phonetic.show_preview = false;
                    s.draft.phonetic.character_mode_default = false;
                    cx.notify();
                })
            }
        },
    ))
    .child(radio_row(
        "ph-orient-horiz",
        "Horizontal Candidate Bar (Modern Style)",
        "Renders numbered suggestions across one compact row.",
        ph.horizontal_candidates,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.phonetic.horizontal_candidates = true;
                    cx.notify();
                })
            }
        },
    ))
    .child(radio_row(
        "ph-orient-vert",
        "Vertical Candidate List (Classic List Style)",
        "Renders stacked suggestions below the typing caret.",
        !ph.horizontal_candidates,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.phonetic.horizontal_candidates = false;
                    cx.notify();
                })
            }
        },
    ))
    .child(numeric_stepper(
        "ph-max-cands",
        "Maximum candidates shown per page",
        format!("{} words", draft.max_candidates),
        palette,
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.max_candidates = s.draft.max_candidates.saturating_sub(1).max(1);
                    cx.notify();
                })
            }
        },
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.max_candidates = (s.draft.max_candidates + 1).min(MAX_CANDIDATES);
                    cx.notify();
                })
            }
        },
    ))
    .child(toggle_row(
        "ph-tab-browse",
        "Use Tab key to cycle candidates in Preview Window",
        "When disabled, Tab passes directly to focused applications.",
        ph.tab_browses_candidates,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.phonetic.tab_browses_candidates =
                        !s.draft.phonetic.tab_browses_candidates;
                    cx.notify();
                })
            }
        },
    ));

    let mut fuzzy_chips = div().flex().gap_2().pt_1();
    for (dist, label) in [
        (0u8, "Exact Only (0)"),
        (1u8, "Balanced Fuzzy (1)"),
        (2u8, "Forgiving Fuzzy (2)"),
    ] {
        let active = ph.fuzzy_max_distance == dist;
        let st = state.clone();
        fuzzy_chips = fuzzy_chips.child(pill_chip(
            format!("ph-fuzzy-{dist}"),
            label,
            active,
            palette,
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.phonetic.fuzzy_max_distance = dist;
                    cx.notify();
                });
            },
        ));
    }

    let rules_card = section_card(
        "Shadhin Phonetic Parsing & Dictionary Intelligence",
        Some("All rules execute offline in `bangla-core` with zero runtime network requests."),
        palette,
    )
    .child(toggle_row(
        "ph-dict-pred",
        dict_summary,
        "Ranks authentic Bengali spellings ahead of raw syllable transliterations.",
        ph.dictionary_prediction,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.phonetic.dictionary_prediction = !s.draft.phonetic.dictionary_prediction; cx.notify(); })
        },
    ))
    .child(toggle_row(
        "ph-auto-vowel",
        "Automatic Vowel Forming (`o` inherent / contextual glides)",
        "Uncheck to keep `o` explicitly rendered as `অ` after consonants.",
        ph.auto_vowel_forming,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.phonetic.auto_vowel_forming = !s.draft.phonetic.auto_vowel_forming; cx.notify(); })
        },
    ))
    .child(toggle_row(
        "ph-suffix",
        "Inflectional Suffix Synthesis (`-gulo`, `-der`, `-er`, `-ke`, `-te`)",
        "Automatically composes inflected compound forms when absent from base lexicon.",
        ph.enable_suffix_synthesis,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.phonetic.enable_suffix_synthesis = !s.draft.phonetic.enable_suffix_synthesis; cx.notify(); })
        },
    ))
    .child(toggle_row(
        "ph-pipe-dot",
        "Use Pipe (`|`) key to type ASCII Period (`.`)",
        "Convenient punctuation escape alongside `.` -> `।`.",
        ph.pipe_to_dot,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.phonetic.pipe_to_dot = !s.draft.phonetic.pipe_to_dot; cx.notify(); })
        },
    ))
    .child(toggle_row(
        "ph-old-reph",
        "Prioritize Old-Style Reph (`র্`) ranking",
        "Avro Phonetic always types Reph (`rr`) before consonants; this boosts Reph dictionary matches.",
        ph.old_style_reph,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.phonetic.old_style_reph = !s.draft.phonetic.old_style_reph; cx.notify(); })
        },
    ))
    .child(toggle_row(
        "ph-jo-nukta",
        "Type Jo+Nukta (`জ\u{09BC}`) with Shift+J",
        "Matches Avro 5 option: when disabled, Shift+J emits plain `জ`.",
        ph.jo_nukta_shift_j,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.phonetic.jo_nukta_shift_j = !s.draft.phonetic.jo_nukta_shift_j; cx.notify(); })
        },
    ))
    .child(toggle_row(
        "ph-case-shortcut",
        "Case-sensitive AutoCorrect / Shortcut matching",
        "Require exact uppercase/lowercase match for Roman shortcuts.",
        ph.case_sensitive_shortcuts,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.phonetic.case_sensitive_shortcuts = !s.draft.phonetic.case_sensitive_shortcuts; cx.notify(); })
        },
    ))
    .child(toggle_row(
        "ph-bigrams",
        "Learn session context bigrams & recency picks",
        "Improves repeat context prediction during typing and voice dictation.",
        ph.enable_bigrams,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.phonetic.enable_bigrams = !s.draft.phonetic.enable_bigrams; cx.notify(); })
        },
    ))
    .child(toggle_row(
        "ph-smart-cache",
        "Persist Smart Word Cache locally (learned_cache.bin)",
        "Stores privacy-filtered word frecency & trigram patterns in atomic 0o600 local binary cache.",
        ph.smart_cache_enabled,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.phonetic.smart_cache_enabled = !s.draft.phonetic.smart_cache_enabled; cx.notify(); })
        },
    ))
    .child(toggle_row(
        "ph-next-word",
        "Show Next-Word predictions right after Space",
        "Floats context guesses after Space without hijacking Enter or Backspace until Tab/Down.",
        ph.next_word_prediction,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.phonetic.next_word_prediction = !s.draft.phonetic.next_word_prediction; cx.notify(); })
        },
    ))
    .child(toggle_row(
        "ph-codemix",
        "Smart English / Tech Pass-through (URLs, API, PDF, git, wifi)",
        "URLs, emails, identifiers, and all-caps acronyms stay English at #1; lowercase tech terms appear at #2.",
        ph.smart_english_passthrough,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.phonetic.smart_english_passthrough = !s.draft.phonetic.smart_english_passthrough; cx.notify(); })
        },
    ))
    .child(toggle_row(
        "ph-ctx-agree",
        "Pronominal Verb Agreement & Homophone Disambiguation",
        "Boosts matching forms (`আমি ভালো আছি`, `আপনি কেমন আছেন`, `তুমি বই পড়ো`, `একটু পরে`).",
        ph.context_agreement_ranking,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.phonetic.context_agreement_ranking = !s.draft.phonetic.context_agreement_ranking; cx.notify(); })
        },
    ))
    .child(toggle_row(
        "ph-auto-typo",
        "Auto-replace literal typing with typo corrections (#1)",
        "OFF (Recommended): keeps what you typed (e.g. সন্নি) at #1 and offers typo guesses (সনি, শনি) at #2+.",
        ph.auto_apply_typo_correction,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.phonetic.auto_apply_typo_correction = !s.draft.phonetic.auto_apply_typo_correction; cx.notify(); })
        },
    ))
    .child(toggle_row(
        "ph-roman-picks",
        "Remember personal `(Banglish -> বাংলা)` word habits across restarts",
        "Applies strictly to the exact same `(Banglish -> বাংলা)` pair after repeat picks or corrections (never cross-contaminates other words).",
        ph.learn_roman_picks,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.phonetic.learn_roman_picks = !s.draft.phonetic.learn_roman_picks; cx.notify(); })
        },
    ))
    .child(toggle_row(
        "ph-learn-corr",
        "Learn softly from Backspace corrections",
        "Down-weights rejected auto-replacements and promotes the word you retype.",
        ph.learn_corrections,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.phonetic.learn_corrections = !s.draft.phonetic.learn_corrections; cx.notify(); })
        },
    ))
    .child(
        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .pt_1()
            .child(fuzzy_chips)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(div().text_xs().text_color(palette.text_secondary).child(cache_summary))
                    .child(action_button(
                        "ph-clear-history",
                        "Clear Learned History",
                        false,
                        palette,
                        {
                            let st = state.clone();
                            move |_, _, cx| st.update(cx, |s, cx| s.clear_learned_history(cx))
                        },
                    )),
            ),
    );

    let mut cand_badges = div().flex().flex_wrap().gap_1p5();
    for (idx, c) in preview_cands.iter().enumerate() {
        let is_top = idx == 0;
        cand_badges = cand_badges.child(
            div()
                .px_2()
                .py_1()
                .rounded_md()
                .bg(if is_top {
                    palette.accent_soft
                } else {
                    palette.bg_elevated
                })
                .border_1()
                .border_color(if is_top {
                    palette.accent
                } else {
                    palette.border
                })
                .text_xs()
                .font_family(ui_font.clone())
                .text_color(palette.text_primary)
                .child(format!("{}. {c}", idx + 1)),
        );
    }

    let emoji_card = crate::tabs::emoji::render_smart_emoji_card(state, "ph", palette, cx);

    let playground_card = section_card(
        "Live Phonetic Playground (`bangla-core` Preview)",
        Some("Type Romanized Bangla below (e.g. `amar sOnar bangla`, `:bd`, or `byakoron`) to verify active rules instantly."),
        palette,
    )
    .child(action_button(
        "ph-open-avro-guide",
        "Open Avro Learning Studio →",
        false,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.active_tab = SettingsTab::AvroGuide;
                    cx.notify();
                });
            }
        },
    ))
    .child(render_text_field(
        phonetic_test_input,
        "ph-playground-input",
        palette,
        window,
        cx,
    ))
    .child(
        div()
            .p_3()
            .rounded_md()
            .bg(palette.bg_input)
            .border_1()
            .border_color(palette.border)
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_base()
                    .font_family(ui_font)
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(palette.text_primary)
                    .child(format!("{committed}{active_preedit}")),
            )
            .when(!preview_cands.is_empty(), |el| el.child(cand_badges)),
    );

    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_4()
        .child(preview_card)
        .child(emoji_card)
        .child(rules_card)
        .child(playground_card)
        .into_any_element()
}

use bangla_core::{
    autocorrect_from_tsv, autocorrect_to_tsv, builtin_shortcuts, current_unix_secs,
    expand_snippet_placeholders, user_words_from_tsv, user_words_to_tsv,
};
use gpui::{AnyElement, ClipboardItem, Entity, SharedString, Window, div, prelude::*, px};

use crate::app_state::AppState;
use crate::text_field::{TextField, render_text_field};
use crate::ui_widgets::{action_button, info_banner, section_card, toggle_row};
use bangla_gui_support::theme::ThemePalette;

/// Text field handles bound to the AutoCorrect & Personal Dictionary tab.
pub struct AutocorrectFields<'a> {
    pub roman: &'a Entity<TextField>,
    pub bangla: &'a Entity<TextField>,
    pub filter: &'a Entity<TextField>,
    pub word: &'a Entity<TextField>,
    pub freq: &'a Entity<TextField>,
    pub overlay_paths: &'a Entity<TextField>,
}

pub fn render_autocorrect_tab(
    state: &Entity<AppState>,
    fields: AutocorrectFields<'_>,
    palette: &ThemePalette,
    window: &Window,
    cx: &gpui::App,
) -> AnyElement {
    let AutocorrectFields {
        roman: ac_roman,
        bangla: ac_bangla,
        filter: ac_filter,
        word: uw_word,
        freq: uw_freq,
        overlay_paths,
    } = fields;
    let st_read = state.read(cx);
    let draft = &st_read.draft;
    let (seed_words, overlay_words) = st_read.playground_engine.dict_stats();
    let overlay_status_msg = if overlay_words > 0 {
        format!(
            "Active Overlay FST: {overlay_words} sanitized local words paired with {seed_words} seed entries."
        )
    } else {
        format!("No local overlay FST loaded ({seed_words} embedded seed words active).")
    };
    let query = ac_filter.read(cx).text().to_ascii_lowercase();
    let ui_font: SharedString = draft.ui_font.clone().into();

    let master_card = section_card(
        "Auto Correct & Personal Dictionary",
        Some("Manage custom Roman shorthand replacements and custom weighted Bengali vocabulary."),
        palette,
    )
    .child(toggle_row(
        "ac-enable-toggle",
        "Enable Auto Correct dictionary while typing",
        "Applies both built-in clean-room shortcuts and your custom rules below.",
        draft.phonetic.auto_correct,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.phonetic.auto_correct = !s.draft.phonetic.auto_correct; cx.notify(); })
        },
    ))
    .child(
        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_end()
            .gap_2()
            .pt_1()
            .child(
                div()
                    .flex_1()
                    .min_w(px(160.))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_xs().text_color(palette.text_secondary).child("Roman Shorthand (e.g. `brb`)"))
                    .child(render_text_field(ac_roman, "ac-roman-in", palette, window, cx)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(160.))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_xs().text_color(palette.text_secondary).child("Bangla Replacement (e.g. `এখনি আসছি`)"))
                    .child(render_text_field(ac_bangla, "ac-bangla-in", palette, window, cx)),
            )
            .child(action_button(
                "ac-add-btn",
                "Add / Update",
                true,
                palette,
                {
                    let st = state.clone();
                    let r_ent = ac_roman.clone();
                    let b_ent = ac_bangla.clone();
                    move |_, _, cx| {
                        let roman = r_ent.read(cx).text().trim().to_owned();
                        let bangla = b_ent.read(cx).text().trim().to_owned();
                        if !roman.is_empty() && !bangla.is_empty() {
                            st.update(cx, |s, cx| {
                                let exists = s.draft.autocorrect_rules.iter().any(|(k, _)| k == &roman);
                                if !exists && s.draft.autocorrect_rules.len() >= bangla_core::MAX_AUTOCORRECT_RULES {
                                    s.status_message = Some(format!(
                                        "AutoCorrect rule limit reached ({}). Remove an entry first.",
                                        bangla_core::MAX_AUTOCORRECT_RULES
                                    ));
                                    cx.notify();
                                    return;
                                }
                                s.draft.autocorrect_rules.retain(|(k, _)| k != &roman);
                                s.draft.autocorrect_rules.insert(0, (roman, bangla));
                                s.status_message = Some("Added custom AutoCorrect entry.".to_owned());
                                cx.notify();
                            });
                            r_ent.update(cx, |f, cx| f.clear(cx));
                            b_ent.update(cx, |f, cx| f.clear(cx));
                        }
                    }
                },
            )),
    )
    .child(
        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .pt_2()
            .child(
                div()
                    .flex_1()
                    .min_w(px(180.))
                    .max_w(px(300.))
                    .child(render_text_field(ac_filter, "ac-filter-in", palette, window, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(action_button(
                        "ac-import-btn",
                        "Import TSV (Clipboard)",
                        false,
                        palette,
                        {
                            let st = state.clone();
                            move |_, _, cx| {
                                if let Some(raw) = cx.read_from_clipboard().and_then(|c| c.text()) {
                                    let imported = autocorrect_from_tsv(&raw);
                                    let count = imported.len();
                                    if count > 0 {
                                        st.update(cx, |s, cx| {
                                            let mut added = 0usize;
                                            let mut skipped = 0usize;
                                            for (r, b) in imported {
                                                let exists = s.draft.autocorrect_rules.iter().any(|(k, _)| k == &r);
                                                if !exists && s.draft.autocorrect_rules.len() >= bangla_core::MAX_AUTOCORRECT_RULES {
                                                    skipped += 1;
                                                    continue;
                                                }
                                                s.draft.autocorrect_rules.retain(|(k, _)| k != &r);
                                                s.draft.autocorrect_rules.push((r, b));
                                                added += 1;
                                            }
                                            s.status_message = Some(if skipped > 0 {
                                                format!("Imported {added} AutoCorrect entries ({skipped} skipped at {} limit).", bangla_core::MAX_AUTOCORRECT_RULES)
                                            } else {
                                                format!("Imported {added} AutoCorrect entries from clipboard TSV.")
                                            });
                                            cx.notify();
                                        });
                                    }
                                }
                            }
                        },
                    ))
                    .child(action_button(
                        "ac-export-btn",
                        "Copy Rules TSV",
                        false,
                        palette,
                        {
                            let st = state.clone();
                            move |_, _, cx| {
                                let tsv = autocorrect_to_tsv(&st.read(cx).draft.autocorrect_rules);
                                cx.write_to_clipboard(ClipboardItem::new_string(tsv));
                                st.update(cx, |s, cx| {
                                    s.status_message = Some("Copied custom AutoCorrect rules TSV to clipboard.".to_owned());
                                    cx.notify();
                                });
                            }
                        },
                    )),
            ),
    );

    let mut rules_list = div()
        .id("ac-rules-scroll")
        .flex()
        .flex_col()
        .gap_1()
        .max_h(px(200.))
        .overflow_y_scroll();

    for (idx, (roman, bangla)) in draft.autocorrect_rules.iter().enumerate() {
        if !query.is_empty()
            && !roman.to_ascii_lowercase().contains(&query)
            && !bangla.contains(&query)
        {
            continue;
        }
        let key_del = roman.clone();
        let edit_r = roman.clone();
        let edit_b = bangla.clone();
        let r_fld = ac_roman.clone();
        let b_fld = ac_bangla.clone();
        let st = state.clone();
        rules_list = rules_list.child(
            div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .px_2p5()
                .py_1()
                .rounded_sm()
                .bg(palette.bg_elevated)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(160.))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(palette.accent)
                                .child("Custom"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(palette.text_primary)
                                .child(roman.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette.text_secondary)
                                .child("->"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_family(ui_font.clone())
                                .text_color(palette.text_primary)
                                .child(bangla.clone()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(action_button(
                            format!("ac-edit-{idx}"),
                            "Edit",
                            false,
                            palette,
                            move |_, _, cx| {
                                r_fld.update(cx, |f, cx| f.set_text(edit_r.clone(), cx));
                                b_fld.update(cx, |f, cx| f.set_text(edit_b.clone(), cx));
                            },
                        ))
                        .child(action_button(
                            format!("ac-del-{idx}"),
                            "Remove",
                            false,
                            palette,
                            move |_, _, cx| {
                                st.update(cx, |s, cx| {
                                    s.draft.autocorrect_rules.retain(|(k, _)| k != &key_del);
                                    cx.notify();
                                });
                            },
                        )),
                ),
        );
    }

    for &(roman, targets) in builtin_shortcuts() {
        let joined = targets.join(" / ");
        if !query.is_empty()
            && !roman.to_ascii_lowercase().contains(&query)
            && !joined.contains(&query)
        {
            continue;
        }
        rules_list = rules_list.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px_2p5()
                .py_1()
                .rounded_sm()
                .bg(palette.bg_input)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette.text_secondary)
                                .child("Built-in"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(palette.text_primary)
                                .child(roman),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette.text_secondary)
                                .child("->"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .font_family(ui_font.clone())
                                .text_color(palette.text_primary)
                                .child(joined),
                        ),
                ),
        );
    }

    let table_card = section_card(
        "Auto Correct Dictionary Entries",
        Some("Built-in clean-room shortcuts plus your editable custom replacements."),
        palette,
    )
    .child(rules_list);

    let mut user_words_list = div()
        .id("uw-words-scroll")
        .flex()
        .flex_col()
        .gap_1()
        .max_h(px(140.))
        .overflow_y_scroll();
    for (idx, (word, freq)) in draft.user_words.iter().enumerate() {
        let w_del = word.clone();
        let st = state.clone();
        user_words_list = user_words_list.child(
            div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .px_2p5()
                .py_1()
                .rounded_sm()
                .bg(palette.bg_elevated)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(160.))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .text_sm()
                                .font_family(ui_font.clone())
                                .text_color(palette.text_primary)
                                .child(word.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette.text_secondary)
                                .child(format!("weight: {freq}")),
                        ),
                )
                .child(action_button(
                    format!("uw-del-{idx}"),
                    "Remove",
                    false,
                    palette,
                    move |_, _, cx| {
                        st.update(cx, |s, cx| {
                            s.draft.user_words.retain(|(w, _)| w != &w_del);
                            cx.notify();
                        });
                    },
                )),
        );
    }

    let user_dict_card = section_card(
        "Personal Overlay Dictionary (`add_user_word`)",
        Some("Add proper nouns, neologisms, or brand words synchronized directly into `user_words.tsv`."),
        palette,
    )
    .child(
        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_end()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w(px(160.))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_xs().text_color(palette.text_secondary).child("Bengali Word (NFC)"))
                    .child(render_text_field(uw_word, "uw-word-in", palette, window, cx)),
            )
            .child(
                div()
                    .w(px(130.))
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_xs().text_color(palette.text_secondary).child("Frequency Weight"))
                    .child(render_text_field(uw_freq, "uw-freq-in", palette, window, cx)),
            )
            .child(action_button(
                "uw-add-btn",
                "Add Word",
                true,
                palette,
                {
                    let st = state.clone();
                    let w_ent = uw_word.clone();
                    let f_ent = uw_freq.clone();
                    move |_, _, cx| {
                        let word = w_ent.read(cx).text().trim().to_owned();
                        let freq = f_ent.read(cx).text().trim().parse::<u64>().unwrap_or(50_000).max(1);
                        if !word.is_empty() {
                            st.update(cx, |s, cx| {
                                let exists = s.draft.user_words.iter().any(|(w, _)| w == &word);
                                if !exists && s.draft.user_words.len() >= bangla_core::MAX_USER_WORDS {
                                    s.status_message = Some(format!(
                                        "Custom word limit reached ({}). Remove a word first.",
                                        bangla_core::MAX_USER_WORDS
                                    ));
                                    cx.notify();
                                    return;
                                }
                                s.draft.user_words.retain(|(w, _)| w != &word);
                                s.draft.user_words.insert(0, (word, freq));
                                cx.notify();
                            });
                            w_ent.update(cx, |f, cx| f.clear(cx));
                        }
                    }
                },
            ))
            .child(action_button(
                "uw-import-tsv",
                "Import TSV",
                false,
                palette,
                {
                    let st = state.clone();
                    move |_, _, cx| {
                        if let Some(raw) = cx.read_from_clipboard().and_then(|c| c.text()) {
                            let imported = user_words_from_tsv(&raw);
                            let count = imported.len();
                            if count > 0 {
                                st.update(cx, |s, cx| {
                                    let mut added = 0usize;
                                    let mut skipped = 0usize;
                                    for (w, f) in imported {
                                        let exists = s.draft.user_words.iter().any(|(prev, _)| prev == &w);
                                        if !exists && s.draft.user_words.len() >= bangla_core::MAX_USER_WORDS {
                                            skipped += 1;
                                            continue;
                                        }
                                        s.draft.user_words.retain(|(prev, _)| prev != &w);
                                        s.draft.user_words.push((w, f));
                                        added += 1;
                                    }
                                    s.status_message = Some(if skipped > 0 {
                                        format!("Imported {added} user words ({skipped} skipped at {} limit).", bangla_core::MAX_USER_WORDS)
                                    } else {
                                        format!("Imported {added} user words from clipboard TSV.")
                                    });
                                    cx.notify();
                                });
                            }
                        }
                    }
                },
            ))
            .child(action_button(
                "uw-copy-tsv",
                "Copy Words TSV",
                false,
                palette,
                {
                    let st = state.clone();
                    move |_, _, cx| {
                        let tsv = user_words_to_tsv(&st.read(cx).draft.user_words);
                        cx.write_to_clipboard(ClipboardItem::new_string(tsv));
                    }
                },
            )),
    )
    .child(
        if draft.user_words.is_empty() {
            info_banner("No custom user words added yet. Words typed in Bengali above are persisted across all IME backends.", false, palette)
        } else {
            user_words_list.into_any_element()
        },
    );

    let overlay_fst_card = section_card(
        "Local Mmapped Wordlist Overlay (`user_dict.fst`)",
        Some("Compile any local .txt/.tsv wordlists into a zero-copy personal FST (sanitizes NFC, upgrades legacy ত্‌->ৎ, drops ASCII/noise)."),
        palette,
    )
    .child(info_banner(overlay_status_msg, overlay_words > 0, palette))
    .child(
        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_end()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w(px(220.))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_xs().text_color(palette.text_secondary).child("Local Wordlist Path(s) (comma-separated for multi-file consensus)"))
                    .child(render_text_field(overlay_paths, "ov-paths-in", palette, window, cx)),
            )
            .child(action_button(
                "ov-build-union",
                "Build Overlay (All Clean)",
                true,
                palette,
                {
                    let st = state.clone();
                    let p_ent = overlay_paths.clone();
                    move |_, _, cx| {
                        let spec = p_ent.read(cx).text().trim().to_owned();
                        st.update(cx, |s, cx| s.build_local_overlay_fst(&spec, 1, cx));
                    }
                },
            ))
            .child(action_button(
                "ov-build-cons",
                "Build Consensus (2+ Files)",
                false,
                palette,
                {
                    let st = state.clone();
                    let p_ent = overlay_paths.clone();
                    move |_, _, cx| {
                        let spec = p_ent.read(cx).text().trim().to_owned();
                        st.update(cx, |s, cx| s.build_local_overlay_fst(&spec, 2, cx));
                    }
                },
            ))
            .child(action_button(
                "ov-clear-btn",
                "Remove Overlay",
                false,
                palette,
                {
                    let st = state.clone();
                    move |_, _, cx| st.update(cx, |s, cx| s.clear_local_overlay_fst(cx))
                },
            )),
    );

    let now_secs = current_unix_secs();
    let mut snippet_previews = div().w_full().flex().flex_wrap().gap_2();
    for tok in ["{date}", "{date_bn}", "{time}", "{time_bn}", "{year}"] {
        let preview = expand_snippet_placeholders(tok, now_secs);
        snippet_previews = snippet_previews.child(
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
                .child(format!("{tok} -> {preview}")),
        );
    }
    let mut preset_row = div().w_full().flex().flex_wrap().gap_2();
    for (idx, &(trigger, template)) in [
        ("dt", "{date}"),
        ("today", "আজ {date_bn}"),
        ("tm", "{time}"),
        ("tmbn", "{time_bn}"),
        ("yr", "{year}"),
    ]
    .iter()
    .enumerate()
    {
        let already_added = draft
            .autocorrect_rules
            .iter()
            .any(|(k, v)| k == trigger && v == template);
        let st = state.clone();
        let trig = trigger.to_owned();
        let tmpl = template.to_owned();
        let label = if already_added {
            format!("✓ {trigger} -> {template}")
        } else {
            format!("+ {trigger} -> {template}")
        };
        preset_row = preset_row.child(action_button(
            format!("ac-snippet-preset-{idx}"),
            label,
            !already_added,
            palette,
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    let exists = s.draft.autocorrect_rules.iter().any(|(k, _)| k == &trig);
                    if !exists
                        && s.draft.autocorrect_rules.len() >= bangla_core::MAX_AUTOCORRECT_RULES
                    {
                        s.status_message = Some(format!(
                            "AutoCorrect rule limit reached ({}). Remove an entry first.",
                            bangla_core::MAX_AUTOCORRECT_RULES
                        ));
                        cx.notify();
                        return;
                    }
                    s.draft.autocorrect_rules.retain(|(k, _)| k != &trig);
                    s.draft
                        .autocorrect_rules
                        .insert(0, (trig.clone(), tmpl.clone()));
                    s.status_message = Some(format!(
                        "Added '{trig}' -> '{tmpl}'. Click Apply or OK below to activate."
                    ));
                    cx.notify();
                });
            },
        ));
    }
    let snippet_card = section_card(
        "Dynamic Date & Time Snippets (Local Time)",
        Some(
            "Type a short Roman trigger (e.g. `tm` + Space) in Bangla mode — never type `{time}` directly. Click a preset below, then click Apply or OK.",
        ),
        palette,
    )
    .child(snippet_previews)
    .child(preset_row);

    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_4()
        .child(master_card)
        .child(snippet_card)
        .child(table_card)
        .child(user_dict_card)
        .child(overlay_fst_card)
        .into_any_element()
}

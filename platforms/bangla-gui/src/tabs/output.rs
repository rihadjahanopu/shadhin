use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

use bangla_core::{
    AppConfig, LocaleVariant, OutputEncoding, autocorrect_to_tsv, current_unix_secs,
    expand_snippet_placeholders, user_words_to_tsv,
};
use gpui::{AnyElement, ClipboardItem, Entity, SharedString, Window, div, prelude::*, px};

use crate::app_state::{AppState, open_about_dialog};
use crate::self_update::UpdateState;
use crate::text_field::{TextField, render_text_field};
use crate::ui_widgets::{
    action_button, info_banner, pill_chip, radio_row, section_card, shadhin_svg_logo,
};
use bangla_gui_support::ansi_converter::{bijoy_ansi_to_unicode, unicode_to_bijoy_ansi};
use bangla_gui_support::theme::ThemePalette;

pub fn render_output_tab(
    state: &Entity<AppState>,
    ansi_source: &Entity<TextField>,
    to_bijoy: bool,
    on_toggle_dir: impl Fn(bool, &mut gpui::App) + Clone + 'static,
    palette: &ThemePalette,
    window: &Window,
    cx: &gpui::App,
) -> AnyElement {
    let st_read = state.read(cx);
    let draft = &st_read.draft;
    let ui_font: SharedString = draft.ui_font.clone().into();
    let src = ansi_source.read(cx).text().to_owned();
    let detected = bangla_gui_support::ansi_converter::detect_text_encoding(&src);
    let converted = if to_bijoy {
        unicode_to_bijoy_ansi(&src)
    } else {
        bijoy_ansi_to_unicode(&src)
    };

    let encoding_card = section_card(
        "Global Output Encoding & Locale Profile",
        Some("Controls global output standard and Bengali regional language tag."),
        palette,
    )
    .child(radio_row(
        "out-unicode",
        "Output as Unicode (UTF-8 / UTF-16 NFC — Recommended)",
        "Universal standard required by modern browsers, Office apps, Wayland, macOS IMK, and Win11 AppContainer.",
        draft.output_encoding == OutputEncoding::Unicode,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.output_encoding = OutputEncoding::Unicode; cx.notify(); })
        },
    ))
    .child(radio_row(
        "out-ansi-helper",
        "Legacy ANSI Helper Workflow (Show Bijoy ANSI Converter & Reminder)",
        "Note: Modern sandboxed IMEs strictly inject Unicode; use the integrated converter below to paste into legacy DTP apps.",
        draft.output_encoding == OutputEncoding::LegacyAnsiHelper,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| st.update(cx, |s, cx| { s.draft.output_encoding = OutputEncoding::LegacyAnsiHelper; cx.notify(); })
        },
    ))
    .child(
        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .pt_2()
            .child(div().text_xs().text_color(palette.text_secondary).child("Active Bengali Locale Tag:"))
            .children(LocaleVariant::ALL.iter().map(|&loc| {
                let st = state.clone();
                pill_chip(
                    format!("loc-{}", loc.as_str()),
                    loc.label(),
                    draft.locale == loc,
                    palette,
                    move |_, _, cx| st.update(cx, |s, cx| { s.draft.locale = loc; cx.notify(); }),
                )
            })),
    );

    let on_b1 = on_toggle_dir.clone();
    let on_b2 = on_toggle_dir;
    let converter_card = section_card(
        "Unicode <-> Legacy Bijoy ANSI Converter",
        Some(
            "Convert ready Bengali text safely without unsafe global hooks or clipboard sniffing.",
        ),
        palette,
    )
    .child(
        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(pill_chip(
                "conv-u2b",
                "Unicode -> Bijoy ANSI",
                to_bijoy,
                palette,
                move |_, _, cx| on_b1(true, cx),
            ))
            .child(pill_chip(
                "conv-b2u",
                "Bijoy ANSI -> Unicode NFC",
                !to_bijoy,
                palette,
                move |_, _, cx| on_b2(false, cx),
            ))
            .child(
                div()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .bg(palette.accent_soft)
                    .border_1()
                    .border_color(palette.accent)
                    .text_xs()
                    .text_color(palette.text_primary)
                    .child(format!("Auto-detected: {detected:?}")),
            ),
    )
    .child(render_text_field(
        ansi_source,
        "ansi-src-input",
        palette,
        window,
        cx,
    ))
    .child(
        div()
            .w_full()
            .min_w_0()
            .p_3()
            .rounded_md()
            .bg(palette.bg_input)
            .border_1()
            .border_color(palette.border)
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .font_family(ui_font)
                    .text_color(palette.text_primary)
                    .flex_1()
                    .min_w(px(160.))
                    .child(if converted.is_empty() {
                        "Converted output appears here...".to_owned()
                    } else {
                        converted.clone()
                    }),
            )
            .child(action_button("conv-copy", "Copy Result", true, palette, {
                let st = state.clone();
                let res = converted.clone();
                move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(res.clone()));
                    st.update(cx, |s, cx| {
                        s.status_message = Some("Copied converted text to clipboard.".to_owned());
                        cx.notify();
                    });
                }
            })),
    );

    let doctor_report =
        bangla_gui_support::doctor::ShadhinDoctorReport::collect(Some(&st_read.config_dir));
    let doctor_json = doctor_report.to_json_pretty();
    let doctor_notes = doctor_report.notes.join(" | ");

    let update_state = st_read.update_state.clone();
    let (out_upd_label, out_upd_primary) = match &update_state {
        UpdateState::Checking { .. } => ("Checking...".to_owned(), false),
        UpdateState::Available(u) => (format!("Download v{}", u.version), true),
        UpdateState::Downloading { .. } => ("Downloading...".to_owned(), false),
        UpdateState::ReadyToRestart { update, .. } => {
            (update.install_kind.action_button_label().to_owned(), true)
        }
        _ => ("Check for Updates".to_owned(), false),
    };
    let st_out_upd = state.clone();
    let out_upd_kind = update_state;

    let diag_card = section_card(
        "System Diagnostics & Health Check",
        Some("Offline-first Bengali engine health, graphics adapter, and safe recovery tools."),
        palette,
    )
    .child(
        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_3()
            .p_2p5()
            .rounded_md()
            .bg(palette.bg_elevated)
            .border_1()
            .border_color(palette.border)
            .child(shadhin_svg_logo(28.0))
            .child(
                div()
                    .flex_1()
                    .min_w(px(180.))
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(palette.text_primary)
                            .child(format!(
                                "Shadhin — Offline Bengali IME & Voice (Health {}/100)",
                                doctor_report.overall_score
                            )),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_secondary)
                            .child("Pure-Rust Phonetic, Probhat, Jatiya & Voice Engine (MIT / Apache-2.0)"),
                    ),
            ),
    )
    .child(info_banner(
        format!(
            "GPU Renderer: {} ({}, {}) | Config Dir: {} | Core: bangla-core {} (#![deny(unsafe_code)]) | {}",
            st_read.gpu_info.name,
            st_read.gpu_info.backend,
            st_read.gpu_info.device_type,
            st_read.config_dir.display(),
            env!("CARGO_PKG_VERSION"),
            doctor_notes
        ),
        doctor_report.overall_score < 85,
        palette,
    ))
    .child(
        div()
            .flex()
            .flex_wrap()
            .justify_end()
            .gap_2()
            .pt_1()
            .child(action_button(
                "out-open-about",
                "About Shadhin...",
                false,
                palette,
                {
                    let st = state.clone();
                    move |_, _, cx| open_about_dialog(&st, cx)
                },
            ))
            .child(action_button(
                "out-check-updates",
                out_upd_label,
                out_upd_primary,
                palette,
                move |_, _, cx| {
                    st_out_upd.update(cx, |s, cx| match out_upd_kind {
                        UpdateState::Available(_) => s.download_available_update(cx),
                        UpdateState::ReadyToRestart { .. } => s.restart_to_apply_update(cx),
                        UpdateState::Checking { .. } | UpdateState::Downloading { .. } => {}
                        _ => s.check_for_updates(true, cx),
                    });
                },
            ))
            .child(action_button(
                "out-copy-doctor-json",
                "Copy Diagnostics JSON",
                false,
                palette,
                {
                    let st = state.clone();
                    move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(doctor_json.clone()));
                        st.update(cx, |s, cx| {
                            s.status_message = Some("Copied Shadhin Doctor JSON report to clipboard.".to_owned());
                            cx.notify();
                        });
                    }
                },
            ))
            .child(action_button(
                "out-restore-all",
                "Restore All Shadhin Settings Defaults",
                false,
                palette,
                {
                    let st = state.clone();
                    move |_, _, cx| st.update(cx, |s, cx| s.restore_defaults(cx))
                },
            )),
    );

    let backup_card = {
        let backup_payload = format_readonly_backup(draft);
        let date_ymd = expand_snippet_placeholders("{date}", current_unix_secs());
        let target_dir = default_downloads_dir(&st_read.config_dir);
        let st_bkp_copy = state.clone();
        let st_bkp_save = state.clone();
        let payload_copy = backup_payload.clone();
        let payload_save = backup_payload;
        section_card(
            "Read-Only Backup Export (Settings & Rules)",
            Some(
                "Saves a human-readable snapshot of settings.ini, AutoCorrect rules, and custom words without modifying your active config.",
            ),
            palette,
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
                .child(
                    div()
                        .text_xs()
                        .text_color(palette.text_secondary)
                        .child(format!(
                            "{} AutoCorrect rule(s) · {} custom word(s) · Never overwrites existing files.",
                            draft.autocorrect_rules.len(),
                            draft.user_words.len()
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(action_button(
                            "out-backup-copy",
                            "Copy Settings Backup",
                            false,
                            palette,
                            move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    payload_copy.clone(),
                                ));
                                st_bkp_copy.update(cx, |s, cx| {
                                    s.status_message = Some(
                                        "Copied read-only settings backup to clipboard.".to_owned(),
                                    );
                                    cx.notify();
                                });
                            },
                        ))
                        .child(action_button(
                            "out-backup-save",
                            "Save Backup to Downloads",
                            false,
                            palette,
                            move |_, _, cx| {
                                let res =
                                    save_unique_backup_file(&target_dir, &date_ymd, &payload_save);
                                st_bkp_save.update(cx, |s, cx| {
                                    match res {
                                        Ok(path) => {
                                            s.status_message = Some(format!(
                                                "Saved backup to {}",
                                                path.display()
                                            ));
                                        }
                                        Err(err) => {
                                            s.status_message =
                                                Some(format!("Backup export failed: {err}"));
                                        }
                                    }
                                    cx.notify();
                                });
                            },
                        )),
                ),
        )
    };

    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_4()
        .child(encoding_card)
        .child(converter_card)
        .child(backup_card)
        .child(diag_card)
        .into_any_element()
}

/// Formats a read-only, human-readable snapshot of active settings and user word tables.
pub fn format_readonly_backup(cfg: &AppConfig) -> String {
    let date_ymd = expand_snippet_placeholders("{date}", current_unix_secs());
    let mut out = String::with_capacity(2048);
    out.push_str("# SHADHIN_BACKUP_EXPORT_V1 (read-only snapshot)\n");
    out.push_str(&format!("exported_at={date_ymd}\n"));
    out.push_str(&format!("app_version={}\n\n", env!("CARGO_PKG_VERSION")));
    out.push_str("[settings.ini]\n");
    out.push_str(&cfg.to_ini());
    out.push_str("\n[autocorrect.tsv]\n");
    out.push_str(&autocorrect_to_tsv(&cfg.autocorrect_rules));
    out.push_str("\n[user_words.tsv]\n");
    out.push_str(&user_words_to_tsv(&cfg.user_words));
    out
}

fn default_downloads_dir(fallback: &Path) -> PathBuf {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("USERPROFILE").map(PathBuf::from);
    #[cfg(not(target_os = "windows"))]
    let base = std::env::var_os("HOME").map(PathBuf::from);

    if let Some(dl) = base.map(|b| b.join("Downloads"))
        && dl.is_dir()
    {
        return dl;
    }
    fallback.to_path_buf()
}

/// Writes `payload` to a unique `shadhin-backup-<date>.txt` file without ever overwriting.
pub fn save_unique_backup_file(
    dir: &Path,
    date_ymd: &str,
    payload: &str,
) -> Result<PathBuf, String> {
    let safe_date: String = date_ymd
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '-')
        .take(16)
        .collect();
    let stem = if safe_date.is_empty() {
        "export"
    } else {
        safe_date.as_str()
    };
    for idx in 1..=99u32 {
        let name = if idx == 1 {
            format!("shadhin-backup-{stem}.txt")
        } else {
            format!("shadhin-backup-{stem}-{idx}.txt")
        };
        let path = dir.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                file.write_all(payload.as_bytes())
                    .map_err(|e| e.to_string())?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("Too many backup files exist for today; delete old exports first.".to_owned())
}

#[cfg(test)]
mod tests {
    use super::{format_readonly_backup, save_unique_backup_file};
    use bangla_core::AppConfig;

    #[test]
    fn backup_export_contains_sections_and_never_overwrites() {
        let mut cfg = AppConfig::default();
        cfg.autocorrect_rules
            .push(("brb".to_owned(), "এখনি আসছি".to_owned()));
        cfg.user_words.push(("স্বাধীন".to_owned(), 500));
        let txt = format_readonly_backup(&cfg);
        assert!(txt.contains("SHADHIN_BACKUP_EXPORT_V1"));
        assert!(txt.contains("[settings.ini]"));
        assert!(txt.contains("[autocorrect.tsv]"));
        assert!(txt.contains("এখনি আসছি"));
        assert!(txt.contains("[user_words.tsv]"));
        assert!(txt.contains("স্বাধীন"));

        let dir = std::env::temp_dir().join(format!("shadhin_bkp_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        let p1 = save_unique_backup_file(&dir, "2027-01-01", &txt).expect("save 1");
        let p2 = save_unique_backup_file(&dir, "2027-01-01", "second").expect("save 2");
        assert_ne!(p1, p2);
        assert!(
            std::fs::read_to_string(&p1)
                .expect("read 1")
                .contains("স্বাধীন")
        );
        assert_eq!(std::fs::read_to_string(&p2).expect("read 2"), "second");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

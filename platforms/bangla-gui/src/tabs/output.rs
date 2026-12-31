use bangla_core::{LocaleVariant, OutputEncoding};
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
        "Engine Diagnostics, `wgpu` Adapter & About Shadhin",
        Some("Offline-first Rust IME + GPUI / wgpu Settings & Tray companion."),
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

    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_4()
        .child(encoding_card)
        .child(converter_card)
        .child(diag_card)
        .into_any_element()
}

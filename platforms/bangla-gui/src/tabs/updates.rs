use bangla_voice::pure_fetch::format_download_progress;
use bangla_voice::updater::DEFAULT_GITHUB_REPO;
use gpui::{AnyElement, Entity, div, prelude::*, px};

use crate::app_state::AppState;
use crate::self_update::{UpdateState, open_url_in_browser};
use crate::ui_widgets::{action_button, info_banner, section_card, status_dot_pill, toggle_row};
use bangla_gui_support::theme::ThemePalette;

/// Computes bounded `0..=100` progress percentage across download, SHA-256 verify, and ready stages.
pub fn compute_update_progress_pct(
    downloaded: u64,
    total: Option<u64>,
    verifying: bool,
    ready: bool,
) -> f32 {
    if ready {
        100.0
    } else if verifying {
        96.0
    } else if let Some(t) = total
        && t > 0
    {
        ((downloaded.min(t) as f32 / t as f32) * 92.0).clamp(4.0, 92.0)
    } else {
        35.0
    }
}

pub fn render_updates_tab(
    state: &Entity<AppState>,
    palette: &ThemePalette,
    cx: &gpui::App,
) -> AnyElement {
    let (update_state, auto_check, ui_phase) = {
        let s = state.read(cx);
        (
            s.update_state.clone(),
            s.draft.check_for_updates,
            s.ui_phase,
        )
    };

    let current_ver = env!("CARGO_PKG_VERSION");
    let default_releases_url = format!("https://github.com/{DEFAULT_GITHUB_REPO}/releases/latest");
    let (headline, detail, pill_text, pill_color, btn_label, btn_primary, btn_disabled, notes_url) =
        match &update_state {
            UpdateState::Idle => (
                format!("Shadhin v{current_ver}"),
                "Click Check for Updates to look for a newer verified release.".to_owned(),
                "Ready",
                palette.text_secondary,
                "Check for Updates".to_owned(),
                true,
                false,
                default_releases_url,
            ),
            UpdateState::Checking { .. } => (
                "Checking for updates…".to_owned(),
                "Contacting GitHub releases securely over HTTPS (rustls).".to_owned(),
                "Checking",
                palette.accent,
                "Checking…".to_owned(),
                false,
                true,
                default_releases_url,
            ),
            UpdateState::UpToDate {
                checked_version, ..
            } => (
                format!("You're up to date (v{checked_version})"),
                "No newer stable Shadhin release is available right now.".to_owned(),
                "Up to date",
                palette.success,
                "Check Again".to_owned(),
                false,
                false,
                default_releases_url,
            ),
            UpdateState::Available(u) => (
                format!("Update available: v{}", u.version),
                format!(
                    "Current version v{current_ver}. Package `{}` will be SHA-256 verified before install.",
                    u.asset_name
                ),
                "Update Ready",
                palette.accent,
                format!("Download v{}", u.version),
                true,
                false,
                u.release_url.clone(),
            ),
            UpdateState::Downloading {
                update,
                progress,
                verifying,
            } => {
                if *verifying {
                    (
                        format!("Verifying v{}…", update.version),
                        format!(
                            "Checking SHA-256 signature & binary integrity for `{}`.",
                            update.asset_name
                        ),
                        "Verifying",
                        palette.accent,
                        "Verifying…".to_owned(),
                        false,
                        true,
                        update.release_url.clone(),
                    )
                } else {
                    let msg = progress.as_ref().map_or_else(
                        || format!("Downloading `{}`…", update.asset_name),
                        |p| {
                            format_download_progress(
                                p.downloaded,
                                p.total,
                                p.started_at.elapsed().as_secs_f32(),
                            )
                        },
                    );
                    (
                        format!("Downloading v{}…", update.version),
                        format!("{} — {msg}", update.asset_name),
                        "Downloading",
                        palette.accent,
                        "Downloading…".to_owned(),
                        false,
                        true,
                        update.release_url.clone(),
                    )
                }
            }
            UpdateState::ReadyToRestart { update, .. } => (
                format!("Shadhin v{} is ready to install!", update.version),
                format!(
                    "Downloaded `{}` and passed strict SHA-256 verification.",
                    update.asset_name
                ),
                "Verified ✓",
                palette.success,
                update.install_kind.action_button_label().to_owned(),
                true,
                false,
                update.release_url.clone(),
            ),
            UpdateState::Error { message, .. } => (
                "Update check failed".to_owned(),
                message.clone(),
                "Error",
                palette.warning,
                "Retry Check".to_owned(),
                true,
                false,
                default_releases_url,
            ),
        };

    // 4-step visual progress tracker (0=none, 1=check, 2=download, 3=verify, 4=ready).
    let active_step: u8 = match &update_state {
        UpdateState::Checking { .. } => 1,
        UpdateState::Downloading {
            verifying: false, ..
        } => 2,
        UpdateState::Downloading {
            verifying: true, ..
        } => 3,
        UpdateState::ReadyToRestart { .. } => 4,
        _ => 0,
    };

    let progress_pct: f32 = match &update_state {
        UpdateState::Checking { .. } => {
            14.0 + ((ui_phase * std::f32::consts::TAU).sin() * 0.5 + 0.5) * 14.0
        }
        UpdateState::Downloading {
            progress,
            verifying,
            ..
        } => {
            let (dl, tot) = progress
                .as_ref()
                .map_or((0, None), |p| (p.downloaded, p.total));
            compute_update_progress_pct(dl, tot, *verifying, false)
        }
        UpdateState::ReadyToRestart { .. } => compute_update_progress_pct(0, None, false, true),
        _ => 0.0,
    };

    let shimmer_offset = ((ui_phase * 1.4).fract() * 0.72).clamp(0.0, 0.72);
    let is_animating = matches!(
        update_state,
        UpdateState::Checking { .. } | UpdateState::Downloading { .. }
    );
    let bar_color = if active_step == 4 {
        palette.success
    } else {
        palette.accent
    };

    let step_pill = |step_num: u8, label: &'static str| {
        let done = active_step > step_num || (active_step == 4 && step_num == 4);
        let active = active_step == step_num && active_step < 4;
        let bg = if done {
            palette.accent_soft
        } else if active {
            palette.bg_elevated
        } else {
            palette.bg_input
        };
        let border = if done {
            palette.success
        } else if active {
            palette.accent
        } else {
            palette.border
        };
        let fg = if done {
            palette.success
        } else if active {
            palette.text_primary
        } else {
            palette.text_secondary
        };
        div()
            .px_2()
            .py_1()
            .rounded_full()
            .bg(bg)
            .border_1()
            .border_color(border)
            .text_xs()
            .font_weight(if done || active {
                gpui::FontWeight::SEMIBOLD
            } else {
                gpui::FontWeight::NORMAL
            })
            .text_color(fg)
            .child(if done {
                format!("✓ {label}")
            } else {
                format!("{step_num}. {label}")
            })
    };

    let progress_panel = (active_step > 0).then(|| {
        let pct_label = if matches!(update_state, UpdateState::Checking { .. }) {
            "Checking…".to_owned()
        } else if matches!(
            update_state,
            UpdateState::Downloading {
                verifying: true,
                ..
            }
        ) {
            "96% · Verifying".to_owned()
        } else if active_step == 4 {
            "100% · Complete".to_owned()
        } else {
            format!("{:.0}%", progress_pct)
        };
        div()
            .w_full()
            .p_3()
            .rounded_md()
            .bg(palette.bg_input)
            .border_1()
            .border_color(bar_color)
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_1p5()
                            .child(step_pill(1, "Check"))
                            .child(step_pill(2, "Download"))
                            .child(step_pill(3, "Verify SHA-256"))
                            .child(step_pill(4, "Ready")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(bar_color)
                            .child(pct_label),
                    ),
            )
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(9.))
                    .rounded_full()
                    .bg(palette.bg_elevated)
                    .overflow_hidden()
                    .child(
                        div()
                            .relative()
                            .h_full()
                            .w(gpui::relative((progress_pct / 100.0).clamp(0.04, 1.0)))
                            .rounded_full()
                            .bg(bar_color)
                            .overflow_hidden()
                            .when(is_animating, |bar| {
                                bar.child(
                                    div()
                                        .absolute()
                                        .top_0()
                                        .bottom_0()
                                        .left(gpui::relative(shimmer_offset))
                                        .w(gpui::relative(0.28))
                                        .rounded_full()
                                        .bg(gpui::rgba(0xffffff55)),
                                )
                            }),
                    ),
            )
    });

    let st_primary = state.clone();
    let act_state = update_state;
    let status_card = section_card(
        "Shadhin Updates",
        Some("Verified in-app updates over HTTPS with live download progress and SHA-256 checks."),
        palette,
    )
    .child(
        div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex_1()
                    .min_w(px(200.))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(palette.text_primary)
                                    .child(headline),
                            )
                            .child(status_dot_pill(pill_text, pill_color, palette)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_secondary)
                            .child(detail),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(action_button(
                        "upd-primary-btn",
                        btn_label,
                        btn_primary,
                        palette,
                        move |_, _, cx| {
                            if btn_disabled {
                                return;
                            }
                            st_primary.update(cx, |s, cx| match act_state {
                                UpdateState::Available(_) => s.download_available_update(cx),
                                UpdateState::ReadyToRestart { .. } => s.restart_to_apply_update(cx),
                                UpdateState::Checking { .. } | UpdateState::Downloading { .. } => {}
                                _ => s.check_for_updates(true, cx),
                            });
                        },
                    ))
                    .child(action_button(
                        "upd-release-notes",
                        "Release Notes",
                        false,
                        palette,
                        move |_, _, _| open_url_in_browser(&notes_url),
                    )),
            ),
    )
    .when_some(progress_panel, |card, panel| card.child(panel));

    let prefs_card = section_card(
        "Update Preferences",
        Some("Offline-first by default — Shadhin never connects to the internet unless you opt in."),
        palette,
    )
    .child(toggle_row(
        "upd-auto-check",
        "Check for updates automatically",
        "Periodically checks GitHub Releases silently in the background without auto-installing.",
        auto_check,
        palette,
        {
            let st = state.clone();
            move |_, _, cx| {
                st.update(cx, |s, cx| {
                    s.draft.check_for_updates = !s.draft.check_for_updates;
                    cx.notify();
                });
            }
        },
    ))
    .child(info_banner(
        "Every downloaded installer is verified against GitHub's SHA-256 manifest and binary magic header before launching. Zero telemetry or keystrokes are ever sent.",
        false,
        palette,
    ));

    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_4()
        .child(status_card)
        .child(prefs_card)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::compute_update_progress_pct;

    #[test]
    fn computes_bounded_update_progress_across_stages() {
        assert_eq!(compute_update_progress_pct(0, Some(100), false, false), 4.0);
        assert_eq!(
            compute_update_progress_pct(50, Some(100), false, false),
            46.0
        );
        assert_eq!(
            compute_update_progress_pct(500, Some(100), false, false),
            92.0
        );
        assert_eq!(compute_update_progress_pct(10, Some(0), false, false), 35.0);
        assert_eq!(compute_update_progress_pct(10, None, false, false), 35.0);
        assert_eq!(
            compute_update_progress_pct(100, Some(100), true, false),
            96.0
        );
        assert_eq!(
            compute_update_progress_pct(100, Some(100), false, true),
            100.0
        );
    }
}

use std::time::Instant;

use gpui::{
    App, AppContext, Bounds, Context, Entity, FontWeight, SharedString, Window,
    WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowKind, WindowOptions, div,
    point, prelude::*, px, size,
};

use crate::app_state::AppState;
use crate::top_bar::{TOP_BAR_HEIGHT_PX, TOP_BAR_WIDTH_PX};
use crate::utility_window::{OVERLAY_APP_ID, configure_click_through_toast_window};

pub const BUBBLE_WIDTH_PX: f32 = 360.0;
pub const BUBBLE_HEIGHT_PX: f32 = 52.0;
pub const BUBBLE_FLASH_MS: u64 = 1200;
const BUBBLE_MAX_CHARS: usize = 44;

/// Truncates live transcript text cleanly on UTF-8 char boundaries for the floating pill.
pub fn format_bubble_text(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() || max_chars == 0 {
        return String::new();
    }
    let total = trimmed.chars().count();
    if total <= max_chars {
        return trimmed.to_owned();
    }
    let keep = max_chars.saturating_sub(1);
    let tail: String = trimmed.chars().skip(total - keep).collect();
    format!("…{tail}")
}

/// Non-activating, click-through translucent live voice transcript pill.
pub struct TranscriptBubbleWindow {
    state: Entity<AppState>,
}

impl TranscriptBubbleWindow {
    fn new(state: Entity<AppState>) -> Self {
        Self { state }
    }
}

impl gpui::Render for TranscriptBubbleWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (palette, ui_font, listening, rms, ui_phase, partial, last_commit, abstain_hint) = {
            let st = self.state.read(cx);
            (
                st.palette(),
                SharedString::from(st.draft.ui_font.clone()),
                st.voice_listening,
                st.voice_rms,
                st.ui_phase,
                st.voice_partial.clone(),
                st.voice_last_commit.clone(),
                st.voice_abstain_hint.clone(),
            )
        };

        let (accent, display_text, sub_label) = if !partial.is_empty() {
            (
                palette.success,
                format_bubble_text(&partial, BUBBLE_MAX_CHARS),
                "Listening live…",
            )
        } else if let Some(hint) = abstain_hint.as_deref() {
            (
                palette.warning,
                format_bubble_text(hint, BUBBLE_MAX_CHARS),
                "Safe abstain",
            )
        } else if listening {
            if !last_commit.is_empty() {
                (
                    palette.success,
                    format!(
                        "✓ {}",
                        format_bubble_text(&last_commit, BUBBLE_MAX_CHARS - 2)
                    ),
                    "Listening… বলুন",
                )
            } else {
                (
                    palette.success,
                    "Listening… বাংলায় বলুন".to_owned(),
                    "100% local · offline",
                )
            }
        } else {
            (
                palette.accent,
                format!(
                    "✓ {}",
                    format_bubble_text(&last_commit, BUBBLE_MAX_CHARS - 2)
                ),
                "Committed",
            )
        };

        let indicator = if listening {
            let amp = rms.clamp(0.08, 1.0);
            let heights = [0.45_f32, 0.85, 1.0, 0.72, 0.50];
            let mut eq = div().flex_shrink_0().flex().items_center().gap(px(2.));
            for (i, scale_h) in heights.iter().enumerate() {
                let wave = ((ui_phase * std::f32::consts::TAU + i as f32 * 1.15).sin() * 0.5 + 0.5)
                    * 0.65
                    + 0.35;
                let h_px = (5.0 + 16.0 * amp * scale_h * wave).clamp(5.0, 21.0);
                eq = eq.child(
                    div()
                        .w(px(3.))
                        .h(px(h_px))
                        .rounded_full()
                        .bg(palette.success),
                );
            }
            eq.into_any_element()
        } else {
            div()
                .flex_shrink_0()
                .w(px(10.))
                .h(px(10.))
                .rounded_full()
                .bg(accent)
                .into_any_element()
        };

        div()
            .size_full()
            .p(px(2.))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .w_full()
                    .h_full()
                    .px_3()
                    .rounded_full()
                    .bg(palette.bg_surface)
                    .border_1()
                    .border_color(accent)
                    .font_family(ui_font)
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .child(indicator)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .justify_center()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.text_primary)
                                    .truncate()
                                    .child(display_text),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(palette.text_secondary)
                                    .truncate()
                                    .child(sub_label),
                            ),
                    ),
            )
    }
}

fn bubble_bounds(state: &AppState, cx: &App) -> Bounds<gpui::Pixels> {
    if let Some(display) = cx.primary_display() {
        let db = display.bounds();
        let ox = f32::from(db.origin.x);
        let oy = f32::from(db.origin.y);
        let dw = f32::from(db.size.width);
        let dh = f32::from(db.size.height);

        let (raw_x, raw_y) =
            if state.top_bar_visible && state.saved.top_bar_x >= 0 && state.saved.top_bar_y >= 0 {
                let tb_x = state.saved.top_bar_x as f32;
                let tb_y = state.saved.top_bar_y as f32;
                (
                    tb_x + (TOP_BAR_WIDTH_PX - BUBBLE_WIDTH_PX) * 0.5,
                    tb_y + TOP_BAR_HEIGHT_PX + 10.0,
                )
            } else {
                (
                    ox + (dw - BUBBLE_WIDTH_PX) * 0.5,
                    oy + dh - BUBBLE_HEIGHT_PX - 138.0,
                )
            };
        let max_x = (ox + dw - BUBBLE_WIDTH_PX - 8.0).max(ox + 8.0);
        let max_y = (oy + dh - BUBBLE_HEIGHT_PX - 24.0).max(oy + 24.0);
        let x = raw_x.clamp(ox + 8.0, max_x);
        let y = raw_y.clamp(oy + 24.0, max_y);
        Bounds::new(
            point(px(x), px(y)),
            size(px(BUBBLE_WIDTH_PX), px(BUBBLE_HEIGHT_PX)),
        )
    } else {
        Bounds::new(
            point(px(460.), px(540.)),
            size(px(BUBBLE_WIDTH_PX), px(BUBBLE_HEIGHT_PX)),
        )
    }
}

/// Opens, updates in place, or cleanly dismisses the click-through live voice transcript bubble.
pub fn sync_transcript_bubble(state: &Entity<AppState>, cx: &mut App) {
    let (listening, flash_until, has_flash_content, existing, bounds) = {
        let st = state.read(cx);
        let has_content = !st.voice_last_commit.is_empty() || st.voice_abstain_hint.is_some();
        (
            st.voice_listening,
            st.transcript_bubble_flash_until,
            has_content,
            st.transcript_bubble_window,
            bubble_bounds(st, cx),
        )
    };

    let now = Instant::now();
    let flash_active = flash_until.is_some_and(|deadline| now < deadline) && has_flash_content;
    let should_show = listening || flash_active;

    if !should_show {
        let to_close = state.update(cx, |st, _| {
            st.transcript_bubble_flash_until = None;
            st.transcript_bubble_window.take()
        });
        if let Some(handle) = to_close {
            let _ = handle.update(cx, |_, win, _| win.remove_window());
        }
        return;
    }

    if let Some(handle) = existing
        && handle.update(cx, |_, _, cx| cx.notify()).is_ok()
    {
        return;
    }

    let state_clone = state.clone();
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        kind: WindowKind::PopUp,
        app_id: Some(OVERLAY_APP_ID.to_owned()),
        titlebar: None,
        focus: false,
        show: true,
        is_movable: false,
        is_resizable: false,
        window_decorations: Some(WindowDecorations::Client),
        window_background: WindowBackgroundAppearance::Transparent,
        ..Default::default()
    };

    if let Ok(handle) = cx.open_window(opts, |window, cx| {
        configure_click_through_toast_window(window);
        cx.new(|_| TranscriptBubbleWindow::new(state_clone.clone()))
    }) {
        state.update(cx, |st, _| {
            st.transcript_bubble_window = Some(handle);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::format_bubble_text;

    #[test]
    fn truncates_bengali_tail_on_char_boundaries() {
        assert_eq!(format_bubble_text("   ", 20), "");
        assert_eq!(format_bubble_text("বাংলা", 0), "");
        assert_eq!(format_bubble_text("আমি বাংলা লিখছি", 20), "আমি বাংলা লিখছি");

        let long = "আমি প্রতিদিন বাংলায় সুন্দর করে লিখছি এবং বলছি";
        let cut = format_bubble_text(long, 12);
        assert!(cut.starts_with('…'));
        assert_eq!(cut.chars().count(), 12);
        assert!(cut.ends_with("বলছি"));
    }
}

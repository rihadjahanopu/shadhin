use std::time::Instant;

use bangla_core::{LayoutKind, NumeralMode};
use gpui::{
    App, AppContext, Bounds, Context, Entity, FontWeight, SharedString, Window,
    WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowKind, WindowOptions, div,
    point, prelude::*, px, size,
};

use crate::app_state::AppState;
use crate::utility_window::{OVERLAY_APP_ID, configure_click_through_toast_window};

pub const TOAST_WIDTH_PX: f32 = 256.0;
pub const TOAST_HEIGHT_PX: f32 = 54.0;
pub const TOAST_DURATION_MS: u64 = 1200;

/// Visual accent category for transient mode, layout, and numeral switch notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastTone {
    Bangla,
    English,
    Layout,
    Numeral,
}

/// Content shown inside the transient non-activating bottom-center toast pill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToastPayload {
    pub badge: SharedString,
    pub title: SharedString,
    pub subtitle: SharedString,
    pub tone: ToastTone,
}

impl ToastPayload {
    pub fn for_mode(bangla_mode: bool, layout: LayoutKind) -> Self {
        if bangla_mode {
            Self {
                badge: "বা".into(),
                title: "বাংলা মোড".into(),
                subtitle: format!("{} · F12", layout.display_name()).into(),
                tone: ToastTone::Bangla,
            }
        } else {
            Self {
                badge: "EN".into(),
                title: "English Mode".into(),
                subtitle: "Pass-through · F12".into(),
                tone: ToastTone::English,
            }
        }
    }

    pub fn for_layout(layout: LayoutKind) -> Self {
        let badge = match layout {
            LayoutKind::Phonetic => "ফো",
            LayoutKind::SylhetiPhonetic => "সি",
            LayoutKind::Probhat => "প্র",
            LayoutKind::Jatiya => "জা",
            _ => "KB",
        };
        Self {
            badge: badge.into(),
            title: format!("Layout: {}", layout.display_name()).into(),
            subtitle: "Ctrl+Shift+L".into(),
            tone: ToastTone::Layout,
        }
    }

    pub fn for_numeral(numeral: NumeralMode) -> Self {
        match numeral {
            NumeralMode::Bengali => Self {
                badge: "১২৩".into(),
                title: "সংখ্যা: ০-৯".into(),
                subtitle: "Bengali Digits".into(),
                tone: ToastTone::Numeral,
            },
            NumeralMode::Ascii => Self {
                badge: "123".into(),
                title: "Numerals: 0-9".into(),
                subtitle: "English Digits".into(),
                tone: ToastTone::Numeral,
            },
        }
    }
}

/// Non-activating, click-through translucent toast pill confirming live IME state changes.
pub struct ToastWindow {
    state: Entity<AppState>,
    payload: ToastPayload,
}

impl ToastWindow {
    fn new(state: Entity<AppState>, payload: ToastPayload) -> Self {
        Self { state, payload }
    }
}

impl gpui::Render for ToastWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let st = self.state.read(cx);
        let palette = st.palette();
        let ui_font: SharedString = st.draft.ui_font.clone().into();
        let accent = match self.payload.tone {
            ToastTone::Bangla => palette.success,
            ToastTone::English => palette.accent,
            ToastTone::Layout => palette.accent_secondary,
            ToastTone::Numeral => palette.warning,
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
                    .rounded_xl()
                    .bg(palette.bg_surface)
                    .border_1()
                    .border_color(accent)
                    .font_family(ui_font)
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .min_w(px(38.))
                            .h(px(32.))
                            .px_2()
                            .rounded_lg()
                            .bg(accent)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(palette.text_on_accent)
                            .child(self.payload.badge.clone()),
                    )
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
                                    .child(self.payload.title.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(palette.text_secondary)
                                    .truncate()
                                    .child(self.payload.subtitle.clone()),
                            ),
                    ),
            )
    }
}

fn toast_bounds(cx: &App) -> Bounds<gpui::Pixels> {
    if let Some(display) = cx.primary_display() {
        let db = display.bounds();
        let x = f32::from(db.origin.x) + (f32::from(db.size.width) - TOAST_WIDTH_PX) * 0.5;
        let y = (f32::from(db.origin.y) + f32::from(db.size.height) - TOAST_HEIGHT_PX - 76.0)
            .max(f32::from(db.origin.y) + 24.0);
        Bounds::new(
            point(px(x), px(y)),
            size(px(TOAST_WIDTH_PX), px(TOAST_HEIGHT_PX)),
        )
    } else {
        Bounds::new(
            point(px(520.), px(620.)),
            size(px(TOAST_WIDTH_PX), px(TOAST_HEIGHT_PX)),
        )
    }
}

/// Opens, updates in place, or auto-dismisses the transient mode/layout toast window
/// safely outside `AppState::update` callbacks.
pub fn sync_toast_window(state: &Entity<AppState>, cx: &mut App) {
    let (seq, displayed_seq, expires_at, payload, existing) = {
        let st = state.read(cx);
        (
            st.toast_seq,
            st.toast_displayed_seq,
            st.toast_expires_at,
            st.toast_payload.clone(),
            st.toast_window,
        )
    };

    if expires_at.is_some_and(|deadline| Instant::now() >= deadline) {
        let to_close = state.update(cx, |st, _| {
            st.toast_expires_at = None;
            st.toast_payload = None;
            st.toast_displayed_seq = st.toast_seq;
            st.toast_window.take()
        });
        if let Some(handle) = to_close {
            let _ = handle.update(cx, |_, win, _| win.remove_window());
        }
        return;
    }

    if seq == displayed_seq {
        return;
    }
    let Some(payload) = payload else {
        return;
    };

    if let Some(handle) = existing {
        let payload_upd = payload.clone();
        if handle
            .update(cx, |view, _win, cx| {
                view.payload = payload_upd;
                cx.notify();
            })
            .is_ok()
        {
            state.update(cx, |st, _| {
                st.toast_displayed_seq = seq;
            });
            return;
        }
    }

    let bounds = toast_bounds(cx);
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
        cx.new(|_| ToastWindow::new(state_clone.clone(), payload))
    }) {
        state.update(cx, |st, _| {
            st.toast_window = Some(handle);
            st.toast_displayed_seq = seq;
        });
    } else {
        state.update(cx, |st, _| {
            st.toast_displayed_seq = seq;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toast_payloads_format_mode_layout_and_numeral_cleanly() {
        let bn = ToastPayload::for_mode(true, LayoutKind::Phonetic);
        assert_eq!(bn.badge.as_ref(), "বা");
        assert_eq!(bn.tone, ToastTone::Bangla);
        assert!(bn.subtitle.contains("Phonetic"));

        let en = ToastPayload::for_mode(false, LayoutKind::Phonetic);
        assert_eq!(en.badge.as_ref(), "EN");
        assert_eq!(en.tone, ToastTone::English);

        let probhat = ToastPayload::for_layout(LayoutKind::Probhat);
        assert_eq!(probhat.badge.as_ref(), "প্র");
        assert!(probhat.title.contains("Probhat"));

        let num = ToastPayload::for_numeral(NumeralMode::Bengali);
        assert_eq!(num.badge.as_ref(), "১২৩");
        assert_eq!(num.tone, ToastTone::Numeral);
    }
}

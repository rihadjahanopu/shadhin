mod app_state;
mod layout_viewer;
mod settings_window;
mod tabs;
mod text_field;
mod top_bar;
mod ui_widgets;

use std::time::Duration;

use bangla_gui_support::tray::TrayController;
use gpui::{App, QuitMode};
use gpui::prelude::*;
use gpui_platform::application;

use crate::app_state::{
    handle_tray_actions, open_or_focus_settings, toggle_top_bar_window, AppState,
};

fn main() {
    let tray_only = std::env::args().any(|a| a == "--tray");
    application()
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            cx.set_quit_mode(QuitMode::Explicit);
            let initial = AppState::bootstrap();
            let tray = TrayController::init(
                initial.bangla_mode,
                initial.draft.layout,
                initial.draft.phonetic.auto_correct,
                initial.top_bar_visible,
            );
            let start_in_tray = initial.draft.start_in_tray;
            let state = cx.new(|_| {
                let mut st = initial;
                st.tray = Some(tray);
                st
            });

            let state_closed = state.clone();
            cx.on_window_closed(move |cx, window_id| {
                state_closed.update(cx, |st, cx| {
                    let mut sync_tray = false;
                    if st.settings_window.is_some_and(|h| h.window_id() == window_id) {
                        st.settings_window = None;
                    }
                    if st.top_bar_window.is_some_and(|h| h.window_id() == window_id) {
                        st.top_bar_window = None;
                        st.top_bar_visible = false;
                        sync_tray = true;
                    }
                    if st
                        .layout_viewer_window
                        .is_some_and(|h| h.window_id() == window_id)
                    {
                        st.layout_viewer_window = None;
                    }
                    if sync_tray {
                        st.sync_tray();
                    }
                    cx.notify();
                });
            })
            .detach();

            // Open Avro Settings UI (and Floating Top Bar unless Start Minimized in Tray is set).
            if !start_in_tray {
                toggle_top_bar_window(&state, true, cx);
            }
            if !tray_only {
                open_or_focus_settings(&state, None, cx);
            }

        // Non-blocking periodic tray + Voice Host pump on GPUI's background executor.
        let state_poll = state.clone();
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(30)).await;
                let pending = cx.update(|app| {
                    state_poll
                        .read(app)
                        .tray
                        .as_ref()
                        .map(TrayController::poll_actions)
                        .unwrap_or_default()
                });
                if !pending.is_empty() {
                    cx.update(|app| handle_tray_actions(&state_poll, pending, app));
                }
                cx.update(|app| {
                    state_poll.update(app, |st, cx| st.pump_voice_tick(cx));
                });
            }
        })
        .detach();
    });
}

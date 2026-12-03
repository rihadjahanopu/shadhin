mod app_state;
mod layout_viewer;
mod settings_window;
mod tabs;
mod text_field;
mod top_bar;
mod ui_widgets;

use std::time::Duration;

use bangla_gui_support::tray::TrayController;
use gpui::App;
use gpui::prelude::*;
use gpui_platform::application;

use crate::app_state::{
    handle_tray_actions, open_or_focus_settings, toggle_top_bar_window, AppState,
};

fn main() {
    application().run(|cx: &mut App| {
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

        // Open Avro Settings UI (and Floating Top Bar unless Start Minimized in Tray is set).
        if !start_in_tray {
            toggle_top_bar_window(&state, true, cx);
        }
        open_or_focus_settings(&state, None, cx);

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

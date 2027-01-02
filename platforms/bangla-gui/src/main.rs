#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod about_dialog;
mod app_state;
mod clipboard_mgr;
mod command_palette;
mod emoji_picker;
mod i18n;
mod icons;
mod layout_viewer;
mod self_update;
mod settings_search;
mod settings_window;
mod tabs;
mod text_field;
mod toast;
mod top_bar;
mod transcript_bubble;
mod ui_widgets;
mod utility_window;
mod welcome_wizard;

use std::time::{Duration, Instant};

use bangla_core::{
    VoiceInboundCommand, default_config_dir, load_config_dir, migrate_legacy_config_if_needed,
};
use bangla_gui_support::single_instance::{
    InstanceAcquisition, InstanceCommand, SingleInstanceGuard,
};
use bangla_gui_support::tray::TrayController;
use gpui::prelude::*;
use gpui::{App, QuitMode};
use gpui_platform::application;

use crate::app_state::{
    AppState, ensure_linux_im_configured_async, handle_tray_actions, open_emoji_picker,
    open_layout_viewer, open_or_focus_settings, toggle_top_bar_window,
};

#[cfg(all(target_os = "windows", not(debug_assertions)))]
fn attach_parent_console_if_needed() {
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(n_std_handle: u32) -> isize;
        fn AttachConsole(dw_process_id: u32) -> i32;
    }
    // Preserve redirected stdout (pipes/files); only attach when launched interactively with no handle.
    unsafe {
        if GetStdHandle(STD_OUTPUT_HANDLE) == 0 {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

#[cfg(target_os = "windows")]
fn sync_local_timezone_offset() {
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct TimeZoneInformation {
        bias: i32,
        standard_name: [u16; 32],
        standard_date: [u16; 8],
        standard_bias: i32,
        daylight_name: [u16; 32],
        daylight_date: [u16; 8],
        daylight_bias: i32,
    }
    const _: () = assert!(std::mem::size_of::<TimeZoneInformation>() == 172);
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetTimeZoneInformation(lp_time_zone_information: *mut TimeZoneInformation) -> u32;
    }
    let mut tzi = TimeZoneInformation::default();
    let mode = unsafe { GetTimeZoneInformation(&mut tzi) };
    let effective_bias_min = match mode {
        0 => tzi.bias,
        1 => tzi.bias.saturating_add(tzi.standard_bias),
        2 => tzi.bias.saturating_add(tzi.daylight_bias),
        _ => return,
    };
    bangla_core::set_local_utc_offset_secs(effective_bias_min.saturating_mul(-60));
}

#[cfg(not(windows))]
fn sync_local_timezone_offset() {
    bangla_core::sync_unix_local_timezone_offset();
}

fn main() {
    sync_local_timezone_offset();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        #[cfg(all(target_os = "windows", not(debug_assertions)))]
        attach_parent_console_if_needed();
        println!("shadhin {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let is_doctor =
        args.iter().any(|a| a == "--doctor") || args.first().is_some_and(|a| a == "doctor");
    if is_doctor {
        #[cfg(all(target_os = "windows", not(debug_assertions)))]
        attach_parent_console_if_needed();
        migrate_legacy_config_if_needed();
        let report = bangla_gui_support::doctor::ShadhinDoctorReport::collect(None);
        if args.iter().any(|a| a == "--json") {
            print!("{}", report.to_json_pretty());
        } else {
            print!("{}", report.to_summary());
        }
        return;
    }

    let tray_only = args.iter().any(|a| a == "--tray");
    let show_top_bar = args.iter().any(|a| a == "--top-bar");
    migrate_legacy_config_if_needed();

    let cmd_if_running = if show_top_bar {
        InstanceCommand::ShowTopBar
    } else if tray_only {
        InstanceCommand::Ping
    } else {
        InstanceCommand::OpenSettings
    };
    let instance_guard = match SingleInstanceGuard::acquire_default(cmd_if_running) {
        Ok(InstanceAcquisition::Primary(guard)) => Some(guard),
        Ok(InstanceAcquisition::AlreadyRunningNotified) => return,
        Err(_) => None,
    };

    let log_startup = std::env::var_os("SHADHIN_LOG_STARTUP").is_some_and(|v| v == "1");
    let t0 = Instant::now();
    let config_dir =
        default_config_dir().unwrap_or_else(|| std::env::temp_dir().join("shadhin-config"));
    let saved = load_config_dir(&config_dir);
    if saved.activation.auto_activate {
        ensure_linux_im_configured_async(false);
    }

    application()
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            cx.set_quit_mode(QuitMode::Explicit);
            // Register the OS system tray FIRST before loading dictionaries, windows, or shaders.
            let tray = TrayController::init(
                saved.start_bangla_mode,
                saved.layout,
                saved.phonetic.auto_correct,
                !saved.start_in_tray,
            );
            if log_startup {
                eprintln!("[startup] tray_init={}ms", t0.elapsed().as_millis());
            }
            let start_in_tray = saved.start_in_tray;
            let run_at_startup = saved.run_at_startup;
            let initial = AppState::bootstrap(config_dir, saved);
            if log_startup {
                eprintln!("[startup] bootstrap={}ms", t0.elapsed().as_millis());
            }
            let state = cx.new(|_| {
                let mut st = initial;
                st.tray = Some(tray);
                st
            });

            let state_closed = state.clone();
            cx.on_window_closed(move |cx, window_id| {
                let (close_tip, should_notify, has_regular_window) =
                    state_closed.update(cx, |st, _| {
                        let mut sync_tray = false;
                        let mut close_tip = None;
                        let mut should_notify = false;
                        if st
                            .settings_window
                            .is_some_and(|h| h.window_id() == window_id)
                        {
                            st.settings_window = None;
                            should_notify = true;
                        }
                        if st
                            .top_bar_window
                            .is_some_and(|h| h.window_id() == window_id)
                        {
                            st.top_bar_window = None;
                            st.top_bar_visible = false;
                            close_tip = st.top_bar_tooltip_window.take();
                            sync_tray = true;
                            should_notify = true;
                        } else if st
                            .top_bar_tooltip_window
                            .is_some_and(|h| h.window_id() == window_id)
                        {
                            st.top_bar_tooltip_window = None;
                        }
                        if st
                            .layout_viewer_window
                            .is_some_and(|h| h.window_id() == window_id)
                        {
                            st.layout_viewer_window = None;
                            should_notify = true;
                        }
                        if st
                            .emoji_picker_window
                            .is_some_and(|h| h.window_id() == window_id)
                        {
                            st.emoji_picker_window = None;
                            should_notify = true;
                        }
                        if st.toast_window.is_some_and(|h| h.window_id() == window_id) {
                            st.toast_window = None;
                        }
                        if sync_tray {
                            st.sync_tray();
                        }
                        let has_regular_window =
                            st.settings_window.is_some() || st.layout_viewer_window.is_some();
                        (close_tip, should_notify, has_regular_window)
                    });
                crate::utility_window::sync_macos_activation_policy(has_regular_window, cx);
                if should_notify {
                    state_closed.update(cx, |_, cx| cx.notify());
                }
                if let Some(tip) = close_tip {
                    let _ = tip.update(cx, |_, win, _| win.remove_window());
                }
            })
            .detach();

            // Open Shadhin Settings UI (and Floating Top Bar unless Start Minimized in Tray is set).
            crate::utility_window::sync_macos_activation_policy(!tray_only && !show_top_bar, cx);
            if show_top_bar || !start_in_tray {
                toggle_top_bar_window(&state, true, cx);
            }
            if !tray_only && !show_top_bar {
                open_or_focus_settings(&state, None, cx);
            }
            if log_startup {
                eprintln!("[startup] first_window={}ms", t0.elapsed().as_millis());
            }
            state.update(cx, |st, _| st.ensure_syloti_font_probe());
            if run_at_startup {
                std::thread::Builder::new()
                    .name("shadhin-autostart-heal".to_owned())
                    .spawn(|| {
                        let _ = bangla_gui_support::autostart::reconcile_autostart_if_needed(true);
                    })
                    .ok();
            }

            // Non-blocking adaptive single-instance wakeup + tray + Voice Host + opt-in updater pump.
            // Coalesces work into one `cx.update` per tick and sleeps 200 ms when idle (`30 ms` active),
            // using `Instant` wall-clock deadlines so timings match the original 30 ms loop exactly.
            let state_poll = state.clone();
            cx.spawn(async move |cx| {
                let _guard = instance_guard;
                let auto_update_due = Instant::now() + Duration::from_secs(8);
                let mut next_poll_ms = 200u64;
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(next_poll_ms))
                        .await;
                    let instance_cmds = _guard
                        .as_ref()
                        .map(SingleInstanceGuard::poll_commands)
                        .unwrap_or_default();
                    let due_update = Instant::now() >= auto_update_due;
                    let fast_poll = cx.update(|app| {
                        for cmd in instance_cmds {
                            match cmd {
                                InstanceCommand::OpenSettings => {
                                    open_or_focus_settings(&state_poll, None, app);
                                }
                                InstanceCommand::ShowTopBar => {
                                    toggle_top_bar_window(&state_poll, true, app);
                                }
                                InstanceCommand::Ping => {}
                            }
                        }
                        let pending = state_poll
                            .read(app)
                            .tray
                            .as_ref()
                            .map(TrayController::poll_actions)
                            .unwrap_or_default();
                        if !pending.is_empty() {
                            handle_tray_actions(&state_poll, pending, app);
                        }
                        let ui_cmds = state_poll.update(app, |st, cx| {
                            if due_update
                                && st.saved.check_for_updates
                                && !st.auto_update_check_done
                            {
                                st.auto_update_check_done = true;
                                st.check_for_updates(false, cx);
                            }
                            st.pump_update_events(cx);
                            st.pump_voice_tick(cx)
                        });
                        toast::sync_toast_window(&state_poll, app);
                        transcript_bubble::sync_transcript_bubble(&state_poll, app);
                        app_state::sync_layout_viewer_closed_state(&state_poll, app);
                        for cmd in ui_cmds {
                            match cmd {
                                VoiceInboundCommand::ToggleTopBar => {
                                    toggle_top_bar_window(&state_poll, false, app);
                                }
                                VoiceInboundCommand::OpenLayoutViewer => {
                                    open_layout_viewer(&state_poll, false, app);
                                }
                                VoiceInboundCommand::OpenEmojiPicker => {
                                    open_emoji_picker(&state_poll, app);
                                }
                                VoiceInboundCommand::ToggleListening => {}
                            }
                        }
                        state_poll.read(app).needs_fast_poll()
                    });
                    next_poll_ms = if fast_poll { 30 } else { 200 };
                }
            })
            .detach();
        });
}

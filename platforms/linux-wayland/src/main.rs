//! Bangla IME Wayland `zwp_input_method_v2` client binary (`bangla-wayland`).
//!
//! Targets wlroots compositors (Sway, Hyprland, River) and KDE KWin.
//! GNOME Mutter does not expose `zwp_input_method_v2`; use `bangla-ibus` there.

use std::error::Error;
use std::os::fd::AsFd;

use bangla_wayland::{WaylandCommand, WaylandImeState};
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_keyboard, wl_registry, wl_seat};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols_misc::zwp_input_method_v2::client::{
    zwp_input_method_keyboard_grab_v2, zwp_input_method_manager_v2, zwp_input_method_v2,
};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1, zwp_virtual_keyboard_v1,
};

struct App {
    ime: WaylandImeState,
    input_method: Option<zwp_input_method_v2::ZwpInputMethodV2>,
    keyboard_grab: Option<zwp_input_method_keyboard_grab_v2::ZwpInputMethodKeyboardGrabV2>,
    virtual_keyboard: Option<zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1>,
    running: bool,
}

impl App {
    fn new() -> Self {
        Self {
            ime: WaylandImeState::new(),
            input_method: None,
            keyboard_grab: None,
            virtual_keyboard: None,
            running: true,
        }
    }

    fn execute_commands(&mut self, cmds: Vec<WaylandCommand>) {
        for cmd in cmds {
            match cmd {
                WaylandCommand::SetPreedit {
                    text,
                    cursor_begin,
                    cursor_end,
                } => {
                    if let Some(im) = &self.input_method {
                        im.set_preedit_string(text, cursor_begin, cursor_end);
                    }
                }
                WaylandCommand::CommitString(text) => {
                    if let Some(im) = &self.input_method {
                        im.commit_string(text);
                    }
                }
                WaylandCommand::CommitState(serial) => {
                    if let Some(im) = &self.input_method {
                        im.commit(serial);
                    }
                }
                WaylandCommand::ForwardVirtualKey { time, key, pressed } => {
                    if let Some(vk) = &self.virtual_keyboard {
                        let state = if pressed {
                            u32::from(wl_keyboard::KeyState::Pressed)
                        } else {
                            u32::from(wl_keyboard::KeyState::Released)
                        };
                        vk.key(time, key, state);
                    }
                }
                WaylandCommand::UpdateCandidates { .. } => {
                    // Candidate popup surface rendering hook (`zwp_input_popup_surface_v2`).
                }
            }
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for App {
    fn event(
        _state: &mut Self,
        _proxy: &wl_registry::WlRegistry,
        _event: wl_registry::Event,
        _data: &GlobalListContents,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(App: ignore wl_seat::WlSeat);
delegate_noop!(App: ignore zwp_input_method_manager_v2::ZwpInputMethodManagerV2);
delegate_noop!(App: ignore zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1);
delegate_noop!(App: ignore zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1);

impl Dispatch<zwp_input_method_v2::ZwpInputMethodV2, ()> for App {
    fn event(
        state: &mut Self,
        proxy: &zwp_input_method_v2::ZwpInputMethodV2,
        event: zwp_input_method_v2::Event,
        _data: &(),
        _conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            zwp_input_method_v2::Event::Activate => {
                state.ime.on_activate();
            }
            zwp_input_method_v2::Event::Deactivate => {
                state.ime.on_deactivate();
            }
            zwp_input_method_v2::Event::SurroundingText { .. } => {
                state.ime.on_surrounding_text();
            }
            zwp_input_method_v2::Event::Done => {
                let cmds = state.ime.on_done();
                if state.ime.is_active() && state.keyboard_grab.is_none() {
                    state.keyboard_grab = Some(proxy.grab_keyboard(qh, ()));
                } else if !state.ime.is_active() {
                    if let Some(grab) = state.keyboard_grab.take() {
                        grab.release();
                    }
                }
                state.execute_commands(cmds);
            }
            zwp_input_method_v2::Event::Unavailable => {
                let cmds = state.ime.on_unavailable();
                state.execute_commands(cmds);
                if let Some(grab) = state.keyboard_grab.take() {
                    grab.release();
                }
                proxy.destroy();
                state.input_method = None;
                state.running = false;
            }
            _ => {}
        }
    }
}

impl Dispatch<zwp_input_method_keyboard_grab_v2::ZwpInputMethodKeyboardGrabV2, ()> for App {
    fn event(
        state: &mut Self,
        _proxy: &zwp_input_method_keyboard_grab_v2::ZwpInputMethodKeyboardGrabV2,
        event: zwp_input_method_keyboard_grab_v2::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            zwp_input_method_keyboard_grab_v2::Event::Keymap { format, fd, size } => {
                if let Some(vk) = &state.virtual_keyboard {
                    vk.keymap(u32::from(format), fd.as_fd(), size);
                }
            }
            zwp_input_method_keyboard_grab_v2::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                state
                    .ime
                    .on_modifiers(mods_depressed, mods_latched, mods_locked);
                if let Some(vk) = &state.virtual_keyboard {
                    vk.modifiers(mods_depressed, mods_latched, mods_locked, group);
                }
            }
            zwp_input_method_keyboard_grab_v2::Event::Key {
                time,
                key,
                state: key_state,
                ..
            } => {
                let pressed = matches!(key_state, WEnum::Value(wl_keyboard::KeyState::Pressed));
                let cmds = state.ime.on_key(time, key, pressed);
                state.execute_commands(cmds);
            }
            _ => {}
        }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let conn = Connection::connect_to_env()?;
    let (globals, mut event_queue) = registry_queue_init::<App>(&conn)?;
    let qh = event_queue.handle();

    let seat = globals.bind::<wl_seat::WlSeat, _, _>(&qh, 1..=8, ())?;
    let im_mgr = globals
        .bind::<zwp_input_method_manager_v2::ZwpInputMethodManagerV2, _, _>(&qh, 1..=1, ())
        .map_err(|_| {
            "zwp_input_method_manager_v2 not advertised by compositor; use bangla-ibus on GNOME Mutter"
        })?;

    let virtual_keyboard = globals
        .bind::<zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1, _, _>(&qh, 1..=1, ())
        .ok()
        .map(|mgr| mgr.create_virtual_keyboard(&seat, &qh, ()));

    let mut app = App::new();
    app.virtual_keyboard = virtual_keyboard;
    app.input_method = Some(im_mgr.get_input_method(&seat, &qh, ()));

    while app.running {
        event_queue.blocking_dispatch(&mut app)?;
    }
    Ok(())
}

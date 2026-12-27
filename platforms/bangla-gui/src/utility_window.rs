use gpui::{App, Window};

#[cfg(any(target_os = "linux", target_os = "windows"))]
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// Distinct window class / app_id for floating utilities (`TopBar`, `EmojiPicker`, tooltips)
/// so OS docks/taskbars never merge them into the primary `shadhin.desktop` (`StartupWMClass=shadhin`)
/// entry or raise the main Settings window when an overlay opens.
pub const OVERLAY_APP_ID: &str = "shadhin-overlay";

/// Applies native OS utility-window hints so floating overlays stay off the taskbar/dock/pager
/// and float above normal windows when requested without linking to `SettingsWindow`.
pub fn configure_floating_utility_window(window: &Window, always_on_top: bool) {
    #[cfg(target_os = "linux")]
    apply_linux_x11_utility_hints(window, always_on_top);

    #[cfg(not(target_os = "linux"))]
    let _ = (window, always_on_top);
}

/// Configures a transient notification toast so it stays topmost, never steals keyboard focus,
/// stays hidden from the taskbar/Alt+Tab, and passes mouse clicks straight through to the app below.
pub fn configure_click_through_toast_window(window: &Window) {
    #[cfg(target_os = "windows")]
    apply_windows_click_through_hints(window);

    #[cfg(target_os = "linux")]
    apply_linux_x11_utility_hints(window, true);

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    let _ = window;
}

#[cfg(target_os = "windows")]
fn apply_windows_click_through_hints(window: &Window) {
    const GWL_EXSTYLE: i32 = -20;
    const WS_EX_TOPMOST: isize = 0x0000_0008;
    const WS_EX_TRANSPARENT: isize = 0x0000_0020;
    const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
    const WS_EX_NOACTIVATE: isize = 0x0800_0000;
    const HWND_TOPMOST: isize = -1;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_FRAMECHANGED: u32 = 0x0020;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: isize, index: i32, new_long: isize) -> isize;
        fn SetWindowPos(
            hwnd: isize,
            insert_after: isize,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
    }

    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return;
    };
    let hwnd = win.hwnd.get();
    // SAFETY: `hwnd` is borrowed from the live GPUI `Window` handle. Setting extended window
    // styles and `HWND_TOPMOST | SWP_NOACTIVATE` does not retain the handle or alter ownership.
    unsafe {
        let cur = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let desired = cur | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        if desired != cur {
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired);
        }
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

/// Starts an OS-managed drag for frameless floating utility windows (`TopBar`, `EmojiPicker`).
/// `xgpui-windows` leaves `Window::start_window_move` as a no-op, so on Windows we drop capture
/// and queue `WM_SYSCOMMAND(SC_MOVE | HTCAPTION)` outside the active input callback borrow.
pub fn start_floating_window_move(window: &Window) {
    #[cfg(target_os = "windows")]
    start_windows_window_move(window);

    #[cfg(not(target_os = "windows"))]
    window.start_window_move();
}

#[cfg(target_os = "windows")]
fn start_windows_window_move(window: &Window) {
    const WM_SYSCOMMAND: u32 = 0x0112;
    const SC_MOVE_HTCAPTION: usize = 0xF012;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn ReleaseCapture() -> i32;
        fn PostMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> i32;
    }

    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return;
    };
    let hwnd = win.hwnd.get();
    // SAFETY: `hwnd` is borrowed from the live GPUI `Window` handle; `ReleaseCapture` drops
    // GPUI's client capture and `PostMessageW` queues `WM_SYSCOMMAND(SC_MOVE | HTCAPTION)` so
    // `DefWindowProcW` runs the modal move loop without re-entering the active input handler.
    unsafe {
        let _ = ReleaseCapture();
        let _ = PostMessageW(hwnd, WM_SYSCOMMAND, SC_MOVE_HTCAPTION, 0);
    }
}

/// Synchronizes macOS `ActivationPolicy` so `--tray`, `TopBar`, and `EmojiPicker` run quietly
/// as an accessory without bouncing a Dock icon unless Settings or Layout Viewer is open.
pub fn sync_macos_activation_policy(has_regular_window: bool, cx: &mut App) {
    #[cfg(target_os = "macos")]
    {
        if has_regular_window {
            cx.set_activation_policy(gpui::ActivationPolicy::Regular);
            cx.activate(true);
        } else {
            cx.set_activation_policy(gpui::ActivationPolicy::Accessory);
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (has_regular_window, cx);
}

#[cfg(target_os = "linux")]
fn apply_linux_x11_utility_hints(window: &Window, always_on_top: bool) {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{
        AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, PropMode,
    };
    use x11rb::rust_connection::RustConnection;
    use x11rb::wrapper::ConnectionExt as _;

    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let x_window: u32 = match handle.as_raw() {
        RawWindowHandle::Xcb(h) => h.window.get(),
        RawWindowHandle::Xlib(h) => match u32::try_from(h.window) {
            Ok(id) if id != 0 => id,
            _ => return,
        },
        _ => return,
    };

    let Ok((conn, screen_num)) = RustConnection::connect(None) else {
        return;
    };
    let Some(screen) = conn
        .setup()
        .roots
        .get(screen_num)
        .or_else(|| conn.setup().roots.first())
    else {
        return;
    };
    let root = screen.root;

    let atom = |name: &[u8]| -> Option<u32> {
        conn.intern_atom(false, name)
            .ok()?
            .reply()
            .ok()
            .map(|r| r.atom)
    };

    if let (Some(wm_type), Some(utility)) = (
        atom(b"_NET_WM_WINDOW_TYPE"),
        atom(b"_NET_WM_WINDOW_TYPE_UTILITY"),
    ) {
        let _ = conn.change_property32(
            PropMode::REPLACE,
            x_window,
            wm_type,
            AtomEnum::ATOM,
            &[utility],
        );
    }

    let Some(wm_state) = atom(b"_NET_WM_STATE") else {
        let _ = conn.flush();
        return;
    };
    let Some(skip_taskbar) = atom(b"_NET_WM_STATE_SKIP_TASKBAR") else {
        let _ = conn.flush();
        return;
    };
    let Some(skip_pager) = atom(b"_NET_WM_STATE_SKIP_PAGER") else {
        let _ = conn.flush();
        return;
    };
    let above_atom = if always_on_top {
        atom(b"_NET_WM_STATE_ABOVE")
    } else {
        None
    };

    let mut states = vec![skip_taskbar, skip_pager];
    if let Some(above) = above_atom {
        states.push(above);
    }

    let _ = conn.change_property32(
        PropMode::REPLACE,
        x_window,
        wm_state,
        AtomEnum::ATOM,
        &states,
    );

    let send_net_wm_state = |a1: u32, a2: u32| {
        const NET_WM_STATE_ADD: u32 = 1;
        const SOURCE_APPLICATION: u32 = 1;
        let msg = ClientMessageEvent::new(
            32,
            x_window,
            wm_state,
            [NET_WM_STATE_ADD, a1, a2, SOURCE_APPLICATION, 0],
        );
        let _ = conn.send_event(
            false,
            root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            msg,
        );
    };

    send_net_wm_state(skip_taskbar, skip_pager);
    if let Some(above) = above_atom {
        send_net_wm_state(above, 0);
    }
    let _ = conn.flush();
}

//! Bangla IME IBus D-Bus engine daemon (`bangla-ibus`).
//!
//! Serves GNOME Wayland, Linux X11, and XWayland (`XMODIFIERS=@im=ibus`) via
//! `org.freedesktop.IBus.Factory` and `org.freedesktop.IBus.Engine`.

pub mod engine;
pub mod keymap;

use std::env;
use std::error::Error;
use std::future::pending;

use engine::{parse_ibus_bus_file, BanglaIbusEngine, BanglaIbusFactory};
use zbus::connection::Builder;

fn read_dbus_machine_id() -> Option<String> {
    for path in ["/etc/machine-id", "/var/lib/dbus/machine-id"] {
        if let Ok(raw) = std::fs::read_to_string(path) {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_owned());
            }
        }
    }
    None
}

fn resolve_ibus_address() -> Option<String> {
    if let Ok(addr) = env::var("IBUS_ADDRESS") {
        if !addr.is_empty() {
            return Some(addr);
        }
    }
    if let Ok(out) = std::process::Command::new("ibus").arg("address").output() {
        if out.status.success() {
            let addr = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            if !addr.is_empty() && !addr.eq_ignore_ascii_case("(null)") {
                return Some(addr);
            }
        }
    }
    if let Ok(display) = env::var("DISPLAY") {
        let config_dir = env::var("XDG_CONFIG_HOME")
            .ok()
            .filter(|s| !s.is_empty())
            .or_else(|| env::var("HOME").ok().map(|h| format!("{h}/.config")));
        if let (Some(cfg), Some(machine)) = (config_dir, read_dbus_machine_id()) {
            let disp_sanitized = display
                .split('.')
                .next()
                .unwrap_or(&display)
                .replace(':', "-");
            let bus_dir = format!("{cfg}/ibus/bus");
            if let Ok(entries) = std::fs::read_dir(&bus_dir) {
                for entry in entries.flatten() {
                    let name = entry.file_name();
                    let name = name.to_string_lossy();
                    if name.starts_with(&machine) && name.contains(&disp_sanitized) {
                        if let Ok(raw) = std::fs::read_to_string(entry.path()) {
                            if let Some(addr) = parse_ibus_bus_file(&raw) {
                                return Some(addr);
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

async fn run() -> Result<(), Box<dyn Error>> {
    let active_paths = std::sync::Arc::new(std::sync::Mutex::new(vec![
        "/org/freedesktop/IBus/Engine/1".to_owned(),
    ]));
    let factory = BanglaIbusFactory::with_shared_paths(active_paths.clone());
    let initial_engine = BanglaIbusEngine::with_registration(
        "/org/freedesktop/IBus/Engine/1".to_owned(),
        active_paths.clone(),
    );

    let conn = if let Some(addr) = resolve_ibus_address() {
        Builder::address(addr.as_str())?
            .name("org.freedesktop.IBus.Shadhin")?
            .serve_at("/org/freedesktop/IBus/Factory", factory)?
            .serve_at("/org/freedesktop/IBus/Engine/1", initial_engine)?
            .build()
            .await?
    } else {
        Builder::session()?
            .name("org.freedesktop.IBus.Shadhin")?
            .serve_at("/org/freedesktop/IBus/Factory", factory)?
            .serve_at("/org/freedesktop/IBus/Engine/1", initial_engine)?
            .build()
            .await?
    };

    let voice_conn = conn.clone();
    std::thread::Builder::new()
        .name("bangla-ibus-voice-ipc".to_owned())
        .spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_millis(35));
            zbus::block_on(BanglaIbusEngine::flush_voice_paths(
                &voice_conn,
                &active_paths,
            ));
        })?;

    let _keep_alive = conn;
    pending::<()>().await;
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    zbus::block_on(run())
}

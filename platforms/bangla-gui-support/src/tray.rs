use bangla_core::LayoutKind;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// Events dispatched from the OS system tray into GPUI `AppState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ToggleBanglaMode,
    ToggleVoiceDictation,
    SelectLayout(LayoutKind),
    OpenLayoutViewer,
    OpenAvroMouse,
    ToggleAutoCorrect,
    OpenAutoCorrectTab,
    OpenUserDictTab,
    OpenOutputConverterTab,
    OpenVoiceTab,
    ToggleTopBar,
    OpenSettings,
    OpenAboutTab,
    ExitApp,
}

/// Owns the live `tray-icon` handle (`ksni` StatusNotifierItem on Linux, Win32/Cocoa natively).
pub struct TrayController {
    _tray: Option<TrayIcon>,
    toggle_mode_item: CheckMenuItem,
    voice_item: CheckMenuItem,
    phonetic_item: CheckMenuItem,
    probhat_item: CheckMenuItem,
    jatiya_item: CheckMenuItem,
    autocorrect_item: CheckMenuItem,
    topbar_toggle_item: MenuItem,
    id_toggle_mode: MenuId,
    id_toggle_voice: MenuId,
    id_phonetic: MenuId,
    id_probhat: MenuId,
    id_jatiya: MenuId,
    id_layout_viewer: MenuId,
    id_avro_mouse: MenuId,
    id_toggle_autocorrect: MenuId,
    id_edit_autocorrect: MenuId,
    id_personal_dict: MenuId,
    id_converter: MenuId,
    id_open_voice: MenuId,
    id_toggle_topbar: MenuId,
    id_settings: MenuId,
    id_about: MenuId,
    id_exit: MenuId,
}

impl TrayController {
    /// Initializes the native System Tray & Avro-parity context menu cleanly.
    /// Returns an initialized controller even if running headless without a desktop tray host.
    pub fn init(
        bangla_mode: bool,
        layout: LayoutKind,
        autocorrect_enabled: bool,
        top_bar_visible: bool,
    ) -> Self {
        let menu = Menu::new();

        let toggle_mode_item = CheckMenuItem::new(
            format_mode_label(bangla_mode),
            true,
            bangla_mode,
            None,
        );
        let voice_item = CheckMenuItem::new(
            "Bengali Voice Typing (Dictate)",
            true,
            false,
            None,
        );
        let phonetic_item = CheckMenuItem::new(
            "Avro Phonetic (English -> Bangla)",
            true,
            layout == LayoutKind::Phonetic,
            None,
        );
        let probhat_item = CheckMenuItem::new(
            "Probhat",
            true,
            layout == LayoutKind::Probhat,
            None,
        );
        let jatiya_item = CheckMenuItem::new(
            "National (Jatiya)",
            true,
            layout == LayoutKind::Jatiya,
            None,
        );
        let layout_sub = Submenu::with_items(
            "Select Keyboard Layout",
            true,
            &[&phonetic_item, &probhat_item, &jatiya_item],
        )
        .ok();

        let layout_viewer_item = MenuItem::new("Show Active Keyboard Layout...", true, None);
        let avro_mouse_item = MenuItem::new("Avro Mouse (Virtual Keypad)...", true, None);

        let autocorrect_item = CheckMenuItem::new(
            "Enable Auto Correct",
            true,
            autocorrect_enabled,
            None,
        );
        let edit_autocorrect_item = MenuItem::new("Edit Auto Correct Entries...", true, None);
        let personal_dict_item = MenuItem::new("Personal User Dictionary...", true, None);
        let autocorrect_sub = Submenu::with_items(
            "Auto Correct",
            true,
            &[&autocorrect_item, &edit_autocorrect_item, &personal_dict_item],
        )
        .ok();

        let converter_item = MenuItem::new("Unicode <-> Bijoy/ANSI Converter...", true, None);
        let voice_tab_item = MenuItem::new("Voice Typing & Anti-Hallucination...", true, None);
        let topbar_toggle_item = MenuItem::new(
            format_topbar_label(top_bar_visible),
            true,
            None,
        );
        let settings_item = MenuItem::new("Options / Settings...", true, None);
        let about_item = MenuItem::new("About Bangla IME...", true, None);
        let exit_item = MenuItem::new("Exit", true, None);

        let _ = menu.append(&toggle_mode_item);
        let _ = menu.append(&voice_item);
        if let Some(sub) = &layout_sub {
            let _ = menu.append(sub);
        }
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&layout_viewer_item);
        let _ = menu.append(&avro_mouse_item);
        if let Some(sub) = &autocorrect_sub {
            let _ = menu.append(sub);
        }
        let _ = menu.append(&converter_item);
        let _ = menu.append(&voice_tab_item);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&topbar_toggle_item);
        let _ = menu.append(&settings_item);
        let _ = menu.append(&about_item);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&exit_item);

        let id_toggle_mode = toggle_mode_item.id().clone();
        let id_toggle_voice = voice_item.id().clone();
        let id_phonetic = phonetic_item.id().clone();
        let id_probhat = probhat_item.id().clone();
        let id_jatiya = jatiya_item.id().clone();
        let id_layout_viewer = layout_viewer_item.id().clone();
        let id_avro_mouse = avro_mouse_item.id().clone();
        let id_toggle_autocorrect = autocorrect_item.id().clone();
        let id_edit_autocorrect = edit_autocorrect_item.id().clone();
        let id_personal_dict = personal_dict_item.id().clone();
        let id_converter = converter_item.id().clone();
        let id_open_voice = voice_tab_item.id().clone();
        let id_toggle_topbar = topbar_toggle_item.id().clone();
        let id_settings = settings_item.id().clone();
        let id_about = about_item.id().clone();
        let id_exit = exit_item.id().clone();

        let icon = build_badge_icon(bangla_mode);
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip(format_tooltip(bangla_mode, layout))
            .with_icon(icon)
            .build()
            .ok();

        Self {
            _tray: tray,
            toggle_mode_item,
            voice_item,
            phonetic_item,
            probhat_item,
            jatiya_item,
            autocorrect_item,
            topbar_toggle_item,
            id_toggle_mode,
            id_toggle_voice,
            id_phonetic,
            id_probhat,
            id_jatiya,
            id_layout_viewer,
            id_avro_mouse,
            id_toggle_autocorrect,
            id_edit_autocorrect,
            id_personal_dict,
            id_converter,
            id_open_voice,
            id_toggle_topbar,
            id_settings,
            id_about,
            id_exit,
        }
    }

    pub fn sync_voice_listening(&self, listening: bool) {
        self.voice_item.set_checked(listening);
        self.voice_item.set_text(if listening {
            "Stop Bengali Voice Typing"
        } else {
            "Bengali Voice Typing (Dictate)"
        });
    }

    pub fn sync_state(
        &self,
        bangla_mode: bool,
        layout: LayoutKind,
        autocorrect_enabled: bool,
        top_bar_visible: bool,
    ) {
        self.toggle_mode_item.set_checked(bangla_mode);
        self.toggle_mode_item
            .set_text(format_mode_label(bangla_mode));
        self.phonetic_item
            .set_checked(layout == LayoutKind::Phonetic);
        self.probhat_item.set_checked(layout == LayoutKind::Probhat);
        self.jatiya_item.set_checked(layout == LayoutKind::Jatiya);
        self.autocorrect_item.set_checked(autocorrect_enabled);
        self.topbar_toggle_item
            .set_text(format_topbar_label(top_bar_visible));

        if let Some(tray) = &self._tray {
            let _ = tray.set_icon(Some(build_badge_icon(bangla_mode)));
            let _ = tray.set_tooltip(Some(format_tooltip(bangla_mode, layout)));
        }
    }

    /// Drains any pending tray icon or context menu interactions cleanly without blocking.
    pub fn poll_actions(&self) -> Vec<TrayAction> {
        let mut out = Vec::new();
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            match ev {
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } => out.push(TrayAction::ToggleBanglaMode),
                TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } => out.push(TrayAction::ToggleTopBar),
                _ => {}
            }
        }
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            let id = &ev.id;
            if id == &self.id_toggle_mode {
                out.push(TrayAction::ToggleBanglaMode);
            } else if id == &self.id_toggle_voice {
                out.push(TrayAction::ToggleVoiceDictation);
            } else if id == &self.id_phonetic {
                out.push(TrayAction::SelectLayout(LayoutKind::Phonetic));
            } else if id == &self.id_probhat {
                out.push(TrayAction::SelectLayout(LayoutKind::Probhat));
            } else if id == &self.id_jatiya {
                out.push(TrayAction::SelectLayout(LayoutKind::Jatiya));
            } else if id == &self.id_layout_viewer {
                out.push(TrayAction::OpenLayoutViewer);
            } else if id == &self.id_avro_mouse {
                out.push(TrayAction::OpenAvroMouse);
            } else if id == &self.id_toggle_autocorrect {
                out.push(TrayAction::ToggleAutoCorrect);
            } else if id == &self.id_edit_autocorrect {
                out.push(TrayAction::OpenAutoCorrectTab);
            } else if id == &self.id_personal_dict {
                out.push(TrayAction::OpenUserDictTab);
            } else if id == &self.id_converter {
                out.push(TrayAction::OpenOutputConverterTab);
            } else if id == &self.id_open_voice {
                out.push(TrayAction::OpenVoiceTab);
            } else if id == &self.id_toggle_topbar {
                out.push(TrayAction::ToggleTopBar);
            } else if id == &self.id_settings {
                out.push(TrayAction::OpenSettings);
            } else if id == &self.id_about {
                out.push(TrayAction::OpenAboutTab);
            } else if id == &self.id_exit {
                out.push(TrayAction::ExitApp);
            }
        }
        out
    }
}

fn format_mode_label(bangla: bool) -> &'static str {
    if bangla {
        "Bangla Mode Active (Switch to English)"
    } else {
        "English Mode Active (Switch to Bangla)"
    }
}

fn format_topbar_label(visible: bool) -> &'static str {
    if visible {
        "Jump to System Tray (Hide Top Bar)"
    } else {
        "Restore Avro Top Bar"
    }
}

fn format_tooltip(bangla: bool, layout: LayoutKind) -> String {
    let mode = if bangla { "Bangla" } else { "English" };
    format!("Bangla IME — {mode} ({})", layout.display_name())
}

/// Generates a crisp 32x32 RGBA rounded pill icon (`বা` vs `En`) with zero external assets.
pub fn build_badge_icon(bangla: bool) -> Icon {
    let rgba = generate_badge_rgba(bangla);
    Icon::from_rgba(rgba, 32, 32).expect("32x32 icon buffer length is exact")
}

pub fn generate_badge_rgba(bangla: bool) -> Vec<u8> {
    const W: usize = 32;
    const H: usize = 32;
    let mut buf = vec![0u8; W * H * 4];

    // Emerald green for Bangla active; Slate/Blue for English System Default.
    let (r0, g0, b0) = if bangla { (16, 185, 129) } else { (59, 130, 246) };

    for y in 0..H {
        for x in 0..W {
            let fx = x as f32 + 0.5 - (W as f32 / 2.0);
            let fy = y as f32 + 0.5 - (H as f32 / 2.0);
            let qx = fx.abs() - 10.0;
            let qy = fy.abs() - 10.0;
            let dist = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - 5.0;
            let alpha = (0.5 - dist).clamp(0.0, 1.0);
            let grad = 1.0 - (y as f32 / H as f32) * 0.22;
            let idx = (y * W + x) * 4;
            buf[idx] = (r0 as f32 * grad) as u8;
            buf[idx + 1] = (g0 as f32 * grad) as u8;
            buf[idx + 2] = (b0 as f32 * grad) as u8;
            buf[idx + 3] = (alpha * 255.0) as u8;
        }
    }

    // Crisp minimalist monogram glyphs inside the pill: `BN` vs `EN`.
    let bitmap: &[&str] = if bangla {
        &[
            "####   #   #",
            "#   #  ##  #",
            "####   # # #",
            "#   #  #  ##",
            "#   #  #   #",
            "####   #   #",
        ]
    } else {
        &[
            "#####  #   #",
            "#      ##  #",
            "####   # # #",
            "#      #  ##",
            "#      #   #",
            "#####  #   #",
        ]
    };

    let start_x = 6usize;
    let start_y = 10usize;
    for (row_idx, row) in bitmap.iter().enumerate() {
        for (col_idx, ch) in row.chars().enumerate() {
            if ch == '#' {
                for dy in 0..2 {
                    for dx in 0..2 {
                        let px = start_x + col_idx + dx;
                        let py = start_y + row_idx * 2 + dy;
                        if px < W && py < H {
                            let idx = (py * W + px) * 4;
                            buf[idx] = 255;
                            buf[idx + 1] = 255;
                            buf[idx + 2] = 255;
                            buf[idx + 3] = 255;
                        }
                    }
                }
            }
        }
    }

    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_rgba_tray_icons() {
        let bn = generate_badge_rgba(true);
        let en = generate_badge_rgba(false);
        assert_eq!(bn.len(), 32 * 32 * 4);
        assert_eq!(en.len(), 32 * 32 * 4);
        assert_ne!(bn, en);
    }
}

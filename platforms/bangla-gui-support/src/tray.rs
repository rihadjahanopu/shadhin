use bangla_core::LayoutKind;
use tray_icon::menu::{
    CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu,
};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// Events dispatched from the OS system tray into GPUI `AppState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ToggleBanglaMode,
    ToggleNumeralMode,
    ToggleVoiceDictation,
    SelectLayout(LayoutKind),
    OpenLayoutViewer,
    OpenAvroMouse,
    OpenEmojiPicker,
    ToggleAutoCorrect,
    OpenAutoCorrectTab,
    OpenUserDictTab,
    OpenOutputConverterTab,
    OpenVoiceTab,
    ToggleTopBar,
    ReloadSettings,
    OpenSettings,
    CheckForUpdates,
    OpenAboutTab,
    ExitApp,
}

/// Owns the live `tray-icon` handle (`ksni` StatusNotifierItem on Linux, Win32/Cocoa natively).
pub struct TrayController {
    _tray: Option<TrayIcon>,
    toggle_mode_item: CheckMenuItem,
    numeral_item: CheckMenuItem,
    voice_item: CheckMenuItem,
    phonetic_item: CheckMenuItem,
    sylheti_item: CheckMenuItem,
    probhat_item: CheckMenuItem,
    jatiya_item: CheckMenuItem,
    autocorrect_item: CheckMenuItem,
    topbar_toggle_item: MenuItem,
    update_item: MenuItem,
    id_toggle_mode: MenuId,
    id_toggle_numeral: MenuId,
    id_toggle_voice: MenuId,
    id_phonetic: MenuId,
    id_sylheti: MenuId,
    id_probhat: MenuId,
    id_jatiya: MenuId,
    id_layout_viewer: MenuId,
    id_avro_mouse: MenuId,
    id_emoji_picker: MenuId,
    id_toggle_autocorrect: MenuId,
    id_edit_autocorrect: MenuId,
    id_personal_dict: MenuId,
    id_converter: MenuId,
    id_open_voice: MenuId,
    id_toggle_topbar: MenuId,
    id_reload_settings: MenuId,
    id_settings: MenuId,
    id_update: MenuId,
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

        let toggle_mode_item =
            CheckMenuItem::new(format_mode_label(bangla_mode), true, bangla_mode, None);
        let numeral_item = CheckMenuItem::new("Numeral Mode: 0-9 (ASCII)", true, false, None);
        let voice_item = CheckMenuItem::new("Bengali Voice Typing (Dictate)", true, false, None);
        let phonetic_item = CheckMenuItem::new(
            "Shadhin Phonetic (English -> Bangla)",
            true,
            layout == LayoutKind::Phonetic,
            None,
        );
        let sylheti_item = CheckMenuItem::new(
            "Sylheti Phonetic (Syloti Nagri)",
            true,
            layout == LayoutKind::SylhetiPhonetic,
            None,
        );
        let probhat_item = CheckMenuItem::new("Probhat", true, layout == LayoutKind::Probhat, None);
        let jatiya_item = CheckMenuItem::new(
            "National (Jatiya)",
            true,
            layout == LayoutKind::Jatiya,
            None,
        );
        let layout_sub = Submenu::with_items(
            "Select Keyboard Layout",
            true,
            &[&phonetic_item, &sylheti_item, &probhat_item, &jatiya_item],
        )
        .ok();

        let layout_viewer_item = MenuItem::new("Show Active Keyboard Layout...", true, None);
        let avro_mouse_item = MenuItem::new("Click-to-Type Pad (Virtual Keys)...", true, None);
        let emoji_picker_item = MenuItem::new("Emoji Picker (EN / বাংলা / Banglish)...", true, None);

        let autocorrect_item =
            CheckMenuItem::new("Enable Auto Correct", true, autocorrect_enabled, None);
        let edit_autocorrect_item = MenuItem::new("Edit Auto Correct Entries...", true, None);
        let personal_dict_item = MenuItem::new("Personal User Dictionary...", true, None);
        let autocorrect_sub = Submenu::with_items(
            "Auto Correct",
            true,
            &[
                &autocorrect_item,
                &edit_autocorrect_item,
                &personal_dict_item,
            ],
        )
        .ok();

        let converter_item = MenuItem::new("Unicode <-> Bijoy/ANSI Converter...", true, None);
        let voice_tab_item = MenuItem::new("Voice Typing & Anti-Hallucination...", true, None);
        let topbar_toggle_item = MenuItem::new(format_topbar_label(top_bar_visible), true, None);
        let reload_settings_item = MenuItem::new("Reload Settings Now", true, None);
        let settings_item = MenuItem::new("Options / Settings...", true, None);
        let update_item = MenuItem::new("Check for Updates...", true, None);
        let about_item = MenuItem::new("About Shadhin...", true, None);
        let exit_item = MenuItem::new("Exit", true, None);

        let _ = menu.append(&toggle_mode_item);
        let _ = menu.append(&numeral_item);
        let _ = menu.append(&voice_item);
        if let Some(sub) = &layout_sub {
            let _ = menu.append(sub);
        }
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&layout_viewer_item);
        let _ = menu.append(&avro_mouse_item);
        let _ = menu.append(&emoji_picker_item);
        if let Some(sub) = &autocorrect_sub {
            let _ = menu.append(sub);
        }
        let _ = menu.append(&converter_item);
        let _ = menu.append(&voice_tab_item);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&topbar_toggle_item);
        let _ = menu.append(&reload_settings_item);
        let _ = menu.append(&settings_item);
        let _ = menu.append(&update_item);
        let _ = menu.append(&about_item);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&exit_item);

        let id_toggle_mode = toggle_mode_item.id().clone();
        let id_toggle_numeral = numeral_item.id().clone();
        let id_toggle_voice = voice_item.id().clone();
        let id_phonetic = phonetic_item.id().clone();
        let id_sylheti = sylheti_item.id().clone();
        let id_probhat = probhat_item.id().clone();
        let id_jatiya = jatiya_item.id().clone();
        let id_layout_viewer = layout_viewer_item.id().clone();
        let id_avro_mouse = avro_mouse_item.id().clone();
        let id_emoji_picker = emoji_picker_item.id().clone();
        let id_toggle_autocorrect = autocorrect_item.id().clone();
        let id_edit_autocorrect = edit_autocorrect_item.id().clone();
        let id_personal_dict = personal_dict_item.id().clone();
        let id_converter = converter_item.id().clone();
        let id_open_voice = voice_tab_item.id().clone();
        let id_toggle_topbar = topbar_toggle_item.id().clone();
        let id_reload_settings = reload_settings_item.id().clone();
        let id_settings = settings_item.id().clone();
        let id_update = update_item.id().clone();
        let id_about = about_item.id().clone();
        let id_exit = exit_item.id().clone();

        let icon = build_badge_icon(bangla_mode);
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip(format_tooltip(bangla_mode, layout))
            .with_icon(icon)
            .build()
            .ok();

        Self {
            _tray: tray,
            toggle_mode_item,
            numeral_item,
            voice_item,
            phonetic_item,
            sylheti_item,
            probhat_item,
            jatiya_item,
            autocorrect_item,
            topbar_toggle_item,
            update_item,
            id_toggle_mode,
            id_toggle_numeral,
            id_toggle_voice,
            id_phonetic,
            id_sylheti,
            id_probhat,
            id_jatiya,
            id_layout_viewer,
            id_avro_mouse,
            id_emoji_picker,
            id_toggle_autocorrect,
            id_edit_autocorrect,
            id_personal_dict,
            id_converter,
            id_open_voice,
            id_toggle_topbar,
            id_reload_settings,
            id_settings,
            id_update,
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

    pub fn sync_update_status(&self, label: &str) {
        self.update_item.set_text(label);
    }

    pub fn sync_numeral_mode(&self, ascii_digits: bool) {
        self.numeral_item.set_checked(ascii_digits);
        self.numeral_item.set_text(if ascii_digits {
            "Numerals: 0-9 (English) — switch to ০-৯"
        } else {
            "Numerals: ০-৯ (Bengali) — switch to 0-9"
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
        self.sylheti_item
            .set_checked(layout == LayoutKind::SylhetiPhonetic);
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
            } else if id == &self.id_toggle_numeral {
                out.push(TrayAction::ToggleNumeralMode);
            } else if id == &self.id_toggle_voice {
                out.push(TrayAction::ToggleVoiceDictation);
            } else if id == &self.id_phonetic {
                out.push(TrayAction::SelectLayout(LayoutKind::Phonetic));
            } else if id == &self.id_sylheti {
                out.push(TrayAction::SelectLayout(LayoutKind::SylhetiPhonetic));
            } else if id == &self.id_probhat {
                out.push(TrayAction::SelectLayout(LayoutKind::Probhat));
            } else if id == &self.id_jatiya {
                out.push(TrayAction::SelectLayout(LayoutKind::Jatiya));
            } else if id == &self.id_layout_viewer {
                out.push(TrayAction::OpenLayoutViewer);
            } else if id == &self.id_avro_mouse {
                out.push(TrayAction::OpenAvroMouse);
            } else if id == &self.id_emoji_picker {
                out.push(TrayAction::OpenEmojiPicker);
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
            } else if id == &self.id_reload_settings {
                out.push(TrayAction::ReloadSettings);
            } else if id == &self.id_settings {
                out.push(TrayAction::OpenSettings);
            } else if id == &self.id_update {
                out.push(TrayAction::CheckForUpdates);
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
        "Restore Shadhin Top Bar"
    }
}

fn format_tooltip(bangla: bool, layout: LayoutKind) -> String {
    let mode = if bangla { "Bangla" } else { "English" };
    format!("Shadhin — {mode} ({})", layout.display_name())
}

/// Rasterizes the shared `shadhin.svg` logo into a crisp 32x32 RGBA system tray icon
/// with an emerald (`বা`) or cobalt (`EN`) mode indicator badge.
pub fn build_badge_icon(bangla: bool) -> Icon {
    let rgba = generate_badge_rgba(bangla);
    Icon::from_rgba(rgba, 32, 32).expect("32x32 icon buffer length is exact")
}

pub fn generate_badge_rgba(bangla: bool) -> Vec<u8> {
    use std::sync::OnceLock;
    static CACHED_BADGES: OnceLock<[Vec<u8>; 2]> = OnceLock::new();
    let cache = CACHED_BADGES.get_or_init(|| {
        [
            crate::logo::render_shadhin_rgba(32, Some(false))
                .unwrap_or_else(|_| vec![0u8; 32 * 32 * 4]),
            crate::logo::render_shadhin_rgba(32, Some(true))
                .unwrap_or_else(|_| vec![0u8; 32 * 32 * 4]),
        ]
    });
    cache[usize::from(bangla)].clone()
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

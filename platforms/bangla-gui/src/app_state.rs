use std::path::PathBuf;

use bangla_core::{
    default_config_dir, load_config_dir, save_config_dir, AppConfig, Dict, Engine, LayoutKind,
};
use gpui::{
    px, size, App, AppContext, Bounds, Context, Entity, WindowBounds, WindowDecorations,
    WindowHandle, WindowKind, WindowOptions,
};

use bangla_gui_support::autostart::apply_run_at_startup;
use bangla_gui_support::gpu_surface::{AvroShaderSurface, WgpuAdapterSummary};
use crate::layout_viewer::LayoutViewerWindow;
use crate::settings_window::SettingsWindow;
use bangla_gui_support::theme::ThemePalette;
use crate::top_bar::TopBarWindow;
use bangla_gui_support::tray::{TrayAction, TrayController};

/// Settings sidebar navigation tabs providing 100% Avro Keyboard v5 Options parity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    General,
    Interface,
    Hotkeys,
    Phonetic,
    FixedLayouts,
    AutoCorrect,
    GlobalOutput,
}

impl SettingsTab {
    pub const ALL: &'static [Self] = &[
        Self::General,
        Self::Interface,
        Self::Hotkeys,
        Self::Phonetic,
        Self::FixedLayouts,
        Self::AutoCorrect,
        Self::GlobalOutput,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Interface => "Interface & Skins",
            Self::Hotkeys => "Global Hotkeys",
            Self::Phonetic => "Avro Phonetic",
            Self::FixedLayouts => "Fixed Layouts",
            Self::AutoCorrect => "Auto Correct & Dict",
            Self::GlobalOutput => "Global Output & About",
        }
    }

    pub fn short_badge(self) -> &'static str {
        match self {
            Self::General => "GEN",
            Self::Interface => "UI",
            Self::Hotkeys => "KEY",
            Self::Phonetic => "PHN",
            Self::FixedLayouts => "FIX",
            Self::AutoCorrect => "ACR",
            Self::GlobalOutput => "OUT",
        }
    }
}

/// Shared application state synchronized across Settings, Top Bar, Layout Viewer, and Tray.
pub struct AppState {
    pub config_dir: PathBuf,
    pub saved: AppConfig,
    pub draft: AppConfig,
    pub active_tab: SettingsTab,
    pub bangla_mode: bool,
    pub top_bar_visible: bool,
    pub avro_mouse_mode: bool,
    pub status_message: Option<String>,
    pub playground_engine: Engine,
    pub shader_surface: Option<AvroShaderSurface>,
    pub gpu_info: WgpuAdapterSummary,
    pub tray: Option<TrayController>,
    pub settings_window: Option<WindowHandle<SettingsWindow>>,
    pub top_bar_window: Option<WindowHandle<TopBarWindow>>,
    pub layout_viewer_window: Option<WindowHandle<LayoutViewerWindow>>,
}

impl AppState {
    pub fn bootstrap() -> Self {
        let config_dir = default_config_dir()
            .unwrap_or_else(|| std::env::temp_dir().join("bangla-ime-config"));
        let saved = load_config_dir(&config_dir);
        let draft = saved.clone();
        let bangla_mode = saved.start_bangla_mode;
        let top_bar_visible = !saved.start_in_tray;

        let mut playground_engine = Engine::with_dict(
            std::sync::Arc::new(Dict::embedded()),
            Default::default(),
        );
        playground_engine.apply_config(&saved);

        let shader_surface = AvroShaderSurface::compile().ok();
        let gpu_info = WgpuAdapterSummary::probe();

        Self {
            config_dir,
            saved,
            draft,
            active_tab: SettingsTab::General,
            bangla_mode,
            top_bar_visible,
            avro_mouse_mode: false,
            status_message: None,
            playground_engine,
            shader_surface,
            gpu_info,
            tray: None,
            settings_window: None,
            top_bar_window: None,
            layout_viewer_window: None,
        }
    }

    pub fn palette(&self) -> ThemePalette {
        ThemePalette::from_kind(self.draft.theme)
    }

    pub fn is_dirty(&self) -> bool {
        self.draft != self.saved
    }

    pub fn sync_tray(&self) {
        if let Some(tray) = &self.tray {
            tray.sync_state(
                self.bangla_mode,
                self.draft.layout,
                self.draft.phonetic.auto_correct,
                self.top_bar_visible,
            );
        }
    }

    pub fn apply_changes(&mut self, cx: &mut Context<Self>) {
        let prev_startup = self.saved.run_at_startup;
        self.saved = self.draft.clone();
        self.playground_engine.apply_config(&self.saved);

        if let Err(err) = save_config_dir(&self.config_dir, &self.saved) {
            self.status_message = Some(format!("Failed saving config: {err}"));
        } else {
            sync_platform_preferences(&self.saved);
            self.status_message = Some(format!(
                "Applied & synced settings to {}",
                self.config_dir.display()
            ));
        }

        if prev_startup != self.saved.run_at_startup
            && let Err(err) = apply_run_at_startup(self.saved.run_at_startup)
        {
            self.status_message = Some(format!("Saved config, startup toggle note: {err}"));
        }
        self.sync_tray();
        cx.notify();
    }

    pub fn revert_draft(&mut self, cx: &mut Context<Self>) {
        self.draft = self.saved.clone();
        self.playground_engine.apply_config(&self.draft);
        self.status_message = Some("Reverted unsaved changes.".to_owned());
        self.sync_tray();
        cx.notify();
    }

    pub fn restore_defaults(&mut self, cx: &mut Context<Self>) {
        self.draft = AppConfig::default();
        self.playground_engine.apply_config(&self.draft);
        self.status_message = Some(
            "Restored Avro Keyboard defaults cleanly. Click Apply or OK to save.".to_owned(),
        );
        self.sync_tray();
        cx.notify();
    }

    pub fn set_layout_immediate(&mut self, layout: LayoutKind, cx: &mut Context<Self>) {
        self.draft.layout = layout;
        self.saved.layout = layout;
        self.playground_engine.set_layout(layout);
        let _ = save_config_dir(&self.config_dir, &self.saved);
        sync_platform_preferences(&self.saved);
        self.sync_tray();
        cx.notify();
    }

    pub fn toggle_mode(&mut self, cx: &mut Context<Self>) {
        self.bangla_mode = !self.bangla_mode;
        self.sync_tray();
        cx.notify();
    }

    pub fn toggle_autocorrect_immediate(&mut self, cx: &mut Context<Self>) {
        let next = !self.draft.phonetic.auto_correct;
        self.draft.phonetic.auto_correct = next;
        self.saved.phonetic.auto_correct = next;
        self.playground_engine.set_phonetic_options(self.saved.phonetic);
        let _ = save_config_dir(&self.config_dir, &self.saved);
        sync_platform_preferences(&self.saved);
        self.sync_tray();
        cx.notify();
    }

    pub fn clear_learned_history(&mut self, cx: &mut Context<Self>) {
        self.playground_engine.clear_user_data();
        self.draft.user_words.clear();
        self.saved.user_words.clear();
        let _ = save_config_dir(&self.config_dir, &self.saved);
        self.status_message = Some("Cleared session learned bigrams & user overlay words.".to_owned());
        cx.notify();
    }
}

/// Syncs sandboxed platform preference stores where native OS IMEs look for instant updates.
pub fn sync_platform_preferences(cfg: &AppConfig) {
    #[cfg(target_os = "macos")]
    {
        let ini = cfg.to_ini();
        let _ = std::process::Command::new("defaults")
            .args([
                "write",
                "dev.bangla.inputmethod.Bangla",
                "BanglaIMEConfigINI",
                "-string",
                &ini,
            ])
            .status();
    }
    #[cfg(not(target_os = "macos"))]
    let _ = cfg;
}

/// Opens or activates the main Settings window cleanly.
pub fn open_or_focus_settings(state: &Entity<AppState>, tab: Option<SettingsTab>, cx: &mut App) {
    if let Some(t) = tab {
        state.update(cx, |st, cx| {
            st.active_tab = t;
            cx.notify();
        });
    }
    let existing = state.read(cx).settings_window;
    if let Some(handle) = existing
        && handle
            .update(cx, |_, window, _| {
                window.activate_window();
            })
            .is_ok()
    {
        return;
    }
    let state_clone = state.clone();
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::centered(size(px(980.), px(680.)), cx)),
        window_min_size: Some(size(px(840.), px(560.))),
        kind: WindowKind::Normal,
        titlebar: Some(gpui::TitlebarOptions {
            title: Some("Bangla IME — Avro Settings".into()),
            appears_transparent: false,
            traffic_light_position: None,
        }),
        ..Default::default()
    };
    if let Ok(handle) = cx.open_window(opts, |window, cx| {
        cx.new(|cx| SettingsWindow::new(state_clone.clone(), window, cx))
    }) {
        state.update(cx, |st, _| st.settings_window = Some(handle));
    }
}

/// Opens, shows, or hides the semi-transparent Floating Avro Top Bar window cleanly.
pub fn toggle_top_bar_window(state: &Entity<AppState>, show_only: bool, cx: &mut App) {
    let existing = state.read(cx).top_bar_window;
    if let Some(handle) = existing {
        let is_open = handle
            .update(cx, |_, window, _| {
                if show_only {
                    window.activate_window();
                } else {
                    window.remove_window();
                }
            })
            .is_ok();
        if is_open {
            if !show_only {
                state.update(cx, |st, cx| {
                    st.top_bar_window = None;
                    st.top_bar_visible = false;
                    st.sync_tray();
                    cx.notify();
                });
            }
            return;
        }
    }

    let (always_on_top, x, y) = {
        let st = state.read(cx);
        (st.draft.always_on_top, st.draft.top_bar_x, st.draft.top_bar_y)
    };
    let bounds = if x >= 0 && y >= 0 {
        Bounds::new(
            gpui::point(px(x as f32), px(y as f32)),
            size(px(510.), px(48.)),
        )
    } else {
        Bounds::new(gpui::point(px(340.), px(14.)), size(px(510.), px(48.)))
    };

    let state_clone = state.clone();
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        kind: if always_on_top {
            WindowKind::PopUp
        } else {
            WindowKind::Normal
        },
        titlebar: None,
        focus: false,
        show: true,
        is_resizable: false,
        window_decorations: Some(WindowDecorations::Client),
        window_background: gpui::WindowBackgroundAppearance::Transparent,
        ..Default::default()
    };
    if let Ok(handle) = cx.open_window(opts, |_, cx| cx.new(|_| TopBarWindow::new(state_clone.clone()))) {
        state.update(cx, |st, cx| {
            st.top_bar_window = Some(handle);
            st.top_bar_visible = true;
            st.sync_tray();
            cx.notify();
        });
    }
}

/// Opens or brings to front the `wgpu`-accelerated Interactive Keyboard Layout Viewer / Avro Mouse.
pub fn open_layout_viewer(state: &Entity<AppState>, avro_mouse: bool, cx: &mut App) {
    state.update(cx, |st, cx| {
        st.avro_mouse_mode = avro_mouse;
        cx.notify();
    });
    let existing = state.read(cx).layout_viewer_window;
    if let Some(handle) = existing
        && handle
            .update(cx, |_, window, _| {
                window.activate_window();
            })
            .is_ok()
    {
        return;
    }
    let state_clone = state.clone();
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::centered(size(px(940.), px(510.)), cx)),
        window_min_size: Some(size(px(820.), px(440.))),
        kind: WindowKind::Normal,
        titlebar: Some(gpui::TitlebarOptions {
            title: Some("Bangla IME — Keyboard Layout Viewer & Avro Mouse".into()),
            appears_transparent: false,
            traffic_light_position: None,
        }),
        ..Default::default()
    };
    if let Ok(handle) = cx.open_window(opts, |_, cx| {
        cx.new(|cx| LayoutViewerWindow::new(state_clone.clone(), cx))
    }) {
        state.update(cx, |st, _| st.layout_viewer_window = Some(handle));
    }
}

/// Dispatches tray click & context-menu actions smoothly inside GPUI `App`.
pub fn handle_tray_actions(state: &Entity<AppState>, actions: Vec<TrayAction>, cx: &mut App) {
    for action in actions {
        match action {
            TrayAction::ToggleBanglaMode => state.update(cx, |st, cx| st.toggle_mode(cx)),
            TrayAction::SelectLayout(l) => state.update(cx, |st, cx| st.set_layout_immediate(l, cx)),
            TrayAction::OpenLayoutViewer => open_layout_viewer(state, false, cx),
            TrayAction::OpenAvroMouse => open_layout_viewer(state, true, cx),
            TrayAction::ToggleAutoCorrect => state.update(cx, |st, cx| st.toggle_autocorrect_immediate(cx)),
            TrayAction::OpenAutoCorrectTab | TrayAction::OpenUserDictTab => {
                open_or_focus_settings(state, Some(SettingsTab::AutoCorrect), cx);
            }
            TrayAction::OpenOutputConverterTab | TrayAction::OpenAboutTab => {
                open_or_focus_settings(state, Some(SettingsTab::GlobalOutput), cx);
            }
            TrayAction::ToggleTopBar => toggle_top_bar_window(state, false, cx),
            TrayAction::OpenSettings => open_or_focus_settings(state, None, cx),
            TrayAction::ExitApp => cx.quit(),
        }
    }
}

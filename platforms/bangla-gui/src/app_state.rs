use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

use bangla_core::{
    default_config_dir, load_config_dir, publish_live_ime_status, read_live_ime_status,
    save_config_dir, AppConfig, Dict, Engine, LayoutKind, VoiceInboundCommand, VoiceIpcOp,
    VoiceIpcPublisher,
};
use bangla_voice::audio::{list_input_devices, AudioCaptureHandle};
use bangla_voice::commands::VoiceCommand;
use bangla_voice::eval::{builtin_eval_suite, run_eval_fixtures};
use bangla_voice::hallucination_guard::{DecoderSource, RawHypothesis};
use bangla_voice::models::{download_and_install_pack, setup_offline_voice};
use bangla_voice::pipeline::{VoicePipeline, VoicePipelineEvent};
use gpui::{
    px, size, App, AppContext, Bounds, Context, Entity, WindowBounds, WindowDecorations,
    WindowHandle, WindowKind, WindowOptions,
};

use bangla_gui_support::autostart::apply_run_at_startup;
use bangla_gui_support::gpu_surface::{ShadhinShaderSurface, WgpuAdapterSummary};
use bangla_gui_support::logo::shadhin_window_icon_64;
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
    Voice,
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
        Self::Voice,
        Self::GlobalOutput,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Interface => "Interface & Skins",
            Self::Hotkeys => "Global Hotkeys",
            Self::Phonetic => "Phonetic",
            Self::FixedLayouts => "Fixed Layouts",
            Self::AutoCorrect => "Auto Correct & Dict",
            Self::Voice => "Voice Typing (99%)",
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
            Self::Voice => "MIC",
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
    pub last_live_mode_seq: u64,
    pub top_bar_visible: bool,
    pub avro_mouse_mode: bool,
    pub status_message: Option<String>,
    pub playground_engine: Engine,
    pub shader_surface: Option<ShadhinShaderSurface>,
    pub gpu_info: WgpuAdapterSummary,
    pub ui_phase: f32,
    pub im_watchdog_ticks: u16,
    pub tray: Option<TrayController>,
    pub settings_window: Option<WindowHandle<SettingsWindow>>,
    pub top_bar_window: Option<WindowHandle<TopBarWindow>>,
    pub layout_viewer_window: Option<WindowHandle<LayoutViewerWindow>>,
    pub voice_pipeline: Option<VoicePipeline>,
    pub voice_capture: Option<AudioCaptureHandle>,
    pub voice_ipc: Option<VoiceIpcPublisher>,
    pub voice_listening: bool,
    pub voice_rms: f32,
    pub voice_partial: String,
    pub voice_last_commit: String,
    pub voice_abstain_hint: Option<String>,
    pub voice_eval_summary: Option<String>,
    pub voice_download_active: Option<String>,
    pub voice_download_rx: Option<mpsc::Receiver<Result<String, String>>>,
    pub voice_devices: Vec<String>,
}

impl AppState {
    pub fn bootstrap() -> Self {
        let config_dir = default_config_dir()
            .unwrap_or_else(|| std::env::temp_dir().join("shadhin-config"));
        let mut saved = load_config_dir(&config_dir);
        let mut draft = saved.clone();
        let mut bangla_mode = saved.start_bangla_mode;
        let top_bar_visible = !saved.start_in_tray;

        let dict = Arc::new(Dict::embedded());
        let mut playground_engine = Engine::with_dict(dict.clone(), Default::default());
        playground_engine.apply_config(&saved);
        playground_engine.attach_cache_dir(&config_dir);

        let last_live_mode_seq = if let Some((seq, mode, layout)) = read_live_ime_status() {
            bangla_mode = mode;
            if layout != saved.layout {
                saved.layout = layout;
                draft.layout = layout;
                playground_engine.set_layout(layout);
            }
            seq
        } else {
            publish_live_ime_status(bangla_mode, saved.layout)
        };
        let _ = playground_engine.set_bangla_mode(bangla_mode);

        let voice_pipeline = VoicePipeline::new(&saved, dict).ok();
        let voice_ipc = VoiceIpcPublisher::bind_default();
        let voice_devices = list_input_devices();

        let shader_surface = ShadhinShaderSurface::compile().ok();
        let gpu_info = WgpuAdapterSummary::probe();

        Self {
            config_dir,
            saved,
            draft,
            active_tab: SettingsTab::General,
            bangla_mode,
            last_live_mode_seq,
            top_bar_visible,
            avro_mouse_mode: false,
            status_message: None,
            playground_engine,
            shader_surface,
            gpu_info,
            ui_phase: 0.0,
            im_watchdog_ticks: 0,
            tray: None,
            settings_window: None,
            top_bar_window: None,
            layout_viewer_window: None,
            voice_pipeline,
            voice_capture: None,
            voice_ipc,
            voice_listening: false,
            voice_rms: 0.0,
            voice_partial: String::new(),
            voice_last_commit: String::new(),
            voice_abstain_hint: None,
            voice_eval_summary: None,
            voice_download_active: None,
            voice_download_rx: None,
            voice_devices,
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
            tray.sync_voice_listening(self.voice_listening);
        }
    }

    pub fn apply_changes(&mut self, cx: &mut Context<Self>) {
        let prev_startup = self.saved.run_at_startup;
        self.saved = self.draft.clone();
        self.playground_engine.apply_config(&self.saved);
        if let Some(vp) = self.voice_pipeline.as_mut() {
            vp.apply_app_config(&self.saved);
        }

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
            "Restored Shadhin defaults cleanly. Click Apply or OK to save.".to_owned(),
        );
        self.sync_tray();
        cx.notify();
    }

    pub fn set_layout_immediate(&mut self, layout: LayoutKind, cx: &mut Context<Self>) {
        self.draft.layout = layout;
        self.saved.layout = layout;
        self.playground_engine.set_layout(layout);
        self.last_live_mode_seq = publish_live_ime_status(self.bangla_mode, layout);
        let _ = save_config_dir(&self.config_dir, &self.saved);
        sync_platform_preferences(&self.saved);
        if self.bangla_mode {
            sync_linux_im_bangla_active(layout);
        }
        self.sync_tray();
        cx.notify();
    }

    pub fn toggle_mode(&mut self, cx: &mut Context<Self>) {
        self.bangla_mode = !self.bangla_mode;
        let _ = self.playground_engine.set_bangla_mode(self.bangla_mode);
        self.last_live_mode_seq = publish_live_ime_status(self.bangla_mode, self.draft.layout);
        if self.bangla_mode {
            sync_linux_im_bangla_active(self.draft.layout);
        }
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
        self.playground_engine.clear_learned_cache();
        let _ = std::fs::remove_file(self.config_dir.join(bangla_core::SMART_CACHE_FILENAME));
        self.draft.user_words.clear();
        self.saved.user_words.clear();
        let _ = save_config_dir(&self.config_dir, &self.saved);
        self.status_message = Some(
            "Cleared persistent learned word cache (learned_cache.bin), bigrams, and user words."
                .to_owned(),
        );
        cx.notify();
    }

    pub fn refresh_voice_devices(&mut self, cx: &mut Context<Self>) {
        self.voice_devices = list_input_devices();
        cx.notify();
    }

    pub fn toggle_voice_listening(&mut self, cx: &mut Context<Self>) {
        if self.voice_listening {
            if let Some(mut cap) = self.voice_capture.take() {
                cap.stop();
            }
            if let Some(vp) = self.voice_pipeline.as_mut()
                && let Ok(events) = vp.flush()
            {
                self.dispatch_voice_events(events);
            }
            if let Some(ipc) = self.voice_ipc.as_mut() {
                ipc.publish(VoiceIpcOp::ClearPreedit, 0, "", 10_000);
            }
            self.voice_listening = false;
            self.voice_rms = 0.0;
            self.voice_partial.clear();
            self.sync_tray();
            cx.notify();
            return;
        }

        if let Some(vp) = self.voice_pipeline.as_mut() {
            vp.reset();
            vp.apply_app_config(&self.draft);
        }
        match AudioCaptureHandle::start(&self.draft.voice.mic_device) {
            Ok(cap) => {
                self.voice_capture = Some(cap);
                self.voice_listening = true;
                self.voice_abstain_hint = None;
                self.status_message = Some("শুনছি... (বাংলায় স্পষ্ট কথা বলুন)".to_owned());
            }
            Err(err) => {
                self.voice_listening = false;
                self.voice_abstain_hint = Some(format!("মাইক্রোফোন ত্রুটি: {err}"));
            }
        }
        self.sync_tray();
        cx.notify();
    }

    /// Pumps OS IME IPC commands, microphone chunks, and model download progress non-blockingly.
    pub fn pump_voice_tick(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;

        if let Some((seq, mode, layout)) = read_live_ime_status()
            && seq > self.last_live_mode_seq
        {
            self.last_live_mode_seq = seq;
            if self.bangla_mode != mode {
                self.bangla_mode = mode;
                let _ = self.playground_engine.set_bangla_mode(mode);
                changed = true;
            }
            if self.draft.layout != layout {
                self.draft.layout = layout;
                self.saved.layout = layout;
                self.playground_engine.set_layout(layout);
                changed = true;
            }
            if changed {
                self.sync_tray();
            }
        }

        let inbound = if let Some(ipc) = self.voice_ipc.as_mut() {
            ipc.poll_inbound_commands()
        } else {
            Vec::new()
        };
        for cmd in inbound {
            if cmd == VoiceInboundCommand::ToggleListening {
                self.toggle_voice_listening(cx);
                return;
            }
        }

        if let Some(rx) = self.voice_download_rx.as_ref()
            && let Ok(res) = rx.try_recv()
        {
            self.voice_download_active = None;
            self.voice_download_rx = None;
            match res {
                Ok(msg) => {
                    self.status_message = Some(msg);
                    self.voice_pipeline = VoicePipeline::new(&self.draft, Arc::new(Dict::embedded())).ok();
                }
                Err(err) => {
                    self.status_message = Some(format!("Model download error: {err}"));
                }
            }
            changed = true;
        }

        if self.voice_listening {
            self.ui_phase = (self.ui_phase + 0.014).rem_euclid(1.0);
            let chunks = self
                .voice_capture
                .as_ref()
                .map(AudioCaptureHandle::poll_chunks)
                .unwrap_or_default();
            if !chunks.is_empty() {
                let mut collected = Vec::new();
                if let Some(vp) = self.voice_pipeline.as_mut() {
                    for ch in chunks {
                        if let Ok(evs) = vp.push_capture_audio(&ch) {
                            collected.extend(evs);
                        }
                    }
                }
                if !collected.is_empty() {
                    self.dispatch_voice_events(collected);
                    changed = true;
                }
            } else {
                changed = true;
            }
        }

        self.im_watchdog_ticks = self.im_watchdog_ticks.saturating_add(1);
        if self.im_watchdog_ticks >= 333 {
            self.im_watchdog_ticks = 0;
            ensure_linux_im_configured_async(self.bangla_mode);
        }

        if changed {
            cx.notify();
        }
    }

    pub fn run_voice_self_eval(&mut self, cx: &mut Context<Self>) {
        let cfg = self
            .voice_pipeline
            .as_ref()
            .map(|vp| vp.config().clone())
            .unwrap_or_else(|| bangla_voice::config::VoiceEngineConfig::from_core_options(&self.draft.voice));
        match run_eval_fixtures(&cfg, &builtin_eval_suite()) {
            Ok(rep) => {
                self.voice_eval_summary = Some(format!(
                    "Clean Pass: {}/{} ({:.1}%) | Silence Hallucinations: {}/{} ({:.1}% clean) | CER: {:.4}",
                    rep.clean_exact_matches,
                    rep.clean_total,
                    rep.clean_pass_rate_pct,
                    rep.silence_hallucinations,
                    rep.silence_total,
                    rep.zero_hallucination_rate_pct,
                    rep.mean_cer
                ));
            }
            Err(err) => {
                self.voice_eval_summary = Some(format!("Eval failed: {err}"));
            }
        }
        cx.notify();
    }

    pub fn simulate_voice_hypothesis(&mut self, raw_bn: &str, conf: f32, no_speech: f32, cx: &mut Context<Self>) {
        if let Some(vp) = self.voice_pipeline.as_mut() {
            vp.apply_app_config(&self.draft);
            let hyp = RawHypothesis {
                text: raw_bn.to_owned(),
                mean_token_prob: conf,
                avg_logprob: if conf >= 0.85 { -0.12 } else { -1.1 },
                no_speech_prob: no_speech,
                blank_dominance_ratio: if no_speech > 0.5 { 0.96 } else { 0.58 },
                source: DecoderSource::ZipformerCtc,
            };
            let evs = vp.evaluate_hypotheses(hyp, None, true, 12);
            self.dispatch_voice_events(evs);
            cx.notify();
        }
    }

    pub fn start_model_download(&mut self, pack_id: &'static str, cx: &mut Context<Self>) {
        if self.voice_download_active.is_some() {
            return;
        }
        let models_dir = self
            .voice_pipeline
            .as_ref()
            .map(|vp| vp.config().models_dir.clone())
            .unwrap_or_else(bangla_voice::config::default_models_dir);
        let (tx, rx) = mpsc::channel();
        self.voice_download_active = Some(pack_id.to_owned());
        self.voice_download_rx = Some(rx);
        self.status_message = Some(format!("Downloading model pack `{pack_id}`..."));
        std::thread::spawn(move || {
            let res = download_and_install_pack(&models_dir, pack_id)
                .map(|dir| format!("Installed `{pack_id}` into {}", dir.display()))
                .map_err(|e| e.to_string());
            let _ = tx.send(res);
        });
        cx.notify();
    }

    /// Downloads Silero VAD v5.1.2 (~2 MB) and Bengali Zipformer (~84 MB) purely in-process.
    pub fn start_one_click_voice_setup(&mut self, cx: &mut Context<Self>) {
        if self.voice_download_active.is_some() {
            return;
        }
        let models_dir = self
            .voice_pipeline
            .as_ref()
            .map(|vp| vp.config().models_dir.clone())
            .unwrap_or_else(bangla_voice::config::default_models_dir);
        let (tx, rx) = mpsc::channel();
        self.voice_download_active = Some("full-setup".to_owned());
        self.voice_download_rx = Some(rx);
        self.status_message = Some("অফলাইন ভয়েস সেটআপ চলছে (Pure-Rust Silero VAD + Zipformer BN)...".to_owned());
        std::thread::spawn(move || {
            let res = setup_offline_voice(&models_dir)
                .map(|rep| format!("Voice Engine Ready ({})", rep.asr_dir.display()))
                .map_err(|e| e.to_string());
            let _ = tx.send(res);
        });
        cx.notify();
    }

    fn dispatch_voice_events(&mut self, events: Vec<VoicePipelineEvent>) {
        let mut stop_after = false;
        for ev in events {
            match ev {
                VoicePipelineEvent::Energy { rms, .. } => {
                    self.voice_rms = rms;
                }
                VoicePipelineEvent::ListeningStarted => {
                    self.voice_abstain_hint = None;
                }
                VoicePipelineEvent::Preedit { text, confidence } => {
                    self.voice_partial = text.clone();
                    self.voice_abstain_hint = None;
                    if let Some(ipc) = self.voice_ipc.as_mut() {
                        ipc.publish(
                            VoiceIpcOp::Preedit,
                            0,
                            &text,
                            (confidence * 10_000.0) as u16,
                        );
                    }
                }
                VoicePipelineEvent::Commit {
                    utterance_id,
                    text,
                    confidence,
                    ..
                } => {
                    self.voice_partial.clear();
                    self.voice_abstain_hint = None;
                    self.voice_last_commit = text.clone();
                    if let Some(ipc) = self.voice_ipc.as_mut() {
                        ipc.publish(
                            VoiceIpcOp::Commit,
                            utterance_id,
                            &text,
                            (confidence * 10_000.0) as u16,
                        );
                    }
                }
                VoicePipelineEvent::Abstained { message_bn, .. } => {
                    self.voice_partial.clear();
                    self.voice_abstain_hint = Some(message_bn);
                    if let Some(ipc) = self.voice_ipc.as_mut() {
                        ipc.publish(VoiceIpcOp::ClearPreedit, 0, "", 0);
                    }
                }
                VoicePipelineEvent::Command(cmd) => match cmd {
                    VoiceCommand::UndoLastUtterance => {
                        if let Some(ipc) = self.voice_ipc.as_mut() {
                            ipc.publish(VoiceIpcOp::UndoLast, 0, "", 10_000);
                        }
                    }
                    VoiceCommand::StopListening => {
                        stop_after = true;
                    }
                },
                VoicePipelineEvent::ShortNoiseIgnored { .. } => {}
            }
        }
        if stop_after {
            self.voice_listening = false;
            if let Some(mut cap) = self.voice_capture.take() {
                cap.stop();
            }
            self.sync_tray();
        }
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
                "dev.shadhin.inputmethod.Shadhin",
                "ShadhinConfigINI",
                "-string",
                &ini,
            ])
            .status();
    }
    #[cfg(not(target_os = "macos"))]
    let _ = cfg;
}

static IM_WATCHDOG_RUNNING: AtomicBool = AtomicBool::new(false);

/// Non-blocking Linux IM registration health check so desktop updates or resets never leave
/// Fcitx5/IBus without `shadhin` active in the user's session.
pub fn ensure_linux_im_configured_async(activate_now: bool) {
    #[cfg(target_os = "linux")]
    {
        if cfg!(test) {
            return;
        }
        if IM_WATCHDOG_RUNNING
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        std::thread::spawn(move || {
            struct Guard;
            impl Drop for Guard {
                fn drop(&mut self) {
                    IM_WATCHDOG_RUNNING.store(false, Ordering::SeqCst);
                }
            }
            let _guard = Guard;
            for helper in [
                "/usr/bin/shadhin-enable-input",
                "/usr/local/bin/shadhin-enable-input",
            ] {
                if std::path::Path::new(helper).is_file() {
                    let mut cmd = std::process::Command::new(helper);
                    cmd.arg("--ensure-only");
                    if activate_now {
                        cmd.arg("--activate");
                    }
                    let _ = cmd.status();
                    break;
                }
            }
        });
    }
    #[cfg(not(target_os = "linux"))]
    let _ = activate_now;
}

/// Best-effort non-blocking Linux OS IME activation so clicking `Bangla Mode` in Tray/TopBar
/// recovers even if the user switched Fcitx5/IBus to plain `keyboard-us`.
fn sync_linux_im_bangla_active(layout: LayoutKind) {
    #[cfg(target_os = "linux")]
    std::thread::spawn(move || {
        use std::process::Command;

        let fcitx_active = Command::new("dbus-send")
            .args([
                "--session",
                "--dest=org.freedesktop.DBus",
                "--type=method_call",
                "--print-reply",
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus.NameHasOwner",
                "string:org.fcitx.Fcitx5",
            ])
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("boolean true"));

        if fcitx_active {
            let _ = Command::new("gdbus")
                .args([
                    "call",
                    "--session",
                    "--dest",
                    "org.fcitx.Fcitx5",
                    "--object-path",
                    "/controller",
                    "--method",
                    "org.fcitx.Fcitx.Controller1.SetCurrentIM",
                    "shadhin",
                ])
                .status();
            let _ = Command::new("gdbus")
                .args([
                    "call",
                    "--session",
                    "--dest",
                    "org.fcitx.Fcitx5",
                    "--object-path",
                    "/controller",
                    "--method",
                    "org.fcitx.Fcitx.Controller1.Activate",
                ])
                .status();
            ensure_linux_im_configured_async(true);
            return;
        }

        let engine_name = match layout {
            LayoutKind::Phonetic => "shadhin-phonetic",
            LayoutKind::Probhat => "shadhin-probhat",
            LayoutKind::Jatiya => "shadhin-jatiya",
        };
        if Command::new("pgrep")
            .args(["-x", "ibus-daemon"])
            .status()
            .is_ok_and(|s| s.success())
        {
            let _ = Command::new("ibus").args(["engine", engine_name]).status();
        }
    });
    #[cfg(not(target_os = "linux"))]
    let _ = layout;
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
        window_bounds: Some(WindowBounds::centered(size(px(960.), px(660.)), cx)),
        window_min_size: Some(size(px(680.), px(500.))),
        kind: WindowKind::Normal,
        app_id: Some("shadhin".to_owned()),
        icon: shadhin_window_icon_64(),
        titlebar: Some(gpui::TitlebarOptions {
            title: Some("Shadhin".into()),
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

/// Opens, shows, or hides the semi-transparent Floating Shadhin Top Bar window cleanly.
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
            size(px(660.), px(48.)),
        )
    } else {
        Bounds::new(gpui::point(px(280.), px(14.)), size(px(660.), px(48.)))
    };

    let state_clone = state.clone();
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        kind: if always_on_top {
            WindowKind::PopUp
        } else {
            WindowKind::Normal
        },
        app_id: Some("shadhin".to_owned()),
        icon: shadhin_window_icon_64(),
        titlebar: None,
        focus: false,
        show: true,
        is_resizable: false,
        window_decorations: Some(WindowDecorations::Client),
        window_background: gpui::WindowBackgroundAppearance::Transparent,
        ..Default::default()
    };
    if let Ok(handle) =
        cx.open_window(opts, |_, cx| cx.new(|cx| TopBarWindow::new(state_clone.clone(), cx)))
    {
        state.update(cx, |st, cx| {
            st.top_bar_window = Some(handle);
            st.top_bar_visible = true;
            st.sync_tray();
            cx.notify();
        });
    }
}

/// Opens or brings to front the `wgpu`-accelerated Interactive Keyboard Layout Viewer / Click-to-Type Pad.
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
        window_bounds: Some(WindowBounds::centered(size(px(940.), px(520.)), cx)),
        window_min_size: Some(size(px(660.), px(440.))),
        kind: WindowKind::Normal,
        app_id: Some("shadhin".to_owned()),
        icon: shadhin_window_icon_64(),
        titlebar: Some(gpui::TitlebarOptions {
            title: Some("Shadhin — Keyboard Layout".into()),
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
            TrayAction::ToggleVoiceDictation => {
                state.update(cx, |st, cx| st.toggle_voice_listening(cx));
            }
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
            TrayAction::OpenVoiceTab => {
                open_or_focus_settings(state, Some(SettingsTab::Voice), cx);
            }
            TrayAction::ToggleTopBar => toggle_top_bar_window(state, false, cx),
            TrayAction::OpenSettings => open_or_focus_settings(state, None, cx),
            TrayAction::ExitApp => cx.quit(),
        }
    }
}

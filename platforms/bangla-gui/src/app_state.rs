use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use bangla_core::{
    ActivationMachine, ActivationPolicy, AppConfig, ConfigRevision, Dict, EmojiPrefs, Engine,
    LayoutKind, SkinTone, USER_OVERLAY_FST_FILENAME, VoiceInboundCommand, VoiceIpcOp,
    VoiceIpcPublisher, compile_clean_wordlists_to_fst, config_dir_revision, current_unix_secs,
    load_config_dir_with_report, publish_live_ime_status_full, read_live_ime_status_full,
    save_config_dir_with_revision,
};
use bangla_voice::audio::{AudioCaptureHandle, list_input_devices};
use bangla_voice::commands::VoiceCommand;
use bangla_voice::eval::{builtin_eval_suite, run_eval_fixtures};
use bangla_voice::hallucination_guard::{DecoderSource, RawHypothesis};
use bangla_voice::models::{
    ModelPackStatus, download_and_install_pack_with_progress, inspect_all_packs,
    setup_offline_voice_with_progress, verify_file_sha256,
};
use bangla_voice::pipeline::{VoicePipeline, VoicePipelineEvent};
use bangla_voice::pure_fetch::fetch_url_to_file;
use gpui::{
    App, AppContext, Bounds, ClipboardItem, Context, Entity, WindowBounds, WindowDecorations,
    WindowHandle, WindowKind, WindowOptions, px, size,
};

use crate::about_dialog::AboutWindow;
use crate::clipboard_mgr::ClipboardHistory;
use crate::emoji_picker::EmojiPickerWindow;
use crate::layout_viewer::LayoutViewerWindow;
use crate::self_update::{self, UpdateEvent, UpdateState};
use crate::settings_window::SettingsWindow;
use crate::toast::{TOAST_DURATION_MS, ToastPayload, ToastWindow};
use crate::top_bar::{TopBarTooltipWindow, TopBarWindow};
use crate::transcript_bubble::{BUBBLE_FLASH_MS, TranscriptBubbleWindow};
use crate::utility_window::{
    OVERLAY_APP_ID, configure_floating_utility_window, sync_macos_activation_policy,
};
use bangla_gui_support::autostart::apply_run_at_startup;
use bangla_gui_support::font_installer::{
    FONT_CATALOG, FontId, FontStatus, MAX_FONT_BYTES, detect_all_fonts, finalize_font_batch,
    find_bundled_font, font_asset, stage_font_for_user,
};
use bangla_gui_support::gpu_surface::{ShadhinShaderSurface, WgpuAdapterSummary};
use bangla_gui_support::logo::shadhin_window_icon_64;
use bangla_gui_support::theme::ThemePalette;
use bangla_gui_support::tray::{TrayAction, TrayController};

/// Settings sidebar navigation tabs providing 100% Avro Keyboard v5 Options parity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    General,
    Interface,
    Fonts,
    Hotkeys,
    Phonetic,
    AvroGuide,
    Emoji,
    FixedLayouts,
    AutoCorrect,
    Tools,
    Voice,
    GlobalOutput,
    Updates,
}

impl SettingsTab {
    #[cfg(test)]
    pub const ALL: &'static [Self] = &[
        Self::General,
        Self::Interface,
        Self::Fonts,
        Self::Hotkeys,
        Self::Phonetic,
        Self::AvroGuide,
        Self::Emoji,
        Self::FixedLayouts,
        Self::AutoCorrect,
        Self::Tools,
        Self::Voice,
        Self::GlobalOutput,
        Self::Updates,
    ];

    pub fn short_badge(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Interface => "interface",
            Self::Fonts => "fonts",
            Self::Hotkeys => "hotkeys",
            Self::Phonetic => "phonetic",
            Self::AvroGuide => "avro-guide",
            Self::Emoji => "emoji",
            Self::FixedLayouts => "fixed",
            Self::AutoCorrect => "autocorrect",
            Self::Tools => "tools",
            Self::Voice => "voice",
            Self::GlobalOutput => "output",
            Self::Updates => "updates",
        }
    }
}

/// Identifies which starter preset matches `cfg`, or `None` if customized manually.
pub fn active_starter_preset(cfg: &AppConfig) -> Option<&'static str> {
    let p = &cfg.phonetic;
    if !p.smart_emoji_enabled
        && !p.smart_english_passthrough
        && !p.context_agreement_ranking
        && !p.next_word_prediction
    {
        Some("avro")
    } else if !p.smart_emoji_enabled
        && p.smart_english_passthrough
        && p.context_agreement_ranking
        && p.next_word_prediction
        && cfg.fade_when_inactive
    {
        Some("writer")
    } else if p.smart_emoji_enabled
        && p.smart_english_passthrough
        && p.context_agreement_ranking
        && p.next_word_prediction
        && p.learn_roman_picks
        && p.learn_corrections
    {
        Some("smart")
    } else {
        None
    }
}

enum VoiceWorkerCmd {
    AudioChunk(Vec<f32>),
    ApplyConfig(Box<AppConfig>),
    FlushAndStop,
}

enum VoiceWorkerOut {
    Events(Vec<VoicePipelineEvent>),
    Stopped(Box<VoicePipeline>),
}

/// Runs `VoicePipeline` decoding off the GPUI UI thread so slow CPU inference never stalls
/// the Top Bar, settings UI, or microphone polling loop.
pub struct VoiceWorkerHandle {
    tx: mpsc::SyncSender<VoiceWorkerCmd>,
    rx: mpsc::Receiver<VoiceWorkerOut>,
    stop_requested: Arc<AtomicBool>,
}

impl VoiceWorkerHandle {
    fn spawn(
        pipeline: VoicePipeline,
        direct_audio_rx: Option<mpsc::Receiver<Vec<f32>>>,
    ) -> Result<Self, Box<VoicePipeline>> {
        let (cmd_tx, cmd_rx) = mpsc::sync_channel::<VoiceWorkerCmd>(256);
        let (out_tx, out_rx) = mpsc::channel::<VoiceWorkerOut>();
        let stop_requested = Arc::new(AtomicBool::new(false));
        let stop_bg = stop_requested.clone();
        let handoff = Arc::new(Mutex::new(Some(pipeline)));
        let handoff_bg = handoff.clone();
        let spawned = std::thread::Builder::new()
            .name("shadhin-voice-worker".to_owned())
            .spawn(move || {
                let Some(mut pipeline) = handoff_bg.lock().ok().and_then(|mut g| g.take()) else {
                    return;
                };
                let flush_and_send = |p: &mut VoicePipeline| {
                    if let Ok(evs) = p.flush()
                        && !evs.is_empty()
                    {
                        let _ = out_tx.send(VoiceWorkerOut::Events(evs));
                    }
                };
                if let Some(audio_rx) = direct_audio_rx {
                    loop {
                        let mut stop_now = stop_bg.load(Ordering::Acquire);
                        while let Ok(cmd) = cmd_rx.try_recv() {
                            match cmd {
                                VoiceWorkerCmd::AudioChunk(chunk) => {
                                    if let Ok(evs) = pipeline.push_capture_audio(&chunk)
                                        && !evs.is_empty()
                                    {
                                        let _ = out_tx.send(VoiceWorkerOut::Events(evs));
                                    }
                                }
                                VoiceWorkerCmd::ApplyConfig(cfg) => {
                                    pipeline.apply_app_config(&cfg);
                                }
                                VoiceWorkerCmd::FlushAndStop => {
                                    stop_now = true;
                                }
                            }
                        }
                        if stop_now {
                            flush_and_send(&mut pipeline);
                            break;
                        }
                        match audio_rx.recv_timeout(Duration::from_millis(8)) {
                            Ok(chunk) => {
                                if let Ok(evs) = pipeline.push_capture_audio(&chunk)
                                    && !evs.is_empty()
                                {
                                    let _ = out_tx.send(VoiceWorkerOut::Events(evs));
                                }
                            }
                            Err(mpsc::RecvTimeoutError::Timeout) => {}
                            Err(mpsc::RecvTimeoutError::Disconnected) => {
                                flush_and_send(&mut pipeline);
                                break;
                            }
                        }
                    }
                } else {
                    while let Ok(cmd) = cmd_rx.recv() {
                        if stop_bg.load(Ordering::Acquire) {
                            flush_and_send(&mut pipeline);
                            break;
                        }
                        match cmd {
                            VoiceWorkerCmd::AudioChunk(chunk) => {
                                if let Ok(evs) = pipeline.push_capture_audio(&chunk)
                                    && !evs.is_empty()
                                {
                                    let _ = out_tx.send(VoiceWorkerOut::Events(evs));
                                }
                            }
                            VoiceWorkerCmd::ApplyConfig(cfg) => {
                                pipeline.apply_app_config(&cfg);
                            }
                            VoiceWorkerCmd::FlushAndStop => {
                                flush_and_send(&mut pipeline);
                                break;
                            }
                        }
                    }
                }
                let _ = out_tx.send(VoiceWorkerOut::Stopped(Box::new(pipeline)));
            });
        if spawned.is_ok() {
            Ok(Self {
                tx: cmd_tx,
                rx: out_rx,
                stop_requested,
            })
        } else if let Some(recovered) = handoff.lock().ok().and_then(|mut g| g.take()) {
            Err(Box::new(recovered))
        } else {
            Ok(Self {
                tx: cmd_tx,
                rx: out_rx,
                stop_requested,
            })
        }
    }
}

/// Tracks lazy background loading of the `pure_nn` offline voice pipeline.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum VoiceLoadState {
    #[default]
    Unloaded,
    Loading,
    Ready,
    Failed(String),
}

/// Tracks detection and offline-first install progress for bundled `SIL OFL` fonts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SylotiFontInstallState {
    Checking,
    Missing,
    Installing,
    Installed,
    Error(String),
}

type FontInstallResult = (Vec<FontId>, Result<Vec<PathBuf>, String>);

/// Live byte progress for an active offline voice model download.
#[derive(Debug, Clone)]
pub struct VoiceDownloadProgress {
    pub pack_id: String,
    pub downloaded: u64,
    pub total: Option<u64>,
    pub started_at: Instant,
}

/// Messages streamed from background voice download threads.
pub enum VoiceDownloadMsg {
    Progress {
        pack_id: String,
        downloaded: u64,
        total: Option<u64>,
    },
    Done(Result<String, String>),
}

/// 3-second microphone loudness test state (zero audio stored or logged).
#[derive(Debug, Clone)]
pub struct MicTestState {
    pub started_at: Instant,
    pub peak_rms: f32,
    pub started_temp_capture: bool,
}

/// Shared application state synchronized across Settings, Top Bar, Layout Viewer, and Tray.
pub struct AppState {
    pub config_dir: PathBuf,
    pub saved: AppConfig,
    pub draft: AppConfig,
    pub session_backup: Option<AppConfig>,
    last_config_rev: Option<ConfigRevision>,
    pub auto_apply_due: Option<Instant>,
    pub last_synced_at: Option<Instant>,
    last_reload_check: Option<Instant>,
    pub active_tab: SettingsTab,
    pub bangla_mode: bool,
    pub last_live_mode_seq: u64,
    pub top_bar_visible: bool,
    pub avro_mouse_mode: bool,
    pub status_message: Option<String>,
    pub cached_dict: Arc<Dict>,
    pub playground_engine: Engine,
    pub shader_surface: Option<ShadhinShaderSurface>,
    shader_compile_attempted: bool,
    pub gpu_info: WgpuAdapterSummary,
    gpu_info_rx: Option<mpsc::Receiver<WgpuAdapterSummary>>,
    gpu_probe_started: bool,
    pub ui_phase: f32,
    pub activation_machine: ActivationMachine,
    next_im_watchdog_at: Instant,
    im_watchdog_failures: u32,
    pub tray: Option<TrayController>,
    pub settings_window: Option<WindowHandle<SettingsWindow>>,
    pub top_bar_window: Option<WindowHandle<TopBarWindow>>,
    pub top_bar_tooltip_window: Option<WindowHandle<TopBarTooltipWindow>>,
    pub top_bar_pos_dirty: bool,
    top_bar_pos_save_due: Option<Instant>,
    pub layout_viewer_window: Option<WindowHandle<LayoutViewerWindow>>,
    pub emoji_picker_window: Option<WindowHandle<EmojiPickerWindow>>,
    pub about_window: Option<WindowHandle<AboutWindow>>,
    pub emoji_prefs: EmojiPrefs,
    pub clipboard_history: ClipboardHistory,
    pub voice_pipeline: Option<VoicePipeline>,
    pub voice_load_state: VoiceLoadState,
    voice_load_rx: Option<mpsc::Receiver<Result<VoicePipeline, String>>>,
    pending_voice_start: bool,
    pub voice_model_statuses: Vec<ModelPackStatus>,
    voice_model_statuses_loaded: bool,
    pub voice_worker: Option<VoiceWorkerHandle>,
    pub voice_capture: Option<AudioCaptureHandle>,
    pub voice_ipc: Option<VoiceIpcPublisher>,
    pub voice_listening: bool,
    pub voice_rms: f32,
    pub voice_partial: String,
    pub voice_last_commit: String,
    pub voice_abstain_hint: Option<String>,
    pub voice_eval_summary: Option<String>,
    pub voice_download_active: Option<String>,
    pub voice_download_progress: Option<VoiceDownloadProgress>,
    pub voice_download_rx: Option<mpsc::Receiver<VoiceDownloadMsg>>,
    pub mic_test: Option<MicTestState>,
    pub mic_test_verdict: Option<String>,
    pub voice_devices: Vec<String>,
    voice_devices_rx: Option<mpsc::Receiver<Vec<String>>>,
    voice_devices_loaded: bool,
    pub update_state: UpdateState,
    pub update_banner_dismissed: bool,
    pub update_rx: Option<mpsc::Receiver<UpdateEvent>>,
    pub auto_update_check_done: bool,
    pub font_states: [SylotiFontInstallState; 4],
    font_install_rx: Option<mpsc::Receiver<FontInstallResult>>,
    font_probe_rx: Option<mpsc::Receiver<Vec<(FontId, FontStatus)>>>,
    syloti_font_probe_started: bool,
    pub linux_shaping_report: Option<bangla_gui_support::doctor::ShadhinDoctorReport>,
    linux_shaping_rx: Option<mpsc::Receiver<bangla_gui_support::doctor::ShadhinDoctorReport>>,
    linux_shaping_probe_started: bool,
    pub toast_window: Option<WindowHandle<ToastWindow>>,
    pub transcript_bubble_window: Option<WindowHandle<TranscriptBubbleWindow>>,
    pub transcript_bubble_flash_until: Option<Instant>,
    pub toast_payload: Option<ToastPayload>,
    pub toast_expires_at: Option<Instant>,
    pub toast_seq: u64,
    pub toast_displayed_seq: u64,
}

impl AppState {
    /// Initializes only lightweight state needed right after the OS tray icon is already visible.
    /// Heavy subsystems (ONNX voice models, `wgpu` adapter probe, mic query, WGSL compile) stay
    /// lazy/off-thread so startup and `--tray` idle RAM remain minimal.
    pub fn bootstrap(config_dir: PathBuf, saved: AppConfig) -> Self {
        let draft = saved.clone();
        let bangla_mode = saved.start_bangla_mode;
        let top_bar_visible = !saved.start_in_tray;

        let cached_dict = load_dict_with_overlay(&config_dir);
        let mut playground_engine = Engine::with_dict(cached_dict.clone(), Default::default());
        playground_engine.apply_config(&saved);
        playground_engine.attach_cache_dir(&config_dir);
        let emoji_prefs = EmojiPrefs::open_in_dir(&config_dir);

        // Always start a fresh session from `start_bangla_mode` (default: English) rather than
        // restoring a stale `ime_mode_state.tsv` persisted before shutdown/reboot.
        let last_live_mode_seq =
            publish_live_ime_status_full(bangla_mode, saved.layout, saved.numeral_mode);
        let _ = playground_engine.set_bangla_mode(bangla_mode);

        let voice_ipc = VoiceIpcPublisher::bind_default();
        sync_platform_preferences(bangla_mode, last_live_mode_seq, &saved);
        let activation_machine = ActivationMachine::new(ActivationPolicy::from(&saved.activation));
        let last_config_rev = config_dir_revision(&config_dir);

        Self {
            config_dir,
            saved,
            draft,
            session_backup: None,
            last_config_rev,
            auto_apply_due: None,
            last_synced_at: Some(Instant::now()),
            last_reload_check: Some(Instant::now()),
            active_tab: SettingsTab::General,
            bangla_mode,
            last_live_mode_seq,
            top_bar_visible,
            avro_mouse_mode: false,
            status_message: None,
            cached_dict,
            playground_engine,
            shader_surface: None,
            shader_compile_attempted: false,
            gpu_info: WgpuAdapterSummary::pending(),
            gpu_info_rx: None,
            gpu_probe_started: false,
            ui_phase: 0.0,
            activation_machine,
            next_im_watchdog_at: Instant::now() + Duration::from_secs(60),
            im_watchdog_failures: 0,
            tray: None,
            settings_window: None,
            top_bar_window: None,
            top_bar_tooltip_window: None,
            top_bar_pos_dirty: false,
            top_bar_pos_save_due: None,
            layout_viewer_window: None,
            emoji_picker_window: None,
            about_window: None,
            emoji_prefs,
            clipboard_history: ClipboardHistory::new(),
            voice_pipeline: None,
            voice_load_state: VoiceLoadState::Unloaded,
            voice_load_rx: None,
            pending_voice_start: false,
            voice_model_statuses: Vec::new(),
            voice_model_statuses_loaded: false,
            voice_worker: None,
            voice_capture: None,
            voice_ipc,
            voice_listening: false,
            voice_rms: 0.0,
            voice_partial: String::new(),
            voice_last_commit: String::new(),
            voice_abstain_hint: None,
            voice_eval_summary: None,
            voice_download_active: None,
            voice_download_progress: None,
            voice_download_rx: None,
            mic_test: None,
            mic_test_verdict: None,
            voice_devices: Vec::new(),
            voice_devices_rx: None,
            voice_devices_loaded: false,
            update_state: UpdateState::Idle,
            update_banner_dismissed: false,
            update_rx: None,
            auto_update_check_done: false,
            font_states: [
                SylotiFontInstallState::Checking,
                SylotiFontInstallState::Checking,
                SylotiFontInstallState::Checking,
                SylotiFontInstallState::Checking,
            ],
            font_install_rx: None,
            font_probe_rx: None,
            syloti_font_probe_started: false,
            linux_shaping_report: None,
            linux_shaping_rx: None,
            linux_shaping_probe_started: false,
            toast_window: None,
            transcript_bubble_window: None,
            transcript_bubble_flash_until: None,
            toast_payload: None,
            toast_expires_at: None,
            toast_seq: 0,
            toast_displayed_seq: 0,
        }
    }

    /// Lazily compiles the WGSL backdrop shader once when the first visible window opens.
    pub fn ensure_shader_surface(&mut self) {
        if self.shader_compile_attempted {
            return;
        }
        self.shader_compile_attempted = true;
        self.shader_surface = ShadhinShaderSurface::compile().ok();
    }

    /// Probes the GPU adapter summary off the UI thread once when Settings opens.
    pub fn ensure_gpu_info_probe(&mut self) {
        if self.gpu_probe_started {
            return;
        }
        self.gpu_probe_started = true;
        let (tx, rx) = mpsc::channel();
        self.gpu_info_rx = Some(rx);
        let _ = std::thread::Builder::new()
            .name("shadhin-gpu-probe".to_owned())
            .spawn(move || {
                let _ = tx.send(WgpuAdapterSummary::probe());
            });
    }

    /// Returns the live install/probe state for a single font in Shadhin's font pack.
    pub fn font_state(&self, id: FontId) -> &SylotiFontInstallState {
        let idx = match id {
            FontId::BengaliSansRegular => 0,
            FontId::BengaliSansBold => 1,
            FontId::Kalpurush => 2,
            FontId::SylotiNagri => 3,
        };
        &self.font_states[idx]
    }

    fn font_state_mut(&mut self, id: FontId) -> &mut SylotiFontInstallState {
        let idx = match id {
            FontId::BengaliSansRegular => 0,
            FontId::BengaliSansBold => 1,
            FontId::Kalpurush => 2,
            FontId::SylotiNagri => 3,
        };
        &mut self.font_states[idx]
    }

    /// Returns combined status for `Noto Sans Bengali` (Regular + Bold).
    pub fn bengali_noto_font_state(&self) -> SylotiFontInstallState {
        let reg = self.font_state(FontId::BengaliSansRegular);
        let bold = self.font_state(FontId::BengaliSansBold);
        if matches!(reg, SylotiFontInstallState::Installing)
            || matches!(bold, SylotiFontInstallState::Installing)
        {
            SylotiFontInstallState::Installing
        } else if matches!(reg, SylotiFontInstallState::Checking)
            && matches!(bold, SylotiFontInstallState::Checking)
        {
            SylotiFontInstallState::Checking
        } else if matches!(reg, SylotiFontInstallState::Installed)
            && matches!(bold, SylotiFontInstallState::Installed)
        {
            SylotiFontInstallState::Installed
        } else if let SylotiFontInstallState::Error(e) = reg {
            SylotiFontInstallState::Error(e.clone())
        } else if let SylotiFontInstallState::Error(e) = bold {
            SylotiFontInstallState::Error(e.clone())
        } else {
            SylotiFontInstallState::Missing
        }
    }

    /// Lists all catalog font IDs currently marked `Missing` or `Error`.
    pub fn missing_font_ids(&self) -> Vec<FontId> {
        FontId::ALL
            .into_iter()
            .filter(|&id| {
                matches!(
                    self.font_state(id),
                    SylotiFontInstallState::Missing | SylotiFontInstallState::Error(_)
                )
            })
            .collect()
    }

    /// Detects all bundled fonts (`Noto Sans Bengali`, `Kalpurush`, `Noto Sans Syloti Nagri`)
    /// off the UI thread once after the tray icon is visible so startup stays instant.
    pub fn ensure_syloti_font_probe(&mut self) {
        if self.syloti_font_probe_started {
            return;
        }
        self.syloti_font_probe_started = true;
        let (tx, rx) = mpsc::channel();
        self.font_probe_rx = Some(rx);
        if std::thread::Builder::new()
            .name("shadhin-font-probe".to_owned())
            .spawn(move || {
                let _ = tx.send(detect_all_fonts());
            })
            .is_err()
        {
            self.font_probe_rx = None;
            for st in &mut self.font_states {
                if matches!(st, SylotiFontInstallState::Checking) {
                    *st = SylotiFontInstallState::Missing;
                }
            }
        }
    }

    /// Returns `true` only once voice model statuses are loaded and the enabled second-pass
    /// verifier (`whisper-turbo-bn-q5`) is missing on disk.
    pub fn is_voice_verifier_missing(&self) -> bool {
        self.voice_model_statuses_loaded
            && self.draft.voice.second_pass_verifier
            && !self
                .voice_model_statuses
                .iter()
                .any(|p| p.id == "whisper-turbo-bn-q5" && p.installed)
    }

    /// Returns `true` if `draft` differs from `session_backup` taken when Settings opened.
    pub fn has_session_changes(&self) -> bool {
        self.session_backup
            .as_ref()
            .is_some_and(|bak| *bak != self.draft)
    }

    /// Caches local voice pack inspection results so the Voice tab never stats disk per frame.
    pub fn ensure_voice_model_statuses(&mut self, force: bool) {
        if self.voice_model_statuses_loaded && !force {
            return;
        }
        let models_dir = self
            .voice_pipeline
            .as_ref()
            .map(|vp| vp.config().models_dir.clone())
            .unwrap_or_else(bangla_voice::config::default_models_dir);
        self.voice_model_statuses = self
            .voice_pipeline
            .as_ref()
            .map(|vp| vp.model_statuses())
            .unwrap_or_else(|| inspect_all_packs(&models_dir));
        self.voice_model_statuses_loaded = true;
    }

    /// Enumerates microphone devices off the UI thread when Voice settings opens or refreshes.
    pub fn ensure_voice_devices_refresh(&mut self, force: bool) {
        if self.voice_devices_rx.is_some() || (self.voice_devices_loaded && !force) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.voice_devices_rx = Some(rx);
        let _ = std::thread::Builder::new()
            .name("shadhin-mic-probe".to_owned())
            .spawn(move || {
                let _ = tx.send(list_input_devices());
            });
    }

    /// Lazily loads ONNX voice models on a background thread on first Voice tab open or mic click.
    pub fn ensure_voice_pipeline_loading(&mut self, start_when_ready: bool) {
        if self.voice_pipeline.is_some() || self.voice_worker.is_some() {
            return;
        }
        if self.voice_load_rx.is_some() {
            self.pending_voice_start |= start_when_ready;
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.voice_load_rx = Some(rx);
        self.voice_load_state = VoiceLoadState::Loading;
        self.pending_voice_start |= start_when_ready;
        if start_when_ready {
            self.status_message = Some("ভয়েস মডেল লোড হচ্ছে...".to_owned());
        }
        let cfg = self.draft.clone();
        let dict = self.cached_dict.clone();
        let spawned = std::thread::Builder::new()
            .name("shadhin-voice-loader".to_owned())
            .spawn(move || {
                let res = VoicePipeline::new(&cfg, dict).map_err(|e| e.to_string());
                let _ = tx.send(res);
            });
        if let Err(err) = spawned {
            self.voice_load_rx = None;
            self.pending_voice_start = false;
            self.voice_load_state = VoiceLoadState::Failed(err.to_string());
            self.voice_abstain_hint = Some(format!("ভয়েস ইঞ্জিন লোড ব্যর্থ: {err}"));
        }
    }

    /// Triggers lazy async warm-up whenever the user enters the Voice settings tab.
    pub fn on_voice_tab_opened(&mut self) {
        self.ensure_voice_model_statuses(false);
        self.ensure_voice_devices_refresh(false);
        self.ensure_voice_pipeline_loading(false);
    }

    pub fn palette(&self) -> ThemePalette {
        ThemePalette::from_config(&self.draft)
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
            tray.sync_numeral_mode(self.draft.numeral_mode == bangla_core::NumeralMode::Ascii);
            tray.sync_voice_listening(self.voice_listening);
            tray.sync_update_status(&self.update_tray_label());
        }
    }

    pub fn update_tray_label(&self) -> String {
        match &self.update_state {
            UpdateState::Checking { .. } => "Checking for Updates...".to_owned(),
            UpdateState::Available(u) => format!("Update v{} Available...", u.version),
            UpdateState::Downloading {
                update,
                progress,
                verifying,
            } => {
                if *verifying {
                    format!("Verifying v{} (SHA-256)...", update.version)
                } else if let Some(p) = progress
                    && let Some(t) = p.total
                    && t > 0
                {
                    let pct = ((p.downloaded.min(t) as f32 / t as f32) * 100.0).round() as u32;
                    format!("Downloading v{} ({pct}%)...", update.version)
                } else {
                    format!("Downloading v{}...", update.version)
                }
            }
            UpdateState::ReadyToRestart { update, .. } => {
                format!("Restart to Update (v{})", update.version)
            }
            _ => "Check for Updates...".to_owned(),
        }
    }

    pub fn check_for_updates(&mut self, manual: bool, cx: &mut Context<Self>) {
        if matches!(
            self.update_state,
            UpdateState::Checking { .. } | UpdateState::Downloading { .. }
        ) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.update_rx = Some(rx);
        self.update_state = UpdateState::Checking { manual };
        if manual {
            self.update_banner_dismissed = false;
            self.status_message = Some("Checking GitHub for a newer Shadhin release...".to_owned());
        }
        self.sync_tray();
        self_update::spawn_check(env!("CARGO_PKG_VERSION"), manual, tx);
        cx.notify();
    }

    pub fn download_available_update(&mut self, cx: &mut Context<Self>) {
        let UpdateState::Available(update) = self.update_state.clone() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        self.update_rx = Some(rx);
        self.update_banner_dismissed = false;
        self.status_message = Some(format!(
            "Downloading & verifying {} (SHA-256)...",
            update.asset_name
        ));
        self.update_state = UpdateState::Downloading {
            update: update.clone(),
            progress: Some(self_update::UpdateDownloadProgress {
                downloaded: 0,
                total: None,
                started_at: Instant::now(),
            }),
            verifying: false,
        };
        self.sync_tray();
        self_update::spawn_download(update, tx);
        cx.notify();
    }

    pub fn restart_to_apply_update(&mut self, cx: &mut Context<Self>) {
        let UpdateState::ReadyToRestart {
            update,
            artifact_path,
        } = self.update_state.clone()
        else {
            return;
        };
        match self_update::apply_update_and_relaunch(&update, &artifact_path) {
            Ok(true) => {
                cx.quit();
            }
            Ok(false) => {
                self.status_message = Some(format!(
                    "Opened verified update package `{}` — follow the installer prompt, then reopen Shadhin.",
                    update.asset_name
                ));
                cx.notify();
            }
            Err(err) => {
                self.update_state = UpdateState::Error {
                    message: err.clone(),
                    manual: true,
                };
                self.update_banner_dismissed = false;
                self.status_message = Some(err);
                self.sync_tray();
                cx.notify();
            }
        }
    }

    pub fn dismiss_update_banner(&mut self, cx: &mut Context<Self>) {
        self.update_banner_dismissed = true;
        cx.notify();
    }

    pub fn pump_update_events(&mut self, cx: &mut Context<Self>) {
        let mut drained = Vec::new();
        let mut disconnected = false;
        if let Some(rx) = self.update_rx.as_ref() {
            loop {
                match rx.try_recv() {
                    Ok(ev) => drained.push(ev),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        } else {
            return;
        }
        if drained.is_empty() && !disconnected {
            return;
        }
        let mut finished = false;
        for event in drained {
            match event {
                UpdateEvent::CheckFinished(next_state) => {
                    finished = true;
                    match &next_state {
                        UpdateState::Available(u) => {
                            self.update_banner_dismissed = false;
                            self.status_message = Some(format!(
                                "Update available: Shadhin v{} (current v{}).",
                                u.version,
                                env!("CARGO_PKG_VERSION")
                            ));
                        }
                        UpdateState::UpToDate {
                            checked_version,
                            manual: true,
                        } => {
                            self.status_message =
                                Some(format!("Shadhin is up to date (v{checked_version})."));
                        }
                        UpdateState::Error {
                            message,
                            manual: true,
                        } => {
                            self.update_banner_dismissed = false;
                            self.status_message = Some(message.clone());
                        }
                        _ => {}
                    }
                    self.update_state = next_state;
                }
                UpdateEvent::DownloadProgress { downloaded, total } => {
                    if let UpdateState::Downloading {
                        progress,
                        verifying,
                        ..
                    } = &mut self.update_state
                    {
                        let started_at = progress
                            .as_ref()
                            .map_or_else(Instant::now, |p| p.started_at);
                        *progress = Some(self_update::UpdateDownloadProgress {
                            downloaded,
                            total,
                            started_at,
                        });
                        *verifying = false;
                    }
                }
                UpdateEvent::DownloadVerifying => {
                    if let UpdateState::Downloading { verifying, .. } = &mut self.update_state {
                        *verifying = true;
                        self.status_message =
                            Some("Verifying downloaded update (SHA-256)...".to_owned());
                    }
                }
                UpdateEvent::DownloadFinished(Ok((update, artifact_path))) => {
                    finished = true;
                    self.update_banner_dismissed = false;
                    self.status_message = Some(format!(
                        "Shadhin v{} verified (SHA-256) and ready to install.",
                        update.version
                    ));
                    self.update_state = UpdateState::ReadyToRestart {
                        update,
                        artifact_path,
                    };
                }
                UpdateEvent::DownloadFinished(Err(err)) => {
                    finished = true;
                    self.update_banner_dismissed = false;
                    self.status_message = Some(err.clone());
                    self.update_state = UpdateState::Error {
                        message: err,
                        manual: true,
                    };
                }
            }
        }
        if !finished && disconnected {
            finished = true;
            self.update_state = UpdateState::Error {
                message: "Update task stopped unexpectedly.".to_owned(),
                manual: true,
            };
        }
        if finished {
            self.update_rx = None;
        }
        self.sync_tray();
        cx.notify();
    }

    pub fn begin_settings_session(&mut self) {
        if self.settings_window.is_none() {
            self.session_backup = Some(self.saved.clone());
        }
    }

    pub fn apply_changes(&mut self, cx: &mut Context<Self>) {
        self.auto_apply_due = None;
        let prev_startup = self.saved.run_at_startup;
        self.saved = self.draft.clone();
        self.playground_engine.apply_config(&self.saved);
        self.activation_machine
            .update_policy(ActivationPolicy::from(&self.saved.activation));
        if let Some(vp) = self.voice_pipeline.as_mut() {
            vp.apply_app_config(&self.saved);
        } else if let Some(worker) = self.voice_worker.as_ref() {
            let _ = worker
                .tx
                .try_send(VoiceWorkerCmd::ApplyConfig(Box::new(self.saved.clone())));
        }

        match save_config_dir_with_revision(&self.config_dir, &self.saved) {
            Ok(rev) => {
                self.last_config_rev = Some(rev);
                self.last_synced_at = Some(Instant::now());
                sync_platform_preferences(self.bangla_mode, self.last_live_mode_seq, &self.saved);
                self.status_message = Some(format!(
                    "Synced live across Shadhin ({})",
                    self.config_dir.display()
                ));
            }
            Err(err) => {
                self.status_message = Some(format!("Failed saving config: {err}"));
            }
        }

        if prev_startup != self.saved.run_at_startup
            && let Err(err) = apply_run_at_startup(self.saved.run_at_startup)
        {
            self.status_message = Some(format!("Saved config, startup toggle note: {err}"));
        }
        self.sync_tray();
        cx.notify();
    }

    /// Checks `config_dir` for external edits (`config_epoch.seq` + file fingerprint) and reloads
    /// cleanly without clobbering active unsaved `draft` edits unless `force == true`.
    pub fn reload_config_from_disk(&mut self, force: bool, cx: &mut Context<Self>) -> bool {
        let current = config_dir_revision(&self.config_dir);
        let changed_on_disk = current.is_some() && current != self.last_config_rev;
        if !force && !changed_on_disk {
            return false;
        }
        if !force && self.is_dirty() {
            self.status_message =
                Some("External config change detected — click Reload to load.".to_owned());
            cx.notify();
            return false;
        }
        let report = load_config_dir_with_report(&self.config_dir);
        let cfg = report.config;
        let prev_startup = self.saved.run_at_startup;
        self.saved = cfg.clone();
        self.draft = cfg;
        self.session_backup = Some(self.saved.clone());
        self.auto_apply_due = None;
        self.last_config_rev = current;
        self.last_synced_at = Some(Instant::now());
        self.playground_engine.apply_config(&self.saved);
        self.activation_machine
            .update_policy(ActivationPolicy::from(&self.saved.activation));
        if let Some(vp) = self.voice_pipeline.as_mut() {
            vp.apply_app_config(&self.saved);
        } else if let Some(worker) = self.voice_worker.as_ref() {
            let _ = worker
                .tx
                .try_send(VoiceWorkerCmd::ApplyConfig(Box::new(self.saved.clone())));
        }
        sync_platform_preferences(self.bangla_mode, self.last_live_mode_seq, &self.saved);
        if prev_startup != self.saved.run_at_startup {
            let _ = apply_run_at_startup(self.saved.run_at_startup);
        }
        self.status_message = Some(if report.recovered_from_backup {
            "Reloaded recovered settings from settings.ini.bak.".to_owned()
        } else {
            "Reloaded settings from disk.".to_owned()
        });
        self.sync_tray();
        cx.notify();
        true
    }

    pub fn revert_draft(&mut self, cx: &mut Context<Self>) {
        self.auto_apply_due = None;
        if self.saved.auto_apply_settings
            && let Some(backup) = self.session_backup.take()
            && backup != self.saved
        {
            self.draft = backup;
            self.apply_changes(cx);
            self.status_message = Some("Reverted session changes across all apps.".to_owned());
            return;
        }
        self.session_backup = None;
        self.draft = self.saved.clone();
        self.playground_engine.apply_config(&self.draft);
        self.status_message = Some("Reverted unsaved changes.".to_owned());
        self.sync_tray();
        cx.notify();
    }

    pub fn restore_defaults(&mut self, cx: &mut Context<Self>) {
        self.draft = AppConfig::default();
        self.playground_engine.apply_config(&self.draft);
        self.status_message =
            Some("Restored Shadhin defaults cleanly. Click Apply or OK to save.".to_owned());
        self.sync_tray();
        cx.notify();
    }

    pub fn queue_toast(&mut self, payload: ToastPayload) {
        self.toast_payload = Some(payload);
        self.toast_expires_at = Some(Instant::now() + Duration::from_millis(TOAST_DURATION_MS));
        self.toast_seq = self.toast_seq.wrapping_add(1);
    }

    pub fn set_layout_immediate(&mut self, layout: LayoutKind, cx: &mut Context<Self>) {
        let changed = self.draft.layout != layout || self.saved.layout != layout;
        self.draft.layout = layout;
        self.saved.layout = layout;
        self.playground_engine.set_layout(layout);
        self.last_live_mode_seq =
            publish_live_ime_status_full(self.bangla_mode, layout, self.draft.numeral_mode);
        if let Ok(rev) = save_config_dir_with_revision(&self.config_dir, &self.saved) {
            self.last_config_rev = Some(rev);
        }
        sync_platform_preferences(self.bangla_mode, self.last_live_mode_seq, &self.saved);
        if self.bangla_mode {
            sync_linux_im_bangla_active(layout);
        }
        if changed {
            self.queue_toast(ToastPayload::for_layout(layout));
        }
        self.sync_tray();
        cx.notify();
    }

    pub fn toggle_mode(&mut self, cx: &mut Context<Self>) {
        self.bangla_mode = !self.bangla_mode;
        let now_ms = current_unix_secs().saturating_mul(1_000);
        if !self.bangla_mode {
            // Respect explicit manual English switch so background watchdogs never fight the user.
            self.activation_machine.on_manual_user_switch(now_ms);
        } else {
            self.activation_machine.on_environment_change(now_ms);
        }
        let _ = self.playground_engine.set_bangla_mode(self.bangla_mode);
        self.last_live_mode_seq = publish_live_ime_status_full(
            self.bangla_mode,
            self.draft.layout,
            self.draft.numeral_mode,
        );
        sync_platform_preferences(self.bangla_mode, self.last_live_mode_seq, &self.saved);
        if self.bangla_mode {
            sync_linux_im_bangla_active(self.draft.layout);
        }
        self.queue_toast(ToastPayload::for_mode(self.bangla_mode, self.draft.layout));
        self.sync_tray();
        cx.notify();
    }

    pub fn toggle_numeral_mode(&mut self, cx: &mut Context<Self>) {
        let next = self.draft.numeral_mode.toggled();
        self.draft.numeral_mode = next;
        self.saved.numeral_mode = next;
        self.playground_engine.set_numeral_mode(next);
        self.last_live_mode_seq =
            publish_live_ime_status_full(self.bangla_mode, self.draft.layout, next);
        if let Ok(rev) = save_config_dir_with_revision(&self.config_dir, &self.saved) {
            self.last_config_rev = Some(rev);
        }
        sync_platform_preferences(self.bangla_mode, self.last_live_mode_seq, &self.saved);
        self.status_message = Some(match next {
            bangla_core::NumeralMode::Bengali => "Numeral Mode: ০-৯ (Bengali digits)".to_owned(),
            bangla_core::NumeralMode::Ascii => "Numeral Mode: 0-9 (English digits)".to_owned(),
        });
        self.queue_toast(ToastPayload::for_numeral(next));
        self.sync_tray();
        cx.notify();
    }

    pub fn apply_starter_preset(&mut self, preset: &'static str, cx: &mut Context<Self>) {
        match preset {
            "avro" => {
                self.draft.phonetic.smart_emoji_enabled = false;
                self.draft.phonetic.smart_english_passthrough = false;
                self.draft.phonetic.context_agreement_ranking = false;
                self.draft.phonetic.next_word_prediction = false;
            }
            "writer" => {
                self.draft.phonetic.smart_emoji_enabled = false;
                self.draft.phonetic.smart_english_passthrough = true;
                self.draft.phonetic.context_agreement_ranking = true;
                self.draft.phonetic.next_word_prediction = true;
                self.draft.fade_when_inactive = true;
            }
            _ => {
                self.draft.phonetic.smart_emoji_enabled = true;
                self.draft.phonetic.smart_english_passthrough = true;
                self.draft.phonetic.context_agreement_ranking = true;
                self.draft.phonetic.next_word_prediction = true;
                self.draft.phonetic.learn_roman_picks = true;
                self.draft.phonetic.learn_corrections = true;
            }
        }
        self.playground_engine.apply_config(&self.draft);
        self.status_message = Some(if self.saved.auto_apply_settings {
            format!("Applied `{preset}` starter preset — syncing live...")
        } else {
            format!("Applied `{preset}` starter preset — click Apply to save.")
        });
        cx.notify();
    }

    pub fn toggle_autocorrect_immediate(&mut self, cx: &mut Context<Self>) {
        let next = !self.draft.phonetic.auto_correct;
        self.draft.phonetic.auto_correct = next;
        self.saved.phonetic.auto_correct = next;
        self.playground_engine
            .set_phonetic_options(self.saved.phonetic);
        if let Ok(rev) = save_config_dir_with_revision(&self.config_dir, &self.saved) {
            self.last_config_rev = Some(rev);
        }
        sync_platform_preferences(self.bangla_mode, self.last_live_mode_seq, &self.saved);
        self.sync_tray();
        cx.notify();
    }

    pub fn clear_learned_history(&mut self, cx: &mut Context<Self>) {
        self.playground_engine.clear_learned_cache();
        let _ = std::fs::remove_file(self.config_dir.join(bangla_core::SMART_CACHE_FILENAME));
        self.draft.user_words.clear();
        self.saved.user_words.clear();
        if let Ok(rev) = save_config_dir_with_revision(&self.config_dir, &self.saved) {
            self.last_config_rev = Some(rev);
        }
        self.status_message = Some(
            "Cleared persistent learned word cache (learned_cache.bin), bigrams, and user words."
                .to_owned(),
        );
        cx.notify();
    }

    pub fn build_local_overlay_fst(
        &mut self,
        paths_spec: &str,
        min_consensus: usize,
        cx: &mut Context<Self>,
    ) {
        let paths: Vec<PathBuf> = paths_spec
            .split([',', ';', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .collect();
        if paths.is_empty() {
            self.status_message =
                Some("Enter one or more local .txt / .tsv wordlist paths first.".to_owned());
            cx.notify();
            return;
        }
        let path_refs: Vec<&std::path::Path> = paths.iter().map(PathBuf::as_path).collect();
        let out_fst = self.config_dir.join(USER_OVERLAY_FST_FILENAME);
        match compile_clean_wordlists_to_fst(&path_refs, &out_fst, 50, min_consensus) {
            Ok(stats) => {
                if let Err(err) = self.playground_engine.load_overlay_fst_path(&out_fst) {
                    self.status_message = Some(format!("Built overlay FST, load failed: {err}"));
                } else {
                    self.status_message = Some(format!(
                        "Loaded local overlay FST ({} clean words from {} lines) into {}.",
                        stats.written_words,
                        stats.scanned_lines,
                        out_fst.display()
                    ));
                }
            }
            Err(err) => {
                self.status_message = Some(format!("Failed building local overlay FST: {err}"));
            }
        }
        cx.notify();
    }

    pub fn clear_local_overlay_fst(&mut self, cx: &mut Context<Self>) {
        self.playground_engine.clear_overlay_fst();
        let _ = std::fs::remove_file(self.config_dir.join(USER_OVERLAY_FST_FILENAME));
        self.status_message = Some("Removed local user_dict.fst overlay dictionary.".to_owned());
        cx.notify();
    }

    pub fn refresh_voice_devices(&mut self, cx: &mut Context<Self>) {
        self.ensure_voice_devices_refresh(true);
        cx.notify();
    }

    pub fn set_emoji_skin_tone(&mut self, tone: SkinTone, cx: &mut Context<Self>) {
        self.emoji_prefs.skin_tone = tone;
        let _ = self.emoji_prefs.save();
        self.playground_engine.attach_cache_dir(&self.config_dir);
        cx.notify();
    }

    pub fn pick_emoji_from_picker(
        &mut self,
        glyph: &str,
        direct_insert: bool,
        cx: &mut Context<Self>,
    ) {
        let now = current_unix_secs();
        self.emoji_prefs.record_pick(glyph, now);
        let _ = self.emoji_prefs.save();
        self.playground_engine.record_emoji_pick(glyph);
        if self.draft.emoji_copy_fallback || !direct_insert {
            cx.write_to_clipboard(ClipboardItem::new_string(glyph.to_owned()));
        }
        if direct_insert && let Some(ipc) = self.voice_ipc.as_mut() {
            ipc.publish_one_shot_commit(glyph, 4000);
        }
        cx.notify();
    }

    fn stop_voice_listening_internal(&mut self, clear_hint: bool) {
        if let Some(mut cap) = self.voice_capture.take() {
            cap.stop();
        }
        if let Some(worker) = self.voice_worker.as_ref() {
            worker.stop_requested.store(true, Ordering::Release);
            let _ = worker.tx.try_send(VoiceWorkerCmd::FlushAndStop);
        } else if let Some(vp) = self.voice_pipeline.as_mut()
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
        if !self.voice_last_commit.is_empty() || self.voice_abstain_hint.is_some() {
            self.transcript_bubble_flash_until =
                Some(Instant::now() + Duration::from_millis(BUBBLE_FLASH_MS));
        } else {
            self.transcript_bubble_flash_until = None;
        }
        if clear_hint {
            self.voice_abstain_hint = None;
        }
    }

    pub fn toggle_voice_listening(&mut self, cx: &mut Context<Self>) {
        if self.voice_listening {
            self.pending_voice_start = false;
            self.stop_voice_listening_internal(false);
            self.sync_tray();
            cx.notify();
            return;
        }

        if self.pending_voice_start && self.voice_load_rx.is_some() {
            self.pending_voice_start = false;
            self.status_message = None;
            cx.notify();
            return;
        }

        if self.voice_worker.is_some() {
            self.voice_abstain_hint = Some("ভয়েস ইঞ্জিন বন্ধ হচ্ছে, এক মুহূর্ত অপেক্ষা করুন...".to_owned());
            cx.notify();
            return;
        }

        if self.voice_pipeline.is_none() {
            self.ensure_voice_pipeline_loading(true);
            self.sync_tray();
            cx.notify();
            return;
        }

        match AudioCaptureHandle::start(&self.draft.voice.mic_device) {
            Ok(mut cap) => {
                let sample_rate = cap.sample_rate();
                let direct_rx = cap.take_receiver();
                if let Some(mut vp) = self.voice_pipeline.take() {
                    vp.reset();
                    vp.apply_app_config(&self.draft);
                    let _ = vp.set_capture_sample_rate(sample_rate);
                    match VoiceWorkerHandle::spawn(vp, direct_rx) {
                        Ok(worker) => self.voice_worker = Some(worker),
                        Err(recovered) => self.voice_pipeline = Some(*recovered),
                    }
                }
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
    /// Returns any UI navigation commands requested by a focused IME adapter (`F8`/`F9`).
    pub fn pump_voice_tick(&mut self, cx: &mut Context<Self>) -> Vec<VoiceInboundCommand> {
        let mut changed = false;
        let mut ui_cmds = Vec::new();

        if let Some((seq, mode, layout, numeral)) = read_live_ime_status_full()
            && seq > self.last_live_mode_seq
        {
            self.last_live_mode_seq = seq;
            let mut mode_changed = false;
            let mut layout_changed = false;
            let mut numeral_changed = false;
            if self.bangla_mode != mode {
                self.bangla_mode = mode;
                let _ = self.playground_engine.set_bangla_mode(mode);
                mode_changed = true;
                changed = true;
            }
            if self.draft.layout != layout {
                self.draft.layout = layout;
                self.saved.layout = layout;
                self.playground_engine.set_layout(layout);
                layout_changed = true;
                changed = true;
            }
            if self.draft.numeral_mode != numeral {
                self.draft.numeral_mode = numeral;
                self.saved.numeral_mode = numeral;
                self.playground_engine.set_numeral_mode(numeral);
                numeral_changed = true;
                changed = true;
            }
            if mode_changed {
                self.queue_toast(ToastPayload::for_mode(mode, layout));
            } else if layout_changed {
                self.queue_toast(ToastPayload::for_layout(layout));
            } else if numeral_changed {
                self.queue_toast(ToastPayload::for_numeral(numeral));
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
            match cmd {
                VoiceInboundCommand::ToggleListening => {
                    self.toggle_voice_listening(cx);
                }
                VoiceInboundCommand::ToggleTopBar
                | VoiceInboundCommand::OpenLayoutViewer
                | VoiceInboundCommand::OpenEmojiPicker => {
                    ui_cmds.push(cmd);
                }
            }
        }

        if let Some(rx) = self.gpu_info_rx.as_ref() {
            match rx.try_recv() {
                Ok(info) => {
                    self.gpu_info = info;
                    self.gpu_info_rx = None;
                    changed = true;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.gpu_info_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        if let Some(rx) = self.voice_devices_rx.as_ref() {
            match rx.try_recv() {
                Ok(devs) => {
                    self.voice_devices = devs;
                    self.voice_devices_loaded = true;
                    self.voice_devices_rx = None;
                    changed = true;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.voice_devices_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        let mut start_after_load = false;
        if let Some(rx) = self.voice_load_rx.as_ref() {
            match rx.try_recv() {
                Ok(Ok(vp)) => {
                    self.voice_load_rx = None;
                    self.voice_pipeline = Some(vp);
                    self.voice_load_state = VoiceLoadState::Ready;
                    self.ensure_voice_model_statuses(true);
                    start_after_load = self.pending_voice_start;
                    self.pending_voice_start = false;
                    changed = true;
                }
                Ok(Err(err)) => {
                    self.voice_load_rx = None;
                    self.pending_voice_start = false;
                    self.voice_load_state = VoiceLoadState::Failed(err.clone());
                    self.voice_abstain_hint = Some(format!("ভয়েস ইঞ্জিন লোড ব্যর্থ: {err}"));
                    changed = true;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.voice_load_rx = None;
                    self.pending_voice_start = false;
                    self.voice_load_state =
                        VoiceLoadState::Failed("Voice loader stopped unexpectedly.".to_owned());
                    changed = true;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if start_after_load {
            self.toggle_voice_listening(cx);
        }

        if let Some(rx) = self.font_probe_rx.as_ref() {
            match rx.try_recv() {
                Ok(results) => {
                    self.font_probe_rx = None;
                    for (id, status) in results {
                        let slot = self.font_state_mut(id);
                        if matches!(slot, SylotiFontInstallState::Checking) {
                            *slot = if status.is_installed() {
                                SylotiFontInstallState::Installed
                            } else {
                                SylotiFontInstallState::Missing
                            };
                            changed = true;
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.font_probe_rx = None;
                    for slot in &mut self.font_states {
                        if matches!(slot, SylotiFontInstallState::Checking) {
                            *slot = SylotiFontInstallState::Missing;
                            changed = true;
                        }
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        if let Some(rx) = self.font_install_rx.as_ref() {
            match rx.try_recv() {
                Ok((ids, Ok(paths))) => {
                    self.font_install_rx = None;
                    for id in &ids {
                        *self.font_state_mut(*id) = SylotiFontInstallState::Installed;
                    }
                    self.linux_shaping_probe_started = false;
                    self.ensure_linux_shaping_probe();
                    self.status_message = Some(if paths.len() == 1 {
                        format!("Installed font ({}) — ready to use!", paths[0].display())
                    } else {
                        format!(
                            "Installed/repaired {} fonts from Shadhin OFL pack — ready to use!",
                            paths.len()
                        )
                    });
                    changed = true;
                }
                Ok((ids, Err(err))) => {
                    self.font_install_rx = None;
                    for id in &ids {
                        *self.font_state_mut(*id) = SylotiFontInstallState::Error(err.clone());
                    }
                    self.status_message = Some(format!("Font install failed: {err}"));
                    changed = true;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.font_install_rx = None;
                    for slot in &mut self.font_states {
                        if matches!(slot, SylotiFontInstallState::Installing) {
                            *slot = SylotiFontInstallState::Error(
                                "Install task stopped unexpectedly.".to_owned(),
                            );
                        }
                    }
                    changed = true;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        if let Some(rx) = self.linux_shaping_rx.as_ref() {
            match rx.try_recv() {
                Ok(rep) => {
                    self.linux_shaping_rx = None;
                    self.linux_shaping_report = Some(rep);
                    changed = true;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.linux_shaping_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }

        if let Some(rx) = self.voice_download_rx.as_ref() {
            let mut finished: Option<Result<String, String>> = None;
            let mut disconnected = false;
            loop {
                match rx.try_recv() {
                    Ok(VoiceDownloadMsg::Progress {
                        pack_id,
                        downloaded,
                        total,
                    }) => {
                        let started = self
                            .voice_download_progress
                            .as_ref()
                            .filter(|p| p.pack_id == pack_id)
                            .map_or_else(Instant::now, |p| p.started_at);
                        self.voice_download_progress = Some(VoiceDownloadProgress {
                            pack_id,
                            downloaded,
                            total,
                            started_at: started,
                        });
                        changed = true;
                    }
                    Ok(VoiceDownloadMsg::Done(res)) => {
                        finished = Some(res);
                        break;
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                }
            }
            if let Some(res) = finished {
                self.voice_download_active = None;
                self.voice_download_progress = None;
                self.voice_download_rx = None;
                match res {
                    Ok(msg) => {
                        self.status_message = Some(msg);
                        self.ensure_voice_model_statuses(true);
                        if self.voice_worker.is_none() {
                            self.voice_pipeline = None;
                            self.voice_load_state = VoiceLoadState::Unloaded;
                            self.ensure_voice_pipeline_loading(false);
                        }
                    }
                    Err(err) => {
                        self.status_message = Some(format!("Model download error: {err}"));
                    }
                }
                changed = true;
            } else if disconnected {
                self.voice_download_active = None;
                self.voice_download_progress = None;
                self.voice_download_rx = None;
                self.status_message =
                    Some("Model download interrupted before completion.".to_owned());
                changed = true;
            }
        }

        if let Some(mut mt) = self.mic_test.take() {
            if self.voice_rms > mt.peak_rms {
                mt.peak_rms = self.voice_rms;
            }
            if mt.started_at.elapsed() >= Duration::from_secs(3) {
                if mt.started_temp_capture && self.voice_listening {
                    self.stop_voice_listening_internal(false);
                }
                self.mic_test_verdict = Some(classify_mic_peak(mt.peak_rms).to_owned());
                changed = true;
            } else {
                self.mic_test = Some(mt);
                changed = true;
            }
        }

        let mut worker_events = Vec::new();
        let mut returned_pipeline = None;
        let mut worker_disconnected = false;
        if let Some(worker) = self.voice_worker.as_ref() {
            loop {
                match worker.rx.try_recv() {
                    Ok(VoiceWorkerOut::Events(evs)) => worker_events.extend(evs),
                    Ok(VoiceWorkerOut::Stopped(vp)) => {
                        returned_pipeline = Some(*vp);
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        worker_disconnected = true;
                        break;
                    }
                }
            }
        }
        if let Some(vp) = returned_pipeline {
            self.voice_worker = None;
            self.voice_pipeline = Some(vp);
            changed = true;
        } else if worker_disconnected {
            self.voice_worker = None;
            changed = true;
        }
        if !worker_events.is_empty() {
            self.dispatch_voice_events(worker_events);
            changed = true;
        }

        if self.voice_listening {
            self.ui_phase = (self.ui_phase + 0.014).rem_euclid(1.0);
            if let Some(cap) = self.voice_capture.as_ref()
                && cap.is_stopped()
            {
                let err_msg = cap
                    .last_error()
                    .unwrap_or_else(|| "মাইক্রোফোন স্ট্রিম বন্ধ হয়ে গেছে".to_owned());
                self.stop_voice_listening_internal(false);
                self.voice_abstain_hint = Some(format!("মাইক্রোফোন ত্রুটি: {err_msg}"));
                self.status_message = self.voice_abstain_hint.clone();
                self.sync_tray();
                changed = true;
            } else {
                let chunks = self
                    .voice_capture
                    .as_ref()
                    .map(AudioCaptureHandle::poll_chunks)
                    .unwrap_or_default();
                if !chunks.is_empty()
                    && let Some(worker) = self.voice_worker.as_ref()
                {
                    for ch in chunks {
                        let _ = worker.tx.try_send(VoiceWorkerCmd::AudioChunk(ch));
                    }
                }
                changed = true;
            }
        }

        let now = Instant::now();
        if self.saved.activation.auto_activate && now >= self.next_im_watchdog_at {
            let now_ms = current_unix_secs().saturating_mul(1_000);
            let in_cooldown = self.activation_machine.cooldown_remaining_ms(now_ms) > 0;
            let backoff_ms = self
                .activation_machine
                .backoff_ms_for_failure(self.im_watchdog_failures.saturating_add(1))
                .max(60_000);
            self.next_im_watchdog_at = now + Duration::from_millis(backoff_ms);
            if !in_cooldown {
                // Background health check NEVER forces `--activate` so manual OS switches win.
                ensure_linux_im_configured_async(false);
                self.im_watchdog_failures = self.im_watchdog_failures.saturating_add(1).min(8);
            }
        }

        if self.saved.auto_apply_settings && self.is_dirty() {
            match self.auto_apply_due {
                None => {
                    self.auto_apply_due = Some(now + Duration::from_millis(180));
                }
                Some(due) if now >= due => {
                    self.apply_changes(cx);
                }
                Some(_) => {}
            }
        } else if !self.is_dirty() {
            self.auto_apply_due = None;
        }

        if self
            .last_reload_check
            .is_none_or(|prev| now.duration_since(prev) >= Duration::from_millis(500))
        {
            self.last_reload_check = Some(now);
            let _ = self.reload_config_from_disk(false, cx);
        }

        if self.top_bar_pos_dirty && self.top_bar_pos_save_due.is_some_and(|due| now >= due) {
            self.top_bar_pos_dirty = false;
            self.top_bar_pos_save_due = None;
            if self.saved.remember_top_bar_pos
                && let Ok(rev) = save_config_dir_with_revision(&self.config_dir, &self.saved)
            {
                self.last_config_rev = Some(rev);
            }
        }

        if changed {
            cx.notify();
        }
        ui_cmds
    }

    /// Returns `true` when active animations, voice capture, toasts, or background jobs warrant
    /// a `30 ms` pump interval; otherwise the tray loop sleeps `200 ms` to stay near `0%` idle CPU.
    pub fn needs_fast_poll(&self) -> bool {
        self.voice_listening
            || self.auto_apply_due.is_some()
            || (self.saved.auto_apply_settings && self.is_dirty())
            || self.toast_window.is_some()
            || self.toast_expires_at.is_some()
            || self.transcript_bubble_window.is_some()
            || self.transcript_bubble_flash_until.is_some()
            || self.top_bar_pos_dirty
            || self.update_rx.is_some()
            || self.voice_load_rx.is_some()
            || self.voice_download_rx.is_some()
            || self.font_install_rx.is_some()
            || self.linux_shaping_rx.is_some()
            || self.font_probe_rx.is_some()
            || self.gpu_info_rx.is_some()
            || self.voice_devices_rx.is_some()
    }

    pub fn record_top_bar_position(&mut self, x: i32, y: i32) {
        if !self.draft.remember_top_bar_pos || (x < 0 && y < 0) {
            return;
        }
        if self.saved.top_bar_x == x && self.saved.top_bar_y == y {
            return;
        }
        self.draft.top_bar_x = x;
        self.draft.top_bar_y = y;
        self.saved.top_bar_x = x;
        self.saved.top_bar_y = y;
        self.top_bar_pos_dirty = true;
        self.top_bar_pos_save_due = Some(Instant::now() + Duration::from_millis(450));
    }

    /// Installs or repairs one or more fonts from Shadhin's `SIL OFL` pack per-user without admin.
    /// Copies from bundled `data/fonts/` offline first; falls back to pinned-SHA-256 HTTPS download
    /// strictly on explicit user trigger, refreshing OS font caches once per batch.
    pub fn install_fonts(&mut self, ids: Vec<FontId>, cx: &mut Context<Self>) {
        if ids.is_empty() || self.font_install_rx.is_some() {
            return;
        }
        for &id in &ids {
            *self.font_state_mut(id) = SylotiFontInstallState::Installing;
        }
        self.status_message = Some(if ids.len() == 1 {
            format!("Installing {}...", font_asset(ids[0]).display_name)
        } else {
            format!("Installing {} fonts from Shadhin OFL pack...", ids.len())
        });
        let (tx, rx) = mpsc::channel();
        self.font_install_rx = Some(rx);
        let thread_ids = ids.clone();
        if std::thread::Builder::new()
            .name("shadhin-font-install".to_owned())
            .spawn(move || {
                let res = (|| -> Result<Vec<PathBuf>, String> {
                    let mut installed = Vec::with_capacity(thread_ids.len());
                    for id in &thread_ids {
                        let asset = font_asset(*id);
                        if let Some(bundled) = find_bundled_font(asset) {
                            installed.push(stage_font_for_user(asset, &bundled)?);
                            continue;
                        }
                        let tmp = std::env::temp_dir().join(format!(
                            "shadhin-{}-{}",
                            std::process::id(),
                            asset.filename
                        ));
                        fetch_url_to_file(asset.url, &tmp, MAX_FONT_BYTES)
                            .map_err(|e| format!("{}: {e}", asset.display_name))?;
                        if let Err(err) = verify_file_sha256(&tmp, asset.sha256) {
                            let _ = std::fs::remove_file(&tmp);
                            return Err(format!(
                                "{} checksum verification failed: {err}",
                                asset.display_name
                            ));
                        }
                        let staged = stage_font_for_user(asset, &tmp);
                        let _ = std::fs::remove_file(&tmp);
                        installed.push(staged?);
                    }
                    finalize_font_batch(&installed)?;
                    Ok(installed)
                })();
                let _ = tx.send((thread_ids, res));
            })
            .is_err()
        {
            self.font_install_rx = None;
            for id in &ids {
                *self.font_state_mut(*id) = SylotiFontInstallState::Error(
                    "Unable to spawn font installer thread.".to_owned(),
                );
            }
        }
        cx.notify();
    }

    /// Starts an off-thread Linux shaping health check (`fc-match`, `fc-list`, v3 policy, Qt plugin).
    pub fn ensure_linux_shaping_probe(&mut self) {
        if !cfg!(all(unix, not(target_os = "macos")))
            || self.linux_shaping_probe_started
            || self.linux_shaping_rx.is_some()
        {
            return;
        }
        self.linux_shaping_probe_started = true;
        let cfg_dir = self.config_dir.clone();
        let (tx, rx) = mpsc::channel();
        self.linux_shaping_rx = Some(rx);
        if std::thread::Builder::new()
            .name("shadhin-linux-shaping-probe".to_owned())
            .spawn(move || {
                let rep = bangla_gui_support::doctor::ShadhinDoctorReport::collect(Some(&cfg_dir));
                let _ = tx.send(rep);
            })
            .is_err()
        {
            self.linux_shaping_rx = None;
        }
    }

    /// Convenience wrapper installing or repairing `Noto Sans Syloti Nagri`.
    pub fn install_syloti_font(&mut self, cx: &mut Context<Self>) {
        self.install_fonts(vec![FontId::SylotiNagri], cx);
    }

    /// Installs all missing fonts in `FONT_CATALOG` (or repairs all if none are missing).
    pub fn install_or_repair_all_fonts(&mut self, cx: &mut Context<Self>) {
        let missing = self.missing_font_ids();
        let targets = if missing.is_empty() {
            FONT_CATALOG.iter().map(|a| a.id).collect()
        } else {
            missing
        };
        self.install_fonts(targets, cx);
    }

    pub fn run_voice_self_eval(&mut self, cx: &mut Context<Self>) {
        let cfg = self
            .voice_pipeline
            .as_ref()
            .map(|vp| vp.config().clone())
            .unwrap_or_else(|| {
                bangla_voice::config::VoiceEngineConfig::from_core_options(&self.draft.voice)
            });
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

    pub fn simulate_voice_hypothesis(
        &mut self,
        raw_bn: &str,
        conf: f32,
        no_speech: f32,
        cx: &mut Context<Self>,
    ) {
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
        } else {
            self.ensure_voice_pipeline_loading(false);
            self.voice_abstain_hint =
                Some("ভয়েস মডেল লোড হচ্ছে, এক মুহূর্ত পরে আবার চেষ্টা করুন।".to_owned());
            cx.notify();
        }
    }

    /// Starts a 3-second peak-loudness mic check without saving or logging any audio.
    pub fn start_mic_test(&mut self, cx: &mut Context<Self>) {
        if self.mic_test.is_some() {
            return;
        }
        let started_temp = if !self.voice_listening {
            self.ensure_voice_pipeline_loading(true);
            true
        } else {
            false
        };
        self.mic_test_verdict = None;
        self.mic_test = Some(MicTestState {
            started_at: Instant::now(),
            peak_rms: self.voice_rms,
            started_temp_capture: started_temp,
        });
        cx.notify();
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
        self.voice_download_progress = Some(VoiceDownloadProgress {
            pack_id: pack_id.to_owned(),
            downloaded: 0,
            total: None,
            started_at: Instant::now(),
        });
        self.voice_download_rx = Some(rx);
        self.status_message = Some(format!("Downloading model pack `{pack_id}`…"));
        std::thread::spawn(move || {
            let tx_p = tx.clone();
            let mut on_prog = |done: u64, total: Option<u64>| {
                let _ = tx_p.send(VoiceDownloadMsg::Progress {
                    pack_id: pack_id.to_owned(),
                    downloaded: done,
                    total,
                });
            };
            let res = download_and_install_pack_with_progress(&models_dir, pack_id, &mut on_prog)
                .map(|dir| format!("Installed `{pack_id}` into {}", dir.display()))
                .map_err(|e| e.to_string());
            let _ = tx.send(VoiceDownloadMsg::Done(res));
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
        self.voice_download_progress = Some(VoiceDownloadProgress {
            pack_id: "full-setup".to_owned(),
            downloaded: 0,
            total: Some(86 * 1024 * 1024),
            started_at: Instant::now(),
        });
        self.voice_download_rx = Some(rx);
        self.status_message = Some("Setting up offline voice models…".to_owned());
        std::thread::spawn(move || {
            let tx_p = tx.clone();
            let mut on_prog = |pack: &str, done: u64, total: Option<u64>| {
                let _ = tx_p.send(VoiceDownloadMsg::Progress {
                    pack_id: pack.to_owned(),
                    downloaded: done,
                    total,
                });
            };
            let res = setup_offline_voice_with_progress(&models_dir, &mut on_prog)
                .map(|rep| format!("Voice Engine Ready ({})", rep.asr_dir.display()))
                .map_err(|e| e.to_string());
            let _ = tx.send(VoiceDownloadMsg::Done(res));
        });
        cx.notify();
    }

    fn dispatch_voice_events(&mut self, events: Vec<VoicePipelineEvent>) {
        let mut stop_after = false;
        let last_preedit_idx = events
            .iter()
            .rposition(|e| matches!(e, VoicePipelineEvent::Preedit { .. }));
        for (idx, ev) in events.iter().enumerate() {
            match ev {
                VoicePipelineEvent::Energy { rms, .. } => {
                    self.voice_rms = *rms;
                }
                VoicePipelineEvent::ListeningStarted => {
                    self.voice_abstain_hint = None;
                }
                VoicePipelineEvent::Preedit { text, confidence } => {
                    self.voice_partial = text.clone();
                    self.voice_abstain_hint = None;
                    let superseded = Some(idx) != last_preedit_idx
                        || events[idx + 1..].iter().any(|later| {
                            matches!(
                                later,
                                VoicePipelineEvent::Commit { .. }
                                    | VoicePipelineEvent::Abstained { .. }
                            )
                        });
                    if superseded {
                        continue;
                    }
                    if let Some(ipc) = self.voice_ipc.as_mut() {
                        ipc.publish(
                            VoiceIpcOp::Preedit,
                            0,
                            text,
                            (*confidence * 10_000.0) as u16,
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
                    self.transcript_bubble_flash_until =
                        Some(Instant::now() + Duration::from_millis(BUBBLE_FLASH_MS));
                    if let Some(ipc) = self.voice_ipc.as_mut() {
                        ipc.publish(
                            VoiceIpcOp::Commit,
                            *utterance_id,
                            text,
                            (*confidence * 10_000.0) as u16,
                        );
                    }
                }
                VoicePipelineEvent::Abstained { message_bn, .. } => {
                    self.voice_partial.clear();
                    self.voice_abstain_hint = Some(message_bn.clone());
                    self.transcript_bubble_flash_until =
                        Some(Instant::now() + Duration::from_millis(BUBBLE_FLASH_MS));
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
                    VoiceCommand::DeletePrevWord => {
                        if let Some(ipc) = self.voice_ipc.as_mut() {
                            ipc.publish(VoiceIpcOp::DeletePrevWord, 0, "", 10_000);
                        }
                        self.status_message = Some("Spoken command: আগের শব্দ মুছুন।".to_owned());
                    }
                    VoiceCommand::DeleteLine => {
                        if let Some(ipc) = self.voice_ipc.as_mut() {
                            ipc.publish(VoiceIpcOp::DeleteLine, 0, "", 10_000);
                        }
                        self.status_message = Some("Spoken command: বর্তমান লাইন মুছুন।".to_owned());
                    }
                    VoiceCommand::StopListening => {
                        stop_after = true;
                    }
                },
                VoicePipelineEvent::ShortNoiseIgnored { .. } => {}
            }
        }
        if stop_after {
            self.stop_voice_listening_internal(false);
            self.sync_tray();
        }
    }
}

/// Classifies 3-second microphone peak RMS into plain actionable guidance.
pub fn classify_mic_peak(peak_rms: f32) -> &'static str {
    if !peak_rms.is_finite() || peak_rms < 0.02 {
        "Too Quiet — move closer to the mic or raise input boost."
    } else if peak_rms > 0.65 {
        "Clipping / Too Loud — lower microphone gain slightly."
    } else {
        "Optimal — microphone level looks great for Bengali voice typing."
    }
}

/// Closes any floating tooltip window owned by [`TopBarWindow`] cleanly.
pub fn dismiss_top_bar_tooltip(state: &Entity<AppState>, cx: &mut App) {
    let tip = state.update(cx, |st, _| st.top_bar_tooltip_window.take());
    if let Some(handle) = tip {
        let _ = handle.update(cx, |_, win, _| win.remove_window());
    }
}

/// Syncs sandboxed platform preference stores where native OS IMEs look for instant updates.
pub fn sync_platform_preferences(bangla_mode: bool, live_seq: u64, cfg: &AppConfig) {
    #[cfg(target_os = "macos")]
    {
        use std::sync::OnceLock;
        static MACOS_DEFAULTS_TX: OnceLock<mpsc::Sender<(bool, u8, u64, String)>> = OnceLock::new();
        let tx = MACOS_DEFAULTS_TX.get_or_init(|| {
            let (tx, rx) = mpsc::channel::<(bool, u8, u64, String)>();
            std::thread::Builder::new()
                .name("shadhin-macos-defaults".to_owned())
                .spawn(move || {
                    while let Ok((mut mode, mut layout_num, mut seq, mut ini)) = rx.recv() {
                        while let Ok(newer) = rx.try_recv() {
                            (mode, layout_num, seq, ini) = newer;
                        }
                        let mode_arg = if mode { "YES" } else { "NO" };
                        let layout_arg = layout_num.to_string();
                        let seq_arg = seq.to_string();
                        let _ = std::process::Command::new("defaults")
                            .args([
                                "write",
                                "dev.shadhin.inputmethod.Shadhin",
                                "ShadhinConfigINI",
                                "-string",
                                &ini,
                            ])
                            .status();
                        let _ = std::process::Command::new("defaults")
                            .args([
                                "write",
                                "dev.shadhin.inputmethod.Shadhin",
                                "ShadhinLiveMode",
                                "-bool",
                                mode_arg,
                            ])
                            .status();
                        let _ = std::process::Command::new("defaults")
                            .args([
                                "write",
                                "dev.shadhin.inputmethod.Shadhin",
                                "ShadhinLiveLayout",
                                "-int",
                                &layout_arg,
                            ])
                            .status();
                        let _ = std::process::Command::new("defaults")
                            .args([
                                "write",
                                "dev.shadhin.inputmethod.Shadhin",
                                "ShadhinLiveSeq",
                                "-int",
                                &seq_arg,
                            ])
                            .status();
                    }
                })
                .ok();
            tx
        });
        let _ = tx.send((bangla_mode, cfg.layout as u8, live_seq, cfg.to_ini()));
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (bangla_mode, live_seq, cfg);
}

fn load_dict_with_overlay(config_dir: &std::path::Path) -> Arc<Dict> {
    let mut base_dict = Dict::embedded();
    let overlay_path = config_dir.join(USER_OVERLAY_FST_FILENAME);
    if overlay_path.is_file()
        && let Ok(with_overlay) = base_dict.with_overlay_path(&overlay_path)
    {
        base_dict = with_overlay;
    }
    Arc::new(base_dict)
}

#[cfg(target_os = "linux")]
static IM_WATCHDOG_RUNNING: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "linux")]
fn find_linux_enable_input_helper() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("shadhin-enable-input"));
    }
    if let Some(appdir) = std::env::var_os("APPDIR").filter(|v| !v.is_empty()) {
        candidates.push(PathBuf::from(appdir).join("usr/bin/shadhin-enable-input"));
    }
    if let Some(bin_home) = std::env::var_os("XDG_BIN_HOME").filter(|v| !v.is_empty()) {
        candidates.push(PathBuf::from(bin_home).join("shadhin-enable-input"));
    }
    if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        candidates.push(PathBuf::from(home).join(".local/bin/shadhin-enable-input"));
    }
    for sys in [
        "/usr/bin/shadhin-enable-input",
        "/usr/local/bin/shadhin-enable-input",
        "/run/current-system/sw/bin/shadhin-enable-input",
    ] {
        candidates.push(PathBuf::from(sys));
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            candidates.push(dir.join("shadhin-enable-input"));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Non-blocking Linux IM registration health check so desktop updates or resets never leave
/// Fcitx5/IBus without `shadhin` registered. Skips execution inside Flatpak/Snap sandboxes and
/// never panics or blocks the UI thread.
pub fn ensure_linux_im_configured_async(activate_now: bool) {
    #[cfg(target_os = "linux")]
    {
        if cfg!(test) {
            return;
        }
        if std::env::var_os("FLATPAK_ID").is_some_and(|v| !v.is_empty())
            || std::path::Path::new("/.flatpak-info").is_file()
            || std::env::var_os("SNAP").is_some_and(|v| !v.is_empty())
        {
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
            if let Some(helper) = find_linux_enable_input_helper() {
                let mut cmd = std::process::Command::new(helper);
                cmd.arg("--ensure-only");
                if activate_now {
                    cmd.arg("--activate");
                }
                let _ = cmd.status();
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
    {
        if std::env::var_os("FLATPAK_ID").is_some_and(|v| !v.is_empty())
            || std::path::Path::new("/.flatpak-info").is_file()
            || std::env::var_os("SNAP").is_some_and(|v| !v.is_empty())
        {
            return;
        }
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
                .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("boolean true"))
                || Command::new("fcitx5-remote")
                    .output()
                    .is_ok_and(|o| o.status.success());

            if fcitx_active {
                let gdbus_ok = Command::new("gdbus")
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
                    .status()
                    .is_ok_and(|s| s.success());
                if gdbus_ok {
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
                } else {
                    let _ = Command::new("fcitx5-remote")
                        .args(["-s", "shadhin"])
                        .status();
                    let _ = Command::new("fcitx5-remote").arg("-o").status();
                }
                ensure_linux_im_configured_async(false);
                return;
            }

            let engine_name = match layout {
                LayoutKind::Phonetic => "shadhin-phonetic",
                LayoutKind::SylhetiPhonetic => "shadhin-sylheti",
                LayoutKind::Probhat => "shadhin-probhat",
                LayoutKind::Jatiya => "shadhin-jatiya",
                _ => "shadhin-phonetic",
            };
            let ibus_active = Command::new("pgrep")
                .args(["-x", "ibus-daemon"])
                .status()
                .is_ok_and(|s| s.success())
                || Command::new("ibus").arg("address").output().is_ok_and(|o| {
                    o.status.success() && {
                        let s = String::from_utf8_lossy(&o.stdout);
                        let t = s.trim();
                        !t.is_empty() && !t.eq_ignore_ascii_case("(null)")
                    }
                });
            if ibus_active {
                let _ = Command::new("ibus").args(["engine", engine_name]).status();
            }
        });
    }
    #[cfg(not(target_os = "linux"))]
    let _ = layout;
}

/// Opens or activates the main Settings window cleanly.
pub fn open_or_focus_settings(state: &Entity<AppState>, tab: Option<SettingsTab>, cx: &mut App) {
    sync_macos_activation_policy(true, cx);
    state.update(cx, |st, cx| {
        st.begin_settings_session();
        st.ensure_shader_surface();
        st.ensure_gpu_info_probe();
        st.ensure_syloti_font_probe();
        st.ensure_linux_shaping_probe();
        if let Some(t) = tab {
            st.active_tab = t;
        }
        if st.active_tab == SettingsTab::Voice {
            st.on_voice_tab_opened();
        }
        cx.notify();
    });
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

/// Hides and closes the Floating Shadhin Top Bar window cleanly without toggling it back open.
pub fn hide_top_bar_window(state: &Entity<AppState>, cx: &mut App) {
    let (existing, tip) = state.update(cx, |st, _| {
        (st.top_bar_window.take(), st.top_bar_tooltip_window.take())
    });
    if let Some(tip_handle) = tip {
        let _ = tip_handle.update(cx, |_, win, _| win.remove_window());
    }
    if let Some(handle) = existing {
        let _ = handle.update(cx, |_, win, _| win.remove_window());
    }
    state.update(cx, |st, cx| {
        st.top_bar_window = None;
        st.top_bar_visible = false;
        st.sync_tray();
        cx.notify();
    });
}

/// Opens, shows, or hides the semi-transparent Floating Shadhin Top Bar window cleanly.
pub fn toggle_top_bar_window(state: &Entity<AppState>, show_only: bool, cx: &mut App) {
    let existing = state.read(cx).top_bar_window;
    if let Some(handle) = existing {
        let is_open = handle
            .update(cx, |_, window, _| {
                if show_only {
                    window.activate_window();
                }
            })
            .is_ok();
        if is_open {
            if !show_only {
                hide_top_bar_window(state, cx);
            }
            return;
        }
    }

    state.update(cx, |st, _| st.ensure_shader_surface());
    let (always_on_top, x, y) = {
        let st = state.read(cx);
        (
            st.draft.always_on_top,
            st.draft.top_bar_x,
            st.draft.top_bar_y,
        )
    };
    let tb_size = size(
        px(crate::top_bar::TOP_BAR_WIDTH_PX),
        px(crate::top_bar::TOP_BAR_HEIGHT_PX),
    );
    let bounds = if x >= 0 && y >= 0 {
        Bounds::new(gpui::point(px(x as f32), px(y as f32)), tb_size)
    } else {
        Bounds::new(gpui::point(px(280.), px(14.)), tb_size)
    };

    let state_clone = state.clone();
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        // Use WindowKind::Normal on Linux so X11/Wayland WMs never attach `WM_TRANSIENT_FOR` to
        // `SettingsWindow`, and combine with distinct `OVERLAY_APP_ID` + EWMH `SKIP_TASKBAR` /
        // `UTILITY` hints so TopBar never lights up the Dock icon or groups with Settings.
        kind: if cfg!(target_os = "linux") {
            WindowKind::Normal
        } else if always_on_top {
            WindowKind::PopUp
        } else {
            WindowKind::Normal
        },
        app_id: Some(OVERLAY_APP_ID.to_owned()),
        icon: shadhin_window_icon_64(),
        titlebar: None,
        focus: false,
        show: true,
        is_movable: true,
        is_resizable: false,
        window_decorations: Some(WindowDecorations::Client),
        window_background: gpui::WindowBackgroundAppearance::Transparent,
        ..Default::default()
    };
    if let Ok(handle) = cx.open_window(opts, |window, cx| {
        configure_floating_utility_window(window, always_on_top);
        cx.new(|cx| TopBarWindow::new(state_clone.clone(), window, cx))
    }) {
        state.update(cx, |st, cx| {
            st.top_bar_window = Some(handle);
            st.top_bar_visible = true;
            st.sync_tray();
            cx.notify();
        });
    }
}

/// Toggles the Top Bar's Virtual Keypad (Click-to-Type Pad): opens with `Pad ON` when inactive,
/// or disables `avro_mouse_mode` and closes the window cleanly when already active.
pub fn toggle_virtual_keypad(state: &Entity<AppState>, cx: &mut App) {
    let (existing, pad_on) = {
        let st = state.read(cx);
        (st.layout_viewer_window, st.avro_mouse_mode)
    };
    if let Some(handle) = existing {
        let is_open = handle.update(cx, |_, _, _| {}).is_ok();
        if is_open && pad_on {
            let _ = handle.update(cx, |_, win, _| win.remove_window());
            state.update(cx, |st, cx| {
                st.layout_viewer_window = None;
                st.avro_mouse_mode = false;
                cx.notify();
            });
            return;
        }
        if !is_open {
            state.update(cx, |st, cx| {
                st.layout_viewer_window = None;
                st.avro_mouse_mode = false;
                cx.notify();
            });
        }
    }
    open_layout_viewer(state, true, cx);
}

/// Clears `avro_mouse_mode` if the user closed the Layout Viewer window via the OS close button.
pub fn sync_layout_viewer_closed_state(state: &Entity<AppState>, cx: &mut App) {
    let existing = state.read(cx).layout_viewer_window;
    if let Some(handle) = existing
        && handle.update(cx, |_, _, _| {}).is_err()
    {
        state.update(cx, |st, cx| {
            st.layout_viewer_window = None;
            st.avro_mouse_mode = false;
            cx.notify();
        });
    }
}

/// Opens or brings to front the `wgpu`-accelerated Interactive Keyboard Layout Viewer / Click-to-Type Pad.
pub fn open_layout_viewer(state: &Entity<AppState>, avro_mouse: bool, cx: &mut App) {
    sync_macos_activation_policy(true, cx);
    state.update(cx, |st, cx| {
        st.begin_settings_session();
        st.ensure_shader_surface();
        st.ensure_syloti_font_probe();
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
        window_bounds: Some(WindowBounds::centered(size(px(960.), px(680.)), cx)),
        window_min_size: Some(size(px(520.), px(380.))),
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

/// Opens or focuses the searchable bilingual (English + Bengali + Banglish) Emoji Picker popup.
pub fn open_emoji_picker(state: &Entity<AppState>, cx: &mut App) {
    let existing = state.read(cx).emoji_picker_window;
    if let Some(handle) = existing
        && handle
            .update(cx, |picker, window, cx| {
                window.activate_window();
                picker.focus_search(window, cx);
            })
            .is_ok()
    {
        return;
    }

    state.update(cx, |st, _| {
        st.emoji_prefs.reload_if_changed();
    });
    let state_clone = state.clone();
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::centered(size(px(388.), px(444.)), cx)),
        kind: if cfg!(target_os = "windows") {
            WindowKind::PopUp
        } else if cfg!(target_os = "macos") {
            WindowKind::Floating
        } else {
            WindowKind::Normal
        },
        app_id: Some(OVERLAY_APP_ID.to_owned()),
        icon: shadhin_window_icon_64(),
        titlebar: None,
        focus: true,
        show: true,
        is_movable: true,
        is_resizable: false,
        window_decorations: Some(WindowDecorations::Client),
        ..Default::default()
    };
    if let Ok(handle) = cx.open_window(opts, |window, cx| {
        configure_floating_utility_window(window, true);
        cx.new(|cx| EmojiPickerWindow::new(state_clone.clone(), window, cx))
    }) {
        state.update(cx, |st, _| st.emoji_picker_window = Some(handle));
    }
}

/// Opens or focuses the compact floating `About Shadhin` popup dialog (with logo, tabs, GPU info).
pub fn open_about_dialog(state: &Entity<AppState>, cx: &mut App) {
    state.update(cx, |st, _| {
        st.ensure_gpu_info_probe();
    });
    let existing = state.read(cx).about_window;
    if let Some(handle) = existing
        && handle
            .update(cx, |dialog, window, cx| {
                window.activate_window();
                dialog.focus_dialog(window, cx);
            })
            .is_ok()
    {
        return;
    }

    let state_clone = state.clone();
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::centered(size(px(520.), px(410.)), cx)),
        kind: if cfg!(target_os = "windows") {
            WindowKind::PopUp
        } else if cfg!(target_os = "macos") {
            WindowKind::Floating
        } else {
            WindowKind::Normal
        },
        app_id: Some(OVERLAY_APP_ID.to_owned()),
        icon: shadhin_window_icon_64(),
        titlebar: None,
        focus: true,
        show: true,
        is_movable: true,
        is_resizable: false,
        window_decorations: Some(WindowDecorations::Client),
        ..Default::default()
    };
    if let Ok(handle) = cx.open_window(opts, |window, cx| {
        configure_floating_utility_window(window, true);
        cx.new(|cx| AboutWindow::new(state_clone.clone(), window, cx))
    }) {
        state.update(cx, |st, _| st.about_window = Some(handle));
    }
}

/// Dispatches tray click & context-menu actions smoothly inside GPUI `App`.
pub fn handle_tray_actions(state: &Entity<AppState>, actions: Vec<TrayAction>, cx: &mut App) {
    for action in actions {
        match action {
            TrayAction::ToggleBanglaMode => state.update(cx, |st, cx| st.toggle_mode(cx)),
            TrayAction::ToggleNumeralMode => state.update(cx, |st, cx| st.toggle_numeral_mode(cx)),
            TrayAction::ToggleVoiceDictation => {
                state.update(cx, |st, cx| st.toggle_voice_listening(cx));
            }
            TrayAction::SelectLayout(l) => {
                state.update(cx, |st, cx| st.set_layout_immediate(l, cx))
            }
            TrayAction::OpenLayoutViewer => open_layout_viewer(state, false, cx),
            TrayAction::OpenAvroMouse => open_layout_viewer(state, true, cx),
            TrayAction::OpenEmojiPicker => open_emoji_picker(state, cx),
            TrayAction::ToggleAutoCorrect => {
                state.update(cx, |st, cx| st.toggle_autocorrect_immediate(cx))
            }
            TrayAction::OpenAutoCorrectTab | TrayAction::OpenUserDictTab => {
                open_or_focus_settings(state, Some(SettingsTab::AutoCorrect), cx);
            }
            TrayAction::OpenOutputConverterTab => {
                open_or_focus_settings(state, Some(SettingsTab::GlobalOutput), cx);
            }
            TrayAction::OpenAboutTab => open_about_dialog(state, cx),
            TrayAction::OpenVoiceTab => {
                open_or_focus_settings(state, Some(SettingsTab::Voice), cx);
            }
            TrayAction::ToggleTopBar => toggle_top_bar_window(state, false, cx),
            TrayAction::ReloadSettings => {
                state.update(cx, |st, cx| {
                    let _ = st.reload_config_from_disk(true, cx);
                });
            }
            TrayAction::OpenSettings => open_or_focus_settings(state, None, cx),
            TrayAction::CheckForUpdates => {
                let already_actionable = matches!(
                    state.read(cx).update_state,
                    UpdateState::Available(_) | UpdateState::ReadyToRestart { .. }
                );
                state.update(cx, |st, cx| {
                    st.update_banner_dismissed = false;
                    if !already_actionable {
                        st.check_for_updates(true, cx);
                    } else {
                        cx.notify();
                    }
                });
                open_or_focus_settings(state, Some(SettingsTab::Updates), cx);
            }
            TrayAction::ExitApp => cx.quit(),
        }
    }
}

#[cfg(test)]
mod startup_tests {
    use super::*;

    #[test]
    fn bootstrap_defers_heavy_subsystems_until_needed() {
        let dir = std::env::temp_dir().join(format!("shadhin-lazy-test-{}", std::process::id()));
        let cfg = AppConfig::default();
        let mut st = AppState::bootstrap(dir, cfg);
        assert!(st.voice_pipeline.is_none());
        assert_eq!(st.voice_load_state, VoiceLoadState::Unloaded);
        assert!(!st.pending_voice_start);
        assert!(st.voice_devices.is_empty());
        assert!(!st.voice_devices_loaded);
        assert!(st.shader_surface.is_none());
        assert!(!st.shader_compile_attempted);
        assert_eq!(st.gpu_info.backend, "Pending");
        assert!(!st.gpu_probe_started);
        assert_eq!(
            st.font_state(FontId::BengaliSansRegular),
            &SylotiFontInstallState::Checking
        );
        assert_eq!(
            st.font_state(FontId::Kalpurush),
            &SylotiFontInstallState::Checking
        );
        assert_eq!(
            st.font_state(FontId::SylotiNagri),
            &SylotiFontInstallState::Checking
        );
        assert!(!st.syloti_font_probe_started);
        assert!(!st.needs_fast_poll());

        st.top_bar_pos_dirty = true;
        assert!(st.needs_fast_poll());

        st.top_bar_pos_dirty = false;
        assert!(!st.needs_fast_poll());
        st.draft.phonetic.auto_correct = !st.saved.phonetic.auto_correct;
        assert!(st.is_dirty());
        assert!(st.needs_fast_poll());
    }
}

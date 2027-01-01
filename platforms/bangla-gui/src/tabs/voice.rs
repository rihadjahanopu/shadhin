use bangla_core::{HotkeyBinding, VoiceStrictness};
use bangla_voice::commands::SPOKEN_COMMANDS_HELP;
use bangla_voice::config::default_models_dir;
use bangla_voice::models::ModelPackStatus;
use gpui::{AnyElement, Entity, SharedString, Window, div, prelude::*, px};

use crate::app_state::{AppState, VoiceLoadState};
use crate::text_field::{TextField, render_text_field};
use crate::ui_widgets::{
    action_button, info_banner, numeric_stepper, pill_chip, radio_row, section_card, toggle_row,
};
use bangla_gui_support::theme::ThemePalette;

/// Renders the Offline Bengali Voice Typing (`99% Safe Abstain`) settings & live monitor tab.
pub fn render_voice_tab(
    state: &Entity<AppState>,
    voice_test_input: &Entity<TextField>,
    palette: &ThemePalette,
    window: &Window,
    cx: &gpui::App,
) -> AnyElement {
    let st = state.read(cx);
    let voice = &st.draft.voice;
    let ui_font: SharedString = st.draft.ui_font.clone().into();
    let listening = st.voice_listening;
    let rms = st.voice_rms;
    let partial = st.voice_partial.clone();
    let last_commit = st.voice_last_commit.clone();
    let abstain_hint = st.voice_abstain_hint.clone();
    let eval_summary = st.voice_eval_summary.clone();
    let download_active = st.voice_download_active.clone();
    let download_progress = st.voice_download_progress.clone();
    let mic_testing = st.mic_test.is_some();
    let mic_test_verdict = st.mic_test_verdict.clone();
    let devices = st.voice_devices.clone();

    let models_dir = st
        .voice_pipeline
        .as_ref()
        .map(|vp| vp.config().models_dir.clone())
        .unwrap_or_else(default_models_dir);
    let statuses = st.voice_model_statuses.clone();
    let voice_load_state = st.voice_load_state.clone();
    let stats = st
        .voice_pipeline
        .as_ref()
        .map(|vp| vp.stats.clone())
        .unwrap_or_default();

    let runtime_banner = {
        let mut msg = match &voice_load_state {
            VoiceLoadState::Unloaded => {
                "Neural Runtime: Pure-Rust pure_nn (lazy — loads on demand when Voice starts)"
                    .to_owned()
            }
            VoiceLoadState::Loading => {
                "Neural Runtime: Loading pure_nn offline voice models in background...".to_owned()
            }
            VoiceLoadState::Failed(err) => {
                format!("Neural Runtime: Failed to load voice models ({err})")
            }
            VoiceLoadState::Ready => format!(
                "Neural Runtime: Pure-Rust pure_nn (0 external binaries) | Engine: {}",
                stats.runtime_note
            ),
        };
        if voice_load_state == VoiceLoadState::Ready && !stats.runtime_ready {
            msg.push_str(&format!(
                " | Models Dir: `{}` — click '1-Click Offline Voice Setup (~86 MB)' below.",
                models_dir.display()
            ));
        }
        if let Some(ref derr) = stats.last_decode_error {
            msg.push_str(&format!(" | Last Decode Err: {derr}"));
        }
        info_banner(
            msg,
            matches!(voice_load_state, VoiceLoadState::Failed(_))
                || (voice_load_state == VoiceLoadState::Ready && !stats.runtime_ready),
            palette,
        )
    };

    let live_card = build_live_control_card(
        state,
        voice,
        listening,
        mic_testing,
        mic_test_verdict.as_deref(),
        rms,
        &devices,
        &partial,
        &last_commit,
        abstain_hint.as_deref(),
        &stats,
        &ui_font,
        palette,
    );
    let whisper_installed = statuses
        .iter()
        .any(|p| p.id == "whisper-turbo-bn-q5" && p.installed);
    let guard_card = build_guard_policy_card(state, voice, whisper_installed, palette);
    let models_card = build_model_packs_card(
        state,
        &voice.active_model_pack,
        download_active.as_deref(),
        download_progress.as_ref(),
        &statuses,
        palette,
    );
    let eval_card = build_eval_playground_card(
        state,
        voice_test_input,
        eval_summary.as_deref(),
        &last_commit,
        abstain_hint.as_deref(),
        &ui_font,
        palette,
        window,
        cx,
    );
    let commands_card = build_spoken_commands_card(&ui_font, palette);

    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap_4()
        .child(runtime_banner)
        .child(live_card)
        .child(guard_card)
        .child(models_card)
        .child(eval_card)
        .child(commands_card)
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn build_live_control_card(
    state: &Entity<AppState>,
    voice: &bangla_core::VoiceOptions,
    listening: bool,
    mic_testing: bool,
    mic_test_verdict: Option<&str>,
    rms: f32,
    devices: &[String],
    partial: &str,
    last_commit: &str,
    abstain_hint: Option<&str>,
    stats: &bangla_voice::pipeline::VoiceStats,
    ui_font: &SharedString,
    palette: &ThemePalette,
) -> gpui::Div {
    let meter_pct = (rms * 420.0).clamp(0.0, 100.0);
    let mut mic_chips = div().flex().flex_wrap().gap_1p5().pt_1();

    let st_def = state.clone();
    mic_chips = mic_chips.child(pill_chip(
        "voice-mic-default",
        "System Default Mic",
        voice.mic_device.is_empty(),
        palette,
        move |_, _, cx| {
            st_def.update(cx, |s, cx| {
                s.draft.voice.mic_device.clear();
                cx.notify();
            });
        },
    ));

    for (idx, dev) in devices.iter().enumerate() {
        let active = voice.mic_device == *dev;
        let dev_clone = dev.clone();
        let st_dev = state.clone();
        mic_chips = mic_chips.child(pill_chip(
            format!("voice-mic-{idx}"),
            dev.clone(),
            active,
            palette,
            move |_, _, cx| {
                st_dev.update(cx, |s, cx| {
                    s.draft.voice.mic_device = dev_clone.clone();
                    cx.notify();
                });
            },
        ));
    }

    let st_toggle = state.clone();
    let st_refresh = state.clone();
    let st_mic_test = state.clone();
    let st_enable = state.clone();

    let live_text = if !partial.is_empty() {
        format!("Live Partial: {partial}")
    } else if let Some(hint) = abstain_hint {
        format!("Safe Abstain (0 chars typed): {hint}")
    } else if !last_commit.is_empty() {
        format!("Last Verified Commit: {last_commit}")
    } else {
        "Ready — press F7 (or Start Mic) and speak clearly in Bengali.".to_owned()
    };

    section_card(
        "Live Bengali Voice Dictation",
        Some(
            "100% Local • Zero Audio Stored — offline capture with adaptive denoising & safe IPC.",
        ),
        palette,
    )
    .child(toggle_row(
        "voice-engine-enabled",
        "Enable Offline Bengali Voice Typing Engine",
        "Allows F7 / Ctrl+Alt+V or Floating Top Bar mic button to dictate into any focused window.",
        voice.enabled,
        palette,
        move |_, _, cx| {
            st_enable.update(cx, |s, cx| {
                s.draft.voice.enabled = !s.draft.voice.enabled;
                if !s.draft.voice.enabled && s.voice_listening {
                    s.toggle_voice_listening(cx);
                } else {
                    cx.notify();
                }
            });
        },
    ))
    .child(
        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .p_2p5()
            .rounded_md()
            .bg(palette.bg_elevated)
            .border_1()
            .border_color(if listening {
                palette.success
            } else {
                palette.border
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(action_button(
                        "voice-listen-btn",
                        if listening {
                            "Stop Mic Listening"
                        } else {
                            "Start Mic Listening"
                        },
                        listening,
                        palette,
                        move |_, _, cx| st_toggle.update(cx, |s, cx| s.toggle_voice_listening(cx)),
                    ))
                    .child(action_button(
                        "voice-refresh-mics",
                        "Refresh Mics",
                        false,
                        palette,
                        move |_, _, cx| st_refresh.update(cx, |s, cx| s.refresh_voice_devices(cx)),
                    ))
                    .child(action_button(
                        "voice-test-mic",
                        if mic_testing {
                            "Testing (3s)…"
                        } else {
                            "Test My Mic (3s)"
                        },
                        false,
                        palette,
                        move |_, _, cx| st_mic_test.update(cx, |s, cx| s.start_mic_test(cx)),
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .flex_1()
                    .min_w(px(180.))
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_secondary)
                            .child(format!("Level {:.0}%", meter_pct)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h(px(8.))
                            .rounded_full()
                            .bg(palette.bg_input)
                            .overflow_hidden()
                            .child(div().h_full().w(px((meter_pct * 1.4).max(4.0))).bg(
                                if listening {
                                    palette.success
                                } else {
                                    palette.accent
                                },
                            )),
                    ),
            ),
    )
    .when_some(mic_test_verdict, |d, verdict| {
        d.child(info_banner(
            format!("Mic Check: {verdict}"),
            !verdict.starts_with("Optimal"),
            palette,
        ))
    })
    .child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_xs()
                    .text_color(palette.text_secondary)
                    .child("Input Microphone Device"),
            )
            .child(mic_chips),
    )
    .child(
        div()
            .p_2p5()
            .rounded_md()
            .bg(palette.bg_input)
            .border_1()
            .border_color(if abstain_hint.is_some() {
                palette.warning
            } else {
                palette.border
            })
            .font_family(ui_font.clone())
            .text_sm()
            .text_color(if abstain_hint.is_some() {
                palette.warning
            } else {
                palette.text_primary
            })
            .child(live_text),
    )
    .child(
        div()
            .flex()
            .flex_wrap()
            .gap_3()
            .text_xs()
            .text_color(palette.text_secondary)
            .child(format!("Accepted: {}", stats.accepted_count))
            .child(format!("Safe Abstained: {}", stats.abstained_count))
            .child(format!(
                "Short Clicks Filtered: {}",
                stats.dropped_short_clicks
            ))
            .child(format!("Last Confidence: {:.2}", stats.last_confidence))
            .child(format!("First Word: {} ms", stats.first_partial_latency_ms))
            .child(format!("Latency: {} ms", stats.last_latency_ms)),
    )
}

fn build_guard_policy_card(
    state: &Entity<AppState>,
    voice: &bangla_core::VoiceOptions,
    whisper_installed: bool,
    palette: &ThemePalette,
) -> gpui::Div {
    let mut strict_rows = div().flex().flex_col().gap_1p5();
    for &mode in VoiceStrictness::ALL {
        let selected = voice.strictness == mode;
        let desc = match mode {
            VoiceStrictness::Strict99 => {
                "Zero phantom typing: suppresses silence ghosts, repetition loops & confidence < threshold."
            }
            VoiceStrictness::Balanced => {
                "Recommended when speaking fast; balances high recall with FST lexicon repair."
            }
            VoiceStrictness::FastStreaming => {
                "Lowest-latency CTC streaming output; less aggressive abstention."
            }
        };
        let st_mode = state.clone();
        strict_rows = strict_rows.child(radio_row(
            format!("voice-strict-{}", mode.as_str()),
            mode.label(),
            desc,
            selected,
            palette,
            move |_, _, cx| {
                st_mode.update(cx, |s, cx| {
                    s.draft.voice.strictness = mode;
                    s.draft.voice.abstain_threshold_pct = match mode {
                        VoiceStrictness::Strict99 => 85,
                        VoiceStrictness::Balanced => 72,
                        VoiceStrictness::FastStreaming => 58,
                    };
                    cx.notify();
                });
            },
        ));
    }

    let mut hotkey_chips = div().flex().flex_wrap().gap_1p5().pt_1();
    for &hk in HotkeyBinding::VOICE_PRESETS {
        let active = voice.voice_hotkey == hk;
        let st_hk = state.clone();
        hotkey_chips = hotkey_chips.child(pill_chip(
            format!("voice-hk-{}", hk.as_str()),
            hk.as_str(),
            active,
            palette,
            move |_, _, cx| {
                st_hk.update(cx, |s, cx| {
                    s.draft.voice.voice_hotkey = hk;
                    cx.notify();
                });
            },
        ));
    }

    let st_dec = state.clone();
    let st_inc = state.clone();
    let st_ns = state.clone();
    let st_sec = state.clone();
    let st_punc = state.clone();
    let st_cmd = state.clone();
    let st_num = state.clone();
    let st_rt = state.clone();

    section_card(
        "Accuracy & Safety Guard",
        Some("4-stage offline pipeline: denoising + speech detection, ASR consensus, loop filter & Bengali dictionary repair."),
        palette,
    )
    .child(strict_rows)
    .child(numeric_stepper(
        "voice-abstain-pct",
        "Abstain Confidence Threshold (0 chars typed below this)",
        format!("{}%", voice.abstain_threshold_pct),
        palette,
        move |_, _, cx| {
            st_dec.update(cx, |s, cx| {
                s.draft.voice.abstain_threshold_pct = s.draft.voice.abstain_threshold_pct.saturating_sub(2).max(50);
                cx.notify();
            });
        },
        move |_, _, cx| {
            st_inc.update(cx, |s, cx| {
                s.draft.voice.abstain_threshold_pct = (s.draft.voice.abstain_threshold_pct + 2).min(98);
                cx.notify();
            });
        },
    ))
    .child(toggle_row(
        "voice-noise-supp",
        "RNNoise Spectral Noise Suppression & 80 Hz High-Pass",
        "Removes keyboard clatter, fan hum, and DC thumps before VAD/ASR.",
        voice.noise_suppression,
        palette,
        move |_, _, cx| {
            st_ns.update(cx, |s, cx| {
                s.draft.voice.noise_suppression = !s.draft.voice.noise_suppression;
                cx.notify();
            });
        },
    ))
    .child(toggle_row(
        "voice-second-pass",
        "Whisper-Turbo-BN Second-Pass Consensus Verifier",
        "Cross-checks borderline CTC segments against Whisper encoder/decoder when installed.",
        voice.second_pass_verifier,
        palette,
        move |_, _, cx| {
            st_sec.update(cx, |s, cx| {
                s.draft.voice.second_pass_verifier = !s.draft.voice.second_pass_verifier;
                cx.notify();
            });
        },
    ))
    .when(voice.second_pass_verifier && !whisper_installed, |d| {
        d.child(info_banner(
            "Second-pass verifier enabled, but whisper-turbo-bn-q5 (~760 MB) is not installed yet. Download it below or disable this toggle."
                .to_owned(),
            true,
            palette,
        ))
    })
    .child(toggle_row(
        "voice-auto-punc",
        "Auto Bengali Punctuation & NFC/Hasanta Cleanup",
        "Appends দাঁড়ি (।) on pause when not a question, repairs ঢ়/ড়/য় + জ-ফলা/র-ফলা.",
        voice.auto_punctuate,
        palette,
        move |_, _, cx| {
            st_punc.update(cx, |s, cx| {
                s.draft.voice.auto_punctuate = !s.draft.voice.auto_punctuate;
                cx.notify();
            });
        },
    ))
    .child(toggle_row(
        "voice-spoken-cmds",
        "Spoken Bengali Commands & Punctuation Words",
        "Converts 'দাঁড়ি', 'কমা', 'নতুন লাইন', 'মুছে ফেলো', 'আগের শব্দ মুছো', 'পুরো লাইন মুছো', 'মাইক বন্ধ করো'.",
        voice.spoken_commands,
        palette,
        move |_, _, cx| {
            st_cmd.update(cx, |s, cx| {
                s.draft.voice.spoken_commands = !s.draft.voice.spoken_commands;
                cx.notify();
            });
        },
    ))
    .child(toggle_row(
        "voice-realtime-commit",
        "Realtime Word-by-Word Commit (Google-Style)",
        "Shows live underlined words immediately and locks stable prefix words as you speak (Strict99 still guards final commits).",
        voice.realtime_word_commit,
        palette,
        move |_, _, cx| {
            st_rt.update(cx, |s, cx| {
                s.draft.voice.realtime_word_commit = !s.draft.voice.realtime_word_commit;
                cx.notify();
            });
        },
    ))
    .child(toggle_row(
        "voice-numeral-norm",
        "Normalize spoken Bengali numerals (Opt-in)",
        "Converts spoken amounts like 'পাঁচশো টাকা' -> '৫০০ টাকা' during final commit.",
        voice.numeral_normalize,
        palette,
        move |_, _, cx| {
            st_num.update(cx, |s, cx| {
                s.draft.voice.numeral_normalize = !s.draft.voice.numeral_normalize;
                cx.notify();
            });
        },
    ))
    .child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .pt_1()
            .child(div().text_xs().text_color(palette.text_secondary).child("Voice Dictation Toggle Hotkey"))
            .child(hotkey_chips),
    )
}

fn build_model_packs_card(
    state: &Entity<AppState>,
    active_pack: &str,
    download_active: Option<&str>,
    download_progress: Option<&crate::app_state::VoiceDownloadProgress>,
    statuses: &[ModelPackStatus],
    palette: &ThemePalette,
) -> gpui::Div {
    let st_setup = state.clone();
    let is_setup_running = download_active == Some("full-setup");
    let mut card = section_card(
        "Offline ONNX Model Packs (Permissive MIT / Apache-2.0)",
        Some("100% local inference. Zero weights checked into Git; downloaded on explicit click only."),
        palette,
    )
    .child(
        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .p_2p5()
            .rounded_md()
            .bg(palette.accent_soft)
            .border_1()
            .border_color(palette.accent)
            .child(
                div()
                    .flex_1()
                    .min_w(px(200.))
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(palette.text_primary)
                            .child("1-Click Offline Voice Setup (Silero VAD v5 + Bengali Zipformer)"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_secondary)
                            .child("Downloads Silero VAD v5 + Bengali Zipformer weights (~86 MB) via pure-Rust TLS cleanly."),
                    ),
            )
            .child(div().flex_shrink_0().child(action_button(
                "voice-one-click-setup",
                if is_setup_running {
                    "Setting Up..."
                } else {
                    "Install All Required"
                },
                true,
                palette,
                move |_, _, cx| st_setup.update(cx, |s, cx| s.start_one_click_voice_setup(cx)),
            ))),
    );

    for pack in statuses {
        let is_asr = pack.id != "silero-vad-v5";
        let is_selected = active_pack == pack.id;
        let is_downloading = download_active == Some(pack.id);
        let status_label = if pack.installed {
            format!("Installed (~{} MB, {})", pack.approx_size_mb, pack.license)
        } else {
            format!(
                "Not Installed (~{} MB, {} | missing: {})",
                pack.approx_size_mb,
                pack.license,
                pack.missing_files.join(", ")
            )
        };

        let st_dl = state.clone();
        let pack_id = pack.id;
        let mut actions = div()
            .flex()
            .flex_wrap()
            .flex_shrink_0()
            .items_center()
            .gap_1p5();
        if is_asr {
            let st_use = state.clone();
            actions = actions.child(pill_chip(
                format!("voice-pack-use-{}", pack.id),
                if is_selected {
                    "Active Primary"
                } else {
                    "Select"
                },
                is_selected,
                palette,
                move |_, _, cx| {
                    st_use.update(cx, |s, cx| {
                        s.draft.voice.active_model_pack = pack_id.to_owned();
                        cx.notify();
                    });
                },
            ));
        }
        actions = actions.child(action_button(
            format!("voice-pack-dl-{}", pack.id),
            if is_downloading {
                "Downloading..."
            } else if pack.installed {
                "Re-verify"
            } else {
                "Download"
            },
            !pack.installed,
            palette,
            move |_, _, cx| st_dl.update(cx, |s, cx| s.start_model_download(pack_id, cx)),
        ));

        card = card.child(
            div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_3()
                .px_2p5()
                .py_2()
                .rounded_md()
                .bg(palette.bg_elevated)
                .border_1()
                .border_color(if pack.installed {
                    palette.border_strong
                } else {
                    palette.border
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .flex_1()
                        .min_w(px(200.))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(palette.text_primary)
                                .child(pack.display_name),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(if pack.installed {
                                    palette.success
                                } else {
                                    palette.text_secondary
                                })
                                .child(status_label),
                        ),
                )
                .child(actions),
        );
    }

    if let Some(prog) = download_progress {
        let elapsed = prog.started_at.elapsed().as_secs_f32();
        let text = bangla_voice::pure_fetch::format_download_progress(
            prog.downloaded,
            prog.total,
            elapsed,
        );
        let pct = prog.total.filter(|&t| t > 0).map_or(35.0_f32, |t| {
            ((prog.downloaded.min(t) as f32 / t as f32) * 100.0).clamp(4.0, 100.0)
        });
        card = card.child(
            div()
                .w_full()
                .p_2p5()
                .rounded_md()
                .bg(palette.bg_input)
                .border_1()
                .border_color(palette.accent)
                .flex()
                .flex_col()
                .gap_1p5()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(palette.text_primary)
                        .child(format!("Downloading {}: {text}", prog.pack_id)),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(7.))
                        .rounded_full()
                        .bg(palette.bg_elevated)
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(pct / 100.0))
                                .bg(palette.accent),
                        ),
                ),
        );
    }

    card
}

#[allow(clippy::too_many_arguments)]
fn build_eval_playground_card(
    state: &Entity<AppState>,
    voice_test_input: &Entity<TextField>,
    eval_summary: Option<&str>,
    last_commit: &str,
    abstain_hint: Option<&str>,
    ui_font: &SharedString,
    palette: &ThemePalette,
    window: &Window,
    cx: &gpui::App,
) -> gpui::Div {
    let sample_text = voice_test_input.read(cx).text().to_owned();
    let sample_clean = sample_text.clone();
    let sample_ambig = sample_text;

    let st_clean = state.clone();
    let st_phantom = state.clone();
    let st_ambig = state.clone();
    let st_eval = state.clone();

    let mut card = section_card(
        "Accuracy Guard Sandbox & Built-in Benchmark",
        Some(
            "Verify Bengali post-processing, spoken punctuation commands, and safe silence rejection.",
        ),
        palette,
    )
    .child(render_text_field(
        voice_test_input,
        "voice-sandbox-input",
        palette,
        window,
        cx,
    ))
    .child(
        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(action_button(
                "voice-test-clean",
                "Test Clean Speech (0.94)",
                true,
                palette,
                move |_, _, cx| {
                    st_clean.update(cx, |s, cx| {
                        s.simulate_voice_hypothesis(&sample_clean, 0.94, 0.04, cx);
                    });
                },
            ))
            .child(action_button(
                "voice-test-phantom",
                "Test Silence Hallucination",
                false,
                palette,
                move |_, _, cx| {
                    st_phantom.update(cx, |s, cx| {
                        s.simulate_voice_hypothesis("সাবস্ক্রাইব করুন ধন্যবাদ", 0.42, 0.92, cx);
                    });
                },
            ))
            .child(action_button(
                "voice-test-ambig",
                "Test Ambiguous (0.62)",
                false,
                palette,
                move |_, _, cx| {
                    st_ambig.update(cx, |s, cx| {
                        s.simulate_voice_hypothesis(&sample_ambig, 0.62, 0.25, cx);
                    });
                },
            ))
            .child(action_button(
                "voice-run-eval",
                "Run Self-Eval Suite",
                false,
                palette,
                move |_, _, cx| st_eval.update(cx, |s, cx| s.run_voice_self_eval(cx)),
            )),
    );

    if let Some(summary) = eval_summary {
        card = card.child(info_banner(summary.to_owned(), false, palette));
    }

    if !last_commit.is_empty() || abstain_hint.is_some() {
        let out_line = if let Some(hint) = abstain_hint {
            format!("Guard Output: ABSTAINED cleanly (0 chars) — {hint}")
        } else {
            format!("Guard Output: {last_commit}")
        };
        card = card.child(
            div()
                .p_2()
                .rounded_md()
                .bg(palette.bg_input)
                .font_family(ui_font.clone())
                .text_sm()
                .text_color(if abstain_hint.is_some() {
                    palette.warning
                } else {
                    palette.success
                })
                .child(out_line),
        );
    }

    card
}

fn build_spoken_commands_card(ui_font: &SharedString, palette: &ThemePalette) -> gpui::Div {
    let mut rows = div().flex().flex_wrap().gap_2();
    for &(phrase, action) in SPOKEN_COMMANDS_HELP {
        rows = rows.child(
            div()
                .px_2p5()
                .py_1()
                .rounded_md()
                .bg(palette.bg_elevated)
                .border_1()
                .border_color(palette.border)
                .font_family(ui_font.clone())
                .text_xs()
                .text_color(palette.text_primary)
                .child(format!("{phrase}  →  {action}")),
        );
    }

    section_card(
        "Spoken Bengali Voice Commands",
        Some("Speak naturally inside sentences or pauses when Spoken Commands is enabled."),
        palette,
    )
    .child(rows)
}

#[cfg(test)]
mod tests {
    use crate::app_state::classify_mic_peak;

    #[test]
    fn classifies_mic_peak_levels_cleanly() {
        assert!(classify_mic_peak(0.0).starts_with("Too Quiet"));
        assert!(classify_mic_peak(f32::NAN).starts_with("Too Quiet"));
        assert!(classify_mic_peak(0.18).starts_with("Optimal"));
        assert!(classify_mic_peak(0.85).starts_with("Clipping"));
    }
}

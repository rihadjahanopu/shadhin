use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use bangla_core::{
    Dict, VoiceInboundCommand, VoiceIpcOp, VoiceIpcPublisher, default_config_dir, load_config_dir,
};
use bangla_voice::audio::{
    AudioCaptureHandle, VoiceResampler, list_input_devices, load_wav_mono_f32,
};
use bangla_voice::commands::VoiceCommand;
use bangla_voice::config::VoiceEngineConfig;
use bangla_voice::eval::{builtin_eval_suite, run_eval_fixtures};
use bangla_voice::models::{download_and_install_pack, inspect_all_packs, setup_offline_voice};
use bangla_voice::pipeline::{VoicePipeline, VoicePipelineEvent};
use bangla_voice::pure_nn::PureSession;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(cmd) = args.next() else {
        print_usage();
        return ExitCode::SUCCESS;
    };

    let app_cfg = default_config_dir()
        .map(|d| load_config_dir(&d))
        .unwrap_or_default();
    let voice_cfg = VoiceEngineConfig::from_core_options(&app_cfg.voice);

    match cmd.as_str() {
        "doctor" => {
            let as_json = args.any(|a| a == "--json");
            let mics = list_input_devices();
            let packs = inspect_all_packs(&voice_cfg.models_dir);
            let installed_count = packs.iter().filter(|p| p.installed).count();
            if as_json {
                let doc = serde_json::json!({
                    "models_dir": voice_cfg.models_dir.display().to_string(),
                    "strictness": format!("{:?}", voice_cfg.strictness),
                    "abstain_threshold_pct": (voice_cfg.abstain_threshold * 100.0).round(),
                    "neural_vm": "pure_nn",
                    "installed_packs": installed_count,
                    "total_packs": packs.len(),
                    "input_devices": mics,
                });
                println!(
                    "{}",
                    serde_json::to_string_pretty(&doc).unwrap_or_else(|_| "{}".to_owned())
                );
            } else {
                println!("Bangla Voice Engine Diagnostics");
                println!(
                    "  Models Dir : {} ({installed_count}/{} packs installed)",
                    voice_cfg.models_dir.display(),
                    packs.len()
                );
                println!(
                    "  Strictness : {:?} (abstain >= {:.0}%)",
                    voice_cfg.strictness,
                    voice_cfg.abstain_threshold * 100.0
                );
                println!(
                    "  Neural VM  : Pure-Rust pure_nn (0 external binaries; SIMD via matrixmultiply)"
                );
                println!("  Microphones:");
                for m in &mics {
                    println!("    - {m}");
                }
            }
            ExitCode::SUCCESS
        }
        "setup" => {
            println!(
                "Setting up offline Bengali Voice Engine in {}...",
                voice_cfg.models_dir.display()
            );
            match setup_offline_voice(&voice_cfg.models_dir) {
                Ok(rep) => {
                    println!("  [ok] Neural VM    : {}", rep.runtime);
                    println!("  [ok] Silero VAD   : {}", rep.vad_dir.display());
                    println!("  [ok] Zipformer BN : {}", rep.asr_dir.display());
                    match VoicePipeline::new(&app_cfg, Arc::new(Dict::embedded())) {
                        Ok(pipe) => {
                            println!(
                                "  [ok] Pipeline     : {} (ready={})",
                                pipe.stats.runtime_note, pipe.stats.runtime_ready
                            );
                            ExitCode::SUCCESS
                        }
                        Err(err) => {
                            eprintln!(
                                "Setup files ready, but pipeline failed to initialize: {err}"
                            );
                            ExitCode::FAILURE
                        }
                    }
                }
                Err(err) => {
                    eprintln!("Setup failed: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        "listen" => run_live_listen(&app_cfg, args.collect()),
        "models" => {
            for pack in inspect_all_packs(&voice_cfg.models_dir) {
                println!(
                    "[{}] {} ({}, ~{} MB) -> {}",
                    if pack.installed {
                        "INSTALLED"
                    } else {
                        "MISSING"
                    },
                    pack.id,
                    pack.license,
                    pack.approx_size_mb,
                    pack.pack_dir.display()
                );
            }
            ExitCode::SUCCESS
        }
        "download" => {
            let Some(pack_id) = args.next() else {
                eprintln!("Usage: bangla_voice_cli download <pack_id>");
                return ExitCode::FAILURE;
            };
            match download_and_install_pack(&voice_cfg.models_dir, &pack_id) {
                Ok(dir) => {
                    println!("Installed model pack `{pack_id}` into {}", dir.display());
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("Error: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        "eval" => {
            let fixtures = builtin_eval_suite();
            match run_eval_fixtures(&voice_cfg, &fixtures) {
                Ok(rep) => {
                    println!(
                        "Eval Report: clean {}/{} ({:.1}%), silence rejections {}/{} ({:.1}% hallucination-free), mean CER {:.4}",
                        rep.clean_exact_matches,
                        rep.clean_total,
                        rep.clean_pass_rate_pct,
                        rep.silence_total - rep.silence_hallucinations,
                        rep.silence_total,
                        rep.zero_hallucination_rate_pct,
                        rep.mean_cer
                    );
                    if rep.silence_hallucinations == 0 && rep.clean_exact_matches == rep.clean_total
                    {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::FAILURE
                    }
                }
                Err(err) => {
                    eprintln!("Eval failed: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        "transcribe" => {
            let Some(wav_arg) = args.next() else {
                eprintln!("Usage: bangla_voice_cli transcribe <audio.wav>");
                return ExitCode::FAILURE;
            };
            let path = PathBuf::from(wav_arg);
            let Ok((samples, rate)) = load_wav_mono_f32(&path) else {
                eprintln!("Failed reading WAV file: {}", path.display());
                return ExitCode::FAILURE;
            };
            let Ok(mut resampler) = VoiceResampler::new(rate, 16_000) else {
                eprintln!("Invalid WAV sample rate: {rate}");
                return ExitCode::FAILURE;
            };
            let Ok(samples_16k) = resampler.resample_clip(&samples) else {
                eprintln!("Resampling failed");
                return ExitCode::FAILURE;
            };
            eprintln!(
                "WAV resampled: {} @ {} Hz -> {} @ 16000 Hz ({:.2}s)",
                samples.len(),
                rate,
                samples_16k.len(),
                samples_16k.len() as f32 / 16_000.0
            );
            let Ok(mut pipe) = VoicePipeline::new(&app_cfg, Arc::new(Dict::embedded())) else {
                eprintln!("Failed initializing pipeline");
                return ExitCode::FAILURE;
            };
            eprintln!(
                "Pipeline runtime: {} (ready={})",
                pipe.stats.runtime_note, pipe.stats.runtime_ready
            );
            let mut events = pipe.push_16k_audio(&samples_16k);
            if let Ok(tail) = pipe.flush() {
                events.extend(tail);
            }
            if let Some(ref err) = pipe.stats.last_decode_error {
                eprintln!("Decode error: {err}");
            }
            if let Some(raw_hyp) = pipe.peek_last_raw_hypothesis() {
                eprintln!("Raw ASR: {:?}", raw_hyp);
            }
            for ev in events {
                match ev {
                    VoicePipelineEvent::Commit {
                        text,
                        confidence,
                        verified_ratio,
                        lexicon_corrections,
                        latency_ms,
                        ..
                    } => {
                        println!(
                            "[COMMIT conf={:.0}% lex={:.0}% fix={} {latency_ms}ms] {text}",
                            confidence * 100.0,
                            verified_ratio * 100.0,
                            lexicon_corrections
                        );
                    }
                    VoicePipelineEvent::Abstained {
                        reason,
                        message_bn,
                        confidence,
                    } => {
                        eprintln!(
                            "[ABSTAINED {:?} conf={:.0}%] {message_bn}",
                            reason,
                            confidence * 100.0
                        );
                    }
                    _ => {}
                }
            }
            ExitCode::SUCCESS
        }
        "inspect" => {
            for arg in args {
                let p = PathBuf::from(&arg);
                println!("=== {} ===", p.display());
                match PureSession::from_file(&p) {
                    Ok(sess) => {
                        for key in [
                            "model_type",
                            "version",
                            "comment",
                            "T",
                            "decode_chunk_len",
                            "num_encoder_layers",
                            "encoder_dims",
                            "attention_dims",
                            "left_context_len",
                            "cnn_module_kernels",
                            "context_size",
                            "vocab_size",
                            "feature_dim",
                            "subsampling_factor",
                            "normalize_samples",
                            "sample_rate",
                        ] {
                            if let Some(val) = sess.metadata_value(key) {
                                println!("  meta[{key}] = {val}");
                            }
                        }
                        println!("  Inputs:");
                        for inp in sess.inputs() {
                            println!("    - {} : {:?}", inp.name, inp.dtype);
                        }
                        println!("  Outputs:");
                        for out in sess.outputs() {
                            println!("    - {} : {:?}", out.name, out.dtype);
                        }
                    }
                    Err(e) => eprintln!("  Load error: {e}"),
                }
            }
            ExitCode::SUCCESS
        }
        _ => {
            print_usage();
            ExitCode::SUCCESS
        }
    }
}

fn run_live_listen(app_cfg: &bangla_core::AppConfig, flags: Vec<String>) -> ExitCode {
    let disable_ipc = flags.iter().any(|f| f == "--no-ipc");
    let Ok(mut pipe) = VoicePipeline::new(app_cfg, Arc::new(Dict::embedded())) else {
        eprintln!("Failed initializing VoicePipeline");
        return ExitCode::FAILURE;
    };
    if !pipe.stats.runtime_ready {
        eprintln!(
            "Offline voice models not ready ({}). Run `bangla_voice_cli setup` first.",
            pipe.stats.runtime_note
        );
        return ExitCode::FAILURE;
    }

    let mut ipc = if disable_ipc {
        None
    } else {
        VoiceIpcPublisher::bind_default()
    };
    let mut capture = match AudioCaptureHandle::start(&app_cfg.voice.mic_device) {
        Ok(c) => c,
        Err(err) => {
            eprintln!("Failed starting microphone capture: {err}");
            return ExitCode::FAILURE;
        }
    };
    if let Err(err) = pipe.set_capture_sample_rate(capture.sample_rate()) {
        eprintln!("Invalid microphone sample rate: {err}");
        return ExitCode::FAILURE;
    }
    let mut listening = true;
    println!(
        "Bangla Voice Live Dictation active ({} @ {} Hz).",
        pipe.stats.runtime_note,
        capture.sample_rate()
    );
    println!(
        "  IME IPC   : {}",
        if ipc.is_some() {
            "Connected (forwards preedit/commit/undo to running Bangla IME; press F7/Ctrl+Alt+V in any app to toggle)"
        } else {
            "Disabled (--no-ipc)"
        }
    );
    println!(
        "  Strictness: {:?} (99% safe abstain; Ctrl+C to quit)",
        pipe.config().strictness
    );

    loop {
        if let Some(pub_ipc) = ipc.as_mut() {
            for cmd in pub_ipc.poll_inbound_commands() {
                if cmd == VoiceInboundCommand::ToggleListening {
                    listening = !listening;
                    if listening {
                        pipe.reset();
                        capture = match AudioCaptureHandle::start(&app_cfg.voice.mic_device) {
                            Ok(c) => c,
                            Err(err) => {
                                eprintln!("\nMic restart error: {err}");
                                return ExitCode::FAILURE;
                            }
                        };
                        let _ = pipe.set_capture_sample_rate(capture.sample_rate());
                        println!("\n[MIC ON] শুনছি...");
                    } else {
                        capture.stop();
                        pub_ipc.publish(VoiceIpcOp::ClearPreedit, 0, "", 0);
                        println!("\n[MIC PAUSED]");
                    }
                }
            }
        }

        if listening {
            if capture.is_stopped() {
                listening = false;
                let msg = capture
                    .last_error()
                    .unwrap_or_else(|| "Microphone stream stopped unexpectedly".to_owned());
                eprintln!("\n[MIC ERROR] {msg}");
                if let Some(p) = ipc.as_mut() {
                    p.publish(VoiceIpcOp::ClearPreedit, 0, "", 0);
                }
                continue;
            }
            for chunk in capture.poll_chunks() {
                if let Ok(events) = pipe.push_capture_audio(&chunk) {
                    for ev in events {
                        match ev {
                            VoicePipelineEvent::Preedit { text, confidence } => {
                                print!("\r[Live {:.0}%] {text}          ", confidence * 100.0);
                                let _ = std::io::stdout().flush();
                                if let Some(p) = ipc.as_mut() {
                                    p.publish(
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
                                latency_ms,
                                ..
                            } => {
                                println!(
                                    "\n[COMMIT #{utterance_id} conf={:.0}% {latency_ms}ms] {text}",
                                    confidence * 100.0
                                );
                                if let Some(p) = ipc.as_mut() {
                                    p.publish(
                                        VoiceIpcOp::Commit,
                                        utterance_id,
                                        &text,
                                        (confidence * 10_000.0) as u16,
                                    );
                                }
                            }
                            VoicePipelineEvent::Abstained {
                                message_bn,
                                confidence,
                                ..
                            } => {
                                println!(
                                    "\n[SAFE ABSTAIN {:.0}%] {message_bn}",
                                    confidence * 100.0
                                );
                                if let Some(p) = ipc.as_mut() {
                                    p.publish(VoiceIpcOp::ClearPreedit, 0, "", 0);
                                }
                            }
                            VoicePipelineEvent::Command(
                                VoiceCommand::UndoLastUtterance
                                | VoiceCommand::DeletePrevWord
                                | VoiceCommand::DeleteLine,
                            ) => {
                                println!("\n[CMD] Undo last utterance");
                                if let Some(p) = ipc.as_mut() {
                                    p.publish(VoiceIpcOp::UndoLast, 0, "", 10_000);
                                }
                            }
                            VoicePipelineEvent::Command(VoiceCommand::StopListening) => {
                                println!("\n[CMD] মাইক বন্ধ করা হয়েছে।");
                                listening = false;
                                capture.stop();
                                if let Some(p) = ipc.as_mut() {
                                    p.publish(VoiceIpcOp::ClearPreedit, 0, "", 0);
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

fn print_usage() {
    println!(
        "bangla_voice_cli <doctor|setup|models|download <id>|eval|transcribe <wav>|listen [--no-ipc]|inspect <onnx...>>"
    );
}

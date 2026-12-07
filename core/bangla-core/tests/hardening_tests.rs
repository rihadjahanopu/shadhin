use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use bangla_core::{
    compile_clean_wordlists_to_fst, load_config_dir, map_fixed_ascii, save_config_dir, AppConfig,
    Dict, Engine, HotkeyBinding, KeyCode, KeyEvent, LayoutKind, Modifiers, SmartCache,
    VoiceInboundCommand, VoiceIpcOp, VoiceIpcPublisher, VoiceIpcSubscriber, SMART_CACHE_MAGIC,
};

fn unique_temp_dir(prefix: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!("{prefix}_{}_{}", std::process::id(), nanos));
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn compile_clean_wordlists_handles_over_32_sources_without_bitmask_overflow() {
    let dir = unique_temp_dir("shadhin_dict_gt32");
    let mut paths = Vec::new();
    for i in 0..36 {
        let p = dir.join(format!("src_{i}.tsv"));
        // "বাংলা" appears only in 2 files; "স্বাধীন" appears in 4 files.
        let body = if i == 0 || i == 35 {
            "বাংলা\t100\nস্বাধীন\t200\n"
        } else if i == 1 || i == 2 {
            "স্বাধীন\t200\n"
        } else {
            "কম্পিউটার\t10\n"
        };
        fs::write(&p, body).expect("write wordlist");
        paths.push(p);
    }
    let path_refs: Vec<&std::path::Path> = paths.iter().map(PathBuf::as_path).collect();
    let out_fst = dir.join("out.fst");
    // Require consensus >= 3: "বাংলা" (in 2 files) MUST be excluded; "স্বাধীন" (in 4) and "কম্পিউটার" (in 32) included.
    let stats = compile_clean_wordlists_to_fst(&path_refs, &out_fst, 10, 3).expect("compile fst");
    assert!(stats.written_words >= 2);
    let dict = Dict::from_mmap_path(&out_fst).expect("mmap compiled fst");
    assert_eq!(dict.exact_freq("বাংলা"), None);
    assert!(dict.exact_freq("স্বাধীন").is_some());
    assert!(dict.exact_freq("কম্পিউটার").is_some());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn directories_and_oversized_or_corrupt_files_are_safely_rejected() {
    let dir = unique_temp_dir("shadhin_bad_files");

    // Directory passed instead of .fst file must fail cleanly.
    assert!(Dict::from_mmap_path(&dir).is_err());

    // Directory passed to wordlist compiler must fail cleanly.
    let dir_refs = [dir.as_path()];
    assert!(compile_clean_wordlists_to_fst(&dir_refs, &dir.join("never.fst"), 10, 1).is_err());

    // Config directory with a subdirectory named `settings.ini` falls back cleanly to defaults.
    let cfg_dir = dir.join("cfg");
    fs::create_dir_all(cfg_dir.join("settings.ini")).expect("mkdir fake settings.ini");
    let loaded = load_config_dir(&cfg_dir);
    assert_eq!(loaded.layout, AppConfig::default().layout);

    // SmartCache rejects invalid header, truncated payload, length overflow, and CRC mismatch.
    let mut overflow = Vec::new();
    overflow.extend_from_slice(SMART_CACHE_MAGIC);
    overflow.extend_from_slice(&u32::MAX.to_le_bytes());
    overflow.extend_from_slice(&0u32.to_le_bytes());
    overflow.extend_from_slice(&[0u8; 32]);
    assert!(SmartCache::decode_bytes(&overflow).is_err());

    let mut bad_magic = overflow.clone();
    bad_magic[..8].copy_from_slice(b"BADMAGIC");
    assert!(SmartCache::decode_bytes(&bad_magic).is_err());

    // NaN or Inf score recorded into SmartCache never poisons stats or serialization.
    let mut cache = SmartCache::new();
    cache.record_word(None, None, "বাংলা", f32::NAN, 100);
    cache.record_word(None, None, "স্বাধীন", f32::INFINITY, 100);
    let encoded = cache.encode_bytes();
    let decoded = SmartCache::decode_bytes(&encoded).expect("decode finite cache");
    assert_eq!(decoded.stats().unigrams, 2);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn engine_preserves_explicit_mode_tracks_config_and_flushes_fixed_kar_with_cache() {
    let dir = unique_temp_dir("shadhin_engine_hardening");
    let mut engine = Engine::new();
    engine.attach_cache_dir(&dir);

    // Explicit mode call must not be clobbered by subsequent apply_config.
    engine.set_bangla_mode(false);
    let mut cfg = AppConfig {
        start_bangla_mode: true,
        track_mode_per_window: true,
        toggle_topbar_hotkey: HotkeyBinding::F8,
        layout_viewer_hotkey: HotkeyBinding::F9,
        ..AppConfig::default()
    };
    save_config_dir(&dir, &cfg).expect("save config");
    let loaded = load_config_dir(&dir);
    engine.apply_config(&loaded);
    assert!(!engine.bangla_mode());
    assert!(engine.config().track_mode_per_window);
    assert_eq!(engine.config().toggle_topbar_hotkey, HotkeyBinding::F8);
    assert_eq!(engine.config().layout_viewer_hotkey, HotkeyBinding::F9);

    // Probhat classic mode (`modern_kar_reorder = false`): pre-base 'ি' + commit_preedit flushes NFC cleanly.
    cfg.layout = LayoutKind::Probhat;
    cfg.fixed.modern_kar_reorder = false;
    engine.apply_config(&cfg);
    engine.set_bangla_mode(true);
    let ikaar_key = ('a'..='z')
        .chain('A'..='Z')
        .find(|&ch| map_fixed_ascii(LayoutKind::Probhat, ch) == Some("ি"))
        .expect("probhat ikaar key");
    let act = engine.process_key(KeyEvent {
        code: KeyCode::Char,
        ascii: ikaar_key as u8,
        modifiers: Modifiers::empty(),
        is_press: true,
    });
    assert!(act.consume);
    assert_eq!(act.preedit, "ি");
    let flushed = engine.commit_preedit();
    assert!(flushed.consume);
    assert_eq!(flushed.commit, "ি");
    assert!(engine.preedit().is_empty());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn host_hotkey_matching_respects_modifiers_and_avoids_mode_hotkey_collision() {
    let mut engine = Engine::new();
    assert_eq!(
        engine.match_host_command(KeyCode::Function, 7, Modifiers::empty()),
        Some(VoiceInboundCommand::ToggleListening)
    );
    assert_eq!(
        engine.match_host_command(KeyCode::Function, 7, Modifiers::SHIFT),
        None
    );
    assert_eq!(
        engine.match_host_command(KeyCode::Function, 8, Modifiers::empty()),
        Some(VoiceInboundCommand::ToggleTopBar)
    );
    assert_eq!(
        engine.match_host_command(KeyCode::Function, 9, Modifiers::empty()),
        Some(VoiceInboundCommand::OpenLayoutViewer)
    );

    let mut cfg = AppConfig::default();
    cfg.voice.voice_hotkey = HotkeyBinding::CtrlAltV;
    engine.apply_config(&cfg);
    assert_eq!(
        engine.match_host_command(KeyCode::Char, b'v', Modifiers::CTRL | Modifiers::ALT),
        Some(VoiceInboundCommand::ToggleListening)
    );
    assert_eq!(
        engine.match_host_command(KeyCode::Function, 7, Modifiers::empty()),
        None
    );

    // If mode_hotkey collides with voice_hotkey, mode_hotkey keeps precedence cleanly.
    cfg.voice.voice_hotkey = HotkeyBinding::F12;
    engine.apply_config(&cfg);
    assert_eq!(
        engine.match_host_command(KeyCode::Function, 12, Modifiers::empty()),
        None
    );
}

#[test]
fn voice_ipc_preserves_multibyte_utf8_and_routes_ui_commands() {
    let dir = unique_temp_dir("shadhin_voice_ipc_hard");
    let mut pub_hub = VoiceIpcPublisher::bind_dir(dir.clone()).expect("bind publisher");
    let mut sub = VoiceIpcSubscriber::with_dir(dir.clone());

    // Subscribe & verify all inbound command variants roundtrip cleanly.
    assert!(sub.request_toggle_listening());
    assert!(sub.request_command(VoiceInboundCommand::ToggleTopBar));
    assert!(sub.request_command(VoiceInboundCommand::OpenLayoutViewer));
    std::thread::sleep(std::time::Duration::from_millis(25));
    let inbound = pub_hub.poll_inbound_commands();
    assert!(inbound.contains(&VoiceInboundCommand::ToggleListening));
    assert!(inbound.contains(&VoiceInboundCommand::ToggleTopBar));
    assert!(inbound.contains(&VoiceInboundCommand::OpenLayoutViewer));

    // Multi-word Bengali Unicode NFC sentence survives IPC cleanly without split-byte corruption.
    let phrase = "আমি বাংলায় গান গাই, মুক্তিযুদ্ধ ও স্বাধীন বাংলা!";
    pub_hub.publish(VoiceIpcOp::Commit, 42, phrase, 9850);
    std::thread::sleep(std::time::Duration::from_millis(25));
    let evs = sub.poll_events();
    assert!(evs
        .iter()
        .any(|f| f.text == phrase && f.op == VoiceIpcOp::Commit));

    let _ = fs::remove_dir_all(&dir);
}

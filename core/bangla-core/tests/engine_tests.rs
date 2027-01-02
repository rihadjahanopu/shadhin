use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use bangla_core::{
    fold_bengali_key, layout_keycaps, load_config_dir, rescore_asr_sentence, save_config_dir,
    AppConfig, CandidateScale, Dict, Engine, EngineAction, FixedLayoutOptions, HotkeyBinding,
    KeyCode, KeyEvent, LayoutKind, LocaleVariant, Modifiers, PhoneticOptions, ThemeKind,
    VoiceStrictness, MAX_LEVENSHTEIN_QUERY_BYTES, MAX_RAW_BUFFER_LEN,
};
use proptest::prelude::*;
use unicode_normalization::UnicodeNormalization;

fn press_char(ch: char) -> KeyEvent {
    KeyEvent {
        code: KeyCode::Char,
        ascii: ch as u8,
        modifiers: Modifiers::empty(),
        is_press: true,
    }
}

fn press_code(code: KeyCode) -> KeyEvent {
    KeyEvent {
        code,
        ascii: 0,
        modifiers: Modifiers::empty(),
        is_press: true,
    }
}

fn type_str(engine: &mut Engine, s: &str) -> String {
    let mut committed = String::new();
    for ch in s.chars() {
        let ev = match ch {
            ' ' => press_code(KeyCode::Space),
            '\n' => press_code(KeyCode::Enter),
            _ => press_char(ch),
        };
        let act = engine.process_key(ev);
        if !act.commit.is_empty() {
            committed.push_str(&act.commit);
        }
    }
    let tail = engine.commit_preedit();
    if !tail.commit.is_empty() {
        committed.push_str(&tail.commit);
    }
    committed
}

fn smart_dict_engine() -> Engine {
    let mut engine = Engine::new();
    let mut cfg = AppConfig::default();
    cfg.phonetic.character_mode_default = false;
    engine.apply_config(&cfg);
    engine
}

#[test]
fn default_mode_is_literal_first_and_keeps_suggestions_at_slot_two_plus() {
    assert!(AppConfig::default().phonetic.character_mode_default);
    assert!(PhoneticOptions::default().character_mode_default);

    let mut engine = Engine::new();
    for (roman, literal, suggestion) in [
        ("sonni", "সন্নি", "সনি"),
        ("bristi", "ব্রিস্তি", "বৃষ্টি"),
        ("suru", "সুরু", "শুরু"),
        ("kosto", "কস্ত", "কষ্ট"),
        ("dhonnobad", "ধন্নবাদ", "ধন্যবাদ"),
    ] {
        engine.reset();
        for ch in roman.chars() {
            engine.process_key(press_char(ch));
        }
        assert_eq!(engine.preedit(), literal, "literal preedit for `{roman}`");
        assert_eq!(
            engine.candidates().first().map(String::as_str),
            Some(literal),
            "literal #1 for `{roman}`"
        );
        assert!(
            engine.candidates().iter().skip(1).any(|c| c == suggestion),
            "expected `{suggestion}` at #2+ for `{roman}`, got {:?}",
            engine.candidates()
        );
        let sp = engine.process_key(press_code(KeyCode::Space));
        assert_eq!(sp.commit, format!("{literal} "));
    }
}

#[test]
fn types_full_bengali_sentence_with_dictionary_ranking() {
    let mut engine = smart_dict_engine();
    let out = type_str(&mut engine, "kaj ki suru korte pari.");
    assert_eq!(out, "কাজ কি শুরু করতে পারি।");
}

#[test]
fn candidate_cycling_and_alt_selection_work() {
    let mut engine = smart_dict_engine();
    for ch in "korte".chars() {
        engine.process_key(press_char(ch));
    }
    assert!(engine.is_composing());
    assert!(!engine.candidates().is_empty());
    let first = engine.preedit().to_owned();
    assert_eq!(first, "করতে");

    let down = engine.process_key(press_code(KeyCode::Down));
    assert!(down.consume);
    assert_eq!(
        down.selected_candidate,
        1.min(down.candidates.len().saturating_sub(1))
    );

    // Reset and verify Alt+1 selects candidate 0 immediately.
    engine.reset();
    for ch in "suru".chars() {
        engine.process_key(press_char(ch));
    }
    let picked = engine.process_key(KeyEvent {
        code: KeyCode::Char,
        ascii: b'1',
        modifiers: Modifiers::ALT,
        is_press: true,
    });
    assert!(picked.consume);
    assert_eq!(picked.commit, "শুরু");
    assert!(!engine.is_composing());
}

#[test]
fn backspace_escape_and_ctrl_passthrough_work() {
    let mut engine = Engine::new();
    for ch in "ami".chars() {
        engine.process_key(press_char(ch));
    }
    assert_eq!(engine.preedit(), "আমি");

    let bs = engine.process_key(press_code(KeyCode::Backspace));
    assert!(bs.consume);
    assert_eq!(engine.raw_buffer(), "am");

    let ctrl_c = engine.process_key(KeyEvent {
        code: KeyCode::Char,
        ascii: b'c',
        modifiers: Modifiers::CTRL,
        is_press: true,
    });
    assert!(!ctrl_c.consume);

    let esc = engine.process_key(press_code(KeyCode::Escape));
    assert!(esc.consume);
    assert!(!engine.is_composing());
    assert!(engine.preedit().is_empty());

    // Backspace when empty is not consumed so host editor handles deletion normally.
    let empty_bs = engine.process_key(press_code(KeyCode::Backspace));
    assert!(!empty_bs.consume);
}

#[test]
fn bounded_levenshtein_handles_oversized_and_complex_queries_without_panic() {
    let dict = Dict::embedded();
    let long_query = "অআকখগঘঙচছজঝঞটঠডঢণতথদধনপফবভমযরলশষসহ".repeat(3);
    assert!(long_query.len() > MAX_LEVENSHTEIN_QUERY_BYTES);
    let fallback = dict.fuzzy_matches(&long_query, 2, 5);
    assert!(fallback.len() <= 5);

    // Query near byte limit with high edit distance still caps safely.
    let near_limit = "বাংলাদেশ".to_string();
    let results = dict.fuzzy_matches(&near_limit, 99, 5);
    assert!(results.iter().any(|c| c.word == "বাংলাদেশ"));
}

#[test]
fn mmap_dictionary_loads_from_disk_and_serves_engine() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let path: PathBuf = std::env::temp_dir().join(format!("bangla_mmap_{unique}.fst"));

    let seed = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/bn_seed.fst");
    if seed.exists() {
        fs::copy(&seed, &path).expect("copy seed fst");
        let mut engine = Engine::with_dict_path(&path).expect("load mmap fst");
        assert_eq!(type_str(&mut engine, "bangla"), "বাংলা");
        let _ = fs::remove_file(&path);
    }
}

#[test]
fn fixed_layouts_probhat_and_jatiya_emit_expected_characters() {
    let mut engine = Engine::new();
    engine.set_layout(LayoutKind::Probhat);
    let act_k = engine.process_key(press_char('k'));
    assert!(act_k.consume);
    assert_eq!(act_k.commit, "ক");

    let act_q = engine.process_key(press_char('q'));
    assert_eq!(act_q.commit, "দ");

    let act_bracket = engine.process_key(press_char('['));
    assert_eq!(act_bracket.commit, "ে");

    let act_nukta_r = engine.process_key(press_char('R'));
    assert_eq!(act_nukta_r.commit, "ড\u{09BC}");
    assert_eq!(
        act_nukta_r.commit,
        act_nukta_r.commit.nfc().collect::<String>()
    );

    engine.set_layout(LayoutKind::Jatiya);
    let act_j = engine.process_key(press_char('j'));
    assert!(act_j.consume);
    assert_eq!(act_j.commit, "ক");

    for layout in [LayoutKind::Probhat, LayoutKind::Jatiya] {
        engine.set_layout(layout);
        for b in 0x21u8..=0x7Eu8 {
            let act = engine.process_key(press_char(b as char));
            assert_eq!(act.commit, act.commit.nfc().collect::<String>());
        }
    }
}

#[test]
fn canonical_bengali_key_folding_matches_nukta_and_khanda_ta() {
    let dict = Dict::embedded();
    let precomposed_bari = "বা\u{09DC}ি";
    let decomposed_bari = "বাড\u{09BC}ি";
    assert_eq!(fold_bengali_key(precomposed_bari), decomposed_bari);
    assert!(dict.exact_freq(precomposed_bari).is_some());
    assert_eq!(
        dict.exact_freq(precomposed_bari),
        dict.exact_freq(decomposed_bari)
    );

    let legacy_khanda = "হঠাত\u{09CD}\u{200D}";
    assert_eq!(fold_bengali_key(legacy_khanda), "হঠাৎ");
    assert!(dict.exact_freq(legacy_khanda).is_some());
}

#[test]
fn session_recency_boosts_explicitly_selected_candidate() {
    let mut engine = smart_dict_engine();
    for ch in "suru".chars() {
        engine.process_key(press_char(ch));
    }
    assert!(engine.candidates().len() >= 2);
    let second = engine.candidates()[1].clone();
    let picked = engine.select_candidate(1).expect("select index 1");
    assert_eq!(picked.commit, second);

    // Next time `suru` is typed in the same session, `second` is promoted first.
    for ch in "suru".chars() {
        engine.process_key(press_char(ch));
    }
    assert_eq!(engine.candidates().first(), Some(&second));
}

#[test]
fn user_overlay_dictionary_and_session_bigrams_work() {
    let mut engine = smart_dict_engine();
    assert!(engine.add_user_word("কোটলিন", 10_000_000));

    for ch in "koTlin".chars() {
        engine.process_key(press_char(ch));
    }
    assert_eq!(
        engine.candidates().first().map(String::as_str),
        Some("কোটলিন")
    );
    engine.reset();

    // Teach bigram `"আমার" -> "বাসা"` even though `"ভাষা"` has higher unigram prior on `bhasha`.
    assert!(engine.add_user_word("হৃৎস্পন্দন", 500));
    for ch in "amar".chars() {
        engine.process_key(press_char(ch));
    }
    let sp = engine.process_key(press_code(KeyCode::Space));
    assert_eq!(sp.commit, "আমার ");
    assert_eq!(engine.last_committed_word(), "আমার");

    // Pick alternate candidate `"বাসা"` once after `"আমার"`.
    for ch in "bhasha".chars() {
        engine.process_key(press_char(ch));
    }
    if let Some(pos) = engine.candidates().iter().position(|c| c == "বাসা") {
        let picked = engine.select_candidate(pos).expect("pick বাসা");
        assert_eq!(picked.commit, "বাসা");
    }

    // Sentence boundary resets previous word context cleanly ('.' shows live '।' preview so '.`' -> '.').
    let dot = engine.process_key(press_char('.'));
    assert!(dot.consume);
    assert_eq!(dot.preedit, "।");
    let flushed_dot = engine.commit_preedit();
    assert_eq!(flushed_dot.commit, "।");
    assert_eq!(engine.last_committed_word(), "");

    // Live `.` + `` ` `` produces literal `.`, decimals `১.৫`, Numpad `.` -> `.`, `$` -> `৳`, `:` vs `:`+`` ` ``.
    assert_eq!(type_str(&mut engine, "D.` "), "ড. ");
    assert_eq!(type_str(&mut engine, "Dr.` "), "ড্র. ");
    assert_eq!(type_str(&mut engine, "1.`5 "), "১.৫ ");
    assert_eq!(type_str(&mut engine, ": :` $100"), "ঃ : ৳১০০");
    for ch in "ami".chars() {
        engine.process_key(press_char(ch));
    }
    let kp_dot = engine.process_key(KeyEvent {
        code: KeyCode::Char,
        ascii: b'.',
        modifiers: Modifiers::KEYPAD,
        is_press: true,
    });
    assert!(kp_dot.consume);
    assert_eq!(kp_dot.commit, "আমি.");

    // Unindexed custom word stays #1 over longer dictionary prefix matches on Space.
    for ch in "riha".chars() {
        engine.process_key(press_char(ch));
    }
    let custom_sp = engine.process_key(press_code(KeyCode::Space));
    assert_eq!(custom_sp.commit, "রিহা ");
}

#[test]
fn buffer_overflow_flushes_cleanly_at_max_raw_buffer_len() {
    let mut engine = Engine::new();
    let mut total_commits = String::new();
    for _ in 0..(MAX_RAW_BUFFER_LEN + 5) {
        let act: EngineAction = engine.process_key(press_char('k'));
        total_commits.push_str(&act.commit);
    }
    assert!(!total_commits.is_empty());
    assert!(engine.raw_buffer().len() <= MAX_RAW_BUFFER_LEN);
}

#[test]
fn config_ini_and_tsv_roundtrip_and_options_behavior() {
    let mut cfg = AppConfig {
        layout: LayoutKind::Probhat,
        theme: ThemeKind::AvroClassicBlue,
        candidate_scale: CandidateScale::Comfortable,
        locale: LocaleVariant::BnIn,
        mode_hotkey: HotkeyBinding::CtrlSpace,
        autocorrect_rules: vec![("brb".into(), "এখনি আসছি".into())],
        user_words: vec![("রাস্ট".into(), 900_000)],
        ..Default::default()
    };
    cfg.phonetic.pipe_to_dot = true;
    cfg.phonetic.tab_browses_candidates = false;
    cfg.fixed.modern_kar_reorder = false;
    cfg.fixed.bengali_numpad = false;

    let ini = cfg.to_ini();
    let mut parsed = AppConfig::from_ini(&ini);
    parsed.autocorrect_rules = cfg.autocorrect_rules.clone();
    parsed.user_words = cfg.user_words.clone();
    assert_eq!(parsed, cfg);

    let tmp_dir = std::env::temp_dir().join(format!(
        "bangla_cfg_test_{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    save_config_dir(&tmp_dir, &cfg).expect("save config dir");
    let loaded = load_config_dir(&tmp_dir);
    assert_eq!(loaded, cfg);

    let mut engine = Engine::new();
    let mut mtime = None;
    assert!(engine.reload_from_dir_if_changed(&tmp_dir, &mut mtime));
    assert!(!engine.reload_from_dir_if_changed(&tmp_dir, &mut mtime));

    // Classic pre-base kar reordering on Probhat: `i` (`ি`) + `k` (`ক`) -> `"কি"`
    let pre = engine.process_key(press_char('i'));
    assert!(pre.consume);
    assert_eq!(pre.preedit, "ি");
    assert_eq!(pre.commit, "");
    let committed = engine.process_key(press_char('k'));
    assert_eq!(committed.commit, "কি");

    // Classic Chandrabindu auto-fix: `i` (`ি`) + `>` (`ঁ`) + `k` (`ক`) -> `"কিঁ"`
    let pre2 = engine.process_key(press_char('i'));
    assert_eq!(pre2.preedit, "ি");
    let pre_cb = engine.process_key(press_char('>'));
    assert_eq!(pre_cb.preedit, "িঁ");
    let committed_cb = engine.process_key(press_char('k'));
    assert_eq!(committed_cb.commit, "কিঁ");

    // Disabled Bengali numpad leaves ASCII digits unconsumed
    let digit = engine.process_key(press_char('5'));
    assert!(!digit.consume);

    // Custom AutoCorrect & Pipe->Dot & Tab toggle in Phonetic mode
    engine.set_layout(LayoutKind::Phonetic);
    for ch in "brb".chars() {
        engine.process_key(press_char(ch));
    }
    assert_eq!(
        engine.candidates().first().map(String::as_str),
        Some("এখনি আসছি")
    );
    let tab = engine.process_key(press_code(KeyCode::Tab));
    assert!(
        !tab.consume,
        "Tab should pass through when tab_browses_candidates is false"
    );
    let pipe = engine.process_key(press_char('|'));
    assert_eq!(pipe.commit, "এখনি আসছি.");

    // Disabled dictionary prediction keeps direct literal transliteration
    engine.set_phonetic_options(PhoneticOptions {
        dictionary_prediction: false,
        auto_vowel_forming: false,
        ..PhoneticOptions::default()
    });
    assert_eq!(type_str(&mut engine, "ko"), "কঅ");

    // Layout keycaps exposed cleanly for UI viewer
    let caps = layout_keycaps(LayoutKind::Probhat);
    assert!(caps
        .iter()
        .any(|k| k.ascii_normal == 'k' && k.bengali_normal == "ক"));

    // Reset fixed defaults check
    engine.set_fixed_options(FixedLayoutOptions::default());
    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn voice_config_ini_and_asr_confusion_rescorer_work() {
    let mut cfg = AppConfig::default();
    assert!(AppConfig::default().voice.realtime_word_commit);
    cfg.voice.strictness = VoiceStrictness::Balanced;
    cfg.voice.abstain_threshold_pct = 78;
    cfg.voice.realtime_word_commit = false;
    cfg.voice.voice_hotkey = HotkeyBinding::CtrlAltV;
    cfg.voice.mic_device = "Built-in Mic".to_owned();
    let parsed = AppConfig::from_ini(&cfg.to_ini());
    assert_eq!(parsed.voice, cfg.voice);
    assert_eq!(parsed.onboarding_done, cfg.onboarding_done);
    // Legacy INIs lacking `onboarding_done` auto-skip the welcome wizard.
    let legacy = AppConfig::from_ini("layout=phonetic\n");
    assert!(legacy.onboarding_done);

    let dict = Dict::embedded();
    let user_words = vec![("রিহাদ".to_owned(), 950_000)];
    let ac = vec![("জিপিটি".to_owned(), "GPT".to_owned())];
    let rescored = rescore_asr_sentence("রিহাদ বা ং ল া এবং শবদ, মানুশ!", &dict, &user_words, &ac, None);
    assert!(rescored.text.contains("রিহাদ"), "got {}", rescored.text);
    assert!(rescored.text.contains("শব্দ,"), "got {}", rescored.text);
    assert!(rescored.text.contains("মানুষ!"), "got {}", rescored.text);
}

proptest! {
    #[test]
    fn arbitrary_ascii_keystrokes_never_panic_and_produce_nfc_utf8(
        bytes in proptest::collection::vec(any::<u8>(), 0..128)
    ) {
        let mut engine = Engine::new();
        for b in bytes {
            let code = match b % 16 {
                0..=10 => KeyCode::Char,
                11 => KeyCode::Backspace,
                12 => KeyCode::Space,
                13 => KeyCode::Enter,
                14 => KeyCode::Down,
                _ => KeyCode::Escape,
            };
            let act = engine.process_key(KeyEvent {
                code,
                ascii: b & 0x7f,
                modifiers: if b & 0x80 != 0 { Modifiers::SHIFT } else { Modifiers::empty() },
                is_press: true,
            });
            let pre_nfc: String = act.preedit.nfc().collect();
            let com_nfc: String = act.commit.nfc().collect();
            prop_assert_eq!(act.preedit, pre_nfc);
            prop_assert_eq!(act.commit, com_nfc);
        }
        let _ = HashMap::<String, usize>::new();
    }
}

#[test]
fn smart_cache_persists_frecency_prefix_and_clears_disk_file() {
    let dir = std::env::temp_dir().join(format!(
        "bangla_smart_cache_test_{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time")
            .as_nanos()
    ));
    fs::create_dir_all(&dir).expect("mkdir");

    {
        let mut engine = smart_dict_engine();
        engine.attach_cache_dir(&dir);
        assert!(engine.add_user_word("কোটলিন", 900_000));
        for _ in 0..4 {
            for ch in "koTlin".chars() {
                engine.process_key(press_char(ch));
            }
            let sp = engine.process_key(press_code(KeyCode::Space));
            assert!(sp.commit.contains("কোটলিন"), "got {}", sp.commit);
            engine.process_key(press_char('.'));
        }
        engine.flush_cache().expect("flush learned_cache.bin");
        assert!(dir.join(bangla_core::SMART_CACHE_FILENAME).is_file());
    }

    // Fresh Engine in a new session reloads persisted cache and autocompletes `koTl`.
    let mut reloaded = smart_dict_engine();
    reloaded.attach_cache_dir(&dir);
    assert!(reloaded.cache_stats().unigrams >= 1);
    for ch in "koTl".chars() {
        reloaded.process_key(press_char(ch));
    }
    assert!(
        reloaded.candidates().iter().any(|c| c == "কোটলিন"),
        "expected persisted completion in {:?}",
        reloaded.candidates()
    );

    reloaded.clear_learned_cache();
    assert_eq!(reloaded.cache_stats().unigrams, 0);
    assert!(!dir.join(bangla_core::SMART_CACHE_FILENAME).exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn trigram_and_bigram_next_word_prediction_never_hijacks_enter_or_backspace() {
    let mut engine = Engine::new();
    // Teach repeated trigram: `"আমি বাংলা ভালোবাসি।"`
    for _ in 0..3 {
        assert_eq!(
            type_str(&mut engine, "ami bangla bhalObasi."),
            "আমি বাংলা ভালোবাসি।"
        );
    }

    // Type `"ami bangla "` -> Space must commit word and float next-word standby (`"ভালোবাসি"`)
    // without touching preedit.
    for ch in "ami".chars() {
        engine.process_key(press_char(ch));
    }
    engine.process_key(press_code(KeyCode::Space));
    for ch in "bangla".chars() {
        engine.process_key(press_char(ch));
    }
    let after_sp = engine.process_key(press_code(KeyCode::Space));
    assert_eq!(after_sp.commit, "বাংলা ");
    assert!(after_sp.preedit.is_empty());
    assert!(
        after_sp.candidates.iter().any(|c| c == "ভালোবাসি"),
        "expected trigram next-word guess in {:?}",
        after_sp.candidates
    );

    // Pressing Enter directly in standby MUST pass through (`consume = false`) for real newlines!
    let enter_pass = engine.process_key(press_code(KeyCode::Enter));
    assert!(!enter_pass.consume);
    assert!(engine.candidates().is_empty());

    // Now test accepting via Down -> Space cleanly commits predicted word!
    for ch in "ami".chars() {
        engine.process_key(press_char(ch));
    }
    engine.process_key(press_code(KeyCode::Space));
    for ch in "bangla".chars() {
        engine.process_key(press_char(ch));
    }
    engine.process_key(press_code(KeyCode::Space));
    let picked = engine.process_key(press_code(KeyCode::Down));
    assert!(picked.consume);
    assert!(!picked.preedit.is_empty());
    let expected = picked.preedit.clone();
    let committed = engine.process_key(press_code(KeyCode::Space));
    assert_eq!(committed.commit, format!("{expected} "));
}

#[test]
fn fixed_layout_probhat_learns_words_completes_suffixes_and_predicts_next_word() {
    let mut engine = Engine::new();
    engine.set_layout(LayoutKind::Probhat);

    // Train `"বাংলা"` -> `"দেশ"` via external/phonetic context, then verify Probhat next-word + prefix!
    engine.record_external_sentence("আমি বাংলাদেশ ভালোবাসি।");

    // Type Probhat prefix `"বাং"` (`b`=`ব`, `a`=`া`, `L`=`ং`) -> shadow word should offer `"বাংলাদেশ"`.
    for ch in ['b', 'a', 'L'] {
        let act = engine.process_key(press_char(ch));
        assert!(act.consume);
    }
    assert!(
        engine.candidates().iter().any(|c| c == "বাংলাদেশ"),
        "expected Probhat prefix completion in {:?}",
        engine.candidates()
    );
    let idx = engine
        .candidates()
        .iter()
        .position(|c| c == "বাংলাদেশ")
        .expect("বাংলাদেশ");
    for _ in 0..=idx {
        engine.process_key(press_code(KeyCode::Down));
    }
    // Preedit displays ONLY the un-typed suffix (`"লাদেশ"`), avoiding duplicate committed `"বাং"`.
    assert_eq!(engine.preedit(), "লাদেশ");
    let finished = engine.process_key(press_code(KeyCode::Space));
    assert_eq!(finished.commit, "লাদেশ ");
    assert!(
        finished.candidates.iter().any(|c| c == "ভালোবাসি"),
        "expected Probhat next-word prediction in {:?}",
        finished.candidates
    );
}

#[test]
fn voice_external_sentence_trains_smart_word_cache() {
    let mut engine = smart_dict_engine();
    engine.record_external_sentence("আমার প্রিয় শহর চট্টগ্রাম।");
    for ch in "sohor".chars() {
        engine.process_key(press_char(ch));
    }
    let sp = engine.process_key(press_code(KeyCode::Space));
    assert!(
        sp.candidates.iter().any(|c| c == "চট্টগ্রাম"),
        "expected voice-trained bigram prediction after শহর, got {:?}",
        sp.candidates
    );
}

#[test]
fn f12_toggles_english_passthrough_and_bangla_and_flushes_preedit() {
    let mut engine = Engine::new();
    engine.set_bangla_mode(false);
    assert!(!engine.bangla_mode());

    // Normal English keys must pass straight through untouched when Bangla mode is off.
    let passthrough = engine.process_key(press_char('h'));
    assert!(!passthrough.consume);
    assert!(passthrough.preedit.is_empty());
    assert!(passthrough.commit.is_empty());

    // F12 switches into Bangla mode.
    let f12 = KeyEvent {
        code: KeyCode::Function,
        ascii: 12,
        modifiers: Modifiers::empty(),
        is_press: true,
    };
    let on = engine.process_key(f12);
    assert!(on.consume);
    assert!(engine.bangla_mode());

    // Now Roman typing composes Bangla cleanly.
    let a = engine.process_key(press_char('a'));
    assert!(a.consume);
    let m = engine.process_key(press_char('m'));
    assert!(m.consume);
    let i = engine.process_key(press_char('i'));
    assert!(i.consume);
    assert_eq!(i.preedit, "আমি");

    // Pressing F12 again flushes the active preedit cleanly and returns to English.
    let off = engine.process_key(f12);
    assert!(off.consume);
    assert_eq!(off.commit, "আমি");
    assert!(!engine.bangla_mode());
    assert!(engine.preedit().is_empty());

    let after = engine.process_key(press_char('x'));
    assert!(!after.consume);
}

#[test]
fn cycle_layout_hotkey_cycles_enabled_layouts() {
    let mut engine = Engine::new();
    let cfg = AppConfig {
        enabled_phonetic: true,
        enabled_probhat: true,
        enabled_jatiya: false,
        ..Default::default()
    };
    engine.apply_config(&cfg);
    assert_eq!(engine.layout(), LayoutKind::Phonetic);

    let ctrl_shift_l = KeyEvent {
        code: KeyCode::Char,
        ascii: b'l',
        modifiers: Modifiers::CTRL | Modifiers::SHIFT,
        is_press: true,
    };
    let a1 = engine.process_key(ctrl_shift_l);
    assert!(a1.consume);
    assert_eq!(engine.layout(), LayoutKind::Probhat);

    // Since Jatiya is disabled, next press wraps straight back to Phonetic.
    let a2 = engine.process_key(ctrl_shift_l);
    assert!(a2.consume);
    assert_eq!(engine.layout(), LayoutKind::Phonetic);
}

#[test]
fn trailing_dot_and_comma_preserve_explicit_candidate_pick() {
    let mut engine = Engine::new();
    for ch in "bhasha".chars() {
        engine.process_key(press_char(ch));
    }
    let idx = engine
        .candidates()
        .iter()
        .position(|c| c == "বাসা")
        .expect("বাসা alternative");
    for _ in 0..idx {
        engine.process_key(press_code(KeyCode::Down));
    }
    let after_dot = engine.process_key(press_char('.'));
    assert!(after_dot.consume);
    assert_eq!(after_dot.commit, "বাসা");
    assert_eq!(after_dot.preedit, "।");
    let end = engine.process_key(press_code(KeyCode::Space));
    assert_eq!(end.commit, "। ");
    assert!(end.candidates.is_empty());
}

#[test]
fn single_keys_case_sensitive_kars_and_rikar_never_get_hijacked() {
    let mut engine = smart_dict_engine();
    for (roman, expected) in [
        ("v", "ভ"),
        ("V", "ভ"),
        ("bh", "ভ"),
        ("va", "ভা"),
        ("vr", "ভ্র"),
        ("d", "দ"),
        ("T", "ট"),
        ("S", "শ"),
        ("Sh", "ষ"),
        ("N", "ণ"),
        ("z", "য"),
        ("ch", "ছ"),
        ("Dh", "ঢ"),
        ("Th", "ঠ"),
        ("o", "অ"),
        ("R", "ড\u{09BC}"),
        ("J", "\u{099C}\u{09BC}"),
        ("Z", "\u{09CD}য"),
        ("x", "ক্স"),
        ("I", "ঈ"),
        ("kI", "কী"),
        ("vI", "ভী"),
        ("rI", "রী"),
        ("nI", "নী"),
        ("tI", "তী"),
        ("kee", "কী"),
        ("kOI", "কৈ"),
        ("dU", "দূ"),
        ("rri", "ঋ"),
        ("rri`", "ৃ"),
        ("krri", "কৃ"),
        ("grriho", "গৃহ"),
        ("hrri", "হৃ"),
        ("vrri", "ভৃ"),
        ("gyan", "জ্ঞান"),
        ("krishi", "কৃষি"),
        ("krisok", "কৃষক"),
        ("prithibi", "পৃথিবী"),
        ("bristi", "বৃষ্টি"),
        ("hridoy", "হৃদয়"),
    ] {
        engine.reset();
        let got = type_str(&mut engine, roman);
        assert_eq!(
            got, expected,
            "expected `{roman}` -> `{expected}`, got `{got}`"
        );
    }
}

#[test]
fn avro_pdf_bare_conjuncts_omor_byakti_and_preview_modes_work() {
    use bangla_core::{
        compile_clean_wordlists_to_fst, sanitize_lexicon_token, AppConfig,
        USER_OVERLAY_FST_FILENAME,
    };
    use std::fs;
    use std::time::SystemTime;

    // 1. Smart Non-Forcing Dictionary mode: preserves bare conjuncts, lowercase-o `অমর`, and Avro shortcuts.
    let mut dict_eng = smart_dict_engine();
    for (roman, expected) in [
        ("omor", "অমর"),
        ("Omor", "ওমর"),
        ("kkhw", "ক্ষ্ব"),
        ("kkhN", "ক্ষ্ণ"),
        ("kkhm", "ক্ষ্ম"),
        ("ndhr", "ন্ধ্র"),
        ("byakti", "ব্যক্তি"),
        ("lokkhmi", "লক্ষ্মী"),
        ("cOUdhuri", "চৌধুরী"),
        ("aZromeTik", "অ্যারোমেটিক"),
        ("aZDmin", "অ্যাডমিন"),
        ("sof`t`OyZar", "সফটওয়্যার"),
        ("sof`T`OyZar", "সফটওয়্যার"),
        ("samia", "সামিয়া"),
        ("yahoo", "ইয়াহু"),
        ("t``", "ৎ"),
        ("bishwo", "বিশ্ব"),
        ("udwayI", "উদ্বায়ী"),
        ("ambia", "আম্বিয়া"),
        ("balb", "বাল্ব"),
        ("orrko", "অর্ক"),
        ("arrtonad", "আর্তনাদ"),
        ("orrthohIn", "অর্থহীন"),
        ("brahmoN", "ব্রাহ্মণ"),
        ("glOb", "গ্লোব"),
        ("okTOpas", "অক্টোপাস"),
        ("am`ra", "আমরা"),
        ("ek`Ta", "একটা"),
    ] {
        dict_eng.reset();
        let got = type_str(&mut dict_eng, roman);
        assert_eq!(
            got, expected,
            "Dict-mode PDF parity failed for `{roman}`: got `{got}`"
        );
    }

    // 2. Character First mode: preview shows dict hints while locking raw transliteration #1.
    let mut char_cfg = AppConfig::default();
    char_cfg.phonetic.show_preview = true;
    char_cfg.phonetic.dictionary_prediction = true;
    char_cfg.phonetic.character_mode_default = true;
    let mut char_eng = Engine::new();
    char_eng.apply_config(&char_cfg);
    for (roman, raw_expected, dict_hint) in [
        ("byakti", "ব্যাক্তি", "ব্যক্তি"),
        ("kosto", "কস্ত", "কষ্ট"),
        ("bhasha", "ভাশা", "ভাষা"),
    ] {
        char_eng.reset();
        for ch in roman.chars() {
            char_eng.process_key(press_char(ch));
        }
        assert_eq!(
            char_eng.preedit(),
            raw_expected,
            "Character-mode preedit must stay raw phonetic for `{roman}`"
        );
        assert!(
            char_eng.candidates().iter().any(|c| c == dict_hint),
            "Character-mode popup for `{roman}` should still suggest `{dict_hint}`, got {:?}",
            char_eng.candidates()
        );
        let committed = char_eng.commit_preedit();
        assert_eq!(committed.commit, raw_expected);
    }

    // 3. Classic Phonetic mode (No Suggestion Popup): hides popup and never rewrites raw preedit.
    let mut classic_cfg = AppConfig::default();
    classic_cfg.phonetic.show_preview = false;
    classic_cfg.phonetic.dictionary_prediction = true;
    let mut classic_eng = Engine::new();
    classic_eng.apply_config(&classic_cfg);
    classic_eng.reset();
    let classic_out = type_str(&mut classic_eng, "kosto");
    assert_eq!(classic_out, "কস্ত");
    assert!(classic_eng.candidates().is_empty());

    // 4. Local overlay FST sanitization, consensus filtering, and hot reload.
    assert_eq!(
        sanitize_lexicon_token("অকস্মাত্\u{200C}").as_deref(),
        Some("অকস্মাৎ")
    );
    assert_eq!(sanitize_lexicon_token("অংশুমান্\u{200C}"), None);
    assert_eq!(sanitize_lexicon_token("  |abandon|ত্যাগ করা  "), None);
    assert_eq!(sanitize_lexicon_token("eba.n"), None);
    assert_eq!(sanitize_lexicon_token("অই-১"), None);
    assert_eq!(sanitize_lexicon_token("ক্"), None);
    assert_eq!(sanitize_lexicon_token("অনায়াসে").as_deref(), Some("অনায়াসে"));
    assert_eq!(
        sanitize_lexicon_token("র\u{200D}\u{09CD}\u{09AF}াব").as_deref(),
        Some("র\u{200D}\u{09CD}\u{09AF}াব")
    );
    assert_eq!(
        sanitize_lexicon_token("বা\u{200D}ংলা").as_deref(),
        Some("বাংলা")
    );

    let dir = std::env::temp_dir().join(format!("shadhin_overlay_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir temp");
    let f1 = dir.join("list1.txt");
    let f2 = dir.join("list2.txt");
    fs::write(&f1, "অনায়াসে\nঅনতিবিলম্বে\nnoise-123\neba.n\nঅকস্মাত্\u{200C}\n").expect("f1");
    fs::write(&f2, "অনায়াসে\nকেবলফাইল২\nক্\n").expect("f2");

    let overlay_fst = dir.join(USER_OVERLAY_FST_FILENAME);
    let stats = compile_clean_wordlists_to_fst(&[f1.as_path(), f2.as_path()], &overlay_fst, 50, 2)
        .expect("consensus overlay build");
    assert_eq!(stats.written_words, 1);

    let mut ov_eng = Engine::new();
    let mut last_mtime: Option<SystemTime> = None;
    assert!(ov_eng.reload_from_dir_if_changed(&dir, &mut last_mtime));
    let (seed_n, ov_n) = ov_eng.dict_stats();
    assert!(seed_n > 90_000 && ov_n == 1);

    // Ensure common missing word `অনায়াসে` resolves cleanly once loaded via overlay FST.
    ov_eng.reset();
    let got_ov = type_str(&mut ov_eng, "onayase");
    assert_eq!(got_ov, "অনায়াসে");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn smart_emoji_shortcode_standby_inline_and_settings_disable_work() {
    let mut engine = smart_dict_engine();

    // 1. Shortcode mode: `:bd:` and `:smile ` commit emojis cleanly while preserving `: `, `:`+`` ` ``, and `du:kho`.
    assert_eq!(type_str(&mut engine, ":bd:"), "🇧🇩");
    engine.reset();
    assert_eq!(type_str(&mut engine, ":smile "), "😄 ");
    engine.reset();
    assert_eq!(type_str(&mut engine, ": :` "), "ঃ : ");
    engine.reset();
    assert_eq!(type_str(&mut engine, "du:kho"), "দুঃখ");

    // 2. Contextual post-word standby suggests emojis after trigger words without auto-selecting them.
    engine.reset();
    for ch in "Id ".chars() {
        let code = if ch == ' ' {
            KeyCode::Space
        } else {
            KeyCode::Char
        };
        engine.process_key(KeyEvent {
            code,
            ascii: ch as u8,
            modifiers: Modifiers::empty(),
            is_press: true,
        });
    }
    assert_eq!(engine.last_committed_word(), "ঈদ");
    assert!(
        engine.candidates().iter().any(|c| c == "🌙" || c == "🕌"),
        "expected Eid contextual emoji standby suggestions, got {:?}",
        engine.candidates()
    );
    // Typing next word ignores standby automatically without inserting emoji.
    assert_eq!(type_str(&mut engine, "mobarok"), "মোবারক");

    // 3. Inline word companion suggestion is ON by default (`valobasha` -> candidate list includes ❤️).
    engine.reset();
    for ch in "valobasha".chars() {
        engine.process_key(press_char(ch));
    }
    assert_eq!(
        engine.candidates().first().map(String::as_str),
        Some("ভালোবাসা")
    );
    assert!(
        engine.candidates().iter().any(|c| c == "❤️"),
        "expected inline ❤️ companion for ভালোবাসা, got {:?}",
        engine.candidates()
    );
    let mut cfg = AppConfig::default();
    engine.reset();
    for ch in "hasi".chars() {
        engine.process_key(press_char(ch));
    }
    assert_eq!(engine.candidates().first().map(String::as_str), Some("হাসি"));
    assert!(
        engine
            .candidates()
            .iter()
            .any(|c| c == "😊" || c == "😂" || c == "😄"),
        "expected inline emoji companion at tail of candidate list, got {:?}",
        engine.candidates()
    );

    // 4. Master kill-switch from Settings completely turns off ALL smart emoji suggestions.
    cfg.phonetic.smart_emoji_enabled = false;
    engine.apply_config(&cfg);
    engine.reset();
    for ch in ":bd".chars() {
        engine.process_key(press_char(ch));
    }
    assert!(!engine.candidates().iter().any(|c| c == "🇧🇩"));
    engine.reset();
    for ch in "Id ".chars() {
        let code = if ch == ' ' {
            KeyCode::Space
        } else {
            KeyCode::Char
        };
        engine.process_key(KeyEvent {
            code,
            ascii: ch as u8,
            modifiers: Modifiers::empty(),
            is_press: true,
        });
    }
    assert!(
        !engine.candidates().iter().any(|c| c == "🌙" || c == "🕌"),
        "master disable must suppress standby emoji suggestions, got {:?}",
        engine.candidates()
    );
    engine.reset();
    for ch in "hasi".chars() {
        engine.process_key(press_char(ch));
    }
    assert!(
        !engine
            .candidates()
            .iter()
            .any(|c| c == "😊" || c == "😂" || c == "😄"),
        "master disable must suppress inline emoji companion"
    );

    // 5. INI config roundtrip includes emoji & jo_nukta_shift_j fields cleanly.
    cfg.phonetic.jo_nukta_shift_j = false;
    let ini = cfg.to_ini();
    let mut round = AppConfig::from_ini(&ini);
    round.emoji_copy_fallback = cfg.emoji_copy_fallback;
    assert_eq!(round.phonetic, cfg.phonetic);
    assert_eq!(round.emoji_picker_hotkey, cfg.emoji_picker_hotkey);

    // 6. Apostrophe flushes phonetic preedit instead of forming `ৎ` (`t'` -> `ত'`).
    engine.reset();
    let t_ap = type_str(&mut engine, "t'");
    assert_eq!(t_ap, "ত'");
    assert_eq!(type_str(&mut engine, "t``"), "ৎ");
}

#[test]
fn speculative_typos_prefixes_recent_picks_and_user_dict_never_hijack_literal_input() {
    let mut engine = smart_dict_engine();

    // 1. Default non-forcing mode: geminate names & absent words stay exact at #1 / preedit,
    //    while `Space` commits exactly what the user typed (smart guesses stay at #2+).
    for (roman, literal_expected, must_suggest) in [
        ("sonni", "সন্নি", Some("সনি")),
        ("munni", "মুন্নি", None),
        ("tonni", "তন্নি", None),
        ("rabbi", "রাব্বি", None),
        ("bappa", "বাপ্পা", None),
        ("jannat", "জান্নাত", None),
        ("bnagla", "বনাগ্লা", Some("বাংলা")),
        ("kemonn", "কেমন্ন", Some("কেমন")),
    ] {
        engine.reset();
        for ch in roman.chars() {
            engine.process_key(press_char(ch));
        }
        assert_eq!(
            engine.preedit(),
            literal_expected,
            "preedit hijacked for `{roman}`: candidates={:?}",
            engine.candidates()
        );
        assert_eq!(
            engine.candidates().first().map(String::as_str),
            Some(literal_expected),
            "candidate #1 hijacked for `{roman}`: candidates={:?}",
            engine.candidates()
        );
        if let Some(hint) = must_suggest {
            assert!(
                engine.candidates().iter().skip(1).any(|c| c == hint),
                "expected `{hint}` suggested at #2+ for `{roman}`, got {:?}",
                engine.candidates()
            );
        }
        let sp = engine.process_key(press_code(KeyCode::Space));
        assert_eq!(
            sp.commit,
            format!("{literal_expected} "),
            "Space must commit literal `{literal_expected}` for `{roman}`"
        );
        if roman == "rabbi" {
            let cps: Vec<u32> = sp.commit.trim_end().chars().map(|c| c as u32).collect();
            assert_eq!(
                cps,
                vec![0x09B0, 0x09BE, 0x09AC, 0x09CD, 0x09AC, 0x09BF],
                "rabbi must emit clean NFC রাব্বি with zero stray ZWJ/ZWNJ"
            );
        }
    }

    // 2. Global `recent_picks` isolation: picking `সনি` for `soni` must NEVER hijack `sonni`.
    engine.reset();
    for ch in "soni".chars() {
        engine.process_key(press_char(ch));
    }
    if let Some(idx) = engine.candidates().iter().position(|c| c == "সনি") {
        let _ = engine.select_candidate(idx);
    }
    for ch in "sonni".chars() {
        engine.process_key(press_char(ch));
    }
    assert_eq!(
        engine.preedit(),
        "সন্নি",
        "recent pick `সনি` leaked from `soni` into `sonni`: {:?}",
        engine.candidates()
    );
    engine.reset();

    // 3. `user_dict` leak guard: custom word matching via RomanTypo/Prefix must NEVER hijack #1.
    let mut u_eng = smart_dict_engine();
    assert!(u_eng.add_user_word("সনি", 1_000_000));
    assert!(u_eng.add_user_word("সন্নিবেশিত", 1_000_000));
    for ch in "sonni".chars() {
        u_eng.process_key(press_char(ch));
    }
    assert_eq!(
        u_eng.preedit(),
        "সন্নি",
        "user_dict leaked into unrelated `sonni`: {:?}",
        u_eng.candidates()
    );
    u_eng.reset();

    // 4. Exact same `(raw, chosen)` habit STILL promotes deliberately when picked for `sonni`.
    let mut habit_eng = smart_dict_engine();
    for ch in "sonni".chars() {
        habit_eng.process_key(press_char(ch));
    }
    let soni_pos = habit_eng
        .candidates()
        .iter()
        .position(|c| c == "সনি")
        .expect("সনি suggested for sonni");
    assert!(soni_pos >= 1);
    let _ = habit_eng.select_candidate(soni_pos);
    for ch in "sonni".chars() {
        habit_eng.process_key(press_char(ch));
    }
    assert_eq!(
        habit_eng.candidates().first().map(String::as_str),
        Some("সনি"),
        "explicit pick for exact `sonni` key should be remembered"
    );

    // 5. Opt-in `auto_apply_typo_correction = true` restores aggressive #1 typo replacement.
    let mut opt_cfg = AppConfig::default();
    opt_cfg.phonetic.character_mode_default = false;
    opt_cfg.phonetic.auto_apply_typo_correction = true;
    let mut opt_eng = Engine::new();
    opt_eng.apply_config(&opt_cfg);
    for ch in "bnagla".chars() {
        opt_eng.process_key(press_char(ch));
    }
    assert_eq!(
        opt_eng.candidates().first().map(String::as_str),
        Some("বাংলা"),
        "opt-in typo auto-replace should promote বাংলা"
    );

    // 6. Literal-First mode (`character_mode_default = true`) keeps #1 literal AND still surfaces
    //    smart typo suggestions at #2+.
    let mut lit_cfg = AppConfig::default();
    lit_cfg.phonetic.character_mode_default = true;
    let mut lit_eng = Engine::new();
    lit_eng.apply_config(&lit_cfg);
    for ch in "sonni".chars() {
        lit_eng.process_key(press_char(ch));
    }
    assert_eq!(lit_eng.preedit(), "সন্নি");
    assert!(lit_eng.candidates().iter().skip(1).any(|c| c == "সনি"));
    lit_eng.reset();
    for ch in "bnagla".chars() {
        lit_eng.process_key(press_char(ch));
    }
    assert_eq!(lit_eng.preedit(), "বনাগ্লা");
    assert!(lit_eng.candidates().iter().skip(1).any(|c| c == "বাংলা"));
}

#[test]
fn autocorrect_dynamic_snippets_preserve_bengali_digits_under_ascii_numeral_mode() {
    use bangla_core::{
        current_unix_secs, expand_snippet_placeholders, expand_snippet_placeholders_with_offset,
        NumeralMode,
    };

    // 1. Explicit local timezone offset (UTC+06:00) rolls both time and midnight date accurately.
    let late_utc = 1_798_322_400; // 2026-12-26 22:00:00 UTC -> 2026-12-27 04:00:00 +06:00
    assert_eq!(
        expand_snippet_placeholders_with_offset(
            "{date} {date_bn} {time} {time_bn} {year}",
            late_utc,
            21_600
        ),
        "2026-12-27 ২৭ ডিসেম্বর ২০২৬ 04:00 ০৪:০০ 2026"
    );

    // 2. Under NumeralMode::Ascii, AutoCorrect templates using `{date_bn}` / `{time_bn}` must keep
    //    their Bengali digits intact on preedit, candidate #1, and Space commit (including punctuation tail).
    let mut cfg = AppConfig::default();
    cfg.phonetic.auto_correct = true;
    cfg.numeral_mode = NumeralMode::Ascii;
    cfg.autocorrect_rules = vec![
        ("today".to_owned(), "আজ {date_bn}".to_owned()),
        ("tmbn".to_owned(), "{time_bn}".to_owned()),
        ("tm".to_owned(), "{time}".to_owned()),
        ("dt".to_owned(), "{date}".to_owned()),
    ];
    let mut eng = Engine::new();
    eng.apply_config(&cfg);

    let now = current_unix_secs();
    let expected_today = expand_snippet_placeholders("আজ {date_bn}", now);
    let committed_today = type_str(&mut eng, "today ");
    assert_eq!(
        committed_today,
        format!("{expected_today} "),
        "today should expand cleanly and keep Bengali digits under NumeralMode::Ascii"
    );
    assert!(
        !committed_today.chars().any(|c| c.is_ascii_digit()),
        "Bengali date snippet must not be downgraded to ASCII digits: {committed_today:?}"
    );

    eng.reset();
    let expected_tmbn = expand_snippet_placeholders("{time_bn}", current_unix_secs());
    let committed_tmbn_punct = type_str(&mut eng, "tmbn, ");
    assert_eq!(
        committed_tmbn_punct,
        format!("{expected_tmbn}, "),
        "trailing punctuation must still preserve Bengali digits for AutoCorrect hit"
    );
}

#[test]
fn codemix_passthrough_works_live_in_default_literal_first_mode() {
    let mut eng = Engine::new();
    assert!(AppConfig::default().phonetic.character_mode_default);
    assert!(AppConfig::default().phonetic.smart_english_passthrough);

    // 1. Live URLs, domains, emails, identifiers, and acronyms stay English at #1 in default mode.
    for token in [
        "google.com",
        "google.com.",
        "google.co.uk",
        "google.com/search?q=bangla",
        "https://shadhin.dev/docs",
        "http://localhost:8080/api",
        "user@gmail.com",
        "rihad.jahan@shadhin.dev",
        "snake_case",
        "myFunction",
        "API",
        "PDF",
    ] {
        eng.reset();
        let typed = format!("{token} ");
        let out = type_str(&mut eng, &typed);
        assert_eq!(
            out, typed,
            "default Literal-First mode must pass through `{token}` cleanly"
        );
    }

    // 2. Backspace while typing a domain remains fully reversible.
    eng.reset();
    for ch in "google.com".chars() {
        eng.process_key(press_char(ch));
    }
    assert_eq!(eng.preedit(), "google.com");
    assert!(eng.candidates().len() >= 2);
    eng.process_key(press_code(KeyCode::Backspace));
    assert_eq!(eng.preedit(), "google.co");
    eng.process_key(press_code(KeyCode::Backspace));
    eng.process_key(press_code(KeyCode::Backspace));
    assert!(
        eng.preedit().ends_with('।'),
        "expected pending danda after backspacing to `google.`, got {:?}",
        eng.preedit()
    );
    eng.process_key(press_code(KeyCode::Backspace));
    assert!(!eng.preedit().ends_with('।'));

    // 3. Lowercase tech words stay #2+ and never hijack Bengali literal #1.
    for word in ["git", "wifi"] {
        eng.reset();
        for ch in word.chars() {
            eng.process_key(press_char(ch));
        }
        assert_ne!(
            eng.candidates().first().map(String::as_str),
            Some(word),
            "lowercase tech word `{word}` must not hijack Bengali #1"
        );
        assert!(
            eng.candidates().iter().skip(1).any(|c| c == word),
            "lowercase tech word `{word}` should stay selectable at #2+, got {:?}",
            eng.candidates()
        );
    }

    // 4. Normal Bengali sentence-ending `.` and forgotten space (`ami.tumi`) keep `।`.
    eng.reset();
    assert_eq!(type_str(&mut eng, "ami. "), "আমি। ");
    eng.reset();
    assert_eq!(type_str(&mut eng, "ami.tumi "), "আমি।তুমি ");
    eng.reset();
    assert_eq!(type_str(&mut eng, "ami.tumi. "), "আমি।তুমি। ");
    eng.reset();
    assert_eq!(type_str(&mut eng, "ami... "), "আমি… ");

    // 5. Turning off `smart_english_passthrough` disables pass-through cleanly.
    let mut off_cfg = AppConfig::default();
    off_cfg.phonetic.smart_english_passthrough = false;
    eng.apply_config(&off_cfg);
    eng.reset();
    assert_ne!(type_str(&mut eng, "google.com "), "google.com ");
    eng.reset();
    assert_ne!(type_str(&mut eng, "API "), "API ");
}

#[test]
fn config_revision_reload_and_mid_word_recompute_preserve_buffer() {
    use bangla_core::{config_dir_revision, save_config_dir_with_revision, NumeralMode};

    let dir = std::env::temp_dir().join(format!("shadhin_live_reload_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");

    let mut cfg = AppConfig::default();
    let rev1 = save_config_dir_with_revision(&dir, &cfg).expect("save1");
    let mut engine = Engine::new();
    let mut last_rev = None;

    // Initial load picks up rev1 cleanly.
    assert!(engine
        .reload_from_dir_if_revision_changed(&dir, &mut last_rev)
        .is_some());
    assert_eq!(last_rev, Some(rev1));
    // Unchanged revision skips re-reading disk.
    assert!(engine
        .reload_from_dir_if_revision_changed(&dir, &mut last_rev)
        .is_none());

    // Type a partial phonetic buffer (`bristi`) under default Literal-First mode.
    for ch in "bristi".chars() {
        engine.process_key(press_char(ch));
    }
    assert_eq!(engine.preedit(), "ব্রিস্তি");

    // Flip to Smart Dictionary Mode immediately (same tick) and reload mid-word!
    cfg.phonetic.character_mode_default = false;
    cfg.autocorrect_rules
        .push(("shdn".to_owned(), "স্বাধীন".to_owned()));
    let rev2 = save_config_dir_with_revision(&dir, &cfg).expect("save2");
    assert_ne!(rev1, rev2);
    let reloaded = engine
        .reload_from_dir_if_revision_changed(&dir, &mut last_rev)
        .expect("must reload rev2 even on same timestamp tick");
    assert!(!reloaded.phonetic.character_mode_default);
    assert_eq!(engine.raw_buffer(), "bristi");
    assert_eq!(engine.preedit(), "বৃষ্টি");

    // External edit to settings.ini without bumping config_epoch.seq still triggers reload.
    let mut raw_ini = cfg.to_ini();
    raw_ini = raw_ini.replace("numeral_mode=bengali", "numeral_mode=ascii");
    std::fs::write(dir.join("settings.ini"), raw_ini.as_bytes()).expect("external edit");
    assert_ne!(config_dir_revision(&dir), Some(rev2));
    let ext = engine
        .reload_from_dir_if_revision_changed(&dir, &mut last_rev)
        .expect("must detect external edit via fingerprint");
    assert_eq!(ext.numeral_mode, NumeralMode::Ascii);

    // Committing after reload honors newly loaded AutoCorrect rule immediately.
    engine.reset();
    assert_eq!(type_str(&mut engine, "shdn "), "স্বাধীন ");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sylheti_phonetic_layout_dict_conjuncts_codemix_and_cycle_work() {
    let mut engine = Engine::new();
    let mut cfg = AppConfig::default();
    assert!(!cfg.enabled_sylheti_phonetic);
    cfg.enabled_sylheti_phonetic = true;
    cfg.layout = LayoutKind::SylhetiPhonetic;
    engine.apply_config(&cfg);

    // 1. Embedded SYFST001 Syloti dictionary loads lazily and holds 90k+ converted + core entries.
    assert!(
        engine.syloti_dict_len() >= 90_000,
        "expected >= 90k Syloti entries, got {}",
        engine.syloti_dict_len()
    );

    // 2. Literal-First mode keeps raw transliteration at #1 and authentic Syloti spelling at #2+.
    for ch in "siloTi".chars() {
        engine.process_key(press_char(ch));
    }
    assert_eq!(engine.preedit(), "ꠡꠤꠟꠐꠤ");
    assert!(
        engine.candidates().iter().skip(1).any(|c| c == "ꠍꠤꠟꠐꠤ"),
        "expected ꠍꠤꠟꠐꠤ in suggestions, got {:?}",
        engine.candidates()
    );

    // 3. Conjuncts (`U+A806`), alternate hasanta (`U+A82C`), numerals (`০–৯`), and Bengali danda.
    engine.reset();
    assert_eq!(
        type_str(&mut engine, "amar sonar bangla. "),
        "ꠀꠝꠣꠞ ꠡꠘꠣꠞ ꠛꠣꠋꠟꠣ। "
    );
    engine.reset();
    assert_eq!(type_str(&mut engine, "kto t`` rlo 2026 "), "ꠇ꠆ꠔ ꠔ꠬ ꠞ꠆ꠟ ২০২৬ ");

    // 4. Smart Dictionary mode promotes `ꠍꠤꠟꠐꠤ` to #1 cleanly.
    cfg.phonetic.character_mode_default = false;
    engine.apply_config(&cfg);
    engine.reset();
    for ch in "siloTi".chars() {
        engine.process_key(press_char(ch));
    }
    assert_eq!(engine.preedit(), "ꠍꠤꠟꠐꠤ");

    // 5. Live URL / email / acronym pass-through works identically in Sylheti Phonetic.
    engine.reset();
    assert_eq!(type_str(&mut engine, "google.com "), "google.com ");
    engine.reset();
    assert_eq!(type_str(&mut engine, "user@gmail.com "), "user@gmail.com ");

    // 6. Config INI round-trip preserves `sylheti_phonetic`, `enabled_sylheti_phonetic`, `syloti_font`.
    let ini = cfg.to_ini();
    let parsed = AppConfig::from_ini(&ini);
    assert_eq!(parsed.layout, LayoutKind::SylhetiPhonetic);
    assert!(parsed.enabled_sylheti_phonetic);
    assert_eq!(parsed.syloti_font, "Noto Sans Syloti Nagri");

    // 7. Layout cycling visits SylhetiPhonetic when enabled.
    engine.set_layout(LayoutKind::Phonetic);
    let _ = engine.cycle_enabled_layout();
    assert_eq!(engine.layout(), LayoutKind::SylhetiPhonetic);

    // 8. Arbitrary ASCII input never panics and yields valid NFC UTF-8.
    engine.reset();
    let mut all = String::new();
    for b in 0x20u8..=0x7Eu8 {
        let act = engine.process_key(press_char(b as char));
        all.push_str(&act.commit);
    }
    all.push_str(&engine.commit_preedit().commit);
    assert_eq!(all, all.nfc().collect::<String>());
}

#[test]
fn syloti_nagri_never_leaks_into_bengali_suggestions() {
    let mut cfg = AppConfig {
        enabled_sylheti_phonetic: true,
        layout: LayoutKind::SylhetiPhonetic,
        ..AppConfig::default()
    };
    cfg.phonetic.character_mode_default = false;
    cfg.phonetic.smart_cache_enabled = true;
    cfg.phonetic.enable_bigrams = true;
    cfg.phonetic.next_word_prediction = true;
    cfg.phonetic.learn_roman_picks = true;
    cfg.phonetic.auto_correct = true;

    let mut engine = Engine::new();
    engine.apply_config(&cfg);
    engine.add_user_word("ꠍꠤꠟꠐꠤ", 99_999);
    engine.add_user_word("বাংলাꠍ", 99_999);
    engine.add_autocorrect_rule("amar", "ꠀꠝꠣꠞ");

    // 1. Type and commit multiple Syloti Nagri words in Sylheti Phonetic mode.
    let out = type_str(&mut engine, "amar bangla siloTi ");
    assert!(out.contains("ꠀꠝꠣꠞ"));
    assert!(engine.last_committed_word().is_empty());

    // 2. Also simulate an external mixed-script sentence commit.
    engine.record_external_sentence("আমার ꠍꠤꠟꠐꠤ বাংলাꠍ কাজ");
    assert_eq!(engine.cache_stats().roman_picks, 0);

    // 3. Switch across all Bengali layouts and assert zero Syloti Nagri candidates ever appear.
    let assert_no_syloti = |label: &str, eng: &Engine| {
        assert!(
            !bangla_core::contains_syloti_nagri(eng.preedit()),
            "Syloti leaked into preedit in {label}: {:?}",
            eng.preedit()
        );
        for c in eng.candidates() {
            assert!(
                !bangla_core::contains_syloti_nagri(c),
                "Syloti leaked into candidates in {label}: {:?}",
                eng.candidates()
            );
        }
    };

    for layout in [
        LayoutKind::Phonetic,
        LayoutKind::Probhat,
        LayoutKind::Jatiya,
    ] {
        engine.set_layout(LayoutKind::SylhetiPhonetic);
        let _ = type_str(&mut engine, "amar ");
        assert!(engine.last_committed_word().is_empty());
        engine.set_layout(layout);
        assert!(engine.last_committed_word().is_empty());
        if layout == LayoutKind::Phonetic {
            for probe in ["amar", "bangla", "siloTi", "kaj"] {
                engine.reset();
                for ch in probe.chars() {
                    engine.process_key(press_char(ch));
                }
                assert_no_syloti(&format!("Phonetic({probe})"), &engine);
                let _ = engine.process_key(press_code(KeyCode::Space));
                assert_no_syloti(&format!("Phonetic-standby({probe})"), &engine);
            }
        } else {
            engine.reset();
            for ch in "kjb".chars() {
                engine.process_key(press_char(ch));
            }
            assert_no_syloti(&format!("{layout:?}"), &engine);
        }
    }

    // 4. Sylheti Phonetic itself continues working normally.
    engine.set_layout(LayoutKind::SylhetiPhonetic);
    for ch in "siloTi".chars() {
        engine.process_key(press_char(ch));
    }
    assert!(engine.candidates().iter().any(|c| c == "ꠍꠤꠟꠐꠤ"));
}

#[test]
fn hard_conjunct_and_matra_clusters_commit_exact_nfc_on_space() {
    // Covers geminates + trailing pre-base `ি` (the exact class broken by GNU FreeFont),
    // primary ligatures (`ক্ষ`), and multi-consonant conjuncts in both default literal-first
    // and smart-dict modes.
    let cases: &[(&str, &str)] = &[
        ("rabbi", "রাব্বি"),
        ("abbu", "আব্বু"),
        ("nobboi", "নব্বই"),
        ("shikkha", "শিক্ষা"),
        ("buddhi", "বুদ্ধি"),
        ("bappa", "বাপ্পা"),
        ("jannat", "জান্নাত"),
    ];
    for smart in [false, true] {
        let mut engine = if smart {
            smart_dict_engine()
        } else {
            Engine::new()
        };
        for &(roman, expected) in cases {
            engine.reset();
            for ch in roman.chars() {
                engine.process_key(press_char(ch));
            }
            let pre = engine.preedit().to_owned();
            assert_eq!(
                pre, expected,
                "preedit mismatch for `{roman}` (smart={smart})"
            );
            let sp = engine.process_key(press_code(KeyCode::Space));
            assert_eq!(
                sp.commit,
                format!("{expected} "),
                "Space must commit verbatim NFC `{expected} ` for `{roman}` (smart={smart})"
            );
            assert!(
                !sp.commit.contains('\u{200C}') && !sp.commit.contains('\u{200D}'),
                "stray ZWJ/ZWNJ emitted for `{roman}`: {:?}",
                sp.commit.chars().map(|c| c as u32).collect::<Vec<_>>()
            );
        }
    }
    // Verify exact NFC sequence of রাব্বি (`র + া + ব + ্ + ব + ি + ' '`).
    let mut engine = Engine::new();
    for ch in "rabbi".chars() {
        engine.process_key(press_char(ch));
    }
    let sp = engine.process_key(press_code(KeyCode::Space));
    let cps: Vec<u32> = sp.commit.chars().map(|c| c as u32).collect();
    assert_eq!(
        cps,
        vec![0x09B0, 0x09BE, 0x09AC, 0x09CD, 0x09AC, 0x09BF, 0x0020]
    );
}

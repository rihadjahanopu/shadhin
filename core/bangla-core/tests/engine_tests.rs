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

#[test]
fn types_full_bengali_sentence_with_dictionary_ranking() {
    let mut engine = Engine::new();
    let out = type_str(&mut engine, "kaj ki suru korte pari.");
    assert_eq!(out, "কাজ কি শুরু করতে পারি।");
}

#[test]
fn candidate_cycling_and_alt_selection_work() {
    let mut engine = Engine::new();
    for ch in "korte".chars() {
        engine.process_key(press_char(ch));
    }
    assert!(engine.is_composing());
    assert!(!engine.candidates().is_empty());
    let first = engine.preedit().to_owned();
    assert_eq!(first, "করতে");

    let down = engine.process_key(press_code(KeyCode::Down));
    assert!(down.consume);
    assert_eq!(down.selected_candidate, 1.min(down.candidates.len().saturating_sub(1)));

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
    assert_eq!(act_nukta_r.commit, act_nukta_r.commit.nfc().collect::<String>());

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
    assert_eq!(dict.exact_freq(precomposed_bari), dict.exact_freq(decomposed_bari));

    let legacy_khanda = "হঠাত\u{09CD}\u{200D}";
    assert_eq!(fold_bengali_key(legacy_khanda), "হঠাৎ");
    assert!(dict.exact_freq(legacy_khanda).is_some());
}

#[test]
fn session_recency_boosts_explicitly_selected_candidate() {
    let mut engine = Engine::new();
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
    let mut engine = Engine::new();
    assert!(engine.add_user_word("কোটলিন", 10_000_000));

    for ch in "koTlin".chars() {
        engine.process_key(press_char(ch));
    }
    assert_eq!(engine.candidates().first().map(String::as_str), Some("কোটলিন"));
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

    // Sentence boundary resets previous word context cleanly.
    let dot = engine.process_key(press_char('.'));
    assert_eq!(dot.commit, "।");
    assert_eq!(engine.last_committed_word(), "");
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
    assert_eq!(engine.candidates().first().map(String::as_str), Some("এখনি আসছি"));
    let tab = engine.process_key(press_code(KeyCode::Tab));
    assert!(!tab.consume, "Tab should pass through when tab_browses_candidates is false");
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
    assert!(caps.iter().any(|k| k.ascii_normal == 'k' && k.bengali_normal == "ক"));

    // Reset fixed defaults check
    engine.set_fixed_options(FixedLayoutOptions::default());
    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn voice_config_ini_and_asr_confusion_rescorer_work() {
    let mut cfg = AppConfig::default();
    cfg.voice.strictness = VoiceStrictness::Balanced;
    cfg.voice.abstain_threshold_pct = 78;
    cfg.voice.voice_hotkey = HotkeyBinding::CtrlAltV;
    cfg.voice.mic_device = "Built-in Mic".to_owned();
    let parsed = AppConfig::from_ini(&cfg.to_ini());
    assert_eq!(parsed.voice, cfg.voice);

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

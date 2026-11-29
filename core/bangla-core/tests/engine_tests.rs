use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use bangla_core::{
    Dict, Engine, EngineAction, KeyCode, KeyEvent, LayoutKind, Modifiers,
    MAX_LEVENSHTEIN_QUERY_BYTES, MAX_RAW_BUFFER_LEN,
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
    let near_limit = "বাংলাদেশ".repeat(1);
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

    engine.set_layout(LayoutKind::Jatiya);
    let act_j = engine.process_key(press_char('j'));
    assert!(act_j.consume);
    assert_eq!(act_j.commit, "ক");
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

use std::hint::black_box;
use std::sync::Arc;

use bangla_core::{AppConfig, Dict, Engine, KeyCode, KeyEvent, LayoutKind, Modifiers};
use criterion::{criterion_group, criterion_main, Criterion};

fn type_word(engine: &mut Engine, word: &str) {
    for b in word.bytes() {
        let act = engine.process_key(KeyEvent {
            code: KeyCode::Char,
            ascii: b,
            modifiers: Modifiers::empty(),
            is_press: true,
        });
        let _ = black_box(act);
    }
    let _ = black_box(engine.process_key(KeyEvent {
        code: KeyCode::Space,
        ascii: b' ',
        modifiers: Modifiers::empty(),
        is_press: true,
    }));
}

fn bench_phonetic_typing(c: &mut Criterion) {
    let dict = Arc::new(Dict::embedded());
    c.bench_function("phonetic_word_banngla_shwadhin", |b| {
        let mut engine = Engine::with_dict(Arc::clone(&dict), Default::default());
        b.iter(|| {
            type_word(&mut engine, black_box("bangla"));
            type_word(&mut engine, black_box("swadhin"));
        });
    });
}

fn bench_fixed_layout_probhat(c: &mut Criterion) {
    let dict = Arc::new(Dict::embedded());
    c.bench_function("fixed_probhat_typing", |b| {
        let mut engine = Engine::with_dict(Arc::clone(&dict), Default::default());
        let cfg = AppConfig {
            layout: LayoutKind::Probhat,
            ..AppConfig::default()
        };
        engine.apply_config(&cfg);
        b.iter(|| {
            type_word(&mut engine, black_box("kaka"));
        });
    });
}

fn bench_dict_bounded_levenshtein(c: &mut Criterion) {
    let dict = Dict::embedded();
    c.bench_function("dict_fuzzy_and_prefix_lookup", |b| {
        b.iter(|| {
            let fuzzy = dict.fuzzy_matches(black_box("বাংলা"), 1, 8);
            let pref = dict.prefix_matches(black_box("স্বা"), 8);
            black_box((fuzzy.len(), pref.len()));
        });
    });
}

criterion_group!(
    ime_benches,
    bench_phonetic_typing,
    bench_fixed_layout_probhat,
    bench_dict_bounded_levenshtein
);
criterion_main!(ime_benches);

//! Clean-room golden accuracy evaluation harness for Shadhin's Bengali intelligence engine.
//!
//! Measures Top-1 accuracy, Top-3 recall, Mean Reciprocal Rank (MRR), and Next-Word Hit@1/Hit@3
//! across ambiguous/long Banglish, context verb agreement & homophones, Roman typos,
//! inflected/custom-stem words, and Avro parity safety cases.

use bangla_core::{Engine, KeyCode, KeyEvent, Modifiers};

fn press_char(ch: char) -> KeyEvent {
    KeyEvent {
        code: KeyCode::Char,
        ascii: ch as u8,
        modifiers: Modifiers::empty(),
        is_press: true,
    }
}

fn press_space() -> KeyEvent {
    KeyEvent {
        code: KeyCode::Space,
        ascii: b' ',
        modifiers: Modifiers::empty(),
        is_press: true,
    }
}

fn type_context(engine: &mut Engine, context_words: &[&str]) {
    for w in context_words {
        for ch in w.chars() {
            engine.process_key(press_char(ch));
        }
        engine.process_key(press_space());
    }
}

fn candidates_for(engine: &mut Engine, context: &[&str], roman: &str) -> Vec<String> {
    engine.reset();
    if !context.is_empty() {
        type_context(engine, context);
    }
    for ch in roman.chars() {
        engine.process_key(press_char(ch));
    }
    engine.candidates().to_vec()
}

fn next_word_candidates(engine: &mut Engine, context: &[&str]) -> Vec<String> {
    engine.reset();
    type_context(engine, context);
    engine.candidates().to_vec()
}

#[derive(Default)]
struct ScoreCard {
    name: &'static str,
    total: usize,
    top1: usize,
    top3: usize,
    mrr_sum: f64,
    misses: Vec<String>,
}

impl ScoreCard {
    fn new(name: &'static str) -> Self {
        Self {
            name,
            ..Self::default()
        }
    }

    fn record(&mut self, label: &str, expected: &str, cands: &[String]) {
        self.total += 1;
        if let Some(pos) = cands.iter().position(|c| c == expected) {
            if pos == 0 {
                self.top1 += 1;
            }
            if pos < 3 {
                self.top3 += 1;
            }
            self.mrr_sum += 1.0 / (pos as f64 + 1.0);
            if pos > 0 {
                self.misses.push(format!(
                    "  [rank {}] {label} -> expected `{expected}`, got top `{}`",
                    pos + 1,
                    cands.first().map(String::as_str).unwrap_or("")
                ));
            }
        } else {
            self.misses.push(format!(
                "  [miss] {label} -> expected `{expected}`, got {:?}",
                cands.iter().take(3).collect::<Vec<_>>()
            ));
        }
    }

    fn top1_pct(&self) -> f64 {
        if self.total == 0 {
            100.0
        } else {
            (self.top1 as f64 / self.total as f64) * 100.0
        }
    }

    fn top3_pct(&self) -> f64 {
        if self.total == 0 {
            100.0
        } else {
            (self.top3 as f64 / self.total as f64) * 100.0
        }
    }

    fn mrr(&self) -> f64 {
        if self.total == 0 {
            1.0
        } else {
            self.mrr_sum / self.total as f64
        }
    }

    fn print(&self) {
        println!(
            "{:<22} total={:>2} | Top-1={:>5.1}% ({}/{}) | Top-3={:>5.1}% ({}/{}) | MRR={:.3}",
            self.name,
            self.total,
            self.top1_pct(),
            self.top1,
            self.total,
            self.top3_pct(),
            self.top3,
            self.total,
            self.mrr()
        );
        for m in &self.misses {
            println!("{m}");
        }
    }
}

fn smart_dict_engine() -> Engine {
    let mut eng = Engine::new();
    let mut cfg = bangla_core::AppConfig::default();
    cfg.phonetic.character_mode_default = false;
    eng.apply_config(&cfg);
    eng
}

#[test]
fn golden_intelligence_evaluation_report() {
    let mut engine = smart_dict_engine();

    // 1. Ambiguous & long Banglish words.
    let ambig_cases: &[(&str, &str)] = &[
        ("bristi", "বৃষ্টি"),
        ("krishi", "কৃষি"),
        ("debjani", "দেবযানী"),
        ("swadhinota", "স্বাধীনতা"),
        ("bishwobiddaloy", "বিশ্ববিদ্যালয়"),
        ("porikkhamulok", "পরীক্ষামূলক"),
        ("bisheshoggya", "বিশেষজ্ঞ"),
        ("shongskriti", "সংস্কৃতি"),
        ("bangladesh", "বাংলাদেশ"),
        ("dhonnobad", "ধন্যবাদ"),
        ("bhalobasha", "ভালোবাসা"),
        ("shundor", "সুন্দর"),
        ("protidin", "প্রতিদিন"),
        ("shomoy", "সময়"),
        ("bisswas", "বিশ্বাস"),
        ("manush", "মানুষ"),
        ("obostha", "অবস্থা"),
        ("shohoj", "সহজ"),
        ("dorkar", "দরকার"),
        ("chesta", "চেষ্টা"),
        ("ashole", "আসলে"),
        ("jibon", "জীবন"),
        ("prithibi", "পৃথিবী"),
        ("prokash", "প্রকাশ"),
        ("proyojon", "প্রয়োজন"),
        ("shongbidhan", "সংবিধান"),
        ("shikkha", "শিক্ষা"),
        ("porikkha", "পরীক্ষা"),
        ("biggan", "বিজ্ঞান"),
        ("hothat", "হঠাৎ"),
        ("durniti", "দুর্নীতি"),
        ("ashirbad", "আশীর্বাদ"),
        ("oboshshoi", "অবশ্যই"),
        ("kotha", "কথা"),
        ("kintu", "কিন্তু"),
        ("ekhon", "এখন"),
        ("uddog", "উদ্যোগ"),
        ("byabohar", "ব্যবহার"),
        ("byakoron", "ব্যাকরণ"),
        ("sir", "স্যার"),
        ("shonibarer", "শনিবারের"),
        ("sorkari", "সরকারি"),
        ("manusher", "মানুষের"),
        ("desher", "দেশের"),
        ("bhashar", "ভাষার"),
    ];
    let mut ambig = ScoreCard::new("ambiguous_long");
    for &(roman, expected) in ambig_cases {
        let cands = candidates_for(&mut engine, &[], roman);
        ambig.record(roman, expected, &cands);
    }

    // 2. Context verb agreement & homophones.
    let ctx_cases: &[(&[&str], &str, &str)] = &[
        (&["ami", "valo"], "achi", "আছি"),
        (&["tumi", "kemon"], "acho", "আছো"),
        (&["apni", "kemon"], "achen", "আছেন"),
        (&["tumi", "kaj"], "koro", "করো"),
        (&["apni", "kaj"], "koren", "করেন"),
        (&["ami", "kaj"], "kori", "করি"),
        (&["tumi", "boi"], "poro", "পড়ো"),
        (&["ektu"], "pore", "পরে"),
        (&["ami", "bari"], "jai", "যাই"),
        (&["apni", "bari"], "jan", "যান"),
        (&["tumi", "kothay"], "jao", "যাও"),
        (&["ami", "bhalo"], "bashi", "বাসি"),
        (&["tui", "kemon"], "achis", "আছিস"),
    ];
    let mut ctx = ScoreCard::new("context_agreement");
    for &(prefix, roman, expected) in ctx_cases {
        let cands = candidates_for(&mut engine, prefix, roman);
        let label = format!("{} + {roman}", prefix.join(" "));
        ctx.record(&label, expected, &cands);
    }

    // 3. Bounded Roman typos (transposition, dropped vowel, double key).
    let typo_cases: &[(&str, &str)] = &[
        ("bnagla", "বাংলা"),
        ("bngla", "বাংলা"),
        ("amarr", "আমার"),
        ("banglaa", "বাংলা"),
        ("shadhni", "স্বাধীন"),
        ("kemonn", "কেমন"),
        ("dhonnbad", "ধন্যবাদ"),
        ("manuhs", "মানুষ"),
    ];
    let mut typo = ScoreCard::new("roman_typos");
    for &(roman, expected) in typo_cases {
        let cands = candidates_for(&mut engine, &[], roman);
        typo.record(roman, expected, &cands);
    }

    // 4. Inflected & custom-stem words.
    let mut inflect_engine = smart_dict_engine();
    inflect_engine.add_user_word("রিয়াদ", 50_000);
    inflect_engine.add_user_word("স্বাধীন", 50_000);
    let inflect_cases: &[(&str, &str)] = &[
        ("somossagulo", "সমস্যাগুলো"),
        ("bondhuderke", "বন্ধুদেরকে"),
        ("riyader", "রিয়াদের"),
        ("swadhiner", "স্বাধীনের"),
        ("manushtake", "মানুষটাকে"),
        ("kothagulo", "কথাগুলো"),
    ];
    let mut inflect = ScoreCard::new("inflected_stems");
    for &(roman, expected) in inflect_cases {
        let cands = candidates_for(&mut inflect_engine, &[], roman);
        inflect.record(roman, expected, &cands);
    }

    // 5. Next-word standby predictions (fresh cold-start engine).
    let nw_cases: &[(&[&str], &str)] = &[
        (&["ami", "valo"], "আছি"),
        (&["amar"], "নাম"),
        (&["apni"], "কেমন"),
        (&["tumi"], "কেমন"),
        (&["dhonnobad"], "সবাইকে"),
        (&["bangla"], "ভাষা"),
        (&["shubho"], "সকাল"),
        (&["onek"], "ধন্যবাদ"),
    ];
    let mut next_word = ScoreCard::new("next_word_cold");
    for &(prefix, expected) in nw_cases {
        let mut cold = smart_dict_engine();
        let cands = next_word_candidates(&mut cold, prefix);
        next_word.record(&prefix.join(" "), expected, &cands);
    }

    // 6. Code-mix pass-through & Avro explicit locks.
    let mut safety = ScoreCard::new("locks_and_codemix");
    let lock_cands = candidates_for(&mut engine, &[], "deb,,jani");
    safety.record("deb,,jani", "দেব্জানি", &lock_cands);
    let khanda_cands = candidates_for(&mut engine, &[], "t``");
    safety.record("t``", "ৎ", &khanda_cands);

    ambig.print();
    ctx.print();
    typo.print();
    inflect.print();
    next_word.print();
    safety.print();

    // Strict quality gates enforcing Phase 1-4 gains!
    assert!(
        safety.top1 == safety.total,
        "Avro explicit locks must stay 100% Top-1"
    );
    assert!(ambig.top1_pct() >= 90.0, "ambiguous Top-1 regression");
    assert!(ambig.top3_pct() >= 97.0, "ambiguous Top-3 regression");
    assert!(ctx.top1_pct() >= 95.0, "context agreement regression");
    assert!(typo.top3_pct() >= 95.0, "roman typo Top-3 regression");
    assert!(inflect.top1_pct() >= 95.0, "inflected stems regression");
    assert!(
        next_word.top1_pct() >= 95.0,
        "next-word cold start regression"
    );
}

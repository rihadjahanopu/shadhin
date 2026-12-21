//! Clean-room irregular phonetic & common Roman shortcut table (`MIT OR Apache-2.0`).
//!
//! Resolves frequent Bengali words whose idiomatic Roman spelling diverges from
//! strict character-by-character transliteration, keeping all rules compile-time static
//! with zero runtime JSON or regex parsing.

use crate::dict::fold_bengali_key;

/// Sorted/direct table of casual Roman spellings to NFC Bengali suggestions.
static ROMAN_SHORTCUTS: &[(&str, &[&str])] = &[
    ("accha", &["আচ্ছা"]),
    ("ashirbad", &["আশীর্বাদ"]),
    ("azrometik", &["অ্যারোমেটিক"]),
    ("bhalo", &["ভালো", "ভাল"]),
    ("biggan", &["বিজ্ঞান"]),
    ("biggyan", &["বিজ্ঞান"]),
    ("byabohar", &["ব্যবহার"]),
    ("byakaran", &["ব্যাকরণ"]),
    ("byakoron", &["ব্যাকরণ"]),
    ("byakti", &["ব্যক্তি"]),
    ("byapar", &["ব্যাপার"]),
    ("chhara", &["ছাড়া"]),
    ("coudhuri", &["চৌধুরী"]),
    ("dukkho", &["দুঃখ"]),
    ("ekhon", &["এখন"]),
    ("gyan", &["জ্ঞান"]),
    ("gyani", &["জ্ঞানী"]),
    ("hoyto", &["হয়তো"]),
    ("kintu", &["কিন্তু"]),
    ("kono", &["কোনো", "কোন"]),
    ("kotha", &["কথা"]),
    ("kothay", &["কোথায়"]),
    ("lokkhmi", &["লক্ষ্মী"]),
    ("mrittu", &["মৃত্যু"]),
    ("oboshshoi", &["অবশ্যই"]),
    ("obosshoi", &["অবশ্যই"]),
    ("onno", &["অন্য"]),
    ("porikkha", &["পরীক্ষা"]),
    ("rishi", &["ঋষি"]),
    ("rritu", &["ঋতু"]),
    ("sathe", &["সাথে"]),
    ("shathe", &["সাথে"]),
    ("shikkha", &["শিক্ষা"]),
    ("shongbidhan", &["সংবিধান"]),
    ("sir", &["স্যার"]),
    ("uddog", &["উদ্যোগ"]),
    ("udyog", &["উদ্যোগ"]),
    ("upodesh", &["উপদেশ"]),
];

/// Returns read-only built-in clean-room shortcut table for settings & layout display.
pub fn builtin_shortcuts() -> &'static [(&'static str, &'static [&'static str])] {
    ROMAN_SHORTCUTS
}

/// Returns canonical NFC shortcut candidates matching `raw_ascii`.
pub(crate) fn shortcut_candidates(raw_ascii: &str, case_sensitive: bool) -> Vec<String> {
    for &(key, targets) in ROMAN_SHORTCUTS {
        let matches = if case_sensitive {
            key == raw_ascii
        } else {
            key.eq_ignore_ascii_case(raw_ascii)
        };
        if matches {
            return targets
                .iter()
                .map(|w| fold_bengali_key(w).into_owned())
                .collect();
        }
    }
    Vec::new()
}

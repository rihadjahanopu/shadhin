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
    ("bhalo", &["ভালো", "ভাল"]),
    ("biggan", &["বিজ্ঞান"]),
    ("biggyan", &["বিজ্ঞান"]),
    ("byabohar", &["ব্যবহার"]),
    ("byakaran", &["ব্যাকরণ"]),
    ("byakoron", &["ব্যাকরণ"]),
    ("byapar", &["ব্যাপার"]),
    ("chhara", &["ছাড়া"]),
    ("dukkho", &["দুঃখ"]),
    ("ekhon", &["এখন"]),
    ("gyan", &["জ্ঞান"]),
    ("gyani", &["জ্ঞানী"]),
    ("hoyto", &["হয়তো"]),
    ("kintu", &["কিন্তু"]),
    ("kono", &["কোনো", "কোন"]),
    ("kotha", &["কথা"]),
    ("kothay", &["কোথায়"]),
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
    ("uddog", &["উদ্যোগ"]),
    ("udyog", &["উদ্যোগ"]),
    ("upodesh", &["উপদেশ"]),
];

/// Returns canonical NFC shortcut candidates matching `raw_ascii` (case-sensitive
/// lowercase or ascii-lowercased match).
pub(crate) fn shortcut_candidates(raw_ascii: &str) -> Vec<String> {
    let lower = raw_ascii.to_ascii_lowercase();
    for &(key, targets) in ROMAN_SHORTCUTS {
        if key == raw_ascii || key == lower {
            return targets
                .iter()
                .map(|w| fold_bengali_key(w).into_owned())
                .collect();
        }
    }
    Vec::new()
}

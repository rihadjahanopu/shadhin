//! Compile-time bilingual (`English` / `বাংলা`) search index for Shadhin Settings tabs.

use crate::app_state::SettingsTab;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchEntry {
    pub tab: SettingsTab,
    pub label_en: &'static str,
    pub label_bn: &'static str,
    pub keywords: &'static str,
}

const MAX_QUERY_BYTES: usize = 128;

pub static SEARCH_INDEX: &[SearchEntry] = &[
    SearchEntry {
        tab: SettingsTab::General,
        label_en: "Starter Presets",
        label_bn: "স্টার্টার প্রিসেট",
        keywords: "preset smart avro writer focus profile প্রিসেট প্রোফাইল",
    },
    SearchEntry {
        tab: SettingsTab::General,
        label_en: "Settings Language (EN / বাংলা)",
        label_bn: "সেটিংসের ভাষা",
        keywords: "language english bangla bengali ui ভাষা বাংলা",
    },
    SearchEntry {
        tab: SettingsTab::General,
        label_en: "Numerals (০-৯ / 0-9)",
        label_bn: "সংখ্যা পদ্ধতি",
        keywords: "numeral digit number 0-9 ০-৯ সংখ্যা",
    },
    SearchEntry {
        tab: SettingsTab::General,
        label_en: "Run at OS Startup",
        label_bn: "কম্পিউটার চালুর সাথে চালু",
        keywords: "startup boot login autostart tray minimize স্টার্টআপ ট্রে",
    },
    SearchEntry {
        tab: SettingsTab::General,
        label_en: "Instant Auto-Apply",
        label_bn: "তাৎক্ষণিক অটো-অ্যাপ্লাই",
        keywords: "auto apply live reload sync save অটো অ্যাপ্লাই",
    },
    SearchEntry {
        tab: SettingsTab::Updates,
        label_en: "Updates & Version",
        label_bn: "আপডেট ও ভার্সন",
        keywords: "update version download release progress আপডেট ভার্সন",
    },
    SearchEntry {
        tab: SettingsTab::General,
        label_en: "Syloti Nagri Layout & Font",
        label_bn: "সিলেটি নাগরী লেআউট ও ফন্ট",
        keywords: "syloti sylheti nagri font সিলেটি নাগরী ফন্ট",
    },
    SearchEntry {
        tab: SettingsTab::Interface,
        label_en: "Themes, Skins & Colors",
        label_bn: "থিম, স্কিন ও রঙ",
        keywords: "theme skin color dark light daylight custom accent থিম রঙ",
    },
    SearchEntry {
        tab: SettingsTab::Fonts,
        label_en: "Fonts & Font Studio",
        label_bn: "ফন্ট ও ফন্ট স্টুডিও",
        keywords: "font kalpurush noto sans bengali syloti repair ui font studio ফন্ট কালপুরুষ সিলেটি",
    },
    SearchEntry {
        tab: SettingsTab::Interface,
        label_en: "Floating Top Bar Opacity & Fade",
        label_bn: "টপ বার স্বচ্ছতা ও ফেড",
        keywords: "topbar top bar opacity transparent fade scale টপ বার",
    },
    SearchEntry {
        tab: SettingsTab::Hotkeys,
        label_en: "Mode & Layout Switch Hotkeys",
        label_bn: "মোড ও লেআউট শর্টকাট",
        keywords: "hotkey shortcut f12 f7 f8 f9 ctrl alt key শর্টকাট কি",
    },
    SearchEntry {
        tab: SettingsTab::Phonetic,
        label_en: "Literal-First / Smart Suggestions",
        label_bn: "লিটারেল-ফার্স্ট ও সাজেশন",
        keywords: "phonetic literal dictionary suggest tab space codemix english ফনেটিক",
    },
    SearchEntry {
        tab: SettingsTab::Phonetic,
        label_en: "Personal Learning & Cache",
        label_bn: "ব্যক্তিগত শেখা ও ক্যাশ",
        keywords: "smart cache learn bigram trigram history clear শেখা ক্যাশ",
    },
    SearchEntry {
        tab: SettingsTab::AvroGuide,
        label_en: "Avro Learning Studio & Conjuncts",
        label_bn: "অভ্র শেখা ও যুক্তবর্ণ গাইড",
        keywords: "avro guide learn tutorial conjunct juktakhor অভ্র যুক্তবর্ণ",
    },
    SearchEntry {
        tab: SettingsTab::Emoji,
        label_en: "Smart Emoji & Shortcodes",
        label_bn: "স্মার্ট ইমোজি ও শর্টকোড",
        keywords: "emoji shortcode skin tone picker smile ইমোজি",
    },
    SearchEntry {
        tab: SettingsTab::FixedLayouts,
        label_en: "Probhat & Jatiya Fixed Layouts",
        label_bn: "প্রভাত ও জাতীয় ফিক্সড লেআউট",
        keywords: "probhat jatiya national fixed bijoy kar প্রভাত জাতীয়",
    },
    SearchEntry {
        tab: SettingsTab::AutoCorrect,
        label_en: "AutoCorrect Rules & User Dictionary",
        label_bn: "অটোকারেক্ট ও ব্যক্তিগত শব্দকোষ",
        keywords: "autocorrect rule snippet word dictionary overlay অটোকারেক্ট শব্দ",
    },
    SearchEntry {
        tab: SettingsTab::Tools,
        label_en: "Offline Spell Check & Number to Words",
        label_bn: "বানান যাচাই ও কথায় সংখ্যা",
        keywords: "spell check conjunct search number words বানান সংখ্যা",
    },
    SearchEntry {
        tab: SettingsTab::Voice,
        label_en: "Voice Typing & Microphone",
        label_bn: "ভয়েস টাইপিং ও মাইক্রোফোন",
        keywords: "voice mic dictation speech whisper zipformer vad ভয়েস মাইক",
    },
    SearchEntry {
        tab: SettingsTab::Voice,
        label_en: "Accuracy & Safety Guard",
        label_bn: "ভয়েস নির্ভুলতা ও নিরাপত্তা",
        keywords: "strict balanced abstain threshold rnnoise noise ভয়েস নির্ভুলতা",
    },
    SearchEntry {
        tab: SettingsTab::GlobalOutput,
        label_en: "Bijoy ANSI <-> Unicode Converter",
        label_bn: "বিজয় ANSI ও ইউনিকোড কনভার্টার",
        keywords: "bijoy ansi unicode converter encoding বিজয় কনভার্টার",
    },
    SearchEntry {
        tab: SettingsTab::GlobalOutput,
        label_en: "System Diagnostics & Doctor",
        label_bn: "সিস্টেম ডায়াগনস্টিকস",
        keywords: "doctor diagnostics health status tsf ibus wayland ডায়াগনস্টিকস",
    },
];

/// Returns up to `limit` matching settings entries for English or Bengali queries.
pub fn search_settings(query: &str, limit: usize) -> Vec<&'static SearchEntry> {
    let trimmed = query.trim();
    if trimmed.is_empty() || limit == 0 {
        return Vec::new();
    }
    let bounded = if trimmed.len() > MAX_QUERY_BYTES {
        let mut end = MAX_QUERY_BYTES;
        while end > 0 && !trimmed.is_char_boundary(end) {
            end -= 1;
        }
        &trimmed[..end]
    } else {
        trimmed
    };
    let q_lower = bounded.to_lowercase();
    let terms: Vec<&str> = q_lower.split_whitespace().collect();

    let mut matches: Vec<(u8, &'static SearchEntry)> = Vec::new();
    for entry in SEARCH_INDEX {
        let en = entry.label_en.to_lowercase();
        let bn = entry.label_bn.to_lowercase();
        let kw = entry.keywords.to_lowercase();
        let all_hit = terms
            .iter()
            .all(|t| en.contains(t) || bn.contains(t) || kw.contains(t));
        if all_hit {
            let score = if en.starts_with(&q_lower) || bn.starts_with(&q_lower) {
                0
            } else if en.contains(&q_lower) || bn.contains(&q_lower) {
                1
            } else {
                2
            };
            matches.push((score, entry));
        }
    }
    matches.sort_by_key(|(score, _)| *score);
    matches
        .into_iter()
        .take(limit)
        .map(|(_, entry)| entry)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn searches_english_bengali_and_handles_edge_queries() {
        assert!(search_settings("", 5).is_empty());
        assert!(search_settings("   ", 5).is_empty());

        let voice_en = search_settings("mic", 5);
        assert!(voice_en.iter().any(|e| e.tab == SettingsTab::Voice));

        let voice_bn = search_settings("ভয়েস", 5);
        assert!(voice_bn.iter().any(|e| e.tab == SettingsTab::Voice));

        let font = search_settings("ফন্ট", 5);
        assert!(font.iter().any(|e| e.tab == SettingsTab::Fonts));

        // Oversized multi-byte query never panics.
        let huge = "বাংলা ".repeat(60);
        let _ = search_settings(&huge, 5);
    }
}

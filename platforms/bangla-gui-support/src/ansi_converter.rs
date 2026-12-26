//! Clean-room Unicode NFC <-> Legacy Bijoy ANSI character converter utility (`Global Output`).
//!
//! Modern Wayland, UWP AppContainer, and macOS sandboxed IMEs strictly emit Unicode UTF-8/UTF-16;
//! this standalone helper lets users convert ready-made Bengali paragraphs for legacy non-Unicode
//! design/DTP software without unsafe clipboard or global keystroke hacks.

use unicode_normalization::UnicodeNormalization;

static UNICODE_TO_BIJOY_CONJ: &[(&str, &str)] = &[
    ("ক্ষ", "ÿ"),
    ("জ্ঞ", "Á"),
    ("ঞ্জ", "Ä"),
    ("ঞ্চ", "Â"),
    ("ঞ্ছ", "Ã"),
    ("হ্ম", "þ"),
    ("ক্ত", "³"),
    ("ক্র", "µ"),
    ("ক্ল", "K¬"),
    ("ক্ষ্ণ", "ÿè"),
    ("ত্ত", "Ë"),
    ("ত্র", "Î"),
    ("দ্দ", "Ï"),
    ("দ্ধ", "×"),
    ("দ্ব", "Ø"),
    ("ন্ত", "šÍ"),
    ("ন্দ", "›`"),
    ("ন্ধ", "Ü"),
    ("ম্প", "¤ú"),
    ("ম্ব", "¤^"),
    ("ম্ম", "¤§"),
    ("ল্ক", "é"),
    ("ল্প", "í"),
    ("শ্চ", "ð"),
    ("ষ্ট", "ó"),
    ("ষ্ঠ", "ô"),
    ("স্ত", "¯Í"),
    ("স্থ", "¯’"),
    ("স্ব", "¯^"),
    ("স্প", "¯ú"),
    ("স্ম", "¯§"),
    ("হৃ", "ü"),
    ("্র", "ª"),
    ("্য", "¨"),
];

/// Converts modern NFC Bengali Unicode text to Bijoy ANSI-compatible legacy glyphs.
pub fn unicode_to_bijoy_ansi(input: &str) -> String {
    let nfc: String = input.nfc().collect();
    let chars: Vec<char> = nfc.chars().collect();
    let mut out = String::with_capacity(nfc.len() * 2);
    let mut i = 0;

    while i < chars.len() {
        let rest: String = chars[i..].iter().collect();

        // Pre-base kars (`ি`, `ে`, `ৈ`) reorder visually before base consonant(s) in Bijoy ANSI.
        if i + 1 < chars.len() && is_consonant(chars[i]) {
            let mut end = i + 1;
            while end + 1 < chars.len() && chars[end] == '\u{09CD}' && is_consonant(chars[end + 1])
            {
                end += 2;
            }
            if end < chars.len() && matches!(chars[end], 'ি' | 'ে' | 'ৈ') {
                let kar = chars[end];
                out.push_str(bijoy_kar(kar));
                let cluster: String = chars[i..end].iter().collect();
                out.push_str(&map_consonant_or_cluster(&cluster));
                i = end + 1;
                continue;
            }
        }

        if let Some((u, b)) = UNICODE_TO_BIJOY_CONJ
            .iter()
            .find(|(u, _)| rest.starts_with(u))
        {
            out.push_str(b);
            i += u.chars().count();
            continue;
        }

        out.push_str(&map_single_unicode_to_bijoy(chars[i]));
        i += 1;
    }

    out
}

/// Converts Bijoy legacy ANSI text back into clean NFC Unicode Bengali.
pub fn bijoy_ansi_to_unicode(input: &str) -> String {
    let mut pre_base_kar: Option<char> = None;
    let mut out = String::with_capacity(input.len() * 3);
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        if let Some(kar) = bijoy_prebase_to_unicode(ch) {
            if let Some(prev) = pre_base_kar.replace(kar) {
                out.push(prev);
            }
            i += 1;
            continue;
        }

        let mapped = map_single_bijoy_to_unicode(ch);
        if let Some(kar) = pre_base_kar.take() {
            if let Some(first) = mapped.chars().next()
                && is_consonant(first)
            {
                out.push_str(&mapped);
                out.push(kar);
                i += 1;
                continue;
            }
            out.push(kar);
        }
        out.push_str(&mapped);
        i += 1;
    }
    if let Some(kar) = pre_base_kar {
        out.push(kar);
    }

    out.nfc().collect()
}

fn map_consonant_or_cluster(cluster: &str) -> String {
    for (u, b) in UNICODE_TO_BIJOY_CONJ {
        if *u == cluster {
            return (*b).to_owned();
        }
    }
    let mut out = String::new();
    for ch in cluster.chars() {
        out.push_str(&map_single_unicode_to_bijoy(ch));
    }
    out
}

fn bijoy_kar(kar: char) -> &'static str {
    match kar {
        'ি' => "w",
        'ে' => "‡",
        'ৈ' => "‰",
        _ => "",
    }
}

fn bijoy_prebase_to_unicode(ch: char) -> Option<char> {
    match ch {
        'w' => Some('ি'),
        '‡' => Some('ে'),
        '‰' => Some('ৈ'),
        _ => None,
    }
}

fn is_consonant(ch: char) -> bool {
    matches!(ch, 'ক'..='হ' | '\u{09DC}' | '\u{09DD}' | '\u{09DF}')
}

fn map_single_unicode_to_bijoy(ch: char) -> String {
    match ch {
        'অ' => "A",
        'আ' => "Av",
        'ই' => "B",
        'ঈ' => "C",
        'উ' => "D",
        'ঊ' => "E",
        'ঋ' => "F",
        'এ' => "G",
        'ঐ' => "H",
        'ও' => "I",
        'ঔ' => "J",
        'ক' => "K",
        'খ' => "L",
        'গ' => "M",
        'ঘ' => "N",
        'ঙ' => "O",
        'চ' => "P",
        'ছ' => "Q",
        'জ' => "R",
        'ঝ' => "S",
        'ঞ' => "T",
        'ট' => "U",
        'ঠ' => "V",
        'ড' => "W",
        'ঢ' => "X",
        'ণ' => "Y",
        'ত' => "Z",
        'থ' => "_",
        'দ' => "`",
        'ধ' => "a",
        'ন' => "b",
        'প' => "c",
        'ফ' => "d",
        'ব' => "e",
        'ভ' => "f",
        'ম' => "g",
        'য' => "h",
        'র' => "i",
        'ল' => "j",
        'শ' => "k",
        'ষ' => "l",
        'স' => "m",
        'হ' => "n",
        '\u{09DC}' => "o",
        '\u{09DD}' => "p",
        '\u{09DF}' => "q",
        'ৎ' => "r",
        'ং' => "s",
        'ঃ' => "t",
        'ঁ' => "u",
        'া' => "v",
        'ি' => "w",
        'ী' => "x",
        'ু' => "y",
        'ূ' => "~",
        'ৃ' => "…",
        'ে' => "‡",
        'ৈ' => "‰",
        'ো' => "‡v",
        'ৌ' => "‡Š",
        '্' => "&",
        '।' => "|",
        '০' => "0",
        '১' => "1",
        '২' => "2",
        '৩' => "3",
        '৪' => "4",
        '৫' => "5",
        '৬' => "6",
        '৭' => "7",
        '৮' => "8",
        '৯' => "9",
        _ => return ch.to_string(),
    }
    .to_owned()
}

fn map_single_bijoy_to_unicode(ch: char) -> String {
    match ch {
        'A' => "অ",
        'B' => "ই",
        'C' => "ঈ",
        'D' => "উ",
        'E' => "ঊ",
        'F' => "ঋ",
        'G' => "এ",
        'H' => "ঐ",
        'I' => "ও",
        'J' => "ঔ",
        'K' => "ক",
        'L' => "খ",
        'M' => "গ",
        'N' => "ঘ",
        'O' => "ঙ",
        'P' => "চ",
        'Q' => "ছ",
        'R' => "জ",
        'S' => "ঝ",
        'T' => "ঞ",
        'U' => "ট",
        'V' => "ঠ",
        'W' => "ড",
        'X' => "ঢ",
        'Y' => "ণ",
        'Z' => "ত",
        '_' => "থ",
        '`' => "দ",
        'a' => "ধ",
        'b' => "ন",
        'c' => "প",
        'd' => "ফ",
        'e' => "ব",
        'f' => "ভ",
        'g' => "ম",
        'h' => "য",
        'i' => "র",
        'j' => "ল",
        'k' => "শ",
        'l' => "ষ",
        'm' => "স",
        'n' => "হ",
        'o' => "ড\u{09BC}",
        'p' => "ঢ\u{09BC}",
        'q' => "য\u{09BC}",
        'r' => "ৎ",
        's' => "ং",
        't' => "ঃ",
        'u' => "ঁ",
        'v' => "া",
        'x' => "ী",
        'y' => "ু",
        '~' => "ূ",
        '…' => "ৃ",
        '&' => "্",
        '|' => "।",
        'ÿ' => "ক্ষ",
        'Á' => "জ্ঞ",
        '0' => "০",
        '1' => "১",
        '2' => "২",
        '3' => "৩",
        '4' => "৪",
        '5' => "৫",
        '6' => "৬",
        '7' => "৭",
        '8' => "৮",
        '9' => "৯",
        _ => return ch.to_string(),
    }
    .to_owned()
}

/// Detected character encoding returned by [`detect_text_encoding`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetectedEncoding {
    Unicode,
    LegacyBijoyAnsi,
    Mixed,
}

/// Automatically detects whether pasted Bengali text is Unicode NFC, legacy Bijoy ANSI, or mixed.
pub fn detect_text_encoding(input: &str) -> DetectedEncoding {
    let mut bn_unicode = 0usize;
    let mut bijoy_markers = 0usize;
    for ch in input.chars() {
        if ('\u{0980}'..='\u{09FF}').contains(&ch) {
            bn_unicode += 1;
        } else if matches!(
            ch,
            '‡' | '‰'
                | 'ÿ'
                | 'Á'
                | 'Ä'
                | 'Â'
                | 'Ã'
                | 'þ'
                | '³'
                | 'µ'
                | 'Ë'
                | 'Î'
                | 'Ï'
                | '×'
                | 'Ø'
                | 'š'
                | 'Í'
                | '›'
                | 'Ü'
                | '¤'
                | 'ú'
                | 'é'
                | 'í'
                | 'ð'
                | 'ó'
                | 'ô'
                | '¯'
                | 'ü'
                | 'ª'
                | '¨'
        ) {
            bijoy_markers += 1;
        }
    }
    if bijoy_markers == 0 && bn_unicode > 0 {
        DetectedEncoding::Unicode
    } else if bn_unicode == 0 && bijoy_markers > 0 {
        DetectedEncoding::LegacyBijoyAnsi
    } else if bijoy_markers > 0 && bn_unicode > 0 {
        DetectedEncoding::Mixed
    } else if input.contains("evsjv") || input.contains("Avgvi") || input.contains("Avwg") {
        DetectedEncoding::LegacyBijoyAnsi
    } else {
        DetectedEncoding::Unicode
    }
}

/// Converts text cleanly using auto-detection when direction is unspecified.
pub fn auto_convert_bengali(input: &str) -> (DetectedEncoding, String) {
    match detect_text_encoding(input) {
        DetectedEncoding::LegacyBijoyAnsi => (
            DetectedEncoding::LegacyBijoyAnsi,
            bijoy_ansi_to_unicode(input),
        ),
        other => (other, unicode_to_bijoy_ansi(input)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_unicode_and_bijoy_ansi_cleanly() {
        assert_eq!(unicode_to_bijoy_ansi("বাংলা।"), "evsjv|");
        assert_eq!(unicode_to_bijoy_ansi("কি"), "wK");
        assert_eq!(bijoy_ansi_to_unicode("wK|"), "কি।");
        assert_eq!(detect_text_encoding("আমার বাংলা"), DetectedEncoding::Unicode);
        assert_eq!(
            detect_text_encoding("evsjv|"),
            DetectedEncoding::LegacyBijoyAnsi
        );
    }
}

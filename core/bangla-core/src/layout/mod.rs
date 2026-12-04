/// Supported input layouts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum LayoutKind {
    #[default]
    Phonetic = 0,
    Probhat = 1,
    Jatiya = 2,
}

/// Metadata for a single physical ANSI keycap in the visual Layout Viewer / Avro Mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeycapSpec {
    pub ascii_normal: char,
    pub ascii_shift: Option<char>,
    pub bengali_normal: &'static str,
    pub bengali_shift: &'static str,
    pub row: u8,
    pub col: u8,
    /// Relative key width in 10ths of a 1u key (e.g. `10` = 1u, `15` = 1.5u, `20` = 2u).
    pub width_u10: u8,
}

impl LayoutKind {
    pub fn from_u8(val: u8) -> Option<Self> {
        match val {
            0 => Some(Self::Phonetic),
            1 => Some(Self::Probhat),
            2 => Some(Self::Jatiya),
            _ => None,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Phonetic => "Avro Phonetic",
            Self::Probhat => "Probhat",
            Self::Jatiya => "National (Jatiya)",
        }
    }

    pub const ALL: &'static [Self] = &[Self::Phonetic, Self::Probhat, Self::Jatiya];
}

/// Translates an ASCII character on a fixed Bengali layout (`Probhat` or `Jatiya`).
/// Returns `None` if `layout` is `Phonetic` or if the key should pass through unmapped.
///
/// All emitted strings are guaranteed to be Unicode NFC (decomposed nukta `ড\u{09BC}`,
/// `ঢ\u{09BC}`, `য\u{09BC}`).
pub fn map_fixed_ascii(layout: LayoutKind, ch: char) -> Option<&'static str> {
    map_fixed_ascii_with_options(layout, ch, true)
}

/// Fixed layout translation respecting the Bengali Numpad setting.
pub fn map_fixed_ascii_with_options(
    layout: LayoutKind,
    ch: char,
    bengali_digits: bool,
) -> Option<&'static str> {
    if !bengali_digits && ch.is_ascii_digit() {
        return None;
    }
    match layout {
        LayoutKind::Phonetic => None,
        LayoutKind::Probhat => probhat_map(ch),
        LayoutKind::Jatiya => jatiya_map(ch),
    }
}

/// Quick-reference primary glyphs shown on each QWERTY key for `Phonetic` mode in the Layout Viewer.
fn phonetic_keycap_glyphs(ch: char) -> &'static str {
    match ch {
        'a' => "আ/া",
        'A' => "আ/া",
        'b' => "ব",
        'B' => "ব",
        'c' => "চ",
        'C' => "চ",
        'd' => "দ",
        'D' => "ড",
        'e' => "এ/ে",
        'E' => "এ/ে",
        'f' => "ফ",
        'F' => "ফ",
        'g' => "গ",
        'G' => "গ/ঞ",
        'h' => "হ",
        'H' => "হ",
        'i' => "ই/ি",
        'I' => "ঈ/ী",
        'j' => "জ",
        'J' => "জ\u{09BC}",
        'k' => "ক",
        'K' => "ক",
        'l' => "ল",
        'L' => "ল",
        'm' => "ম",
        'M' => "ম",
        'n' => "ন",
        'N' => "ণ",
        'o' => "অ/ও",
        'O' => "ও/ো",
        'p' => "প",
        'P' => "প",
        'q' => "ক",
        'Q' => "ক",
        'r' => "র",
        'R' => "ড়",
        's' => "স",
        'S' => "শ",
        't' => "ত",
        'T' => "ট",
        'u' => "উ/ু",
        'U' => "ঊ/ূ",
        'v' => "ভ",
        'V' => "ভ",
        'w' => "ও/ব",
        'W' => "ও/ব",
        'x' => "ক্স",
        'X' => "ক্স",
        'y' => "য়/য",
        'Y' => "য়",
        'z' => "য",
        'Z' => "্য",
        '`' => "‌্/Break",
        '~' => "~",
        '^' => "ঁ",
        ':' => "ঃ",
        '.' => "।",
        '|' => ".",
        ',' => "্ (,,)",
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
        '$' => "৳",
        _ => "",
    }
}

/// Returns ordered ANSI QWERTY rows (`Row 0..=3`) mapped with active layout glyphs
/// directly derived from `bangla-core`'s authoritative layout tables.
pub fn layout_keycaps(layout: LayoutKind) -> Vec<KeycapSpec> {
    const ROWS: &[&[(char, Option<char>, u8)]] = &[
        &[
            ('`', Some('~'), 10),
            ('1', Some('!'), 10),
            ('2', Some('@'), 10),
            ('3', Some('#'), 10),
            ('4', Some('$'), 10),
            ('5', Some('%'), 10),
            ('6', Some('^'), 10),
            ('7', Some('&'), 10),
            ('8', Some('*'), 10),
            ('9', Some('('), 10),
            ('0', Some(')'), 10),
            ('-', Some('_'), 10),
            ('=', Some('+'), 10),
        ],
        &[
            ('q', Some('Q'), 10),
            ('w', Some('W'), 10),
            ('e', Some('E'), 10),
            ('r', Some('R'), 10),
            ('t', Some('T'), 10),
            ('y', Some('Y'), 10),
            ('u', Some('U'), 10),
            ('i', Some('I'), 10),
            ('o', Some('O'), 10),
            ('p', Some('P'), 10),
            ('[', Some('{'), 10),
            (']', Some('}'), 10),
            ('\\', Some('|'), 14),
        ],
        &[
            ('a', Some('A'), 10),
            ('s', Some('S'), 10),
            ('d', Some('D'), 10),
            ('f', Some('F'), 10),
            ('g', Some('G'), 10),
            ('h', Some('H'), 10),
            ('j', Some('J'), 10),
            ('k', Some('K'), 10),
            ('l', Some('L'), 10),
            (';', Some(':'), 10),
            ('\'', Some('"'), 10),
        ],
        &[
            ('z', Some('Z'), 10),
            ('x', Some('X'), 10),
            ('c', Some('C'), 10),
            ('v', Some('V'), 10),
            ('b', Some('B'), 10),
            ('n', Some('N'), 10),
            ('m', Some('M'), 10),
            (',', Some('<'), 10),
            ('.', Some('>'), 10),
            ('/', Some('?'), 10),
        ],
    ];

    let lookup = |ch: char| -> &'static str {
        match layout {
            LayoutKind::Phonetic => phonetic_keycap_glyphs(ch),
            LayoutKind::Probhat | LayoutKind::Jatiya => map_fixed_ascii(layout, ch).unwrap_or(""),
        }
    };

    let mut out = Vec::with_capacity(48);
    for (row_idx, row) in ROWS.iter().enumerate() {
        for (col_idx, &(normal, shift, width_u10)) in row.iter().enumerate() {
            out.push(KeycapSpec {
                ascii_normal: normal,
                ascii_shift: shift,
                bengali_normal: lookup(normal),
                bengali_shift: shift.map(lookup).unwrap_or(""),
                row: row_idx as u8,
                col: col_idx as u8,
                width_u10,
            });
        }
    }
    out
}

fn probhat_map(ch: char) -> Option<&'static str> {
    // Standard Probhat fixed Bengali layout (US QWERTY overlay), NFC-canonicalized.
    match ch {
        'a' => Some("া"),
        'A' => Some("অ"),
        'b' => Some("ব"),
        'B' => Some("ভ"),
        'c' => Some("চ"),
        'C' => Some("ছ"),
        'd' => Some("ড"),
        'D' => Some("ঢ"),
        'e' => Some("ী"),
        'E' => Some("ঈ"),
        'f' => Some("ত"),
        'F' => Some("থ"),
        'g' => Some("গ"),
        'G' => Some("ঘ"),
        'h' => Some("হ"),
        'H' => Some("ঃ"),
        'i' => Some("ি"),
        'I' => Some("ই"),
        'j' => Some("জ"),
        'J' => Some("ঝ"),
        'k' => Some("ক"),
        'K' => Some("খ"),
        'l' => Some("ল"),
        'L' => Some("ং"),
        'm' => Some("ম"),
        'M' => Some("ঙ"),
        'n' => Some("ন"),
        'N' => Some("ণ"),
        'o' => Some("ও"),
        'O' => Some("ঔ"),
        'p' => Some("প"),
        'P' => Some("ফ"),
        'q' => Some("দ"),
        'Q' => Some("ধ"),
        'r' => Some("র"),
        'R' => Some("ড\u{09BC}"),
        's' => Some("স"),
        'S' => Some("ষ"),
        't' => Some("ট"),
        'T' => Some("ঠ"),
        'u' => Some("ু"),
        'U' => Some("উ"),
        'v' => Some("আ"),
        'V' => Some("ঋ"),
        'w' => Some("ূ"),
        'W' => Some("ঊ"),
        'x' => Some("শ"),
        'X' => Some("ঢ\u{09BC}"),
        'y' => Some("এ"),
        'Y' => Some("ঐ"),
        'z' => Some("য\u{09BC}"),
        'Z' => Some("য"),
        '[' => Some("ে"),
        '{' => Some("ৈ"),
        ']' => Some("ো"),
        '}' => Some("ৌ"),
        '/' => Some("্"),
        '.' => Some("।"),
        '<' => Some("ৃ"),
        '>' => Some("ঁ"),
        '&' => Some("ঞ"),
        '*' => Some("ৎ"),
        '$' => Some("৳"),
        '|' => Some("॥"),
        '`' => Some("\u{200D}"),  // ZWJ
        '\\' => Some("\u{200C}"), // ZWNJ
        '0' => Some("০"),
        '1' => Some("১"),
        '2' => Some("২"),
        '3' => Some("৩"),
        '4' => Some("৪"),
        '5' => Some("৫"),
        '6' => Some("৬"),
        '7' => Some("৭"),
        '8' => Some("৮"),
        '9' => Some("৯"),
        _ => None,
    }
}

fn jatiya_map(ch: char) -> Option<&'static str> {
    // Standard Jatiya (National) fixed layout over US QWERTY, NFC-canonicalized.
    match ch {
        'a' => Some("ৃ"),
        'A' => Some("র্"),
        'b' => Some("ন"),
        'B' => Some("ণ"),
        'c' => Some("ে"),
        'C' => Some("ৈ"),
        'd' => Some("ি"),
        'D' => Some("ী"),
        'e' => Some("ড"),
        'E' => Some("ঢ"),
        'f' => Some("া"),
        'F' => Some("অ"),
        'g' => Some("্"),
        'G' => Some("।"),
        'h' => Some("ব"),
        'H' => Some("ভ"),
        'i' => Some("হ"),
        'I' => Some("ঞ"),
        'j' => Some("ক"),
        'J' => Some("খ"),
        'k' => Some("ত"),
        'K' => Some("থ"),
        'l' => Some("দ"),
        'L' => Some("ধ"),
        'm' => Some("ম"),
        'M' => Some("শ"),
        'n' => Some("স"),
        'N' => Some("ষ"),
        'o' => Some("গ"),
        'O' => Some("ঘ"),
        'p' => Some("ড\u{09BC}"),
        'P' => Some("ঢ\u{09BC}"),
        'q' => Some("ং"),
        'Q' => Some("ঙ"),
        'r' => Some("প"),
        'R' => Some("ফ"),
        's' => Some("ু"),
        'S' => Some("ূ"),
        't' => Some("ট"),
        'T' => Some("ঠ"),
        'u' => Some("জ"),
        'U' => Some("ঝ"),
        'v' => Some("র"),
        'V' => Some("ল"),
        'w' => Some("য"),
        'W' => Some("য\u{09BC}"),
        'x' => Some("ো"),
        'X' => Some("ৌ"),
        'y' => Some("চ"),
        'Y' => Some("ছ"),
        'z' => Some("্র"),
        'Z' => Some("্য"),
        '0' => Some("০"),
        '1' => Some("১"),
        '2' => Some("২"),
        '3' => Some("৩"),
        '4' => Some("৪"),
        '5' => Some("৫"),
        '6' => Some("৬"),
        '7' => Some("৭"),
        '8' => Some("৮"),
        '9' => Some("৯"),
        _ => None,
    }
}

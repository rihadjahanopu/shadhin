/// Supported input layouts (all strictly Unicode NFC; zero legacy ANSI emission).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum LayoutKind {
    #[default]
    Phonetic = 0,
    Probhat = 1,
    Jatiya = 2,
    UniJoy = 3,
    InScript = 4,
    MunirOptima = 5,
    Bornona = 6,
    SylhetiPhonetic = 7,
}

/// Metadata for a single physical ANSI keycap in the visual Layout Viewer / Touch Pad.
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
            3 => Some(Self::UniJoy),
            4 => Some(Self::InScript),
            5 => Some(Self::MunirOptima),
            6 => Some(Self::Bornona),
            7 => Some(Self::SylhetiPhonetic),
            _ => None,
        }
    }

    /// Returns `true` for phonetic transliteration layouts (`Avro Phonetic` & `Sylheti Phonetic`).
    pub fn is_phonetic(self) -> bool {
        matches!(self, Self::Phonetic | Self::SylhetiPhonetic)
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Phonetic => "Avro Phonetic",
            Self::Probhat => "Probhat",
            Self::Jatiya => "National (Jatiya)",
            Self::UniJoy => "UniJoy (Unicode)",
            Self::InScript => "InScript (BIS)",
            Self::MunirOptima => "Munir Optima",
            Self::Bornona => "Bornona",
            Self::SylhetiPhonetic => "Sylheti Phonetic",
        }
    }

    pub const ALL: &'static [Self] = &[
        Self::Phonetic,
        Self::SylhetiPhonetic,
        Self::Probhat,
        Self::Jatiya,
        Self::UniJoy,
        Self::InScript,
        Self::MunirOptima,
        Self::Bornona,
    ];
}

/// Translates an ASCII character on a fixed Bengali layout.
/// Returns `None` if `layout` is `Phonetic` or if the key should pass through unmapped.
///
/// All emitted strings are guaranteed to be Unicode NFC (decomposed nukta `ড\u{09BC}`,
/// `ঢ\u{09BC}`, `য\u{09BC}`).
pub fn map_fixed_ascii(layout: LayoutKind, ch: char) -> Option<&'static str> {
    map_fixed_ascii_with_options(layout, ch, true)
}

/// Fixed layout translation respecting the Bengali Numpad / Numeral mode setting.
pub fn map_fixed_ascii_with_options(
    layout: LayoutKind,
    ch: char,
    bengali_digits: bool,
) -> Option<&'static str> {
    if !bengali_digits && ch.is_ascii_digit() {
        return None;
    }
    match layout {
        LayoutKind::Phonetic | LayoutKind::SylhetiPhonetic => None,
        LayoutKind::Probhat => probhat_map(ch),
        LayoutKind::Jatiya => jatiya_map(ch),
        LayoutKind::UniJoy => unijoy_map(ch),
        LayoutKind::InScript => inscript_map(ch),
        LayoutKind::MunirOptima => munir_optima_map(ch),
        LayoutKind::Bornona => bornona_map(ch),
    }
}

/// Filename for an optional user-defined fixed layout table inside the Shadhin config directory.
pub const CUSTOM_LAYOUT_FILENAME: &str = "custom_layout.tsv";

/// Bounded user-defined fixed layout loaded from `custom_layout.tsv` (`ascii\tshift\tunicode_out`).
#[derive(Debug, Clone, Default)]
pub struct CustomLayout {
    normal: std::collections::HashMap<char, String>,
    shifted: std::collections::HashMap<char, String>,
}

impl CustomLayout {
    /// Parses a `custom_layout.tsv` payload (bounded to 128 mappings, pure safe Rust).
    pub fn from_tsv(raw: &str) -> Self {
        let mut normal = std::collections::HashMap::new();
        let mut shifted = std::collections::HashMap::new();
        for line in raw.lines().take(256) {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let mut cols = trimmed.split('\t');
            let Some(key_col) = cols.next().map(str::trim) else {
                continue;
            };
            let Some(is_shift_col) = cols.next().map(str::trim) else {
                continue;
            };
            let Some(out_col) = cols.next().map(str::trim) else {
                continue;
            };
            if key_col.len() != 1 || out_col.is_empty() || out_col.len() > 24 {
                continue;
            }
            let Some(ch) = key_col.chars().next() else {
                continue;
            };
            if !ch.is_ascii_graphic() {
                continue;
            }
            if is_shift_col == "1" || is_shift_col.eq_ignore_ascii_case("shift") {
                if shifted.len() < 128 {
                    shifted.insert(ch, out_col.to_owned());
                }
            } else if normal.len() < 128 {
                normal.insert(ch, out_col.to_owned());
            }
        }
        Self { normal, shifted }
    }

    pub fn load_from_dir(dir: &std::path::Path) -> Option<Self> {
        let raw =
            crate::fs_util::read_bounded_regular_string(&dir.join(CUSTOM_LAYOUT_FILENAME), 32_768)
                .ok()?;
        let parsed = Self::from_tsv(&raw);
        (!parsed.normal.is_empty() || !parsed.shifted.is_empty()).then_some(parsed)
    }

    pub fn map_key(&self, ch: char, is_shift: bool) -> Option<&str> {
        if is_shift {
            self.shifted
                .get(&ch)
                .or_else(|| self.normal.get(&ch))
                .map(String::as_str)
        } else {
            self.normal.get(&ch).map(String::as_str)
        }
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

/// Quick-reference primary Syloti Nagri (`U+A800..=U+A82C`) glyphs shown on each QWERTY key
/// for `SylhetiPhonetic` mode in the visual Layout Viewer (`F9`).
fn sylheti_phonetic_keycap_glyphs(ch: char) -> &'static str {
    match ch {
        'a' | 'A' => "ꠀ/ꠣ",
        'b' => "ꠛ",
        'B' => "ꠜ",
        'c' => "ꠌ",
        'C' => "ꠍ",
        'd' => "ꠖ",
        'D' => "ꠒ",
        'e' | 'E' => "ꠄ/ꠦ",
        'f' | 'F' => "ꠚ",
        'g' => "ꠉ",
        'G' => "ꠊ",
        'h' | 'H' => "ꠢ",
        'i' | 'I' => "ꠁ/ꠤ",
        'j' | 'z' => "ꠎ",
        'J' => "ꠏ",
        'k' | 'q' => "ꠇ",
        'K' | 'Q' => "ꠈ",
        'l' | 'L' => "ꠟ",
        'm' | 'M' => "ꠝ",
        'n' | 'N' => "ꠘ",
        'o' => "ꠅ",
        'O' => "ꠅ/ꠧ",
        'p' => "ꠙ",
        'P' => "ꠚ",
        'r' => "ꠞ",
        'R' => "ꠠ",
        's' | 'S' => "ꠡ",
        't' => "ꠔ",
        'T' => "ꠐ",
        'u' | 'U' => "ꠃ/ꠥ",
        'v' | 'V' => "ꠜ",
        'w' | 'W' => "ꠅ/ꠛ",
        'x' | 'X' => "ꠇ꠆ꠡ",
        'y' | 'Y' => "ꠄ/ꠎ",
        'Z' => "꠆ꠎ",
        '`' => "꠬",
        ',' => "꠆ (,,)",
        '.' => "।",
        '|' => "꠨",
        '$' => "৳",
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
            LayoutKind::SylhetiPhonetic => sylheti_phonetic_keycap_glyphs(ch),
            other => map_fixed_ascii(other, ch).unwrap_or(""),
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

fn bn_digit(ch: char) -> Option<&'static str> {
    match ch {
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

fn unijoy_map(ch: char) -> Option<&'static str> {
    // Clean-room UniJoy (Bijoy physical key positions outputting strictly Unicode NFC).
    if let Some(d) = bn_digit(ch) {
        return Some(d);
    }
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
        '&' => Some("ঁ"),
        ':' => Some("ঃ"),
        '|' => Some("ৎ"),
        '$' => Some("৳"),
        _ => None,
    }
}

fn inscript_map(ch: char) -> Option<&'static str> {
    // Clean-room Indian BIS InScript Bengali Unicode layout.
    if let Some(d) = bn_digit(ch) {
        return Some(d);
    }
    match ch {
        'a' => Some("ো"),
        'A' => Some("ও"),
        'b' => Some("ব"),
        'c' => Some("ম"),
        'C' => Some("ণ"),
        'd' => Some("্"),
        'D' => Some("অ"),
        'e' => Some("া"),
        'E' => Some("আ"),
        'f' => Some("ি"),
        'F' => Some("ই"),
        'g' => Some("ু"),
        'G' => Some("উ"),
        'h' => Some("প"),
        'H' => Some("ফ"),
        'i' => Some("গ"),
        'I' => Some("ঘ"),
        'j' => Some("র"),
        'J' => Some("ড\u{09BC}"),
        'k' => Some("ক"),
        'K' => Some("খ"),
        'l' => Some("ত"),
        'L' => Some("থ"),
        'm' => Some("স"),
        'M' => Some("শ"),
        'n' => Some("ল"),
        'o' => Some("দ"),
        'O' => Some("ধ"),
        'p' => Some("জ"),
        'P' => Some("ঝ"),
        'q' => Some("ৌ"),
        'Q' => Some("ঔ"),
        'r' => Some("ী"),
        'R' => Some("ঈ"),
        's' => Some("ে"),
        'S' => Some("এ"),
        't' => Some("ূ"),
        'T' => Some("ঊ"),
        'u' => Some("হ"),
        'U' => Some("ঙ"),
        'v' => Some("ন"),
        'w' => Some("ৈ"),
        'W' => Some("ঐ"),
        'x' => Some("ং"),
        'X' => Some("ঁ"),
        'y' => Some("ব"),
        'Y' => Some("ভ"),
        'z' => Some("ে"),
        '[' => Some("ড"),
        '{' => Some("ঢ"),
        ']' => Some("ঞ"),
        ';' => Some("চ"),
        ':' => Some("ছ"),
        '\'' => Some("ট"),
        '"' => Some("ঠ"),
        ',' => Some("য"),
        '<' => Some("ষ"),
        '.' => Some("।"),
        '/' => Some("য\u{09BC}"),
        '-' => Some("ঃ"),
        '=' => Some("ৃ"),
        '+' => Some("ঋ"),
        _ => None,
    }
}

fn munir_optima_map(ch: char) -> Option<&'static str> {
    // Clean-room Munir Optima classic Bangladeshi Unicode layout.
    if let Some(d) = bn_digit(ch) {
        return Some(d);
    }
    match ch {
        'a' => Some("ৃ"),
        'A' => Some("অ"),
        'b' => Some("ব"),
        'B' => Some("ভ"),
        'c' => Some("চ"),
        'C' => Some("ছ"),
        'd' => Some("দ"),
        'D' => Some("ধ"),
        'e' => Some("ে"),
        'E' => Some("এ"),
        'f' => Some("া"),
        'F' => Some("আ"),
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
        'o' => Some("ো"),
        'O' => Some("ও"),
        'p' => Some("প"),
        'P' => Some("ফ"),
        'q' => Some("ট"),
        'Q' => Some("ঠ"),
        'r' => Some("র"),
        'R' => Some("ড\u{09BC}"),
        's' => Some("স"),
        'S' => Some("ষ"),
        't' => Some("ত"),
        'T' => Some("থ"),
        'u' => Some("ু"),
        'U' => Some("উ"),
        'v' => Some("্য"),
        'V' => Some("্র"),
        'w' => Some("ূ"),
        'W' => Some("ঊ"),
        'x' => Some("শ"),
        'X' => Some("ঢ\u{09BC}"),
        'y' => Some("য"),
        'Y' => Some("য\u{09BC}"),
        'z' => Some("্"),
        'Z' => Some("র্"),
        '[' => Some("ড"),
        '{' => Some("ঢ"),
        ']' => Some("ী"),
        '}' => Some("ঈ"),
        '.' => Some("।"),
        '$' => Some("৳"),
        _ => None,
    }
}

fn bornona_map(ch: char) -> Option<&'static str> {
    // Clean-room Bornona phonetic-inspired fixed Unicode layout.
    if let Some(d) = bn_digit(ch) {
        return Some(d);
    }
    match ch {
        'a' => Some("া"),
        'A' => Some("আ"),
        'b' => Some("ব"),
        'B' => Some("ভ"),
        'c' => Some("চ"),
        'C' => Some("ছ"),
        'd' => Some("দ"),
        'D' => Some("ধ"),
        'e' => Some("ে"),
        'E' => Some("এ"),
        'f' => Some("ফ"),
        'F' => Some("্"),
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
        'L' => Some("ৎ"),
        'm' => Some("ম"),
        'M' => Some("ঙ"),
        'n' => Some("ন"),
        'N' => Some("ণ"),
        'o' => Some("ো"),
        'O' => Some("ও"),
        'p' => Some("প"),
        'P' => Some("ঁ"),
        'q' => Some("ড"),
        'Q' => Some("ঢ"),
        'r' => Some("র"),
        'R' => Some("ড\u{09BC}"),
        's' => Some("স"),
        'S' => Some("শ"),
        't' => Some("ত"),
        'T' => Some("থ"),
        'u' => Some("ু"),
        'U' => Some("উ"),
        'v' => Some("ট"),
        'V' => Some("ঠ"),
        'w' => Some("ূ"),
        'W' => Some("ঊ"),
        'x' => Some("ষ"),
        'X' => Some("ঞ"),
        'y' => Some("য"),
        'Y' => Some("য\u{09BC}"),
        'z' => Some("ী"),
        'Z' => Some("ঈ"),
        '[' => Some("ৈ"),
        '{' => Some("ঐ"),
        ']' => Some("ৌ"),
        '}' => Some("ঔ"),
        '.' => Some("।"),
        '$' => Some("৳"),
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

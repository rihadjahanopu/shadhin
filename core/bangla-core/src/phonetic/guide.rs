//! Clean-room Avro Phonetic learning catalog (`MIT OR Apache-2.0`).
//!
//! Single source of truth for the interactive Avro Learning Studio in `bangla-gui`
//! (and any future platform frontend). Every documented example and practice drill is
//! verified by unit tests against [`super::PhoneticTransliterator`] and [`crate::Dict`].

/// First-5-words starter entry shown on the Quick Start view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StarterWordEntry {
    pub roman: &'static str,
    pub output_bn: &'static str,
    pub note_en: &'static str,
    pub note_bn: &'static str,
}

/// Case-sensitive key contrast card (`o/O`, `t/T`, `s/S/Sh`, `Z`, etc.).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaseContrastEntry {
    pub keys: &'static str,
    pub output: &'static str,
    pub sample_roman: &'static str,
    pub hint_en: &'static str,
    pub hint_bn: &'static str,
}

/// Vowel letter + dependent kar mapping entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VowelGuideEntry {
    pub keys: &'static str,
    pub independent: &'static str,
    pub kar: &'static str,
    pub forced_kar: &'static str,
    pub example_roman: &'static str,
    pub example_bn: &'static str,
}

/// Single Roman-to-Bengali consonant keycap mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConsonantKeyEntry {
    pub keys: &'static str,
    pub output: &'static str,
    pub sample_roman: &'static str,
}

/// Logical row/group of Bengali consonants (`ক-বর্গ`, `চ-বর্গ`, etc.).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConsonantGroup {
    pub title_en: &'static str,
    pub title_bn: &'static str,
    pub items: &'static [ConsonantKeyEntry],
}

/// Special sign, escape breaker, punctuation, or digit mapping entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpecialSignEntry {
    pub keys: &'static str,
    pub output: &'static str,
    pub label_en: &'static str,
    pub label_bn: &'static str,
    pub sample_roman: &'static str,
}

/// Contextual phonetic rule card (`ng`/`Ng`/`NG`, `rr`/`r`, `y`, `Z`, `aZ`, `w`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContextRuleCard {
    pub pattern: &'static str,
    pub title_en: &'static str,
    pub title_bn: &'static str,
    pub summary_en: &'static str,
    pub summary_bn: &'static str,
    pub examples: &'static [(&'static str, &'static str)],
}

/// Common mistake vs. pro trick comparison card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MistakeTrickEntry {
    pub goal_en: &'static str,
    pub goal_bn: &'static str,
    pub trap_roman: &'static str,
    pub trick_roman: &'static str,
    pub result_bn: &'static str,
}

/// Graduated interactive typing drill verified live inside the Learning Studio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PracticeDrill {
    pub level_en: &'static str,
    pub level_bn: &'static str,
    pub roman: &'static str,
    pub expected_bn: &'static str,
    pub skill_en: &'static str,
    pub skill_bn: &'static str,
}

pub static STARTER_WORDS: &[StarterWordEntry] = &[
    StarterWordEntry {
        roman: "ami",
        output_bn: "আমি",
        note_en: "Word-start `a` → আ, consonant + `i` → ি",
        note_bn: "শব্দের শুরুতে `a` → আ, ব্যঞ্জনের পরে `i` → ি",
    },
    StarterWordEntry {
        roman: "bangla",
        output_bn: "বাংলা",
        note_en: "Contextual `ng` turns into অনুস্বার (ং)",
        note_bn: "`ng` এখানে অনুস্বার (ং) হয়েছে",
    },
    StarterWordEntry {
        roman: "amar sOnar bangla.",
        output_bn: "আমার সোনার বাংলা।",
        note_en: "Capital `O` gives ো; `.` gives দাঁড়ি (।)",
        note_bn: "বড় `O` দিলে ো এবং `.` দিলে দাঁড়ি (।)",
    },
    StarterWordEntry {
        roman: "dhonnobad",
        output_bn: "ধন্যবাদ",
        note_en: "Smart dictionary normalizes casual spelling",
        note_bn: "স্মার্ট ডিকশনারি স্বাভাবিক বানান ধরে নেয়",
    },
    StarterWordEntry {
        roman: "bhalobasha",
        output_bn: "ভালোবাসা",
        note_en: "`bh` → ভ, `sh` → শ, plus color emoji hint",
        note_bn: "`bh` → ভ, `sh` → শ এবং সাথে রঙিন ইমোজি হিন্ট",
    },
];

pub static CASE_CONTRASTS: &[CaseContrastEntry] = &[
    CaseContrastEntry {
        keys: "o / O",
        output: "অ · ও / ো",
        sample_roman: "Omor",
        hint_en: "`o` = inherent অ, `O` = ও / ো",
        hint_bn: "`o` = অ (অন্তর্নিহিত), `O` = ও / ো",
    },
    CaseContrastEntry {
        keys: "i / I",
        output: "ই / ি · ঈ / ী",
        sample_roman: "nodI",
        hint_en: "`i` = short ই-কার, `I`/`ee` = দীর্ঘ ঈ-কার",
        hint_bn: "`i` = হ্রস্ব ই-কার, `I`/`ee` = দীর্ঘ ঈ-কার",
    },
    CaseContrastEntry {
        keys: "u / U",
        output: "উ / ু · ঊ / ূ",
        sample_roman: "dUr",
        hint_en: "`u` = short উ-কার, `U` = দীর্ঘ ঊ-কার",
        hint_bn: "`u` = হ্রস্ব উ-কার, `U` = দীর্ঘ ঊ-কার",
    },
    CaseContrastEntry {
        keys: "t / T",
        output: "ত · ট",
        sample_roman: "Taka",
        hint_en: "`t` = dental ত, `T` = retroflex ট",
        hint_bn: "`t` = ত, বড় `T` = ট",
    },
    CaseContrastEntry {
        keys: "d / D",
        output: "দ · ড",
        sample_roman: "Dak",
        hint_en: "`d` = dental দ, `D` = retroflex ড",
        hint_bn: "`d` = দ, বড় `D` = ড",
    },
    CaseContrastEntry {
        keys: "n / N",
        output: "ন · ণ",
        sample_roman: "gaN",
        hint_en: "`n` = ন, `N` = মূর্ধন্য ণ",
        hint_bn: "`n` = ন, বড় `N` = ণ",
    },
    CaseContrastEntry {
        keys: "s / S / Sh",
        output: "স · শ · ষ",
        sample_roman: "Shraban",
        hint_en: "`s` = স, `S`/`sh` = শ, `Sh` = ষ",
        hint_bn: "`s` = স, `S`/`sh` = শ, `Sh` = ষ",
    },
    CaseContrastEntry {
        keys: "r / R / Rh",
        output: "র · ড় · ঢ়",
        sample_roman: "baRi",
        hint_en: "`r` = র, `R` = ড়, `Rh` = ঢ়",
        hint_bn: "`r` = র, `R` = ড়, `Rh` = ঢ়",
    },
    CaseContrastEntry {
        keys: "y / Y",
        output: "য় (ctx) · য়",
        sample_roman: "somoy",
        hint_en: "`y` adapts contextually, `Y` is always য়",
        hint_bn: "`y` অবস্থান বুঝে বসে, `Y` সবসময় য়",
    },
    CaseContrastEntry {
        keys: "j / J",
        output: "জ · জ়",
        sample_roman: "Jom",
        hint_en: "`j` = জ, `J` = জ় (nukta)",
        hint_bn: "`j` = জ, `J` = জ় (নুকতা)",
    },
    CaseContrastEntry {
        keys: "Z",
        output: "্য (forced)",
        sample_roman: "raZb",
        hint_en: "Forces জ-ফলা (inserts ZWJ after standalone র)",
        hint_bn: "জোরপূর্বক জ-ফলা (র-এর পর র‍্যা হয়)",
    },
    CaseContrastEntry {
        keys: "Ng / NG",
        output: "ঙ · ঞ",
        sample_roman: "jNG",
        hint_en: "`Ng` = ঙ, `NG` = ঞ (`ng` = contextual)",
        hint_bn: "`Ng` = ঙ, `NG` = ঞ (`ng` = প্রসঙ্গভেদে)",
    },
];

pub static VOWEL_GUIDE: &[VowelGuideEntry] = &[
    VowelGuideEntry {
        keys: "o",
        independent: "অ",
        kar: "—",
        forced_kar: "o`",
        example_roman: "omor",
        example_bn: "অমর",
    },
    VowelGuideEntry {
        keys: "O",
        independent: "ও",
        kar: "ো",
        forced_kar: "O`",
        example_roman: "Omor",
        example_bn: "ওমর",
    },
    VowelGuideEntry {
        keys: "a",
        independent: "আ",
        kar: "া",
        forced_kar: "a`",
        example_roman: "amar",
        example_bn: "আমার",
    },
    VowelGuideEntry {
        keys: "i",
        independent: "ই",
        kar: "ি",
        forced_kar: "i`",
        example_roman: "din",
        example_bn: "দিন",
    },
    VowelGuideEntry {
        keys: "I / ee",
        independent: "ঈ",
        kar: "ী",
        forced_kar: "I` / ee`",
        example_roman: "nodI",
        example_bn: "নদী",
    },
    VowelGuideEntry {
        keys: "u / oo",
        independent: "উ",
        kar: "ু",
        forced_kar: "u` / oo`",
        example_roman: "suru",
        example_bn: "শুরু",
    },
    VowelGuideEntry {
        keys: "U",
        independent: "ঊ",
        kar: "ূ",
        forced_kar: "U`",
        example_roman: "dUr",
        example_bn: "দূর",
    },
    VowelGuideEntry {
        keys: "rri",
        independent: "ঋ",
        kar: "ৃ",
        forced_kar: "rri`",
        example_roman: "grriho",
        example_bn: "গৃহ",
    },
    VowelGuideEntry {
        keys: "e",
        independent: "এ",
        kar: "ে",
        forced_kar: "e`",
        example_roman: "desh",
        example_bn: "দেশ",
    },
    VowelGuideEntry {
        keys: "OI",
        independent: "ঐ",
        kar: "ৈ",
        forced_kar: "OI`",
        example_roman: "bOIshakh",
        example_bn: "বৈশাখ",
    },
    VowelGuideEntry {
        keys: "OU",
        independent: "ঔ",
        kar: "ৌ",
        forced_kar: "OU`",
        example_roman: "nOUka",
        example_bn: "নৌকা",
    },
];

pub static CONSONANT_GROUPS: &[ConsonantGroup] = &[
    ConsonantGroup {
        title_en: "Velar (ক-বর্গ)",
        title_bn: "ক-বর্গ",
        items: &[
            ConsonantKeyEntry {
                keys: "k / q",
                output: "ক",
                sample_roman: "kolom",
            },
            ConsonantKeyEntry {
                keys: "kh",
                output: "খ",
                sample_roman: "khobor",
            },
            ConsonantKeyEntry {
                keys: "g",
                output: "গ",
                sample_roman: "gan",
            },
            ConsonantKeyEntry {
                keys: "gh",
                output: "ঘ",
                sample_roman: "ghor",
            },
            ConsonantKeyEntry {
                keys: "Ng",
                output: "ঙ",
                sample_roman: "roNg",
            },
        ],
    },
    ConsonantGroup {
        title_en: "Palatal (চ-বর্গ)",
        title_bn: "চ-বর্গ",
        items: &[
            ConsonantKeyEntry {
                keys: "c",
                output: "চ",
                sample_roman: "cad",
            },
            ConsonantKeyEntry {
                keys: "ch / chh",
                output: "ছ",
                sample_roman: "chobi",
            },
            ConsonantKeyEntry {
                keys: "j",
                output: "জ",
                sample_roman: "jol",
            },
            ConsonantKeyEntry {
                keys: "jh",
                output: "ঝ",
                sample_roman: "jhor",
            },
            ConsonantKeyEntry {
                keys: "NG",
                output: "ঞ",
                sample_roman: "jNG",
            },
        ],
    },
    ConsonantGroup {
        title_en: "Retroflex (ট-বর্গ)",
        title_bn: "ট-বর্গ",
        items: &[
            ConsonantKeyEntry {
                keys: "T",
                output: "ট",
                sample_roman: "Taka",
            },
            ConsonantKeyEntry {
                keys: "Th",
                output: "ঠ",
                sample_roman: "Thik",
            },
            ConsonantKeyEntry {
                keys: "D",
                output: "ড",
                sample_roman: "Dak",
            },
            ConsonantKeyEntry {
                keys: "Dh",
                output: "ঢ",
                sample_roman: "Dhaka",
            },
            ConsonantKeyEntry {
                keys: "N",
                output: "ণ",
                sample_roman: "kaN",
            },
        ],
    },
    ConsonantGroup {
        title_en: "Dental (ত-বর্গ)",
        title_bn: "ত-বর্গ",
        items: &[
            ConsonantKeyEntry {
                keys: "t",
                output: "ত",
                sample_roman: "tumi",
            },
            ConsonantKeyEntry {
                keys: "th",
                output: "থ",
                sample_roman: "thaka",
            },
            ConsonantKeyEntry {
                keys: "d",
                output: "দ",
                sample_roman: "desh",
            },
            ConsonantKeyEntry {
                keys: "dh",
                output: "ধ",
                sample_roman: "dhon",
            },
            ConsonantKeyEntry {
                keys: "n",
                output: "ন",
                sample_roman: "nam",
            },
        ],
    },
    ConsonantGroup {
        title_en: "Labial (প-বর্গ)",
        title_bn: "প-বর্গ",
        items: &[
            ConsonantKeyEntry {
                keys: "p",
                output: "প",
                sample_roman: "pata",
            },
            ConsonantKeyEntry {
                keys: "f / ph",
                output: "ফ",
                sample_roman: "ful",
            },
            ConsonantKeyEntry {
                keys: "b",
                output: "ব",
                sample_roman: "boi",
            },
            ConsonantKeyEntry {
                keys: "v / bh",
                output: "ভ",
                sample_roman: "bhat",
            },
            ConsonantKeyEntry {
                keys: "m",
                output: "ম",
                sample_roman: "mon",
            },
        ],
    },
    ConsonantGroup {
        title_en: "Approximants & Liquids",
        title_bn: "অন্তঃস্থ বর্ণ",
        items: &[
            ConsonantKeyEntry {
                keys: "z",
                output: "য",
                sample_roman: "zog",
            },
            ConsonantKeyEntry {
                keys: "r",
                output: "র",
                sample_roman: "rat",
            },
            ConsonantKeyEntry {
                keys: "l",
                output: "ল",
                sample_roman: "lal",
            },
            ConsonantKeyEntry {
                keys: "y",
                output: "য় / ্য / ইয়",
                sample_roman: "somoy",
            },
            ConsonantKeyEntry {
                keys: "Y",
                output: "য়",
                sample_roman: "Y",
            },
            ConsonantKeyEntry {
                keys: "w",
                output: "ও / ওয় / ্ব",
                sample_roman: "khawa",
            },
        ],
    },
    ConsonantGroup {
        title_en: "Sibilants, Glottal & Nukta",
        title_bn: "উষ্ম ও বিশেষ বর্ণ",
        items: &[
            ConsonantKeyEntry {
                keys: "S / sh",
                output: "শ",
                sample_roman: "shanti",
            },
            ConsonantKeyEntry {
                keys: "Sh",
                output: "ষ",
                sample_roman: "bhaSha",
            },
            ConsonantKeyEntry {
                keys: "s",
                output: "স",
                sample_roman: "sokal",
            },
            ConsonantKeyEntry {
                keys: "h",
                output: "হ",
                sample_roman: "hasi",
            },
            ConsonantKeyEntry {
                keys: "R",
                output: "ড়",
                sample_roman: "baRi",
            },
            ConsonantKeyEntry {
                keys: "Rh",
                output: "ঢ়",
                sample_roman: "gaRh",
            },
            ConsonantKeyEntry {
                keys: "J",
                output: "জ়",
                sample_roman: "J",
            },
            ConsonantKeyEntry {
                keys: "Z",
                output: "্য",
                sample_roman: "raZ",
            },
            ConsonantKeyEntry {
                keys: "x",
                output: "ক্স",
                sample_roman: "bax",
            },
        ],
    },
];

pub static SPECIAL_SIGNS: &[SpecialSignEntry] = &[
    SpecialSignEntry {
        keys: "`",
        output: "break",
        label_en: "Stops auto-conjunct or kar merge",
        label_bn: "যুক্তবর্ণ বা কার ভাঙার জন্য",
        sample_roman: "am`ra",
    },
    SpecialSignEntry {
        keys: ",,",
        output: "্",
        label_en: "Explicit Hasanta (হসন্ত)",
        label_bn: "সরাসরি হসন্ত যোগ করতে",
        sample_roman: "deb,,jani",
    },
    SpecialSignEntry {
        keys: "t``",
        output: "ৎ",
        label_en: "Khanda-Ta (খণ্ড ত)",
        label_bn: "খণ্ড ত লিখতে",
        sample_roman: "t``",
    },
    SpecialSignEntry {
        keys: "^",
        output: "ঁ",
        label_en: "Chandrabindu (চন্দ্রবিন্দু)",
        label_bn: "চন্দ্রবিন্দু দিতে",
        sample_roman: "ca^d",
    },
    SpecialSignEntry {
        keys: ":",
        output: "ঃ",
        label_en: "Visarga (বিসর্গ)",
        label_bn: "বিসর্গ দিতে",
        sample_roman: "du:kh",
    },
    SpecialSignEntry {
        keys: ":`",
        output: ":",
        label_en: "Literal ASCII colon",
        label_bn: "সাধারণ কোলন চিহ্ন",
        sample_roman: ":`",
    },
    SpecialSignEntry {
        keys: ".",
        output: "।",
        label_en: "Bengali Dari (দাঁড়ি)",
        label_bn: "বাংলা দাঁড়ি",
        sample_roman: "ami.",
    },
    SpecialSignEntry {
        keys: ".. / .`",
        output: ".",
        label_en: "Literal ASCII period",
        label_bn: "ইংরেজি ফুলস্টপ",
        sample_roman: "..",
    },
    SpecialSignEntry {
        keys: "...",
        output: "…",
        label_en: "Ellipsis",
        label_bn: "তিন ডট চিহ্ন",
        sample_roman: "...",
    },
    SpecialSignEntry {
        keys: "|",
        output: ".",
        label_en: "Period shortcut (optional)",
        label_bn: "ফুলস্টপ শর্টকাট (ঐচ্ছিক)",
        sample_roman: "|",
    },
    SpecialSignEntry {
        keys: "$",
        output: "৳",
        label_en: "Bangladeshi Taka sign",
        label_bn: "বাংলাদেশি টাকার চিহ্ন",
        sample_roman: "$100",
    },
    SpecialSignEntry {
        keys: "0–9",
        output: "০–৯ / 0–9",
        label_en: "Toggle fast on Top Bar ১২/12",
        label_bn: "টপ বারের ১২/12 বাটনে দ্রুত বদল",
        sample_roman: "2026",
    },
];

pub static CONTEXT_RULES: &[ContextRuleCard] = &[
    ContextRuleCard {
        pattern: "ng / Ng / NG",
        title_en: "Nasals & Anusvara",
        title_bn: "অনুস্বার, ঙ ও ঞ",
        summary_en: "Contextual `ng` forms ং or nasal conjuncts (ঙ্গ/ঙ্ক/ঙ্ঘ); `Ng` is always ঙ; `NG` is always ঞ.",
        summary_bn: "প্রসঙ্গভেদে `ng` হয় ং অথবা ঙ্গ/ঙ্ক; `Ng` সবসময় ঙ; `NG` সবসময় ঞ।",
        examples: &[
            ("bangla", "বাংলা"),
            ("rongin", "রঙিন"),
            ("bongo", "বঙ্গ"),
            ("jNG", "জ্ঞ"),
        ],
    },
    ContextRuleCard {
        pattern: "rr vs r",
        title_en: "Reph (র্) vs r-Phala (্র)",
        title_bn: "রেফ (র্) বনাম র-ফলা (্র)",
        summary_en: "`rr` before a consonant creates Reph (র্); single `r` after a consonant creates r-phala (্র).",
        summary_bn: "ব্যঞ্জনের আগে `rr` দিলে রেফ (র্), আর পরে `r` দিলে র-ফলা (্র) হয়।",
        examples: &[
            ("orrko", "অর্ক"),
            ("arrtonad", "আর্তনাদ"),
            ("prithibi", "পৃথিবী"),
            ("krisok", "কৃষক"),
        ],
    },
    ContextRuleCard {
        pattern: "y",
        title_en: "Contextual `y`",
        title_bn: "অবস্থানভেদে `y`",
        summary_en: "Word-start `y` → ইয়; post-vowel → য়; after consonant → জ-ফলা (্য); after r-phala → ্র্য.",
        summary_bn: "শুরুতে ইয়, স্বরের পর য়, ব্যঞ্জনের পর জ-ফলা (্য), আর র-ফলার পর ্র্য।",
        examples: &[
            ("yahoo", "ইয়াহু"),
            ("somoy", "সময়"),
            ("priyo", "প্রিয়"),
            ("daridryo", "দারিদ্র্য"),
        ],
    },
    ContextRuleCard {
        pattern: "Z",
        title_en: "Forced জ-ফলা & ZWJ",
        title_bn: "জোরপূর্বক জ-ফলা ও ZWJ",
        summary_en: "Forces ্য anywhere. Adds ZWJ after standalone র so shapers show র‍্যা instead of Reph.",
        summary_bn: "যেকোনো জায়গায় ্য বসায়। একক র-এর পর ZWJ দিয়ে র‍্যা ঠিকমতো দেখায়।",
        examples: &[
            ("rZ", "র\u{200D}\u{09CD}য"),
            ("raZ", "র\u{200D}\u{09CD}যা"),
            ("brZanD", "ব্র্যান্ড"),
            ("prZakTis", "প্র্যাকটিস"),
        ],
    },
    ContextRuleCard {
        pattern: "aZ",
        title_en: "Bengali এ-কার অ্যা (aZ)",
        title_bn: "অ্যা লিখতে aZ",
        summary_en: "Word-start / post-break `aZ` becomes অ্যা; after a consonant it cleanly forms C + ্যা.",
        summary_bn: "শুরুতে `aZ` লিখলে অ্যা হয়, আর ব্যঞ্জনের পর ্যা হয়।",
        examples: &[
            ("aZDmin", "অ্যাডমিন"),
            ("aZromeTik", "অ্যারোমেটিক"),
            ("bZa", "ব্যা"),
        ],
    },
    ContextRuleCard {
        pattern: "w",
        title_en: "Contextual `w`",
        title_bn: "অবস্থানভেদে `w`",
        summary_en: "Word-start `w` → ও; between vowels → ওয়; after a consonant → ব-ফলা (্ব).",
        summary_bn: "শুরুতে ও, দুই স্বরের মাঝে ওয়, আর ব্যঞ্জনের পর ব-ফলা (্ব)।",
        examples: &[
            ("wajib", "ওয়াজিব"),
            ("khawa", "খাওয়া"),
            ("howa", "হওয়া"),
            ("bishwo", "বিশ্ব"),
        ],
    },
];

pub static MISTAKE_TRICKS: &[MistakeTrickEntry] = &[
    MistakeTrickEntry {
        goal_en: "Write ওমর instead of অমর",
        goal_bn: "অমর-এর বদলে ওমর লিখতে",
        trap_roman: "omor",
        trick_roman: "Omor",
        result_bn: "ওমর",
    },
    MistakeTrickEntry {
        goal_en: "Keep আমরা unjoined",
        goal_bn: "আমরা-য় ম্র না জোড়াতে",
        trap_roman: "amra",
        trick_roman: "am`ra",
        result_bn: "আমরা",
    },
    MistakeTrickEntry {
        goal_en: "Write র‍্যাব (not Reph র্য)",
        goal_bn: "র্য না হয়ে র‍্যাব লিখতে",
        trap_roman: "ryab",
        trick_roman: "raZb",
        result_bn: "র\u{200D}\u{09CD}যাব",
    },
    MistakeTrickEntry {
        goal_en: "Keep দেব্জানি literal (not দেবযানী)",
        goal_bn: "দেবযানী না হয়ে দেব্জানি লিখতে",
        trap_roman: "debjani",
        trick_roman: "deb,,jani",
        result_bn: "দেব্জানি",
    },
    MistakeTrickEntry {
        goal_en: "Type ৎ (not ত')",
        goal_bn: "ত'-এর বদলে খণ্ড ত (ৎ)",
        trap_roman: "t'",
        trick_roman: "t``",
        result_bn: "ৎ",
    },
    MistakeTrickEntry {
        goal_en: "Keep সন্নি safe at #1",
        goal_bn: "সন্নি যেন জোর করে সনি না হয়",
        trap_roman: "sonni",
        trick_roman: "sonni",
        result_bn: "সন্নি",
    },
];

pub static PRACTICE_DRILLS: &[PracticeDrill] = &[
    PracticeDrill {
        level_en: "Beginner",
        level_bn: "শুরু",
        roman: "amar desh bangladesh.",
        expected_bn: "আমার দেশ বাংলাদেশ।",
        skill_en: "Vowels, ng, sh, dari",
        skill_bn: "স্বর, ng, sh, দাঁড়ি",
    },
    PracticeDrill {
        level_en: "Beginner",
        level_bn: "শুরু",
        roman: "amar sOnar bangla.",
        expected_bn: "আমার সোনার বাংলা।",
        skill_en: "Capital O kar",
        skill_bn: "বড় O কার",
    },
    PracticeDrill {
        level_en: "Beginner",
        level_bn: "শুরু",
        roman: "tumi kemon acho?",
        expected_bn: "তুমি কেমন আছো?",
        skill_en: "Verb agreement",
        skill_bn: "ক্রিয়াপদ মিল",
    },
    PracticeDrill {
        level_en: "Beginner",
        level_bn: "শুরু",
        roman: "apni kemon achen?",
        expected_bn: "আপনি কেমন আছেন?",
        skill_en: "Honorific form",
        skill_bn: "সম্মানসূচক রূপ",
    },
    PracticeDrill {
        level_en: "Intermediate",
        level_bn: "মাঝারি",
        roman: "kaj ki suru korte pari.",
        expected_bn: "কাজ কি শুরু করতে পারি।",
        skill_en: "Dict normalize (suru → শুরু)",
        skill_bn: "ডিকশনারি রূপান্তর",
    },
    PracticeDrill {
        level_en: "Intermediate",
        level_bn: "মাঝারি",
        roman: "amra protidin bangla likhi.",
        expected_bn: "আমরা প্রতিদিন বাংলা লিখি।",
        skill_en: "Multi-word & conjuncts",
        skill_bn: "একাধিক শব্দ ও যুক্তবর্ণ",
    },
    PracticeDrill {
        level_en: "Intermediate",
        level_bn: "মাঝারি",
        roman: "bOIshakh dine nOUka calai.",
        expected_bn: "বৈশাখ দিনে নৌকা চালাই।",
        skill_en: "Diphthongs OI / OU",
        skill_bn: "যৌগিক স্বর OI / OU",
    },
    PracticeDrill {
        level_en: "Advanced",
        level_bn: "উন্নত",
        roman: "swadhinota O bishwobiddaloy shongskriti.",
        expected_bn: "স্বাধীনতা ও বিশ্ববিদ্যালয় সংস্কৃতি।",
        skill_en: "w, shw, multi-conjuncts",
        skill_bn: "w, shw, জটিল যুক্তবর্ণ",
    },
    PracticeDrill {
        level_en: "Advanced",
        level_bn: "উন্নত",
        roman: "brZanD ebong prZakTis dorkar.",
        expected_bn: "ব্র্যান্ড এবং প্র্যাকটিস দরকার।",
        skill_en: "r-phala + Z (no ZWJ)",
        skill_bn: "র-ফলা + Z নিয়ম",
    },
    PracticeDrill {
        level_en: "Master",
        level_bn: "মাস্টার",
        roman: "lokkhmi, byakti, debjani O deb,,jani.",
        expected_bn: "লক্ষ্মী, ব্যক্তি, দেবযানী ও দেব্জানি।",
        skill_en: "Triple conjunct, shortcuts, ,,",
        skill_bn: "তিন-বর্ণ, শর্টকাট ও ,,",
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Dict, Engine, KeyCode, KeyEvent, LayoutKind, Modifiers};
    use unicode_normalization::UnicodeNormalization;

    fn type_phrase(engine: &mut Engine, roman: &str) -> String {
        let mut out = String::new();
        for ch in roman.chars() {
            let act = if ch == ' ' {
                engine.process_key(KeyEvent {
                    code: KeyCode::Space,
                    ascii: b' ',
                    modifiers: Modifiers::empty(),
                    is_press: true,
                })
            } else if ch.is_ascii() {
                engine.process_key(KeyEvent {
                    code: KeyCode::Char,
                    ascii: ch as u8,
                    modifiers: Modifiers::empty(),
                    is_press: true,
                })
            } else {
                continue;
            };
            out.push_str(&act.commit);
        }
        let flush = engine.process_key(KeyEvent {
            code: KeyCode::Enter,
            ascii: b'\n',
            modifiers: Modifiers::empty(),
            is_press: true,
        });
        out.push_str(&flush.commit);
        out.nfc().collect()
    }

    #[test]
    fn guide_catalogs_are_populated_and_examples_stay_consistent() {
        assert_eq!(STARTER_WORDS.len(), 5);
        assert_eq!(CASE_CONTRASTS.len(), 12);
        assert_eq!(VOWEL_GUIDE.len(), 11);
        assert_eq!(CONSONANT_GROUPS.len(), 7);
        assert_eq!(SPECIAL_SIGNS.len(), 12);
        assert_eq!(CONTEXT_RULES.len(), 6);
        assert_eq!(MISTAKE_TRICKS.len(), 6);
        assert_eq!(PRACTICE_DRILLS.len(), 10);

        let dict = Dict::embedded();
        let mut eng = Engine::with_dict(std::sync::Arc::new(dict), Default::default());
        let mut dict_cfg = crate::config::AppConfig::default();
        dict_cfg.phonetic.character_mode_default = false;
        eng.apply_config(&dict_cfg);
        eng.set_layout(LayoutKind::Phonetic);

        for item in STARTER_WORDS {
            eng.reset();
            assert_eq!(
                type_phrase(&mut eng, item.roman),
                item.output_bn.nfc().collect::<String>(),
                "starter mismatch for {}",
                item.roman
            );
        }
        for item in MISTAKE_TRICKS {
            eng.reset();
            assert_eq!(
                type_phrase(&mut eng, item.trick_roman),
                item.result_bn.nfc().collect::<String>(),
                "trick mismatch for {}",
                item.trick_roman
            );
        }
        for item in VOWEL_GUIDE {
            eng.reset();
            assert_eq!(
                type_phrase(&mut eng, item.example_roman),
                item.example_bn.nfc().collect::<String>(),
                "vowel mismatch for {}",
                item.example_roman
            );
        }
        for drill in PRACTICE_DRILLS {
            eng.reset();
            assert_eq!(
                type_phrase(&mut eng, drill.roman),
                drill.expected_bn.nfc().collect::<String>(),
                "drill mismatch for {}",
                drill.roman
            );
        }
    }
}

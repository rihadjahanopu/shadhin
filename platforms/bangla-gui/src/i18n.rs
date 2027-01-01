//! Lightweight compile-time bilingual UI string catalog (`English` / `বাংলা`).

use bangla_core::UiLanguage;

use crate::app_state::SettingsTab;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsGroup {
    Core,
    Typing,
    Smart,
    More,
}

impl SettingsGroup {
    pub const ALL: &'static [Self] = &[Self::Core, Self::Typing, Self::Smart, Self::More];

    pub fn tabs(self) -> &'static [SettingsTab] {
        match self {
            Self::Core => &[
                SettingsTab::General,
                SettingsTab::Interface,
                SettingsTab::Hotkeys,
            ],
            Self::Typing => &[
                SettingsTab::Phonetic,
                SettingsTab::AvroGuide,
                SettingsTab::FixedLayouts,
                SettingsTab::Emoji,
                SettingsTab::AutoCorrect,
            ],
            Self::Smart => &[SettingsTab::Tools, SettingsTab::Voice],
            Self::More => &[SettingsTab::GlobalOutput],
        }
    }
}

pub fn group_label(group: SettingsGroup, lang: UiLanguage) -> &'static str {
    match (group, lang) {
        (SettingsGroup::Core, UiLanguage::English) => "CORE",
        (SettingsGroup::Core, UiLanguage::Bengali) => "মূল সেটিংস",
        (SettingsGroup::Typing, UiLanguage::English) => "TYPING",
        (SettingsGroup::Typing, UiLanguage::Bengali) => "টাইপিং",
        (SettingsGroup::Smart, UiLanguage::English) => "SMART",
        (SettingsGroup::Smart, UiLanguage::Bengali) => "স্মার্ট",
        (SettingsGroup::More, UiLanguage::English) => "MORE",
        (SettingsGroup::More, UiLanguage::Bengali) => "আরও",
    }
}

pub fn tab_label(tab: SettingsTab, lang: UiLanguage) -> &'static str {
    match (tab, lang) {
        (SettingsTab::General, UiLanguage::English) => "General",
        (SettingsTab::General, UiLanguage::Bengali) => "সাধারণ",
        (SettingsTab::Interface, UiLanguage::English) => "Appearance & Themes",
        (SettingsTab::Interface, UiLanguage::Bengali) => "থিম ও ইন্টারফেস",
        (SettingsTab::Hotkeys, UiLanguage::English) => "Hotkeys",
        (SettingsTab::Hotkeys, UiLanguage::Bengali) => "শর্টকাট কি",
        (SettingsTab::Phonetic, UiLanguage::English) => "Phonetic",
        (SettingsTab::Phonetic, UiLanguage::Bengali) => "ফনেটিক",
        (SettingsTab::AvroGuide, UiLanguage::English) => "Avro Guide",
        (SettingsTab::AvroGuide, UiLanguage::Bengali) => "অভ্র গাইড",
        (SettingsTab::Emoji, UiLanguage::English) => "Emoji & Suggest",
        (SettingsTab::Emoji, UiLanguage::Bengali) => "ইমোজি ও সাজেশন",
        (SettingsTab::FixedLayouts, UiLanguage::English) => "Fixed Layouts",
        (SettingsTab::FixedLayouts, UiLanguage::Bengali) => "ফিক্সড লেআউট",
        (SettingsTab::AutoCorrect, UiLanguage::English) => "Auto Correct & Dict",
        (SettingsTab::AutoCorrect, UiLanguage::Bengali) => "অটোকারেক্ট ও শব্দকোষ",
        (SettingsTab::Tools, UiLanguage::English) => "Smart Tools",
        (SettingsTab::Tools, UiLanguage::Bengali) => "স্মার্ট টুলস",
        (SettingsTab::Voice, UiLanguage::English) => "Voice Typing",
        (SettingsTab::Voice, UiLanguage::Bengali) => "ভয়েস টাইপিং",
        (SettingsTab::GlobalOutput, UiLanguage::English) => "Output & Converter",
        (SettingsTab::GlobalOutput, UiLanguage::Bengali) => "আউটপুট ও কনভার্টার",
    }
}

pub fn search_placeholder(lang: UiLanguage) -> &'static str {
    match lang {
        UiLanguage::English => "Search settings… (Ctrl+K)",
        UiLanguage::Bengali => "সেটিংস খুঁজুন… (Ctrl+K)",
    }
}

pub fn quick_test_label(lang: UiLanguage) -> &'static str {
    match lang {
        UiLanguage::English => "Quick Type Test",
        UiLanguage::Bengali => "দ্রুত টাইপ টেস্ট",
    }
}

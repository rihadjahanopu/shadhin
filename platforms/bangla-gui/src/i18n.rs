//! Lightweight compile-time bilingual UI string catalog (`English` / `বাংলা`).

use bangla_core::UiLanguage;

use crate::app_state::SettingsTab;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsGroup {
    Core,
    Typing,
    Smart,
    More,
    Update,
}

impl SettingsGroup {
    pub const ALL: &'static [Self] = &[
        Self::Core,
        Self::Typing,
        Self::Smart,
        Self::More,
        Self::Update,
    ];

    pub fn tabs(self) -> &'static [SettingsTab] {
        match self {
            Self::Core => &[
                SettingsTab::General,
                SettingsTab::Interface,
                SettingsTab::Fonts,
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
            Self::Update => &[SettingsTab::Updates],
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
        (SettingsGroup::Update, UiLanguage::English) => "UPDATE",
        (SettingsGroup::Update, UiLanguage::Bengali) => "আপডেট",
    }
}

pub fn tab_label(tab: SettingsTab, lang: UiLanguage) -> &'static str {
    match (tab, lang) {
        (SettingsTab::General, UiLanguage::English) => "General",
        (SettingsTab::General, UiLanguage::Bengali) => "সাধারণ",
        (SettingsTab::Interface, UiLanguage::English) => "Appearance & Themes",
        (SettingsTab::Interface, UiLanguage::Bengali) => "থিম ও ইন্টারফেস",
        (SettingsTab::Fonts, UiLanguage::English) => "Fonts",
        (SettingsTab::Fonts, UiLanguage::Bengali) => "ফন্ট",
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
        (SettingsTab::Updates, UiLanguage::English) => "Updates",
        (SettingsTab::Updates, UiLanguage::Bengali) => "আপডেট",
    }
}

pub fn quick_test_label(lang: UiLanguage) -> &'static str {
    match lang {
        UiLanguage::English => "Quick Type Test",
        UiLanguage::Bengali => "দ্রুত টাইপ টেস্ট",
    }
}

pub fn footer_reset_label(lang: UiLanguage) -> &'static str {
    match lang {
        UiLanguage::English => "Reset Defaults",
        UiLanguage::Bengali => "ডিফল্ট রিসেট",
    }
}

pub fn footer_confirm_reset_label(lang: UiLanguage) -> &'static str {
    match lang {
        UiLanguage::English => "Confirm Reset?",
        UiLanguage::Bengali => "নিশ্চিত রিসেট?",
    }
}

pub fn footer_keep_label(lang: UiLanguage) -> &'static str {
    match lang {
        UiLanguage::English => "Keep",
        UiLanguage::Bengali => "রাখুন",
    }
}

pub fn footer_done_label(lang: UiLanguage) -> &'static str {
    match lang {
        UiLanguage::English => "Done",
        UiLanguage::Bengali => "সম্পন্ন",
    }
}

pub fn footer_revert_label(lang: UiLanguage) -> &'static str {
    match lang {
        UiLanguage::English => "Revert",
        UiLanguage::Bengali => "আগের অবস্থায়",
    }
}

pub fn footer_live_synced_label(lang: UiLanguage) -> &'static str {
    match lang {
        UiLanguage::English => "Live synced",
        UiLanguage::Bengali => "লাইভ সিঙ্কড",
    }
}

pub fn command_trigger_label(lang: UiLanguage) -> &'static str {
    match lang {
        UiLanguage::English => "Search…",
        UiLanguage::Bengali => "খুঁজুন…",
    }
}

pub fn command_placeholder(lang: UiLanguage) -> &'static str {
    match lang {
        UiLanguage::English => "Type a setting, theme, layout, or command…",
        UiLanguage::Bengali => "সেটিং, থিম, লেআউট বা কমান্ড লিখুন…",
    }
}

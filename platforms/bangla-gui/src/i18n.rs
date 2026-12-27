//! Lightweight compile-time bilingual UI string catalog (`English` / `বাংলা`).

use bangla_core::UiLanguage;

use crate::app_state::SettingsTab;

pub fn tab_label(tab: SettingsTab, lang: UiLanguage) -> &'static str {
    match (tab, lang) {
        (SettingsTab::General, UiLanguage::English) => "General",
        (SettingsTab::General, UiLanguage::Bengali) => "সাধারণ",
        (SettingsTab::Interface, UiLanguage::English) => "Interface & Skins",
        (SettingsTab::Interface, UiLanguage::Bengali) => "থিম ও ইন্টারফেস",
        (SettingsTab::Hotkeys, UiLanguage::English) => "Global Hotkeys",
        (SettingsTab::Hotkeys, UiLanguage::Bengali) => "শর্টকাট কি",
        (SettingsTab::Phonetic, UiLanguage::English) => "Phonetic",
        (SettingsTab::Phonetic, UiLanguage::Bengali) => "ফনেটিক ও বুদ্ধিমত্তা",
        (SettingsTab::AvroGuide, UiLanguage::English) => "Avro Guide",
        (SettingsTab::AvroGuide, UiLanguage::Bengali) => "অভ্র শেখা ও রুল",
        (SettingsTab::Emoji, UiLanguage::English) => "Emoji & Suggest",
        (SettingsTab::Emoji, UiLanguage::Bengali) => "ইমোজি ও সাজেশন",
        (SettingsTab::FixedLayouts, UiLanguage::English) => "Fixed Layouts",
        (SettingsTab::FixedLayouts, UiLanguage::Bengali) => "ফিক্সড লেআউট",
        (SettingsTab::AutoCorrect, UiLanguage::English) => "Auto Correct & Dict",
        (SettingsTab::AutoCorrect, UiLanguage::Bengali) => "অটোকারেক্ট ও শব্দকোষ",
        (SettingsTab::Tools, UiLanguage::English) => "Smart Tools",
        (SettingsTab::Tools, UiLanguage::Bengali) => "স্মার্ট টুলস",
        (SettingsTab::Voice, UiLanguage::English) => "Voice Typing (99%)",
        (SettingsTab::Voice, UiLanguage::Bengali) => "ভয়েস টাইপিং",
        (SettingsTab::GlobalOutput, UiLanguage::English) => "Global Output & About",
        (SettingsTab::GlobalOutput, UiLanguage::Bengali) => "আউটপুট ও কনভার্টার",
    }
}

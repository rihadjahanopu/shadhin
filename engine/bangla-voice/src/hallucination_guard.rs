use std::io::Write;

use flate2::Compression;
use flate2::write::ZlibEncoder;

use crate::config::VoiceEngineConfig;

/// Decoder origin used for consensus confidence scoring.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecoderSource {
    ZipformerCtc,
    WhisperBn,
    SyntheticTest,
}

/// Hypothesis emitted by an ASR decoder before anti-hallucination verification.
#[derive(Debug, Clone)]
pub struct RawHypothesis {
    pub text: String,
    pub mean_token_prob: f32,
    pub avg_logprob: f32,
    pub no_speech_prob: f32,
    pub blank_dominance_ratio: f32,
    pub source: DecoderSource,
}

/// Detailed reason a segment was safely suppressed (`0` characters typed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbstainReason {
    EmptyTranscript,
    HighNoSpeechProb,
    CompressionLoopDetected,
    RepetitiveNGramLoop,
    BlocklistedPhantomPhrase,
    NonBengaliNoiseGarbage,
    DualEngineDisagreement,
    LowAcousticConfidence,
    ZeroLexiconVerification,
}

impl AbstainReason {
    pub fn user_hint_bn(self) -> &'static str {
        match self {
            Self::EmptyTranscript => "কোনো কথা শনাক্ত হয়নি",
            Self::HighNoSpeechProb => "কেবল নীরবতা/শব্দ শনাক্ত — লেখা এড়ানো হয়েছে",
            Self::CompressionLoopDetected | Self::RepetitiveNGramLoop => {
                "পুনরাবৃত্তি লুপ শনাক্ত — ভুল লেখা এড়ানো হয়েছে"
            }
            Self::BlocklistedPhantomPhrase => "ফ্যান্টম সাবটাইটেল শব্দ ব্লক করা হয়েছে",
            Self::NonBengaliNoiseGarbage => "অস্পষ্ট নয়েজ — আবার স্পষ্ট করে বলুন",
            Self::DualEngineDisagreement => "দুই ইঞ্জিনে অমিল — আবার বলুন",
            Self::LowAcousticConfidence => "কথা স্পষ্ট নয় (নিশ্চিত নই) — আবার বলুন",
            Self::ZeroLexiconVerification => "অপরিচিত বা অস্পষ্ট শব্দ — লেখা এড়ানো হয়েছে",
        }
    }
}

/// Output of `HallucinationGuard::evaluate`.
#[derive(Debug, Clone, PartialEq)]
pub enum GuardVerdict {
    Accepted {
        text: String,
        confidence: f32,
        agreement_score: f32,
    },
    Abstained {
        reason: AbstainReason,
        best_guess: String,
        confidence: f32,
    },
}

static PHANTOM_PHRASES: &[&str] = &[
    "সাবস্ক্রাইব করুন",
    "চ্যানেলটি সাবস্ক্রাইব",
    "বেল আইকনটি বাজিয়ে",
    "বেল আইকনে ক্লিক",
    "লাইক কমেন্ট এবং শেয়ার",
    "লাইক কমেন্ট শেয়ার",
    "ধন্যবাদ দেখার জন্য",
    "ভিডিওটি দেখার জন্য ধন্যবাদ",
    "পরবর্তী ভিডিওতে দেখা হবে",
    "সাবটাইটেল",
    "thanks for watching",
    "thank you for watching",
    "please subscribe",
    "amara.org",
    "subtitles by",
];

static TECH_ENGLISH_ALLOWLIST: &[&str] = &[
    "api", "app", "bangla", "bug", "ci", "cli", "cpu", "csv", "db", "dns", "docker", "email",
    "ffi", "fst", "git", "github", "gpu", "gpui", "html", "http", "https", "ide", "ime", "json",
    "linux", "macos", "make", "onnx", "pdf", "pr", "ram", "rust", "sdk", "sql", "ssh", "tcp",
    "tsf", "tsv", "ui", "url", "usb", "utf8", "ux", "vad", "wgpu", "wifi", "windows", "xml",
    "yaml", "zip",
];

/// Multi-layer OpenAI + CTC anti-hallucination gate preventing bogus typing during noise/silence.
pub struct HallucinationGuard<'a> {
    cfg: &'a VoiceEngineConfig,
}

impl<'a> HallucinationGuard<'a> {
    pub fn new(cfg: &'a VoiceEngineConfig) -> Self {
        Self { cfg }
    }

    /// Validates a primary hypothesis alongside an optional second-pass verifier hypothesis
    /// and lexical dictionary verification ratio from `bangla-core`.
    pub fn evaluate(
        &self,
        primary: &RawHypothesis,
        verifier: Option<&RawHypothesis>,
        verified_lexicon_ratio: f32,
        word_count: usize,
    ) -> GuardVerdict {
        let trimmed = collapse_spaces(&primary.text);
        if trimmed.is_empty() {
            return abstained(AbstainReason::EmptyTranscript, trimmed, 0.0);
        }

        // 1. Acoustic silence / no-speech guard.
        if primary.no_speech_prob > self.cfg.max_no_speech_prob
            || primary.blank_dominance_ratio > 0.992
        {
            return abstained(AbstainReason::HighNoSpeechProb, trimmed, 0.12);
        }
        if let Some(sec) = verifier
            && sec.no_speech_prob > self.cfg.max_no_speech_prob
            && primary.mean_token_prob < 0.88
        {
            return abstained(AbstainReason::HighNoSpeechProb, trimmed, 0.20);
        }

        // 2-5. Compression loop, repetitive n-gram, phantom blocklist & script purity checks.
        if let Some(reason) = check_text_anomalies(&trimmed, primary.mean_token_prob, self.cfg) {
            let conf = match reason {
                AbstainReason::CompressionLoopDetected => 0.15,
                AbstainReason::RepetitiveNGramLoop => 0.18,
                AbstainReason::BlocklistedPhantomPhrase => 0.25,
                _ => 0.22,
            };
            return abstained(reason, trimmed, conf);
        }

        // 6. Compute calibrated confidence combining acoustic logprob/token prob & dual-engine agreement.
        let primary_conf = calibrated_confidence(primary);
        let (combined_conf, agreement_score) = match verifier {
            Some(sec) => {
                let sec_clean = collapse_spaces(&sec.text);
                if sec_clean.is_empty() && primary_conf < 0.90 {
                    return abstained(
                        AbstainReason::DualEngineDisagreement,
                        trimmed,
                        primary_conf * 0.7,
                    );
                }
                let sec_conf = calibrated_confidence(sec);
                let sim = normalized_char_similarity(&trimmed, &sec_clean);
                // If second pass has much higher confidence and clean text matches CTC skeleton mostly, blend.
                let score = (primary_conf * 0.50 + sec_conf * 0.35 + sim * 0.15).clamp(0.0, 1.0);
                if sim < 0.38 && primary_conf < 0.89 && sec_conf < 0.89 {
                    return abstained(AbstainReason::DualEngineDisagreement, trimmed, score);
                }
                (score, sim)
            }
            None => (primary_conf, 1.0),
        };

        // 7. Lexical verification check against 99.5k Bengali FST dictionary.
        if word_count >= 3 && verified_lexicon_ratio <= 0.01 && combined_conf < 0.93 {
            return abstained(
                AbstainReason::ZeroLexiconVerification,
                trimmed,
                combined_conf * 0.8,
            );
        }

        let chosen_text = if let Some(sec) = verifier
            && calibrated_confidence(sec) > primary_conf + 0.08
        {
            let sec_clean = collapse_spaces(&sec.text);
            if !sec_clean.is_empty()
                && check_text_anomalies(&sec_clean, sec.mean_token_prob, self.cfg).is_none()
            {
                sec_clean
            } else {
                trimmed
            }
        } else {
            trimmed
        };

        // 8. Final Strict99 / Balanced confidence abstention threshold.
        if combined_conf < self.cfg.abstain_threshold {
            return abstained(
                AbstainReason::LowAcousticConfidence,
                chosen_text,
                combined_conf,
            );
        }

        GuardVerdict::Accepted {
            text: chosen_text,
            confidence: combined_conf,
            agreement_score,
        }
    }

    /// Lightweight safety gate for live underlined `Preedit` hypotheses while speaking.
    /// Keeps silence, repetition-loop, phantom-phrase, and script-purity guards active,
    /// while using a lower acoustic floor so partial words appear immediately like Google Voice.
    pub fn evaluate_provisional(
        &self,
        primary: &RawHypothesis,
        provisional_floor: f32,
    ) -> GuardVerdict {
        let trimmed = collapse_spaces(&primary.text);
        if trimmed.is_empty() {
            return abstained(AbstainReason::EmptyTranscript, trimmed, 0.0);
        }
        if primary.no_speech_prob > self.cfg.max_no_speech_prob
            || primary.blank_dominance_ratio > 0.992
        {
            return abstained(AbstainReason::HighNoSpeechProb, trimmed, 0.12);
        }
        if let Some(reason) = check_text_anomalies(&trimmed, primary.mean_token_prob, self.cfg) {
            return abstained(reason, trimmed, 0.18);
        }
        let conf = calibrated_confidence(primary);
        if conf < provisional_floor.clamp(0.25, 0.95) {
            return abstained(AbstainReason::LowAcousticConfidence, trimmed, conf);
        }
        GuardVerdict::Accepted {
            text: trimmed,
            confidence: conf,
            agreement_score: 1.0,
        }
    }
}

fn check_text_anomalies(
    clean_text: &str,
    mean_token_prob: f32,
    cfg: &VoiceEngineConfig,
) -> Option<AbstainReason> {
    let compact = compact_bengali_for_entropy(clean_text);
    if compact.len() >= 18 && zlib_compression_ratio(&compact) > cfg.max_compression_ratio {
        return Some(AbstainReason::CompressionLoopDetected);
    }
    if has_repetitive_ngram_loop(clean_text) {
        return Some(AbstainReason::RepetitiveNGramLoop);
    }
    if matches_phantom_phrase(clean_text, mean_token_prob) {
        return Some(AbstainReason::BlocklistedPhantomPhrase);
    }
    if !has_valid_script_purity(clean_text) {
        return Some(AbstainReason::NonBengaliNoiseGarbage);
    }
    None
}

fn abstained(reason: AbstainReason, best_guess: String, confidence: f32) -> GuardVerdict {
    GuardVerdict::Abstained {
        reason,
        best_guess,
        confidence,
    }
}

fn calibrated_confidence(hyp: &RawHypothesis) -> f32 {
    let logprob_conf = ((hyp.avg_logprob + 1.4) / 1.4).clamp(0.0, 1.0);
    let prob = hyp.mean_token_prob.clamp(0.0, 1.0);
    match hyp.source {
        DecoderSource::ZipformerCtc => (prob * 0.78 + logprob_conf * 0.22).clamp(0.0, 1.0),
        DecoderSource::WhisperBn => {
            if hyp.avg_logprob < -1.0 {
                (prob * 0.45 + logprob_conf * 0.55).min(0.75)
            } else {
                (prob * 0.55 + logprob_conf * 0.45).clamp(0.0, 1.0)
            }
        }
        DecoderSource::SyntheticTest => prob,
    }
}

fn compact_bengali_for_entropy(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.chars().count());
    for ch in text.chars() {
        let code = ch as u32;
        if (0x0980..=0x09FF).contains(&code) {
            out.push((0x80 + (code - 0x0980)) as u8);
        } else if code < 0x80 {
            out.push(code as u8);
        } else {
            let mut buf = [0u8; 4];
            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
        }
    }
    out
}

pub fn zlib_compression_ratio(bytes: &[u8]) -> f32 {
    if bytes.is_empty() {
        return 1.0;
    }
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    if encoder.write_all(bytes).is_err() {
        return 1.0;
    }
    let Ok(compressed) = encoder.finish() else {
        return 1.0;
    };
    if compressed.is_empty() {
        return 1.0;
    }
    bytes.len() as f32 / compressed.len() as f32
}

pub fn has_repetitive_ngram_loop(text: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() < 3 {
        return false;
    }
    // Check single-word consecutive runs >= 3.
    let mut run = 1usize;
    for w in words.windows(2) {
        if w[0] == w[1] {
            run += 1;
            if run >= 3 {
                return true;
            }
        } else {
            run = 1;
        }
    }
    // Check 2-word bigram repeating >= 3 consecutive times (`ক খ ক খ ক খ`).
    if words.len() >= 6 {
        for i in 0..=words.len() - 6 {
            if words[i..i + 2] == words[i + 2..i + 4] && words[i..i + 2] == words[i + 4..i + 6] {
                return true;
            }
        }
    }
    false
}

fn matches_phantom_phrase(text: &str, token_prob: f32) -> bool {
    let lower = text.to_lowercase();
    let word_count = lower.split_whitespace().count();
    for &phrase in PHANTOM_PHRASES {
        if lower.contains(phrase) && (word_count <= 6 || token_prob < 0.94) {
            return true;
        }
    }
    false
}

fn has_valid_script_purity(text: &str) -> bool {
    let mut bangla_chars = 0usize;
    let mut allowed_ascii_chars = 0usize;
    let mut alien_chars = 0usize;

    for tok in text.split_whitespace() {
        let bare = tok.trim_matches(|c: char| {
            !c.is_alphanumeric() && !('\u{0980}'..='\u{09FF}').contains(&c)
        });
        if bare.is_empty() {
            continue;
        }
        let is_tech = TECH_ENGLISH_ALLOWLIST.contains(&bare.to_ascii_lowercase().as_str())
            || bare.chars().all(|c| c.is_ascii_digit());
        for ch in bare.chars() {
            if ('\u{0980}'..='\u{09FF}').contains(&ch) {
                bangla_chars += 1;
            } else if ch.is_ascii_alphanumeric() && is_tech {
                allowed_ascii_chars += 1;
            } else {
                alien_chars += 1;
            }
        }
    }

    let valid = bangla_chars + allowed_ascii_chars;
    valid > 0 && alien_chars * 4 <= valid + alien_chars
}

fn collapse_spaces(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Computes normalized character similarity (`0.0..=1.0`) for dual-engine agreement checks.
pub fn normalized_char_similarity(a: &str, b: &str) -> f32 {
    let ca: Vec<char> = a.chars().collect();
    let cb: Vec<char> = b.chars().collect();
    let max_len = ca.len().max(cb.len());
    if max_len == 0 {
        return 1.0;
    }
    if ca.len() > 256 || cb.len() > 256 {
        return 0.5;
    }
    let mut prev: Vec<usize> = (0..=cb.len()).collect();
    let mut curr = vec![0usize; cb.len() + 1];
    for (i, &ac) in ca.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &bc) in cb.iter().enumerate() {
            let cost = usize::from(ac != bc);
            curr[j + 1] = (curr[j] + 1).min(prev[j + 1] + 1).min(prev[j] + cost);
        }
        prev.copy_from_slice(&curr);
    }
    1.0 - (prev[cb.len()] as f32 / max_len as f32)
}

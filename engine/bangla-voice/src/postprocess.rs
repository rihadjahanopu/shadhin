use std::collections::HashMap;

use bangla_core::{Dict, rescore_asr_sentence_with_confidences};

use crate::commands::{VoiceCommand, apply_spoken_commands, normalize_spoken_bengali_numerals};

/// Post-processed Bengali utterance output ready to preedit/commit into an OS application.
#[derive(Debug, Clone, PartialEq)]
pub struct PostprocessedUtterance {
    pub text: String,
    pub lexicon_corrections: usize,
    pub verified_ratio: f32,
    pub total_words: usize,
    pub commands: Vec<VoiceCommand>,
}

/// Context passed into `finalize_bengali_utterance` keeping calls compact and immutable.
pub struct PostprocessContext<'a> {
    pub dict: &'a Dict,
    pub user_words: &'a [(String, u64)],
    pub autocorrect: &'a [(String, String)],
    pub bigrams: Option<&'a HashMap<(String, String), u64>>,
    pub spoken_commands: bool,
    pub auto_punctuate: bool,
    pub is_final: bool,
}

/// Runs `bangla-core` FST confusion repair, spoken command execution, optional numeral
/// normalization, and smart Bengali punctuation.
pub fn finalize_bengali_utterance(
    raw_text: &str,
    ctx: &PostprocessContext<'_>,
) -> PostprocessedUtterance {
    finalize_bengali_utterance_with_confidences(raw_text, &[], ctx, false)
}

/// Extended utterance finalizer supporting opt-in Bengali numeral normalization.
pub fn finalize_bengali_utterance_with_options(
    raw_text: &str,
    ctx: &PostprocessContext<'_>,
    numeral_normalize: bool,
) -> PostprocessedUtterance {
    finalize_bengali_utterance_with_confidences(raw_text, &[], ctx, numeral_normalize)
}

/// Extended utterance finalizer accepting per-word acoustic confidence scores so rare valid
/// dictionary confusions (`করুম` -> `করুন`) can be repaired safely using FST & bigram evidence.
pub fn finalize_bengali_utterance_with_confidences(
    raw_text: &str,
    word_confidences: &[f32],
    ctx: &PostprocessContext<'_>,
    numeral_normalize: bool,
) -> PostprocessedUtterance {
    let cmd_res = apply_spoken_commands(raw_text, ctx.spoken_commands);
    if cmd_res.text.is_empty() {
        return PostprocessedUtterance {
            text: String::new(),
            lexicon_corrections: 0,
            verified_ratio: 1.0,
            total_words: 0,
            commands: cmd_res.commands,
        };
    }

    let rescored = rescore_asr_sentence_with_confidences(
        &cmd_res.text,
        word_confidences,
        ctx.dict,
        ctx.user_words,
        ctx.autocorrect,
        ctx.bigrams,
    );

    let mut out = if numeral_normalize {
        normalize_spoken_bengali_numerals(&rescored.text)
    } else {
        rescored.text
    };
    if ctx.is_final && ctx.auto_punctuate && !cmd_res.has_explicit_punctuation && !out.is_empty() {
        let trimmed = out.trim_end();
        if !trimmed.ends_with(['।', '?', '!', '.', ',', ':', ';', '\n']) {
            if looks_interrogative(trimmed) {
                out.push('?');
            } else {
                out.push('।');
            }
        }
    }

    PostprocessedUtterance {
        text: out,
        lexicon_corrections: rescored.corrections,
        verified_ratio: rescored.verified_ratio,
        total_words: rescored.total_words,
        commands: cmd_res.commands,
    }
}

fn looks_interrogative(sentence: &str) -> bool {
    let words: Vec<&str> = sentence
        .split_whitespace()
        .map(|tok| tok.trim_matches(|c: char| matches!(c, '।' | ',' | '?' | '!' | '.')))
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return false;
    }

    // Correlative clauses (`কি/কী ... তা ...`) and explicit negative commands (`করো না`) are declarative.
    let has_correlative_ta = words.contains(&"তা")
        && words
            .iter()
            .any(|&w| w == "কি" || w == "কী" || w == "কেমন" || w == "কত");
    if has_correlative_ta {
        return false;
    }
    if matches!(
        words.last().copied(),
        Some(
            "না" | "নয়"
                | "নেই"
                | "নাই"
                | "হবে"
                | "হয়েছে"
                | "করেছেন"
                | "বলেন"
                | "করুন"
                | "করুম"
        )
    ) && !words.ends_with(&["কি", "না"])
        && !words.ends_with(&["কী", "না"])
    {
        return false;
    }

    if words.iter().any(|&w| {
        matches!(
            w,
            "নাকি"
                | "কেন"
                | "কবে"
                | "কোথায়"
                | "কখন"
                | "কেমন"
                | "কীভাবে"
                | "কিভাবে"
        )
    }) {
        return true;
    }
    let tail_start = words.len().saturating_sub(3);
    words[tail_start..].iter().any(|&w| {
        matches!(w, "কি" | "কী" | "কে" | "কারা" | "কাকে" | "কাদের" | "কত" | "কোন")
    })
}

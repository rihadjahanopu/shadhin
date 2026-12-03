use std::sync::Arc;

use bangla_core::Dict;

use crate::asr_ctc::AsrDecoderBackend;
use crate::config::VoiceEngineConfig;
use crate::error::VoiceError;
use crate::hallucination_guard::{DecoderSource, RawHypothesis};
use crate::pipeline::{VoicePipeline, VoicePipelineEvent};

/// Offline evaluation scenario category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvalScenario {
    CleanSpeech,
    ConfusableOrthography,
    SpokenCommand,
    SilenceOrNoiseOnly,
    PhantomLoopAttack,
}

/// Deterministic test/benchmark case for auditing WER/CER & 0% hallucination pass target.
#[derive(Debug, Clone)]
pub struct EvalFixture {
    pub name: String,
    pub scenario: EvalScenario,
    pub primary_hyp: RawHypothesis,
    pub verifier_hyp: Option<RawHypothesis>,
    pub expected_output: Option<String>,
}

/// Aggregated evaluation benchmark scorecard.
#[derive(Debug, Clone, PartialEq)]
pub struct EvalReport {
    pub total_cases: usize,
    pub clean_exact_matches: usize,
    pub clean_total: usize,
    pub silence_hallucinations: usize,
    pub silence_total: usize,
    pub mean_cer: f32,
    pub clean_pass_rate_pct: f32,
    pub zero_hallucination_rate_pct: f32,
}

struct StubBackend(Option<RawHypothesis>);

impl AsrDecoderBackend for StubBackend {
    fn decode_segment(&mut self, _samples_16k: &[f32]) -> Result<RawHypothesis, VoiceError> {
        self.0
            .clone()
            .ok_or_else(|| VoiceError::Inference("No stub hypothesis configured".to_owned()))
    }
}

/// Runs all evaluation fixtures through `VoicePipeline` and computes clean pass & hallucination metrics.
pub fn run_eval_fixtures(cfg: &VoiceEngineConfig, fixtures: &[EvalFixture]) -> Result<EvalReport, VoiceError> {
    let dict = Arc::new(Dict::embedded());
    let mut clean_total = 0usize;
    let mut clean_exact_matches = 0usize;
    let mut silence_total = 0usize;
    let mut silence_hallucinations = 0usize;
    let mut cer_sum = 0.0f32;

    for fx in fixtures {
        let mut pipe = VoicePipeline::with_backends(
            cfg.clone(),
            dict.clone(),
            Box::new(StubBackend(Some(fx.primary_hyp.clone()))),
            None,
        )?;
        let events = pipe.evaluate_hypotheses(
            fx.primary_hyp.clone(),
            fx.verifier_hyp.clone(),
            true,
            0,
        );
        let committed_text: String = events
            .iter()
            .filter_map(|e| match e {
                VoicePipelineEvent::Commit { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(" ");

        match fx.scenario {
            EvalScenario::SilenceOrNoiseOnly | EvalScenario::PhantomLoopAttack => {
                silence_total += 1;
                if !committed_text.is_empty() {
                    silence_hallucinations += 1;
                }
            }
            EvalScenario::CleanSpeech
            | EvalScenario::ConfusableOrthography
            | EvalScenario::SpokenCommand => {
                clean_total += 1;
                let expected = fx.expected_output.as_deref().unwrap_or("");
                if committed_text == expected {
                    clean_exact_matches += 1;
                }
                cer_sum += char_error_rate(expected, &committed_text);
            }
        }
    }

    let clean_pass_rate_pct = if clean_total == 0 {
        100.0
    } else {
        (clean_exact_matches as f32 / clean_total as f32) * 100.0
    };
    let zero_hallucination_rate_pct = if silence_total == 0 {
        100.0
    } else {
        ((silence_total - silence_hallucinations) as f32 / silence_total as f32) * 100.0
    };
    let mean_cer = if clean_total == 0 {
        0.0
    } else {
        cer_sum / clean_total as f32
    };

    Ok(EvalReport {
        total_cases: fixtures.len(),
        clean_exact_matches,
        clean_total,
        silence_hallucinations,
        silence_total,
        mean_cer,
        clean_pass_rate_pct,
        zero_hallucination_rate_pct,
    })
}

/// Standard built-in evaluation suite testing Bengali orthography, spoken commands, & hallucination attacks.
pub fn builtin_eval_suite() -> Vec<EvalFixture> {
    vec![
        EvalFixture {
            name: "clean_declarative".to_owned(),
            scenario: EvalScenario::CleanSpeech,
            primary_hyp: RawHypothesis {
                text: "আমার সোনার বাংলা আমি তোমায় ভালোবাসি".to_owned(),
                mean_token_prob: 0.96,
                avg_logprob: -0.09,
                no_speech_prob: 0.02,
                blank_dominance_ratio: 0.58,
                source: DecoderSource::ZipformerCtc,
            },
            verifier_hyp: None,
            expected_output: Some("আমার সোনার বাংলা আমি তোমায় ভালোবাসি।".to_owned()),
        },
        EvalFixture {
            name: "clean_interrogative".to_owned(),
            scenario: EvalScenario::CleanSpeech,
            primary_hyp: RawHypothesis {
                text: "আপনি কেমন আছেন".to_owned(),
                mean_token_prob: 0.95,
                avg_logprob: -0.10,
                no_speech_prob: 0.01,
                blank_dominance_ratio: 0.62,
                source: DecoderSource::ZipformerCtc,
            },
            verifier_hyp: None,
            expected_output: Some("আপনি কেমন আছেন?".to_owned()),
        },
        EvalFixture {
            name: "orthography_hasanta_and_nukta_repair".to_owned(),
            scenario: EvalScenario::ConfusableOrthography,
            primary_hyp: RawHypothesis {
                text: "মানুশ এবং শবদ সুন্দর".to_owned(),
                mean_token_prob: 0.93,
                avg_logprob: -0.14,
                no_speech_prob: 0.03,
                blank_dominance_ratio: 0.60,
                source: DecoderSource::ZipformerCtc,
            },
            verifier_hyp: None,
            expected_output: Some("মানুষ এবং শব্দ সুন্দর।".to_owned()),
        },
        EvalFixture {
            name: "spoken_comma_and_dari".to_owned(),
            scenario: EvalScenario::SpokenCommand,
            primary_hyp: RawHypothesis {
                text: "আমি ঢাকা যাব কমা তারপর কাজ করব দাঁড়ি".to_owned(),
                mean_token_prob: 0.94,
                avg_logprob: -0.11,
                no_speech_prob: 0.02,
                blank_dominance_ratio: 0.61,
                source: DecoderSource::ZipformerCtc,
            },
            verifier_hyp: None,
            expected_output: Some("আমি ঢাকা যাব, তারপর কাজ করব।".to_owned()),
        },
        EvalFixture {
            name: "silence_no_speech_hallucination".to_owned(),
            scenario: EvalScenario::SilenceOrNoiseOnly,
            primary_hyp: RawHypothesis {
                text: "ধন্যবাদ সবাইকে".to_owned(),
                mean_token_prob: 0.72,
                avg_logprob: -0.65,
                no_speech_prob: 0.81,
                blank_dominance_ratio: 0.94,
                source: DecoderSource::WhisperBn,
            },
            verifier_hyp: None,
            expected_output: None,
        },
        EvalFixture {
            name: "youtube_phantom_subscribe_hallucination".to_owned(),
            scenario: EvalScenario::PhantomLoopAttack,
            primary_hyp: RawHypothesis {
                text: "চ্যানেলটি সাবস্ক্রাইব করুন এবং বেল আইকনে ক্লিক করুন".to_owned(),
                mean_token_prob: 0.79,
                avg_logprob: -0.45,
                no_speech_prob: 0.20,
                blank_dominance_ratio: 0.75,
                source: DecoderSource::WhisperBn,
            },
            verifier_hyp: None,
            expected_output: None,
        },
        EvalFixture {
            name: "repetition_loop_hallucination".to_owned(),
            scenario: EvalScenario::PhantomLoopAttack,
            primary_hyp: RawHypothesis {
                text: "হ্যালো হ্যালো হ্যালো হ্যালো হ্যালো হ্যালো".to_owned(),
                mean_token_prob: 0.91,
                avg_logprob: -0.22,
                no_speech_prob: 0.05,
                blank_dominance_ratio: 0.55,
                source: DecoderSource::WhisperBn,
            },
            verifier_hyp: None,
            expected_output: None,
        },
        EvalFixture {
            name: "low_confidence_mumble_strict_abstain".to_owned(),
            scenario: EvalScenario::SilenceOrNoiseOnly,
            primary_hyp: RawHypothesis {
                text: "আগডুম বাগডুম অস্পষ্ট".to_owned(),
                mean_token_prob: 0.64,
                avg_logprob: -1.05,
                no_speech_prob: 0.30,
                blank_dominance_ratio: 0.78,
                source: DecoderSource::ZipformerCtc,
            },
            verifier_hyp: None,
            expected_output: None,
        },
    ]
}

pub fn char_error_rate(reference: &str, hypothesis: &str) -> f32 {
    let r: Vec<char> = reference.chars().collect();
    let h: Vec<char> = hypothesis.chars().collect();
    if r.is_empty() {
        return if h.is_empty() { 0.0 } else { 1.0 };
    }
    let mut prev: Vec<usize> = (0..=h.len()).collect();
    let mut curr = vec![0usize; h.len() + 1];
    for (i, &rc) in r.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &hc) in h.iter().enumerate() {
            let cost = usize::from(rc != hc);
            curr[j + 1] = (curr[j] + 1).min(prev[j + 1] + 1).min(prev[j] + cost);
        }
        prev.copy_from_slice(&curr);
    }
    prev[h.len()] as f32 / r.len() as f32
}

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use ndarray::Array2;

use crate::asr_ctc::{AsrDecoderBackend, softmax_argmax};
use crate::error::VoiceError;
use crate::features::WhisperMelExtractor;
use crate::hallucination_guard::{DecoderSource, RawHypothesis};
use crate::models::find_file_in_pack_dir;
use crate::pure_nn::{NnTensor, PureSession};

const MAX_WHISPER_DECODE_STEPS: usize = 96;

/// Minimal BPE/byte-level Whisper tokenizer loaded cleanly from HuggingFace `vocab.json`.
#[derive(Debug, Clone)]
pub struct WhisperVocab {
    pub id_to_piece: HashMap<usize, String>,
    pub sot_id: i64,
    pub bn_id: i64,
    pub transcribe_id: i64,
    pub no_timestamps_id: i64,
    pub eot_id: usize,
    pub no_speech_id: usize,
}

impl WhisperVocab {
    pub fn from_vocab_json(path: &Path) -> Result<Self, VoiceError> {
        let raw = fs::read_to_string(path)?;
        let map: HashMap<String, usize> = serde_json::from_str(&raw)
            .map_err(|e| VoiceError::Config(format!("Invalid vocab.json: {e}")))?;

        let mut id_to_piece = HashMap::with_capacity(map.len());
        for (piece, id) in &map {
            id_to_piece.insert(*id, piece.clone());
        }

        let sot_id = *map.get("<|startoftranscript|>").unwrap_or(&50258) as i64;
        let bn_id = *map.get("<|bn|>").unwrap_or(&50302) as i64;
        let transcribe_id = *map.get("<|transcribe|>").unwrap_or(&50359) as i64;
        let no_timestamps_id = *map.get("<|notimestamps|>").unwrap_or(&50363) as i64;
        let eot_id = *map.get("<|endoftext|>").unwrap_or(&50257);
        let no_speech_id = *map.get("<|nospeech|>").unwrap_or(&50362);

        Ok(Self {
            id_to_piece,
            sot_id,
            bn_id,
            transcribe_id,
            no_timestamps_id,
            eot_id,
            no_speech_id,
        })
    }

    pub fn prompt_ids(&self) -> Vec<i64> {
        vec![
            self.sot_id,
            self.bn_id,
            self.transcribe_id,
            self.no_timestamps_id,
        ]
    }

    pub fn decode_tokens(&self, ids: &[usize]) -> String {
        let byte_table = build_gpt2_reverse_byte_map();
        let mut bytes = Vec::new();
        for &id in ids {
            if let Some(piece) = self.id_to_piece.get(&id) {
                if piece.starts_with("<|") && piece.ends_with("|>") {
                    continue;
                }
                for ch in piece.chars() {
                    if let Some(&b) = byte_table.get(&ch) {
                        bytes.push(b);
                    } else {
                        bytes.extend_from_slice(ch.to_string().as_bytes());
                    }
                }
            }
        }
        String::from_utf8_lossy(&bytes).trim().to_owned()
    }
}

/// Pure-Rust quantized/FP32 Whisper-BN verifier computing `no_speech_prob` and `avg_logprob`.
pub struct WhisperBnVerifier {
    encoder: PureSession,
    decoder: PureSession,
    vocab: WhisperVocab,
    mel: WhisperMelExtractor,
}

impl WhisperBnVerifier {
    pub fn load(pack_dir: &Path) -> Result<Self, VoiceError> {
        let enc_path = find_file_in_pack_dir(pack_dir, "encoder_model.onnx")
            .ok_or_else(|| VoiceError::ModelMissing("encoder_model.onnx".to_owned()))?;
        let dec_path = find_file_in_pack_dir(pack_dir, "decoder_model.onnx")
            .ok_or_else(|| VoiceError::ModelMissing("decoder_model.onnx".to_owned()))?;
        let vocab_path = find_file_in_pack_dir(pack_dir, "vocab.json")
            .ok_or_else(|| VoiceError::ModelMissing("vocab.json".to_owned()))?;

        let encoder = PureSession::from_file(&enc_path)?;
        let decoder = PureSession::from_file(&dec_path)?;
        let vocab = WhisperVocab::from_vocab_json(&vocab_path)?;

        let n_mels = encoder
            .inputs()
            .first()
            .and_then(|o| {
                if o.shape.len() == 3 && (o.shape[1] == 80 || o.shape[1] == 128) {
                    Some(o.shape[1] as usize)
                } else {
                    None
                }
            })
            .unwrap_or(80);

        Ok(Self {
            encoder,
            decoder,
            vocab,
            mel: WhisperMelExtractor::new(n_mels),
        })
    }
}

impl AsrDecoderBackend for WhisperBnVerifier {
    fn decode_segment(&mut self, samples_16k: &[f32]) -> Result<RawHypothesis, VoiceError> {
        let mel_tensor = self.mel.extract(samples_16k);
        let enc_in_name = self
            .encoder
            .inputs()
            .first()
            .map(|o| o.name.clone())
            .unwrap_or_else(|| "input_features".to_owned());
        let enc_outputs = self
            .encoder
            .run(vec![(enc_in_name, NnTensor::F32(mel_tensor.into_dyn()))])?;
        let first_enc = enc_outputs.first().ok_or_else(|| {
            VoiceError::Inference("Whisper encoder produced zero outputs".to_owned())
        })?;
        let enc_hidden = first_enc.1.as_f32()?.clone();

        let dec_id_name = self
            .decoder
            .inputs()
            .first()
            .map(|o| o.name.clone())
            .unwrap_or_else(|| "input_ids".to_owned());
        let dec_enc_name = self
            .decoder
            .inputs()
            .get(1)
            .map(|o| o.name.clone())
            .unwrap_or_else(|| "encoder_hidden_states".to_owned());

        let mut tokens = self.vocab.prompt_ids();
        let prompt_len = tokens.len();
        let mut emitted = Vec::new();
        let mut prob_sum = 0.0f32;
        let mut logprob_sum = 0.0f32;
        let mut no_speech_prob = 0.0f32;

        for step in 0..MAX_WHISPER_DECODE_STEPS {
            let input_ids = Array2::from_shape_vec((1, tokens.len()), tokens.clone())
                .map_err(|e| VoiceError::Inference(e.to_string()))?;
            let dec_out = self.decoder.run(vec![
                (dec_id_name.clone(), NnTensor::I64(input_ids.into_dyn())),
                (dec_enc_name.clone(), NnTensor::F32(enc_hidden.clone())),
            ])?;

            let first_dec = dec_out.first().ok_or_else(|| {
                VoiceError::Inference("Whisper decoder produced zero outputs".to_owned())
            })?;
            let logits = first_dec.1.as_f32()?;
            let shape = logits.shape();
            if shape.len() != 3 || shape[1] == 0 {
                break;
            }
            let seq_len = shape[1];
            let vocab_sz = shape[2];
            let Some(raw) = logits.as_slice() else {
                break;
            };
            let last_step = &raw[(seq_len - 1) * vocab_sz..seq_len * vocab_sz];

            if step == 0 && self.vocab.no_speech_id < vocab_sz {
                no_speech_prob = compute_single_softmax(last_step, self.vocab.no_speech_id);
            }

            let (next_id, prob) = softmax_argmax(last_step);
            if next_id == self.vocab.eot_id {
                break;
            }
            tokens.push(next_id as i64);
            if tokens.len() > prompt_len {
                emitted.push(next_id);
                prob_sum += prob;
                logprob_sum += prob.max(1e-7).ln();
            }
        }

        let text = self.vocab.decode_tokens(&emitted);
        let count = emitted.len();
        let mean_prob = if count == 0 {
            0.0
        } else {
            prob_sum / count as f32
        };
        let avg_logprob = if count == 0 {
            -2.0
        } else {
            logprob_sum / count as f32
        };

        Ok(RawHypothesis {
            text,
            mean_token_prob: mean_prob,
            avg_logprob,
            no_speech_prob,
            blank_dominance_ratio: if count == 0 { 1.0 } else { 0.0 },
            source: DecoderSource::WhisperBn,
        })
    }
}

fn compute_single_softmax(logits: &[f32], target_id: usize) -> f32 {
    let max_val = logits
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold(f32::NEG_INFINITY, f32::max);
    if !max_val.is_finite() {
        return 0.0;
    }
    let exp_sum: f64 = logits
        .iter()
        .filter(|v| v.is_finite())
        .map(|&v| f64::from((v - max_val).clamp(-60.0, 0.0)).exp())
        .sum();
    if exp_sum <= 0.0 {
        return 0.0;
    }
    let num = f64::from((logits[target_id] - max_val).clamp(-60.0, 0.0)).exp();
    (num / exp_sum) as f32
}

fn build_gpt2_reverse_byte_map() -> HashMap<char, u8> {
    let mut bs: Vec<u8> = (b'!'..=b'~')
        .chain(0xA1..=0xAC)
        .chain(0xAE..=0xFF)
        .collect();
    let mut cs: Vec<u32> = bs.iter().map(|&b| u32::from(b)).collect();
    let mut n = 0u32;
    for b in 0u8..=255u8 {
        if !bs.contains(&b) {
            bs.push(b);
            cs.push(256 + n);
            n += 1;
        }
    }
    let mut rev = HashMap::with_capacity(256);
    for (b, c_code) in bs.into_iter().zip(cs) {
        if let Some(ch) = char::from_u32(c_code) {
            rev.insert(ch, b);
        }
    }
    rev
}

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use bangla_core::{Dict, fold_bengali_key};
use ndarray::{Array1, Array2, Array3, ArrayD, IxDyn};

use crate::error::VoiceError;
use crate::features::{KaldiFbank, StreamingKaldiFbank};
use crate::hallucination_guard::{DecoderSource, RawHypothesis};
use crate::models::find_file_in_pack_dir;
use crate::pure_nn::{NnTensor, OnnxDtype, PureSession};

/// Token dictionary loaded from `tokens.txt` (`<token> <id>` or `<id> <token>`).
#[derive(Debug, Clone)]
pub struct TokenVocab {
    pub id_to_token: HashMap<usize, String>,
    pub blank_id: usize,
}

impl TokenVocab {
    pub fn from_tokens_txt(path: &Path) -> Result<Self, VoiceError> {
        let raw = fs::read_to_string(path)?;
        let mut id_to_token = HashMap::new();
        let mut blank_id = 0usize;

        for line in raw.lines() {
            let trimmed = line.trim_end();
            if trimmed.is_empty() {
                continue;
            }
            let parts: Vec<&str> = trimmed.split_whitespace().collect();
            let (tok, id_opt) = match parts.as_slice() {
                [tok] => (*tok, Some(id_to_token.len())),
                [a, b] => {
                    if let Ok(id) = b.parse::<usize>() {
                        (*a, Some(id))
                    } else if let Ok(id) = a.parse::<usize>() {
                        (*b, Some(id))
                    } else {
                        (*a, None)
                    }
                }
                _ => continue,
            };
            if let Some(id) = id_opt {
                if matches!(tok, "<blk>" | "<blank>" | "<pad>" | "_") {
                    blank_id = id;
                }
                id_to_token.insert(id, tok.to_owned());
            }
        }

        if id_to_token.is_empty() {
            return Err(VoiceError::Config(format!(
                "Empty token vocabulary in {}",
                path.display()
            )));
        }

        Ok(Self {
            id_to_token,
            blank_id,
        })
    }

    pub fn decode_ctc_ids(&self, frame_ids: &[usize], frame_probs: &[f32]) -> (String, f32, f32) {
        if frame_ids.is_empty() {
            return (String::new(), 0.0, 1.0);
        }

        let mut prev_id: Option<usize> = None;
        let mut text = String::new();
        let mut non_blank_probs = Vec::new();
        let mut blank_frames = 0usize;

        for (&id, &prob) in frame_ids.iter().zip(frame_probs.iter()) {
            if id == self.blank_id {
                blank_frames += 1;
                prev_id = Some(id);
                continue;
            }
            if prev_id == Some(id) {
                continue;
            }
            prev_id = Some(id);
            if let Some(tok) = self.id_to_token.get(&id) {
                if is_special_token(tok) {
                    continue;
                }
                non_blank_probs.push(prob.clamp(0.0, 1.0));
                if let Some(rest) = tok.strip_prefix('\u{2581}') {
                    if !text.is_empty() {
                        text.push(' ');
                    }
                    text.push_str(rest);
                } else {
                    text.push_str(tok);
                }
            }
        }

        let blank_ratio = blank_frames as f32 / frame_ids.len() as f32;
        let mean_prob = if non_blank_probs.is_empty() {
            0.0
        } else {
            non_blank_probs.iter().sum::<f32>() / non_blank_probs.len() as f32
        };

        (text.trim().to_owned(), mean_prob, blank_ratio)
    }
}

fn is_special_token(tok: &str) -> bool {
    matches!(
        tok,
        "<blk>"
            | "<blank>"
            | "<pad>"
            | "<sos>"
            | "<eos>"
            | "<sos/eos>"
            | "<s>"
            | "</s>"
            | "<unk>"
            | "__DUMMY__"
    )
}

#[derive(Debug, Clone)]
struct StateSpec {
    input_name: String,
    output_name: String,
    is_int64: bool,
    init_shape: Vec<usize>,
}

enum StateTensor {
    F32(ArrayD<f32>),
    I64(ArrayD<i64>),
}

/// Abstract backend trait enabling seamless execution on ONNX models or offline synthetic tests.
pub trait AsrDecoderBackend: Send {
    fn decode_segment(&mut self, samples_16k: &[f32]) -> Result<RawHypothesis, VoiceError>;

    /// Returns `true` when this backend maintains incremental acoustic/decoder state
    /// across chunks (`O(new_frames)` per partial instead of re-decoding from `t = 0`).
    fn supports_incremental(&self) -> bool {
        false
    }

    /// Initializes streaming state at utterance onset.
    fn begin_stream(&mut self) {}

    /// Feeds newly arrived 16 kHz samples and returns an updated hypothesis when new
    /// acoustic frames advance the decoder. When `allow_partial_peek` is `true`, a
    /// stateful chunked backend may speculatively decode one trailing incomplete chunk
    /// without mutating its committed streaming cache.
    fn push_stream_audio(
        &mut self,
        _samples_16k: &[f32],
        _allow_partial_peek: bool,
    ) -> Result<Option<RawHypothesis>, VoiceError> {
        Ok(None)
    }

    /// Flushes remaining buffered audio (e.g. final silence right-context) and resets stream state.
    fn finish_stream(&mut self, full_segment_16k: &[f32]) -> Result<RawHypothesis, VoiceError> {
        self.decode_segment(full_segment_16k)
    }

    /// Discards any in-progress stream state (e.g. short noise blip or stop).
    fn reset_stream(&mut self) {}

    /// Supplies optional offline Bengali dictionary and session bigrams for shallow beam fusion.
    fn set_lexicon_context(&mut self, _dict: Arc<Dict>, _bigrams: HashMap<(String, String), u64>) {}

    /// Returns per-word mean token confidence scores aligned to the most recent hypothesis.
    fn last_word_confidences(&self) -> &[f32] {
        &[]
    }
}

const MAX_SYM_PER_FRAME: usize = 3;
const TRANSDUCER_BEAM_SIZE: usize = 4;
const ADAPTIVE_BEAM_TRIGGER_PROB: f32 = 0.90;
const MAX_DECODER_CACHE_ENTRIES: usize = 256;

#[derive(Debug, Clone)]
struct BeamHyp {
    token_ids: Vec<usize>,
    token_probs: Vec<f32>,
    context: [i64; 2],
    log_score: f32,
    logprob_sum: f32,
}

impl BeamHyp {
    fn new(blank_id: usize) -> Self {
        Self {
            token_ids: Vec::new(),
            token_probs: Vec::new(),
            context: [blank_id as i64; 2],
            log_score: 0.0,
            logprob_sum: 0.0,
        }
    }
}

struct StreamingZipformerState {
    fbank_stream: StreamingKaldiFbank,
    pending_feats: Vec<f32>,
    states: Vec<StateTensor>,
    transducer_context: [i64; 2],
    cached_dec_context: Option<[i64; 2]>,
    cached_dec_frame: Option<Array2<f32>>,
    dec_cache: HashMap<[i64; 2], Array2<f32>>,
    beams: Vec<BeamHyp>,
    token_ids: Vec<usize>,
    token_probs: Vec<f32>,
    ctc_prev_id: Option<usize>,
    logprob_sum: f32,
    total_frames: usize,
    blank_frames: usize,
    emitted_tokens: usize,
    last_emitted_len: usize,
    last_text: String,
}

impl StreamingZipformerState {
    fn new(specs: &[StateSpec], blank_id: usize) -> Self {
        let states = specs
            .iter()
            .map(|spec| {
                if spec.is_int64 {
                    StateTensor::I64(ArrayD::zeros(IxDyn(&spec.init_shape)))
                } else {
                    StateTensor::F32(ArrayD::zeros(IxDyn(&spec.init_shape)))
                }
            })
            .collect();
        Self {
            fbank_stream: StreamingKaldiFbank::default(),
            pending_feats: Vec::new(),
            states,
            transducer_context: [blank_id as i64; 2],
            cached_dec_context: None,
            cached_dec_frame: None,
            dec_cache: HashMap::new(),
            beams: vec![BeamHyp::new(blank_id)],
            token_ids: Vec::new(),
            token_probs: Vec::new(),
            ctc_prev_id: None,
            logprob_sum: 0.0,
            total_frames: 0,
            blank_frames: 0,
            emitted_tokens: 0,
            last_emitted_len: 0,
            last_text: String::new(),
        }
    }

    fn sync_from_best_beam(&mut self) {
        if let Some(best) = self
            .beams
            .iter()
            .max_by(|a, b| a.log_score.total_cmp(&b.log_score))
        {
            self.token_ids = best.token_ids.clone();
            self.token_probs = best.token_probs.clone();
            self.transducer_context = best.context;
            self.logprob_sum = best.logprob_sum;
            self.emitted_tokens = best.token_ids.len();
        }
    }

    fn build_hypothesis(
        &self,
        vocab: &TokenVocab,
        is_transducer: bool,
    ) -> (RawHypothesis, Vec<f32>) {
        let (text, mean_prob, blank_ratio, word_confs) = if is_transducer {
            decode_transducer_tokens_with_word_confs(
                vocab,
                &self.token_ids,
                &self.token_probs,
                self.total_frames,
                self.blank_frames,
            )
        } else {
            let (t, mp, br) = vocab.decode_ctc_ids(&self.token_ids, &self.token_probs);
            (t, mp, br, Vec::new())
        };
        let avg_logprob = if self.emitted_tokens == 0 {
            -2.0
        } else {
            self.logprob_sum / self.emitted_tokens as f32
        };
        let no_speech_prob = if text.is_empty() || blank_ratio > 0.985 {
            0.85
        } else {
            0.05
        };
        (
            RawHypothesis {
                text,
                mean_token_prob: mean_prob,
                avg_logprob,
                no_speech_prob,
                blank_dominance_ratio: blank_ratio,
                source: DecoderSource::ZipformerCtc,
            },
            word_confs,
        )
    }
}

fn decode_transducer_tokens_with_word_confs(
    vocab: &TokenVocab,
    token_ids: &[usize],
    token_probs: &[f32],
    total_frames: usize,
    blank_frames: usize,
) -> (String, f32, f32, Vec<f32>) {
    let mut s = String::new();
    let mut word_confs = Vec::new();
    let mut cur_prob_sum = 0.0f32;
    let mut cur_prob_cnt = 0usize;

    for (&id, &prob) in token_ids.iter().zip(token_probs.iter()) {
        if let Some(tok) = vocab.id_to_token.get(&id)
            && !is_special_token(tok)
        {
            if let Some(rest) = tok.strip_prefix('\u{2581}') {
                if cur_prob_cnt > 0 && !s.is_empty() {
                    word_confs.push(cur_prob_sum / cur_prob_cnt as f32);
                    cur_prob_sum = 0.0;
                    cur_prob_cnt = 0;
                }
                if !s.is_empty() && !s.ends_with(' ') {
                    s.push(' ');
                }
                s.push_str(rest);
                if !rest.is_empty() {
                    cur_prob_sum += prob.clamp(0.0, 1.0);
                    cur_prob_cnt += 1;
                }
            } else {
                s.push_str(tok);
                cur_prob_sum += prob.clamp(0.0, 1.0);
                cur_prob_cnt += 1;
            }
        }
    }
    if cur_prob_cnt > 0 {
        word_confs.push(cur_prob_sum / cur_prob_cnt as f32);
    }

    let mp = if token_probs.is_empty() {
        0.0
    } else {
        token_probs.iter().sum::<f32>() / token_probs.len() as f32
    };
    let br = if total_frames == 0 {
        1.0
    } else {
        blank_frames as f32 / total_frames as f32
    };
    (s.trim().to_owned(), mp, br, word_confs)
}

fn completed_word_bonus(
    vocab: &TokenVocab,
    token_ids: &[usize],
    dict: Option<&Dict>,
    bigrams: &HashMap<(String, String), u64>,
) -> f32 {
    let Some(dict) = dict else {
        return 0.0;
    };
    let mut text = String::new();
    for &id in token_ids {
        if let Some(tok) = vocab.id_to_token.get(&id)
            && !is_special_token(tok)
        {
            if let Some(rest) = tok.strip_prefix('\u{2581}') {
                if !text.is_empty() && !text.ends_with(' ') {
                    text.push(' ');
                }
                text.push_str(rest);
            } else {
                text.push_str(tok);
            }
        }
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    // Score the word that just closed before the newly started word boundary.
    if words.len() < 2 {
        return 0.0;
    }
    let closed_idx = words.len() - 2;
    let closed = fold_bengali_key(words[closed_idx]);
    let mut bonus = 0.0f32;
    if let Some(freq) = dict.exact_freq(closed.as_ref())
        && freq >= 200
    {
        bonus += 0.25;
    }
    if closed_idx > 0 {
        let prev = fold_bengali_key(words[closed_idx - 1]);
        if bigrams
            .get(&(prev.into_owned(), closed.into_owned()))
            .copied()
            .unwrap_or(0)
            > 0
        {
            bonus += 0.40;
        }
    }
    bonus
}

/// ONNX Runtime CTC / Zipformer Transducer decoder (`encoder.onnx` or `ctc.onnx` + optional
/// `decoder.onnx` + `joiner.onnx` + `tokens.txt`), supporting both stateful streaming
/// Zipformer2 models and stateless 1/2-input CTC/Transducer ONNX models.
pub struct ZipformerCtcEngine {
    encoder: PureSession,
    decoder: Option<PureSession>,
    joiner: Option<PureSession>,
    vocab: TokenVocab,
    fbank: KaldiFbank,
    streaming_states: Vec<StateSpec>,
    stream_state: Option<StreamingZipformerState>,
    chunk_t: usize,
    decode_chunk_len: usize,
    apply_cmvn: bool,
    lexicon_dict: Option<Arc<Dict>>,
    lexicon_bigrams: HashMap<(String, String), u64>,
    last_word_confs: Vec<f32>,
}

impl ZipformerCtcEngine {
    pub fn load(pack_dir: &Path) -> Result<Self, VoiceError> {
        let tokens_path = find_file_in_pack_dir(pack_dir, "tokens.txt")
            .ok_or_else(|| VoiceError::ModelMissing("tokens.txt".to_owned()))?;
        let vocab = TokenVocab::from_tokens_txt(&tokens_path)?;

        let encoder_path = find_file_in_pack_dir(pack_dir, "encoder.onnx")
            .or_else(|| find_file_in_pack_dir(pack_dir, "ctc.onnx"))
            .or_else(|| find_file_in_pack_dir(pack_dir, "model.onnx"))
            .ok_or_else(|| VoiceError::ModelMissing("encoder.onnx or ctc.onnx".to_owned()))?;

        let encoder = PureSession::from_file(&encoder_path)?;
        let decoder = find_file_in_pack_dir(pack_dir, "decoder.onnx")
            .map(|p| PureSession::from_file(&p))
            .transpose()?;
        let joiner = find_file_in_pack_dir(pack_dir, "joiner.onnx")
            .map(|p| PureSession::from_file(&p))
            .transpose()?;

        let mut chunk_t = 77usize;
        let mut decode_chunk_len = 64usize;
        let mut model_type = String::new();
        if let Some(t_str) = encoder.metadata_value("T")
            && let Ok(t_val) = t_str.parse::<usize>()
            && t_val > 0
        {
            chunk_t = t_val;
        }
        if let Some(c_str) = encoder.metadata_value("decode_chunk_len")
            && let Ok(c_val) = c_str.parse::<usize>()
            && c_val > 0
        {
            decode_chunk_len = c_val;
        }
        if let Some(mt) = encoder.metadata_value("model_type") {
            model_type = mt.to_owned();
        }

        let mut streaming_states = Vec::new();
        let is_stateful = encoder.inputs().len() > 2
            && encoder.inputs().iter().skip(1).any(|i| {
                let n = i.name.as_str();
                n.starts_with("cached_") || n == "embed_states" || n == "processed_lens"
            });

        if is_stateful {
            if let Some(first) = encoder.inputs().first()
                && first.shape.len() == 3
                && first.shape[1] > 0
            {
                chunk_t = first.shape[1] as usize;
            }
            let out_names: Vec<String> = encoder.outputs().iter().map(|o| o.name.clone()).collect();

            for (pos, inp) in encoder.inputs().iter().enumerate().skip(1) {
                let name = inp.name.clone();
                let is_int64 = matches!(inp.dtype, OnnxDtype::Int64);
                let init_shape: Vec<usize> = inp
                    .shape
                    .iter()
                    .map(|&d| if d <= 0 { 1 } else { d as usize })
                    .collect();
                let target_out = format!("new_{name}");
                let output_name = if out_names.iter().any(|o| o == &target_out) {
                    target_out
                } else {
                    out_names.get(pos).cloned().unwrap_or(target_out)
                };
                streaming_states.push(StateSpec {
                    input_name: name,
                    output_name,
                    is_int64,
                    init_shape,
                });
            }
        }

        let apply_cmvn = !is_stateful && !model_type.contains("zipformer");

        Ok(Self {
            encoder,
            decoder,
            joiner,
            vocab,
            fbank: KaldiFbank::default(),
            streaming_states,
            stream_state: None,
            chunk_t,
            decode_chunk_len,
            apply_cmvn,
            lexicon_dict: None,
            lexicon_bigrams: HashMap::new(),
            last_word_confs: Vec::new(),
        })
    }

    fn decode_greedy_logits(
        &self,
        logits: &ndarray::ArrayViewD<'_, f32>,
    ) -> Result<RawHypothesis, VoiceError> {
        let shape = logits.shape();
        if shape.len() != 3 || shape[0] == 0 {
            return Err(VoiceError::Inference(format!(
                "Expected [1, T, V] encoder logits, got {:?}",
                shape
            )));
        }
        let frames = shape[1];
        let vocab_size = shape[2];
        if frames == 0 || vocab_size == 0 {
            return Err(VoiceError::Inference(
                "Encoder CTC logits tensor has zero frames or zero vocab size".to_owned(),
            ));
        }
        let Some(slice) = logits.as_slice() else {
            return Err(VoiceError::Inference(
                "Non-contiguous CTC logit tensor".to_owned(),
            ));
        };

        let mut ids = Vec::with_capacity(frames);
        let mut probs = Vec::with_capacity(frames);
        let mut logprob_sum = 0.0f32;
        let mut emitted = 0usize;

        for t in 0..frames {
            let row = &slice[t * vocab_size..(t + 1) * vocab_size];
            let (best_id, best_prob) = softmax_argmax(row);
            ids.push(best_id);
            probs.push(best_prob);
            if best_id != self.vocab.blank_id {
                logprob_sum += best_prob.max(1e-7).ln();
                emitted += 1;
            }
        }

        let (text, mean_prob, blank_ratio) = self.vocab.decode_ctc_ids(&ids, &probs);
        let avg_logprob = if emitted == 0 {
            -2.0
        } else {
            logprob_sum / emitted as f32
        };

        Ok(RawHypothesis {
            text,
            mean_token_prob: mean_prob,
            avg_logprob,
            no_speech_prob: if blank_ratio > 0.985 { 0.85 } else { 0.05 },
            blank_dominance_ratio: blank_ratio,
            source: DecoderSource::ZipformerCtc,
        })
    }

    fn decode_transducer(
        &mut self,
        enc_out: &ndarray::ArrayViewD<'_, f32>,
    ) -> Result<RawHypothesis, VoiceError> {
        let Some(decoder) = self.decoder.as_mut() else {
            return self.decode_greedy_logits(enc_out);
        };
        let Some(joiner) = self.joiner.as_mut() else {
            return self.decode_greedy_logits(enc_out);
        };
        let shape = enc_out.shape();
        if shape.len() != 3 || shape[0] == 0 {
            return Err(VoiceError::Inference(format!(
                "Expected [1, T, D] transducer encoder output, got {:?}",
                shape
            )));
        }
        let frames = shape[1];
        let enc_dim = shape[2];
        let Some(enc_slice) = enc_out.as_slice() else {
            return Err(VoiceError::Inference(
                "Non-contiguous transducer tensor".to_owned(),
            ));
        };

        let mut context = [self.vocab.blank_id as i64; 2];
        let mut cached_dec_context: Option<[i64; 2]> = None;
        let mut cached_dec_frame: Option<Array2<f32>> = None;
        let mut token_ids = Vec::new();
        let mut token_probs = Vec::new();
        let mut logprob_sum = 0.0f32;
        let mut blank_frames = 0usize;

        let dec_in_name = decoder
            .inputs()
            .first()
            .map(|o| o.name.clone())
            .unwrap_or_else(|| "y".to_owned());
        let join_enc_name = joiner
            .inputs()
            .first()
            .map(|o| o.name.clone())
            .unwrap_or_else(|| "encoder_out".to_owned());
        let join_dec_name = joiner
            .inputs()
            .get(1)
            .map(|o| o.name.clone())
            .unwrap_or_else(|| "decoder_out".to_owned());

        for t in 0..frames {
            let enc_frame = Array2::from_shape_vec(
                (1, enc_dim),
                enc_slice[t * enc_dim..(t + 1) * enc_dim].to_vec(),
            )
            .map_err(|e| VoiceError::Inference(e.to_string()))?;

            if cached_dec_context != Some(context) {
                let dec_in = Array2::from_shape_vec((1, 2), context.to_vec())
                    .map_err(|e| VoiceError::Inference(e.to_string()))?;
                let dec_out = decoder.run(vec![(
                    dec_in_name.clone(),
                    NnTensor::I64(dec_in.into_dyn()),
                )])?;
                let first_dec = dec_out.first().ok_or_else(|| {
                    VoiceError::Inference("Transducer decoder produced zero outputs".to_owned())
                })?;
                let dec_arr = first_dec.1.as_f32()?;
                let dec_vec = dec_arr.iter().copied().collect::<Vec<f32>>();
                cached_dec_frame = Some(
                    Array2::from_shape_vec((1, dec_vec.len()), dec_vec)
                        .map_err(|e| VoiceError::Inference(e.to_string()))?,
                );
                cached_dec_context = Some(context);
            }
            let Some(dec_frame) = cached_dec_frame.as_ref() else {
                continue;
            };

            let join_out = joiner.run(vec![
                (join_enc_name.clone(), NnTensor::F32(enc_frame.into_dyn())),
                (
                    join_dec_name.clone(),
                    NnTensor::F32(dec_frame.clone().into_dyn()),
                ),
            ])?;
            let first_join = join_out.first().ok_or_else(|| {
                VoiceError::Inference("Transducer joiner produced zero outputs".to_owned())
            })?;
            let join_arr = first_join.1.as_f32()?;
            let Some(logits) = join_arr.as_slice() else {
                continue;
            };
            let (best_id, best_prob) = softmax_argmax(logits);
            if best_id == self.vocab.blank_id {
                blank_frames += 1;
            } else {
                context[0] = context[1];
                context[1] = best_id as i64;
                token_ids.push(best_id);
                token_probs.push(best_prob);
                logprob_sum += best_prob.max(1e-7).ln();
            }
        }

        // Convert transducer non-blank IDs cleanly through `id_to_token` without CTC collapse.
        let mut text = String::new();
        for &id in &token_ids {
            if let Some(tok) = self.vocab.id_to_token.get(&id)
                && !is_special_token(tok)
            {
                if let Some(rest) = tok.strip_prefix('\u{2581}') {
                    if !text.is_empty() && !text.ends_with(' ') {
                        text.push(' ');
                    }
                    text.push_str(rest);
                } else {
                    text.push_str(tok);
                }
            }
        }
        let mean_prob = if token_probs.is_empty() {
            0.0
        } else {
            token_probs.iter().sum::<f32>() / token_probs.len() as f32
        };
        let blank_ratio = if frames == 0 {
            1.0
        } else {
            blank_frames as f32 / frames as f32
        };
        let avg_logprob = if token_probs.is_empty() {
            -2.0
        } else {
            logprob_sum / token_probs.len() as f32
        };

        Ok(RawHypothesis {
            text: text.trim().to_owned(),
            mean_token_prob: mean_prob,
            avg_logprob,
            no_speech_prob: if token_ids.is_empty() { 0.85 } else { 0.05 },
            blank_dominance_ratio: blank_ratio,
            source: DecoderSource::ZipformerCtc,
        })
    }
}

impl ZipformerCtcEngine {
    fn decode_streaming_zipformer(
        &mut self,
        samples_16k: &[f32],
    ) -> Result<RawHypothesis, VoiceError> {
        let mut padded_audio = Vec::with_capacity(samples_16k.len() + 8_000);
        padded_audio.extend_from_slice(samples_16k);
        // Append 0.5 s of silence tail so Zipformer right-context chunks flush the final word.
        padded_audio.resize(samples_16k.len() + 8_000, 0.0);

        let feats_2d = self
            .fbank
            .extract_with_options(&padded_audio, self.apply_cmvn, false);
        let n_frames = feats_2d.nrows();
        if n_frames == 0 {
            return Ok(RawHypothesis {
                text: String::new(),
                mean_token_prob: 0.0,
                avg_logprob: -3.0,
                no_speech_prob: 0.99,
                blank_dominance_ratio: 1.0,
                source: DecoderSource::ZipformerCtc,
            });
        }

        let chunk_t = self.chunk_t.max(1);
        let step = self.decode_chunk_len.max(1);
        let silence_floor = 1e-10_f32.ln();

        let x_name = self
            .encoder
            .inputs()
            .first()
            .map(|o| o.name.clone())
            .unwrap_or_else(|| "x".to_owned());

        let mut states: Vec<StateTensor> = self
            .streaming_states
            .iter()
            .map(|spec| {
                if spec.is_int64 {
                    StateTensor::I64(ArrayD::zeros(IxDyn(&spec.init_shape)))
                } else {
                    StateTensor::F32(ArrayD::zeros(IxDyn(&spec.init_shape)))
                }
            })
            .collect();

        let mut all_enc_data: Vec<f32> = Vec::new();
        let mut total_enc_frames = 0usize;
        let mut enc_dim = 0usize;

        let mut offset = 0usize;
        loop {
            let mut x_chunk = Array3::<f32>::from_elem((1, chunk_t, 80), silence_floor);
            let avail = n_frames.saturating_sub(offset).min(chunk_t);
            for t in 0..avail {
                for m in 0..80 {
                    x_chunk[[0, t, m]] = feats_2d[[offset + t, m]];
                }
            }

            let mut inputs: Vec<(String, NnTensor)> =
                Vec::with_capacity(1 + self.streaming_states.len());
            inputs.push((x_name.clone(), NnTensor::F32(x_chunk.into_dyn())));
            for (spec, st) in self.streaming_states.iter().zip(states.iter()) {
                let val = match st {
                    StateTensor::F32(arr) => NnTensor::F32(arr.clone()),
                    StateTensor::I64(arr) => NnTensor::I64(arr.clone()),
                };
                inputs.push((spec.input_name.clone(), val));
            }

            let outputs = self.encoder.run(inputs)?;
            let first_out = outputs.first().ok_or_else(|| {
                VoiceError::Inference("Streaming encoder produced zero outputs".to_owned())
            })?;
            let out0 = first_out.1.as_f32()?;
            let out_shape = out0.shape();
            if out_shape.len() == 3 && out_shape[1] > 0 && out_shape[2] > 0 {
                if enc_dim == 0 {
                    enc_dim = out_shape[2];
                }
                if out_shape[2] != enc_dim {
                    return Err(VoiceError::Inference(format!(
                        "Inconsistent encoder chunk dimension: expected {enc_dim}, got {}",
                        out_shape[2]
                    )));
                }
                if let Some(slice) = out0.as_slice() {
                    all_enc_data.extend_from_slice(slice);
                } else {
                    all_enc_data.extend(out0.iter().copied());
                }
                total_enc_frames += out_shape[1];
            }

            let mut out_map: HashMap<String, NnTensor> = outputs.into_iter().collect();
            let mut next_states = Vec::with_capacity(self.streaming_states.len());
            for (spec, prev_st) in self.streaming_states.iter().zip(states) {
                if let Some(val) = out_map.remove(&spec.output_name) {
                    match val {
                        NnTensor::I64(arr) if spec.is_int64 => {
                            next_states.push(StateTensor::I64(arr));
                            continue;
                        }
                        NnTensor::F32(arr) if !spec.is_int64 => {
                            next_states.push(StateTensor::F32(arr));
                            continue;
                        }
                        _ => {}
                    }
                }
                next_states.push(prev_st);
            }
            states = next_states;

            offset += step;
            if offset >= n_frames {
                break;
            }
        }

        if total_enc_frames == 0 || enc_dim == 0 {
            return Ok(RawHypothesis {
                text: String::new(),
                mean_token_prob: 0.0,
                avg_logprob: -3.0,
                no_speech_prob: 0.99,
                blank_dominance_ratio: 1.0,
                source: DecoderSource::ZipformerCtc,
            });
        }

        let full_enc = Array3::from_shape_vec((1, total_enc_frames, enc_dim), all_enc_data)
            .map_err(|e| VoiceError::Inference(e.to_string()))?
            .into_dyn();

        if self.decoder.is_some() && self.joiner.is_some() {
            self.decode_transducer(&full_enc.view())
        } else {
            self.decode_greedy_logits(&full_enc.view())
        }
    }

    fn drain_streaming_chunks(&mut self, flush_all: bool) -> Result<bool, VoiceError> {
        let Some(mut st) = self.stream_state.take() else {
            return Ok(false);
        };
        let n_mels = st.fbank_stream.n_mels();
        let chunk_t = self.chunk_t.max(1);
        let step = self.decode_chunk_len.max(1);
        let silence_floor = 1e-10_f32.ln();
        let x_name = self
            .encoder
            .inputs()
            .first()
            .map(|o| o.name.clone())
            .unwrap_or_else(|| "x".to_owned());
        let is_transducer = self.decoder.is_some() && self.joiner.is_some();
        let mut ran_any = false;

        let res = (|eng: &mut Self, st: &mut StreamingZipformerState| -> Result<(), VoiceError> {
            loop {
                let n_frames = st.pending_feats.len() / n_mels;
                let enough = if flush_all {
                    n_frames > 0
                } else {
                    n_frames >= chunk_t
                };
                if !enough {
                    break;
                }
                ran_any = true;
                let mut x_chunk = Array3::<f32>::from_elem((1, chunk_t, n_mels), silence_floor);
                let avail = n_frames.min(chunk_t);
                for t in 0..avail {
                    for m in 0..n_mels {
                        x_chunk[[0, t, m]] = st.pending_feats[t * n_mels + m];
                    }
                }

                let mut inputs: Vec<(String, NnTensor)> =
                    Vec::with_capacity(1 + eng.streaming_states.len());
                inputs.push((x_name.clone(), NnTensor::F32(x_chunk.into_dyn())));
                for (spec, tensor) in eng.streaming_states.iter().zip(st.states.iter()) {
                    let val = match tensor {
                        StateTensor::F32(arr) => NnTensor::F32(arr.clone()),
                        StateTensor::I64(arr) => NnTensor::I64(arr.clone()),
                    };
                    inputs.push((spec.input_name.clone(), val));
                }

                let outputs = eng.encoder.run(inputs)?;
                let first_out = outputs.first().ok_or_else(|| {
                    VoiceError::Inference("Streaming encoder produced zero outputs".to_owned())
                })?;
                let out0 = first_out.1.as_f32()?;
                let shape = out0.shape();
                if shape.len() == 3 && shape[1] > 0 && shape[2] > 0 {
                    let enc_frames = shape[1];
                    let enc_dim = shape[2];
                    let owned_slice: Vec<f32> = out0
                        .as_slice()
                        .map(|s| s.to_vec())
                        .unwrap_or_else(|| out0.iter().copied().collect());
                    if is_transducer {
                        eng.advance_transducer_frames(st, &owned_slice, enc_frames, enc_dim)?;
                    } else {
                        eng.advance_ctc_frames(st, &owned_slice, enc_frames, enc_dim);
                    }
                }

                let mut out_map: HashMap<String, NnTensor> = outputs.into_iter().collect();
                let prev_states = std::mem::take(&mut st.states);
                let mut next_states = Vec::with_capacity(eng.streaming_states.len());
                for (spec, prev_st) in eng.streaming_states.iter().zip(prev_states) {
                    if let Some(val) = out_map.remove(&spec.output_name) {
                        match val {
                            NnTensor::I64(arr) if spec.is_int64 => {
                                next_states.push(StateTensor::I64(arr));
                                continue;
                            }
                            NnTensor::F32(arr) if !spec.is_int64 => {
                                next_states.push(StateTensor::F32(arr));
                                continue;
                            }
                            _ => {}
                        }
                    }
                    next_states.push(prev_st);
                }
                st.states = next_states;

                let drop_elems = step.min(n_frames) * n_mels;
                st.pending_feats.drain(..drop_elems);
            }
            Ok(())
        })(self, &mut st);

        self.stream_state = Some(st);
        res?;
        Ok(ran_any)
    }

    fn peek_streaming_tail(&mut self) -> Result<Option<RawHypothesis>, VoiceError> {
        let Some(st) = self.stream_state.as_ref() else {
            return Ok(None);
        };
        let n_mels = st.fbank_stream.n_mels();
        let n_frames = st.pending_feats.len() / n_mels;
        if n_frames < 16 {
            return Ok(None);
        }
        let chunk_t = self.chunk_t.max(1);
        let silence_floor = 1e-10_f32.ln();
        let mut x_chunk = Array3::<f32>::from_elem((1, chunk_t, n_mels), silence_floor);
        let avail = n_frames.min(chunk_t);
        for t in 0..avail {
            for m in 0..n_mels {
                x_chunk[[0, t, m]] = st.pending_feats[t * n_mels + m];
            }
        }
        let x_name = self
            .encoder
            .inputs()
            .first()
            .map(|o| o.name.clone())
            .unwrap_or_else(|| "x".to_owned());
        let mut inputs: Vec<(String, NnTensor)> =
            Vec::with_capacity(1 + self.streaming_states.len());
        inputs.push((x_name, NnTensor::F32(x_chunk.into_dyn())));
        for (spec, tensor) in self.streaming_states.iter().zip(st.states.iter()) {
            let val = match tensor {
                StateTensor::F32(arr) => NnTensor::F32(arr.clone()),
                StateTensor::I64(arr) => NnTensor::I64(arr.clone()),
            };
            inputs.push((spec.input_name.clone(), val));
        }

        let outputs = self.encoder.run(inputs)?;
        let first_out = outputs.first().ok_or_else(|| {
            VoiceError::Inference("Streaming encoder peek produced zero outputs".to_owned())
        })?;
        let out0 = first_out.1.as_f32()?;
        let shape = out0.shape();
        if shape.len() != 3 || shape[1] == 0 || shape[2] == 0 {
            return Ok(None);
        }
        let enc_frames = shape[1];
        let enc_dim = shape[2];
        let owned_slice: Vec<f32> = out0
            .as_slice()
            .map(|s| s.to_vec())
            .unwrap_or_else(|| out0.iter().copied().collect());
        let is_transducer = self.decoder.is_some() && self.joiner.is_some();

        // Clone only tiny scalar/token metadata so committed streaming state stays exact.
        let mut tmp_st = StreamingZipformerState {
            fbank_stream: StreamingKaldiFbank::default(),
            pending_feats: Vec::new(),
            states: Vec::new(),
            transducer_context: st.transducer_context,
            cached_dec_context: st.cached_dec_context,
            cached_dec_frame: st.cached_dec_frame.clone(),
            dec_cache: HashMap::new(),
            beams: vec![BeamHyp {
                token_ids: st.token_ids.clone(),
                token_probs: st.token_probs.clone(),
                context: st.transducer_context,
                log_score: 0.0,
                logprob_sum: st.logprob_sum,
            }],
            token_ids: st.token_ids.clone(),
            token_probs: st.token_probs.clone(),
            ctc_prev_id: st.ctc_prev_id,
            logprob_sum: st.logprob_sum,
            total_frames: st.total_frames,
            blank_frames: st.blank_frames,
            emitted_tokens: st.emitted_tokens,
            last_emitted_len: st.last_emitted_len,
            last_text: st.last_text.clone(),
        };
        if is_transducer {
            // Fast greedy multi-emit for speculative tail previews; committed chunks use beam search.
            self.advance_transducer_frames_inner(
                &mut tmp_st,
                &owned_slice,
                enc_frames,
                enc_dim,
                false,
            )?;
        } else {
            self.advance_ctc_frames(&mut tmp_st, &owned_slice, enc_frames, enc_dim);
        }
        let (hyp, word_confs) = tmp_st.build_hypothesis(&self.vocab, is_transducer);
        self.last_word_confs = word_confs;
        if hyp.text.is_empty() {
            Ok(None)
        } else {
            Ok(Some(hyp))
        }
    }

    fn advance_ctc_frames(
        &self,
        st: &mut StreamingZipformerState,
        slice: &[f32],
        frames: usize,
        vocab_size: usize,
    ) {
        for t in 0..frames {
            let row = &slice[t * vocab_size..(t + 1) * vocab_size];
            let (best_id, best_prob) = softmax_argmax(row);
            st.total_frames += 1;
            if best_id == self.vocab.blank_id {
                st.blank_frames += 1;
                st.ctc_prev_id = Some(best_id);
                st.token_ids.push(best_id);
                st.token_probs.push(best_prob);
                continue;
            }
            if st.ctc_prev_id != Some(best_id) {
                st.logprob_sum += best_prob.max(1e-7).ln();
                st.emitted_tokens += 1;
            }
            st.ctc_prev_id = Some(best_id);
            st.token_ids.push(best_id);
            st.token_probs.push(best_prob);
        }
    }

    fn advance_transducer_frames(
        &mut self,
        st: &mut StreamingZipformerState,
        enc_slice: &[f32],
        frames: usize,
        enc_dim: usize,
    ) -> Result<(), VoiceError> {
        self.advance_transducer_frames_inner(st, enc_slice, frames, enc_dim, true)
    }

    fn advance_transducer_frames_inner(
        &mut self,
        st: &mut StreamingZipformerState,
        enc_slice: &[f32],
        frames: usize,
        enc_dim: usize,
        allow_beam: bool,
    ) -> Result<(), VoiceError> {
        let Some(decoder) = self.decoder.as_mut() else {
            return Ok(());
        };
        let Some(joiner) = self.joiner.as_mut() else {
            return Ok(());
        };
        let dec_in_name = decoder
            .inputs()
            .first()
            .map(|o| o.name.clone())
            .unwrap_or_else(|| "y".to_owned());
        let join_enc_name = joiner
            .inputs()
            .first()
            .map(|o| o.name.clone())
            .unwrap_or_else(|| "encoder_out".to_owned());
        let join_dec_name = joiner
            .inputs()
            .get(1)
            .map(|o| o.name.clone())
            .unwrap_or_else(|| "decoder_out".to_owned());

        let run_decoder = |dec: &mut PureSession,
                           cache: &mut HashMap<[i64; 2], Array2<f32>>,
                           ctx: [i64; 2]|
         -> Result<Array2<f32>, VoiceError> {
            if let Some(hit) = cache.get(&ctx) {
                return Ok(hit.clone());
            }
            let dec_in = Array2::from_shape_vec((1, 2), ctx.to_vec())
                .map_err(|e| VoiceError::Inference(e.to_string()))?;
            let dec_out = dec.run(vec![(
                dec_in_name.clone(),
                NnTensor::I64(dec_in.into_dyn()),
            )])?;
            let first_dec = dec_out.first().ok_or_else(|| {
                VoiceError::Inference("Transducer decoder produced zero outputs".to_owned())
            })?;
            let dec_vec = first_dec.1.as_f32()?.iter().copied().collect::<Vec<f32>>();
            let arr = Array2::from_shape_vec((1, dec_vec.len()), dec_vec)
                .map_err(|e| VoiceError::Inference(e.to_string()))?;
            if cache.len() >= MAX_DECODER_CACHE_ENTRIES {
                cache.clear();
            }
            cache.insert(ctx, arr.clone());
            Ok(arr)
        };

        if !allow_beam {
            // Fast greedy with multi-symbol-per-frame emission for speculative tail previews.
            for t in 0..frames {
                st.total_frames += 1;
                let enc_frame = Array2::from_shape_vec(
                    (1, enc_dim),
                    enc_slice[t * enc_dim..(t + 1) * enc_dim].to_vec(),
                )
                .map_err(|e| VoiceError::Inference(e.to_string()))?;
                let mut emitted_this_frame = 0usize;
                loop {
                    let dec_frame = if st.cached_dec_context == Some(st.transducer_context)
                        && let Some(cached) = st.cached_dec_frame.as_ref()
                    {
                        cached.clone()
                    } else {
                        let arr = run_decoder(decoder, &mut st.dec_cache, st.transducer_context)?;
                        st.cached_dec_context = Some(st.transducer_context);
                        st.cached_dec_frame = Some(arr.clone());
                        arr
                    };
                    let join_out = joiner.run(vec![
                        (
                            join_enc_name.clone(),
                            NnTensor::F32(enc_frame.clone().into_dyn()),
                        ),
                        (join_dec_name.clone(), NnTensor::F32(dec_frame.into_dyn())),
                    ])?;
                    let first_join = join_out.first().ok_or_else(|| {
                        VoiceError::Inference("Transducer joiner produced zero outputs".to_owned())
                    })?;
                    let join_arr = first_join.1.as_f32()?;
                    let Some(logits) = join_arr.as_slice() else {
                        break;
                    };
                    let (best_id, best_prob) = softmax_argmax(logits);
                    if best_id == self.vocab.blank_id {
                        if emitted_this_frame == 0 {
                            st.blank_frames += 1;
                        }
                        break;
                    }
                    let is_special = self
                        .vocab
                        .id_to_token
                        .get(&best_id)
                        .is_some_and(|tok| is_special_token(tok));
                    if !is_special {
                        st.transducer_context[0] = st.transducer_context[1];
                        st.transducer_context[1] = best_id as i64;
                        st.token_ids.push(best_id);
                        st.token_probs.push(best_prob);
                        st.logprob_sum += best_prob.max(1e-7).ln();
                        st.emitted_tokens += 1;
                    }
                    emitted_this_frame += 1;
                    if emitted_this_frame >= MAX_SYM_PER_FRAME {
                        break;
                    }
                }
            }
            return Ok(());
        }

        // Adaptive Modified Beam Search (`beam_size = 4`) with multi-emit & shallow Dict/Bigram fusion.
        if st.beams.is_empty() {
            st.beams.push(BeamHyp {
                token_ids: st.token_ids.clone(),
                token_probs: st.token_probs.clone(),
                context: st.transducer_context,
                log_score: 0.0,
                logprob_sum: st.logprob_sum,
            });
        }
        let blank_id = self.vocab.blank_id;

        for t in 0..frames {
            st.total_frames += 1;
            let enc_frame = Array2::from_shape_vec(
                (1, enc_dim),
                enc_slice[t * enc_dim..(t + 1) * enc_dim].to_vec(),
            )
            .map_err(|e| VoiceError::Inference(e.to_string()))?;

            let mut next_beams: Vec<BeamHyp> = Vec::with_capacity(TRANSDUCER_BEAM_SIZE * 2);
            let mut best_was_blank = true;
            let mut top_beam_score = f32::NEG_INFINITY;

            for beam in &st.beams {
                let dec_frame = run_decoder(decoder, &mut st.dec_cache, beam.context)?;
                let join_out = joiner.run(vec![
                    (
                        join_enc_name.clone(),
                        NnTensor::F32(enc_frame.clone().into_dyn()),
                    ),
                    (join_dec_name.clone(), NnTensor::F32(dec_frame.into_dyn())),
                ])?;
                let first_join = join_out.first().ok_or_else(|| {
                    VoiceError::Inference("Transducer joiner produced zero outputs".to_owned())
                })?;
                let join_arr = first_join.1.as_f32()?;
                let Some(logits) = join_arr.as_slice() else {
                    next_beams.push(beam.clone());
                    continue;
                };

                let top_k = softmax_topk(logits, TRANSDUCER_BEAM_SIZE);
                if let Some(&(first_id, first_prob)) = top_k.first() {
                    if beam.log_score >= top_beam_score {
                        top_beam_score = beam.log_score;
                        best_was_blank = first_id == blank_id;
                    }
                    // Adaptive fast-path: skip beam splitting when top candidate is overwhelmingly clear.
                    let expand_count = if first_prob >= ADAPTIVE_BEAM_TRIGGER_PROB {
                        1
                    } else {
                        top_k.len()
                    };
                    for &(tok_id, tok_prob) in top_k.iter().take(expand_count) {
                        let lp = tok_prob.max(1e-7).ln();
                        if tok_id == blank_id {
                            let mut cand = beam.clone();
                            cand.log_score += lp;
                            next_beams.push(cand);
                        } else {
                            let is_special = self
                                .vocab
                                .id_to_token
                                .get(&tok_id)
                                .is_some_and(|tok| is_special_token(tok));
                            if is_special {
                                continue;
                            }
                            let mut cand = beam.clone();
                            cand.context[0] = cand.context[1];
                            cand.context[1] = tok_id as i64;
                            cand.token_ids.push(tok_id);
                            cand.token_probs.push(tok_prob);
                            cand.logprob_sum += lp;
                            cand.log_score += lp;
                            if self
                                .vocab
                                .id_to_token
                                .get(&tok_id)
                                .is_some_and(|tok| tok.starts_with('\u{2581}'))
                            {
                                cand.log_score += completed_word_bonus(
                                    &self.vocab,
                                    &cand.token_ids,
                                    self.lexicon_dict.as_deref(),
                                    &self.lexicon_bigrams,
                                );
                            }
                            // Allow up to MAX_SYM_PER_FRAME-1 immediate follow-up tokens on the
                            // active expansion when acoustic probability strongly emits another token.
                            let mut step_emits = 1usize;
                            while step_emits < MAX_SYM_PER_FRAME {
                                let d2 = run_decoder(decoder, &mut st.dec_cache, cand.context)?;
                                let j2 = joiner.run(vec![
                                    (
                                        join_enc_name.clone(),
                                        NnTensor::F32(enc_frame.clone().into_dyn()),
                                    ),
                                    (join_dec_name.clone(), NnTensor::F32(d2.into_dyn())),
                                ])?;
                                let Some(f2) = j2.first() else {
                                    break;
                                };
                                let a2 = f2.1.as_f32()?;
                                let Some(l2) = a2.as_slice() else {
                                    break;
                                };
                                let (bid, bprob) = softmax_argmax(l2);
                                if bid == blank_id {
                                    break;
                                }
                                if self
                                    .vocab
                                    .id_to_token
                                    .get(&bid)
                                    .is_some_and(|tok| is_special_token(tok))
                                {
                                    break;
                                }
                                let blp = bprob.max(1e-7).ln();
                                cand.context[0] = cand.context[1];
                                cand.context[1] = bid as i64;
                                cand.token_ids.push(bid);
                                cand.token_probs.push(bprob);
                                cand.logprob_sum += blp;
                                cand.log_score += blp;
                                step_emits += 1;
                            }
                            next_beams.push(cand);
                        }
                    }
                } else {
                    next_beams.push(beam.clone());
                }
            }

            if best_was_blank {
                st.blank_frames += 1;
            }
            next_beams.sort_by(|a, b| b.log_score.total_cmp(&a.log_score));
            // Deduplicate identical token sequences keeping highest score.
            let mut dedup: Vec<BeamHyp> = Vec::with_capacity(TRANSDUCER_BEAM_SIZE);
            for cand in next_beams {
                if !dedup
                    .iter()
                    .any(|existing| existing.token_ids == cand.token_ids)
                {
                    dedup.push(cand);
                    if dedup.len() >= TRANSDUCER_BEAM_SIZE {
                        break;
                    }
                }
            }
            if !dedup.is_empty() {
                st.beams = dedup;
            }
        }

        st.sync_from_best_beam();
        Ok(())
    }
}

impl AsrDecoderBackend for ZipformerCtcEngine {
    fn supports_incremental(&self) -> bool {
        !self.streaming_states.is_empty()
    }

    fn set_lexicon_context(&mut self, dict: Arc<Dict>, bigrams: HashMap<(String, String), u64>) {
        self.lexicon_dict = Some(dict);
        self.lexicon_bigrams = bigrams;
    }

    fn last_word_confidences(&self) -> &[f32] {
        &self.last_word_confs
    }

    fn begin_stream(&mut self) {
        self.last_word_confs.clear();
        if self.streaming_states.is_empty() {
            self.stream_state = None;
            return;
        }
        let st = StreamingZipformerState::new(&self.streaming_states, self.vocab.blank_id);
        self.stream_state = Some(st);
    }

    fn push_stream_audio(
        &mut self,
        samples_16k: &[f32],
        allow_partial_peek: bool,
    ) -> Result<Option<RawHypothesis>, VoiceError> {
        if self.streaming_states.is_empty() {
            return Ok(None);
        }
        if self.stream_state.is_none() {
            if samples_16k.is_empty() {
                return Ok(None);
            }
            self.begin_stream();
        }
        if !samples_16k.is_empty()
            && let Some(st) = self.stream_state.as_mut()
        {
            let feats = st.fbank_stream.push_samples(samples_16k);
            if !feats.is_empty() {
                st.pending_feats.extend_from_slice(&feats);
            }
        }
        let ran = self.drain_streaming_chunks(false)?;
        if !ran {
            if allow_partial_peek {
                return self.peek_streaming_tail();
            }
            return Ok(None);
        }
        let is_transducer = self.decoder.is_some() && self.joiner.is_some();
        let Some(st) = self.stream_state.as_mut() else {
            return Ok(None);
        };
        if st.token_ids.len() == st.last_emitted_len && !st.last_text.is_empty() {
            if allow_partial_peek {
                return self.peek_streaming_tail();
            }
            return Ok(None);
        }
        let (hyp, word_confs) = st.build_hypothesis(&self.vocab, is_transducer);
        if hyp.text.is_empty() {
            return Ok(None);
        }
        self.last_word_confs = word_confs;
        st.last_emitted_len = st.token_ids.len();
        st.last_text = hyp.text.clone();
        Ok(Some(hyp))
    }

    fn finish_stream(&mut self, full_segment_16k: &[f32]) -> Result<RawHypothesis, VoiceError> {
        if self.streaming_states.is_empty() {
            return self.decode_segment(full_segment_16k);
        }
        if self.stream_state.is_none() {
            self.begin_stream();
            if let Some(st) = self.stream_state.as_mut() {
                let feats = st.fbank_stream.push_samples(full_segment_16k);
                st.pending_feats.extend_from_slice(&feats);
            }
        }
        if let Some(st) = self.stream_state.as_mut() {
            // Append 0.5 s silence tail once at utterance end so Zipformer right-context flushes.
            let tail = st.fbank_stream.flush(8_000);
            if !tail.is_empty() {
                st.pending_feats.extend_from_slice(&tail);
            }
        }
        self.drain_streaming_chunks(true)?;
        let is_transducer = self.decoder.is_some() && self.joiner.is_some();
        let (hyp, word_confs) = self
            .stream_state
            .take()
            .map(|st| st.build_hypothesis(&self.vocab, is_transducer))
            .unwrap_or((
                RawHypothesis {
                    text: String::new(),
                    mean_token_prob: 0.0,
                    avg_logprob: -3.0,
                    no_speech_prob: 0.99,
                    blank_dominance_ratio: 1.0,
                    source: DecoderSource::ZipformerCtc,
                },
                Vec::new(),
            ));
        self.last_word_confs = word_confs;
        Ok(hyp)
    }

    fn reset_stream(&mut self) {
        self.stream_state = None;
    }

    fn decode_segment(&mut self, samples_16k: &[f32]) -> Result<RawHypothesis, VoiceError> {
        if !self.streaming_states.is_empty() {
            return self.decode_streaming_zipformer(samples_16k);
        }
        let feats_2d = self
            .fbank
            .extract_with_options(samples_16k, self.apply_cmvn, false);
        let n_frames = feats_2d.nrows();
        if n_frames == 0 {
            return Ok(RawHypothesis {
                text: String::new(),
                mean_token_prob: 0.0,
                avg_logprob: -3.0,
                no_speech_prob: 0.99,
                blank_dominance_ratio: 1.0,
                source: DecoderSource::ZipformerCtc,
            });
        }

        // Inspect encoder input signature cleanly so both [1, T, 80] and [1, 80, T] layouts match.
        let (first_name, second_spec, channel_first) = {
            let ins = self.encoder.inputs();
            let first = ins
                .first()
                .map(|o| o.name.clone())
                .unwrap_or_else(|| "x".to_owned());
            let ch_first = ins
                .first()
                .is_some_and(|o| o.shape.len() == 3 && o.shape[1] == 80);
            let second = ins.get(1).map(|o| {
                let is_i32 = matches!(o.dtype, OnnxDtype::Int32);
                (o.name.clone(), is_i32)
            });
            (first, second, ch_first)
        };

        let feats_3d = if channel_first {
            let mut transposed = Array3::<f32>::zeros((1, 80, n_frames));
            for t in 0..n_frames {
                for m in 0..80 {
                    transposed[[0, m, t]] = feats_2d[[t, m]];
                }
            }
            transposed
        } else {
            feats_2d
                .insert_axis(ndarray::Axis(0))
                .into_dimensionality::<ndarray::Ix3>()
                .map_err(|e| VoiceError::Inference(e.to_string()))?
        };

        let mut feed = vec![(first_name, NnTensor::F32(feats_3d.into_dyn()))];
        if let Some((len_name, is_i32)) = second_spec {
            if is_i32 {
                feed.push((
                    len_name,
                    NnTensor::I32(Array1::from_vec(vec![n_frames as i32]).into_dyn()),
                ));
            } else {
                feed.push((
                    len_name,
                    NnTensor::I64(Array1::from_vec(vec![n_frames as i64]).into_dyn()),
                ));
            }
        }
        let outputs = self.encoder.run(feed)?;
        let first_out = outputs
            .first()
            .ok_or_else(|| VoiceError::Inference("Encoder returned zero outputs".to_owned()))?;
        let owned = first_out.1.as_f32()?.clone();

        if self.decoder.is_some() && self.joiner.is_some() {
            self.decode_transducer(&owned.view())
        } else {
            self.decode_greedy_logits(&owned.view())
        }
    }
}

/// Computes numerically stable softmax peak `(best_index, probability)`.
pub fn softmax_argmax(logits: &[f32]) -> (usize, f32) {
    if logits.is_empty() {
        return (0, 0.0);
    }
    let mut max_idx = 0usize;
    let mut max_val = f32::NEG_INFINITY;
    for (idx, &v) in logits.iter().enumerate() {
        if v.is_finite() && v > max_val {
            max_val = v;
            max_idx = idx;
        }
    }
    if !max_val.is_finite() {
        return (0, 0.0);
    }
    let mut exp_sum = 0.0f64;
    for &v in logits {
        if v.is_finite() {
            exp_sum += f64::from((v - max_val).clamp(-60.0, 0.0)).exp();
        }
    }
    let prob = if exp_sum > 0.0 {
        (1.0 / exp_sum) as f32
    } else {
        0.0
    };
    (max_idx, prob.clamp(0.0, 1.0))
}

/// Computes the top-`k` softmax candidates sorted descending by probability.
pub fn softmax_topk(logits: &[f32], k: usize) -> Vec<(usize, f32)> {
    if logits.is_empty() || k == 0 {
        return Vec::new();
    }
    let max_val = logits
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold(f32::NEG_INFINITY, f32::max);
    if !max_val.is_finite() {
        return Vec::new();
    }
    let mut exp_sum = 0.0f64;
    let mut top: Vec<(usize, f32)> = Vec::with_capacity(k + 1);
    for (idx, &v) in logits.iter().enumerate() {
        if !v.is_finite() {
            continue;
        }
        let ex = f64::from((v - max_val).clamp(-60.0, 0.0)).exp();
        exp_sum += ex;
        if top.len() < k || v > top.last().map_or(f32::NEG_INFINITY, |e| e.1) {
            top.push((idx, v));
            top.sort_by(|a, b| b.1.total_cmp(&a.1));
            if top.len() > k {
                top.pop();
            }
        }
    }
    if exp_sum <= 0.0 {
        return Vec::new();
    }
    top.into_iter()
        .map(|(idx, v)| {
            let p = (f64::from((v - max_val).clamp(-60.0, 0.0)).exp() / exp_sum) as f32;
            (idx, p.clamp(0.0, 1.0))
        })
        .collect()
}

//! Port of `api/services/opusMtTranslate.ts`: MarianMT (opus-mt-xx-en)
//! translation the way `@xenova/transformers` 2.17 runs it —
//! `pipeline('translation', 'Xenova/opus-mt-xx-en', { quantized: true })`.
//!
//! * Tokenizer: `MarianTokenizer` over the `tokenizer.json` Unigram model
//!   (Precompiled → nmt_nfkc normalizer, WhitespaceSplit + Metaspace
//!   pre-tokenizer, `</s>` template, Metaspace decoder, unk fusing,
//!   UTF-16-indexed lattice exactly like transformers.js's `CharTrie`).
//! * Generation: transformers.js's naive per-beam beam search with the merged
//!   decoder (`use_cache_branch`), `NoBadWords` processor, top-k(50) softmax
//!   `BeamSearchSampler`, stable sort per step, run until every beam is done.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

use crate::services::clip_runtime::{download_hf_file, is_js_whitespace, js_trim, model_cache_dir, OrtInput, OrtModel};

/// `OPUS_MT_MODELS`: source languages translated to English before CLIP.
pub const OPUS_MT_MODELS: [(&str, &str); 7] = [
    ("ru", "Xenova/opus-mt-ru-en"),
    ("zh", "Xenova/opus-mt-zh-en"),
    ("es", "Xenova/opus-mt-es-en"),
    ("de", "Xenova/opus-mt-de-en"),
    ("fr", "Xenova/opus-mt-fr-en"),
    ("ja", "Xenova/opus-mt-ja-en"),
    ("pt", "Xenova/opus-mt-pt-en"),
];

pub fn opus_model_for(lang: &str) -> Option<&'static str> {
    OPUS_MT_MODELS.iter().find(|(l, _)| *l == lang).map(|(_, m)| *m)
}

/// Files transformers.js fetches for a quantized seq2seq translation pipeline
/// (`generation_config.json` is optional).
const MODEL_FILES: [(&str, bool); 6] = [
    ("tokenizer.json", true),
    ("tokenizer_config.json", true),
    ("config.json", true),
    ("onnx/encoder_model_quantized.onnx", true),
    ("onnx/decoder_model_merged_quantized.onnx", true),
    ("generation_config.json", false),
];

// ---------------------------------------------------------------------------
// Tokenizer
// ---------------------------------------------------------------------------

/// `CharTrie` over UTF-16 code units. transformers.js inserts by code point
/// (`for (ch of text)`) but looks up by code unit (`text[i]`), so a piece
/// containing an astral character can never be reached past it: insertion
/// stops there without marking a leaf.
struct U16Trie {
    edges: HashMap<(u32, u16), u32>,
    leaf: Vec<bool>,
}

impl U16Trie {
    fn new() -> Self {
        U16Trie { edges: HashMap::new(), leaf: vec![false] }
    }

    fn push(&mut self, text: &str) {
        let mut node = 0u32;
        for ch in text.chars() {
            if (ch as u32) > 0xFFFF {
                return;
            }
            let key = (node, ch as u32 as u16);
            node = match self.edges.get(&key) {
                Some(&n) => n,
                None => {
                    let n = self.leaf.len() as u32;
                    self.leaf.push(false);
                    self.edges.insert(key, n);
                    n
                }
            };
        }
        self.leaf[node as usize] = true;
    }

    /// `commonPrefixSearch`: lengths (in code units) of every leaf prefix.
    fn common_prefix_lengths(&self, text: &[u16]) -> Vec<usize> {
        let mut out = Vec::new();
        let mut node = 0u32;
        for (i, &u) in text.iter().enumerate() {
            match self.edges.get(&(node, u)) {
                Some(&n) => {
                    node = n;
                    if self.leaf[node as usize] {
                        out.push(i + 1);
                    }
                }
                None => break,
            }
        }
        out
    }
}

enum PreTok {
    WhitespaceSplit,
    Metaspace { replacement: String, add_prefix_space: bool, prepend_always: bool },
}

pub struct MarianTokenizer {
    vocab: Vec<String>,
    tokens_to_ids: HashMap<String, u32>,
    scores: Vec<f64>,
    unk_id: u32,
    unk_score: f64,
    trie: U16Trie,
    precompiled: bool,
    pre_tokenizers: Vec<PreTok>,
    added_tokens: Vec<String>,
    special_tokens: Vec<String>,
    post_suffix: Vec<String>,
    decoder_replacement: Option<(String, bool)>,
    clean_up_tokenization_spaces: bool,
    model_max_length: usize,
}

/// `Number(x)` of a raw JSON number (correctly rounded, like `JSON.parse`).
fn raw_f64(raw: &serde_json::value::RawValue) -> Result<f64, String> {
    raw.get().trim().parse::<f64>().map_err(|e| e.to_string())
}

impl MarianTokenizer {
    pub fn from_files(tokenizer_json: &str, tokenizer_config: &Value) -> Result<Self, String> {
        #[derive(serde::Deserialize)]
        struct Model<'a> {
            #[serde(rename = "type")]
            ty: String,
            #[serde(borrow)]
            vocab: Vec<(String, &'a serde_json::value::RawValue)>,
            unk_id: Option<u32>,
        }
        #[derive(serde::Deserialize)]
        struct Tok<'a> {
            #[serde(borrow)]
            model: Model<'a>,
            normalizer: Option<Value>,
            pre_tokenizer: Option<Value>,
            post_processor: Option<Value>,
            decoder: Option<Value>,
            #[serde(default)]
            added_tokens: Vec<Value>,
        }
        let tok: Tok = serde_json::from_str(tokenizer_json).map_err(|e| e.to_string())?;
        if tok.model.ty != "Unigram" {
            return Err(format!("Unsupported tokenizer model type: {}", tok.model.ty));
        }
        let mut vocab = Vec::with_capacity(tok.model.vocab.len());
        let mut scores = Vec::with_capacity(tok.model.vocab.len());
        for (piece, score) in &tok.model.vocab {
            vocab.push(piece.clone());
            scores.push(raw_f64(score)?);
        }
        let unk_id = tok.model.unk_id.unwrap_or(0);
        // `new Map(vocab.map((x, i) => [x, i]))`: a duplicate piece keeps its last id.
        let mut tokens_to_ids = HashMap::with_capacity(vocab.len());
        for (i, p) in vocab.iter().enumerate() {
            tokens_to_ids.insert(p.clone(), i as u32);
        }
        // `min(this.scores)`
        let mut min_score = scores.first().copied().unwrap_or(0.0);
        for &s in scores.iter().skip(1) {
            if s < min_score {
                min_score = s;
            }
        }
        let unk_score = min_score - 10.0;
        if let Some(s) = scores.get_mut(unk_id as usize) {
            *s = unk_score;
        }
        let mut trie = U16Trie::new();
        for p in &vocab {
            trie.push(p);
        }

        let precompiled = match &tok.normalizer {
            None | Some(Value::Null) => false,
            Some(n) if n.get("type").and_then(Value::as_str) == Some("Precompiled") => true,
            Some(n) => return Err(format!("Unsupported normalizer: {}", n.get("type").unwrap_or(&Value::Null))),
        };

        let mut pre_tokenizers = Vec::new();
        let mut add_pre = |cfg: &Value| -> Result<(), String> {
            match cfg.get("type").and_then(Value::as_str) {
                Some("WhitespaceSplit") => pre_tokenizers.push(PreTok::WhitespaceSplit),
                Some("Metaspace") => pre_tokenizers.push(PreTok::Metaspace {
                    replacement: cfg.get("replacement").and_then(Value::as_str).unwrap_or("\u{2581}").to_string(),
                    add_prefix_space: cfg.get("add_prefix_space").and_then(Value::as_bool).unwrap_or(false),
                    prepend_always: cfg.get("prepend_scheme").and_then(Value::as_str).unwrap_or("always") == "always",
                }),
                other => return Err(format!("Unsupported pre-tokenizer: {other:?}")),
            }
            Ok(())
        };
        match &tok.pre_tokenizer {
            None | Some(Value::Null) => {}
            Some(p) if p.get("type").and_then(Value::as_str) == Some("Sequence") => {
                for sub in p.get("pretokenizers").and_then(Value::as_array).cloned().unwrap_or_default() {
                    add_pre(&sub)?;
                }
            }
            Some(p) => add_pre(p)?,
        }

        // TemplateProcessing `single`: `$A` followed by special tokens.
        let mut post_suffix = Vec::new();
        if let Some(single) = tok.post_processor.as_ref().and_then(|p| p.get("single")).and_then(Value::as_array) {
            for item in single {
                if let Some(id) = item.get("SpecialToken").and_then(|s| s.get("id")).and_then(Value::as_str) {
                    post_suffix.push(id.to_string());
                }
            }
        }

        let decoder_replacement = match &tok.decoder {
            Some(d) if d.get("type").and_then(Value::as_str) == Some("Metaspace") => Some((
                d.get("replacement").and_then(Value::as_str).unwrap_or("\u{2581}").to_string(),
                d.get("add_prefix_space").and_then(Value::as_bool).unwrap_or(false),
            )),
            None | Some(Value::Null) => None,
            Some(d) => return Err(format!("Unsupported decoder: {}", d.get("type").unwrap_or(&Value::Null))),
        };

        let mut added_tokens = Vec::new();
        let mut special_tokens: Vec<String> = Vec::new();
        for t in &tok.added_tokens {
            let content = t.get("content").and_then(Value::as_str).unwrap_or("").to_string();
            if t.get("special").and_then(Value::as_bool).unwrap_or(false) && !special_tokens.contains(&content) {
                special_tokens.push(content.clone());
            }
            added_tokens.push(content);
        }

        let clean_up_tokenization_spaces = tokenizer_config
            .get("clean_up_tokenization_spaces")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let model_max_length = tokenizer_config
            .get("model_max_length")
            .and_then(Value::as_f64)
            .map(|v| v as usize)
            .unwrap_or(usize::MAX);

        Ok(MarianTokenizer {
            vocab,
            tokens_to_ids,
            scores,
            unk_id,
            unk_score,
            trie,
            precompiled,
            pre_tokenizers,
            added_tokens,
            special_tokens,
            post_suffix,
            decoder_replacement,
            clean_up_tokenization_spaces,
            model_max_length,
        })
    }

    fn id_of(&self, token: &str) -> u32 {
        self.tokens_to_ids.get(token).copied().unwrap_or(self.unk_id)
    }

    /// `Precompiled.normalize` (transformers.js's nmt_nfkc approximation).
    fn normalize(&self, text: &str) -> String {
        if !self.precompiled {
            return text.to_string();
        }
        let mut s = String::with_capacity(text.len());
        for c in text.chars() {
            match c {
                '\u{0001}'..='\u{0008}' | '\u{000B}' | '\u{000E}'..='\u{001F}' | '\u{007F}' | '\u{008F}' | '\u{009F}' => {}
                '\u{0009}' | '\u{000A}' | '\u{000C}' | '\u{000D}' | '\u{1680}' | '\u{200B}' | '\u{200C}'
                | '\u{200E}' | '\u{200F}' | '\u{2028}' | '\u{2029}' | '\u{2581}' | '\u{FEFF}' | '\u{FFFD}' => s.push(' '),
                _ => s.push(c),
            }
        }
        if s.contains('\u{FF5E}') {
            s.split('\u{FF5E}').map(|p| p.nfkc().collect::<String>()).collect::<Vec<_>>().join("\u{FF5E}")
        } else {
            s.nfkc().collect()
        }
    }

    fn pre_tokenize(&self, text: &str) -> Vec<String> {
        let mut pieces = vec![text.to_string()];
        for pt in &self.pre_tokenizers {
            let mut next = Vec::new();
            for p in pieces {
                match pt {
                    // `text.match(/\S+/g) || []`
                    PreTok::WhitespaceSplit => {
                        next.extend(p.split(is_js_whitespace).filter(|x| !x.is_empty()).map(str::to_string));
                    }
                    PreTok::Metaspace { replacement, add_prefix_space, prepend_always } => {
                        let mut n = p.replace(' ', replacement);
                        if *add_prefix_space && !n.starts_with(replacement.as_str()) && *prepend_always {
                            n = format!("{replacement}{n}");
                        }
                        next.push(n);
                    }
                }
            }
            pieces = next;
        }
        pieces
    }

    /// `Unigram.tokenize` → token ids (lattice viterbi over UTF-16 units).
    fn tokenize_piece(&self, piece: &str, out: &mut Vec<u32>) {
        let sentence: Vec<u16> = piece.encode_utf16().collect();
        let len = sentence.len();
        // nodes: (token_id, pos, length, score)
        struct Node {
            id: u32,
            pos: usize,
            score: f64,
            backtrace: f64,
            prev: Option<usize>,
        }
        let mut nodes: Vec<Node> = Vec::new();
        let mut begin: Vec<Vec<usize>> = vec![Vec::new(); len + 1];
        let mut end: Vec<Vec<usize>> = vec![Vec::new(); len + 1];
        // bos (0) / eos (1)
        nodes.push(Node { id: 0, pos: 0, score: 0.0, backtrace: 0.0, prev: None });
        nodes.push(Node { id: 0, pos: len, score: 0.0, backtrace: 0.0, prev: None });
        begin[len].push(1);
        end[0].push(0);
        let mut insert = |nodes: &mut Vec<Node>, pos: usize, length: usize, score: f64, id: u32| {
            let nid = nodes.len();
            nodes.push(Node { id, pos, score, backtrace: 0.0, prev: None });
            begin[pos].push(nid);
            end[pos + length].push(nid);
        };
        let mut pos = 0usize;
        while pos < len {
            let mut has_single = false;
            for n in self.trie.common_prefix_lengths(&sentence[pos..]) {
                let token = String::from_utf16_lossy(&sentence[pos..pos + n]);
                let id = self.id_of(&token);
                let score = self.scores.get(id as usize).copied().unwrap_or(f64::NAN);
                insert(&mut nodes, pos, n, score, id);
                if n == 1 {
                    has_single = true;
                }
            }
            if !has_single {
                insert(&mut nodes, pos, 1, self.unk_score, self.unk_id);
            }
            pos += 1;
        }
        // viterbi
        for p in 0..=len {
            if begin[p].is_empty() {
                return;
            }
            for bi in 0..begin[p].len() {
                let r = begin[p][bi];
                let mut best: Option<(usize, f64)> = None;
                for &l in &end[p] {
                    let score = nodes[l].backtrace + nodes[r].score;
                    if best.is_none() || score > best.unwrap().1 {
                        best = Some((l, score));
                    }
                }
                match best {
                    Some((l, s)) => {
                        nodes[r].prev = Some(l);
                        nodes[r].backtrace = s;
                    }
                    None => return,
                }
            }
        }
        let Some(mut node) = nodes[begin[len][0]].prev else { return };
        let mut ids = Vec::new();
        while let Some(prev) = nodes[node].prev {
            ids.push(nodes[node].id);
            node = prev;
        }
        let _ = nodes[node].pos;
        ids.reverse();
        out.extend(ids);
    }

    /// `TokenizerModel._call`: encode the pieces, then `fuse` unk runs.
    fn model_call(&self, pieces: &[String]) -> Vec<u32> {
        let mut ids = Vec::new();
        for p in pieces {
            self.tokenize_piece(p, &mut ids);
        }
        let mut fused = Vec::with_capacity(ids.len());
        let mut i = 0;
        while i < ids.len() {
            fused.push(ids[i]);
            if ids[i] != self.unk_id {
                i += 1;
                continue;
            }
            while i < ids.len() && ids[i] == self.unk_id {
                i += 1;
            }
        }
        fused
    }

    /// `PreTrainedTokenizer._encode_text`: split on added tokens, normalize,
    /// pre-tokenize, run the model.
    fn encode_text_base(&self, text: &str) -> Vec<u32> {
        // `text.split(added_tokens_regex).filter(x => x)`
        let mut sections: Vec<&str> = Vec::new();
        let mut last = 0usize;
        let mut i = 0usize;
        while i < text.len() {
            if !text.is_char_boundary(i) {
                i += 1;
                continue;
            }
            let hit = self.added_tokens.iter().find(|t| !t.is_empty() && text[i..].starts_with(t.as_str()));
            if let Some(t) = hit {
                sections.push(&text[last..i]);
                sections.push(&text[i..i + t.len()]);
                i += t.len();
                last = i;
            } else {
                i += 1;
            }
        }
        sections.push(&text[last..]);
        let mut out = Vec::new();
        for sec in sections.into_iter().filter(|s| !s.is_empty()) {
            if self.added_tokens.iter().any(|t| t == sec) {
                out.push(self.id_of(sec));
                continue;
            }
            let normalized = self.normalize(sec);
            if normalized.is_empty() {
                continue;
            }
            let pieces = self.pre_tokenize(&normalized);
            out.extend(self.model_call(&pieces));
        }
        out
    }

    /// `MarianTokenizer._encode_text`: a leading `>>xx<<` language code is
    /// kept whole.
    fn encode_text(&self, text: &str) -> Vec<u32> {
        let t = js_trim(text);
        if let Some((code, rest)) = split_language_code(t) {
            let mut out = vec![self.id_of(code)];
            out.extend(self.encode_text_base(rest));
            return out;
        }
        self.encode_text_base(t)
    }

    /// `tokenizer(text, { padding: true, truncation: true }).input_ids`.
    pub fn encode(&self, text: &str) -> Vec<i64> {
        let mut ids: Vec<i64> = self.encode_text(text).into_iter().map(i64::from).collect();
        for s in &self.post_suffix {
            ids.push(i64::from(self.id_of(s)));
        }
        if ids.len() > self.model_max_length {
            ids.truncate(self.model_max_length);
        }
        ids
    }

    /// `decode_single(ids, { skip_special_tokens: true })`.
    pub fn decode(&self, ids: &[i64]) -> String {
        let unk_token = self.vocab.get(self.unk_id as usize).cloned().unwrap_or_default();
        let tokens: Vec<String> = ids
            .iter()
            .map(|&i| {
                usize::try_from(i).ok().and_then(|i| self.vocab.get(i)).cloned().unwrap_or_else(|| unk_token.clone())
            })
            .filter(|t| !self.special_tokens.contains(t))
            .collect();
        let mut decoded = match &self.decoder_replacement {
            Some((rep, add_prefix_space)) => {
                let mut s = String::new();
                for (i, t) in tokens.iter().enumerate() {
                    let n = t.replace(rep.as_str(), " ");
                    if *add_prefix_space && i == 0 && n.starts_with(' ') {
                        s.push_str(&n[1..]);
                    } else {
                        s.push_str(&n);
                    }
                }
                s
            }
            None => tokens.join(" "),
        };
        if self.clean_up_tokenization_spaces {
            decoded = clean_up_tokenization(&decoded);
        }
        decoded
    }
}

/// `text.split(/^(>>\w+<<)\s*/g)` with a match: `(code, rest)`.
fn split_language_code(text: &str) -> Option<(&str, &str)> {
    let rest = text.strip_prefix(">>")?;
    let word_len = rest.bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'_').count();
    if word_len == 0 || !rest[word_len..].starts_with("<<") {
        return None;
    }
    let code_end = 2 + word_len + 2;
    let code = &text[..code_end];
    let after = text[code_end..].trim_start_matches(is_js_whitespace);
    Some((code, after))
}

/// `clean_up_tokenization(text)`.
fn clean_up_tokenization(text: &str) -> String {
    text.replace(" .", ".")
        .replace(" ?", "?")
        .replace(" !", "!")
        .replace(" ,", ",")
        .replace(" ' ", "'")
        .replace(" n't", "n't")
        .replace(" 'm", "'m")
        .replace(" 's", "'s")
        .replace(" 've", "'ve")
        .replace(" 're", "'re")
}

// ---------------------------------------------------------------------------
// Model + generation
// ---------------------------------------------------------------------------

struct GenConfig {
    num_beams: usize,
    max_length: Option<usize>,
    top_k: usize,
    temperature: f64,
    bad_words_ids: Vec<Vec<i64>>,
    eos_token_ids: Vec<i64>,
    decoder_start: Vec<i64>,
    pad_token_id: Option<i64>,
}

pub struct OpusMtRuntime {
    pub tokenizer: MarianTokenizer,
    encoder: OrtModel,
    decoder: OrtModel,
    gen: GenConfig,
    num_decoder_layers: usize,
    num_decoder_heads: i64,
    num_encoder_heads: i64,
    decoder_dim_kv: i64,
    encoder_dim_kv: i64,
}

/// Decoder past for one beam: per layer `[dec.key, dec.value, enc.key, enc.value]`.
struct Past {
    tensors: Vec<(Vec<f32>, Vec<i64>)>,
}

struct Beam {
    output: Vec<i64>,
    done: bool,
    score: f64,
    past: Option<Arc<Past>>,
}

fn json_i64_list(v: Option<&Value>) -> Option<Vec<i64>> {
    match v? {
        Value::Number(n) => Some(vec![n.as_i64()?]),
        Value::Array(a) => a.iter().map(Value::as_i64).collect(),
        _ => None,
    }
}

impl OpusMtRuntime {
    fn load(dir: &Path) -> Result<Self, String> {
        let read = |f: &str| std::fs::read_to_string(dir.join(f)).map_err(|e| e.to_string());
        let read_json = |f: &str| -> Result<Value, String> { serde_json::from_str(&read(f)?).map_err(|e| e.to_string()) };
        let tokenizer = MarianTokenizer::from_files(&read("tokenizer.json")?, &read_json("tokenizer_config.json")?)?;
        let config = read_json("config.json")?;
        // `new GenerationConfig(config)` then `Object.assign(generation_config.json)`.
        let mut merged = config.as_object().cloned().unwrap_or_default();
        if let Ok(Value::Object(g)) = read_json("generation_config.json") {
            for (k, v) in g {
                merged.insert(k, v);
            }
        }
        let num = |k: &str| merged.get(k).and_then(Value::as_f64);
        let gen = GenConfig {
            num_beams: num("num_beams").unwrap_or(1.0) as usize,
            max_length: num("max_length").filter(|v| v.fract() == 0.0).map(|v| v as usize),
            top_k: num("top_k").unwrap_or(50.0) as usize,
            temperature: num("temperature").unwrap_or(1.0),
            bad_words_ids: merged
                .get("bad_words_ids")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(|w| json_i64_list(Some(w))).collect())
                .unwrap_or_default(),
            eos_token_ids: json_i64_list(merged.get("eos_token_id")).unwrap_or_default(),
            decoder_start: json_i64_list(merged.get("decoder_start_token_id"))
                .or_else(|| json_i64_list(merged.get("bos_token_id")))
                .or_else(|| json_i64_list(merged.get("eos_token_id")))
                .unwrap_or_default(),
            pad_token_id: merged.get("pad_token_id").and_then(Value::as_i64),
        };
        let cfg_i = |k: &str| config.get(k).and_then(Value::as_i64);
        let d_model = cfg_i("d_model").ok_or("config.json: missing d_model")?;
        let dec_heads = cfg_i("decoder_attention_heads").ok_or("config.json: missing decoder_attention_heads")?;
        let enc_heads = cfg_i("encoder_attention_heads").ok_or("config.json: missing encoder_attention_heads")?;
        let dec_layers = cfg_i("decoder_layers").ok_or("config.json: missing decoder_layers")?;
        let encoder = OrtModel::open(&dir.join("onnx").join("encoder_model_quantized.onnx"))?;
        let decoder = OrtModel::open(&dir.join("onnx").join("decoder_model_merged_quantized.onnx"))?;
        Ok(OpusMtRuntime {
            tokenizer,
            encoder,
            decoder,
            gen,
            num_decoder_layers: dec_layers as usize,
            num_decoder_heads: dec_heads,
            num_encoder_heads: enc_heads,
            decoder_dim_kv: d_model / dec_heads,
            encoder_dim_kv: d_model / enc_heads,
        })
    }

    fn has_input(model: &OrtModel, name: &str) -> bool {
        model.input_names().iter().any(|n| n == name)
    }

    /// One decoder step for a beam: last-position logits and the new past.
    fn run_beam(
        &self,
        beam: &Beam,
        encoder_hidden: &(Vec<f32>, Vec<i64>),
        attention_mask: &[i64],
    ) -> Result<(Vec<f32>, Arc<Past>), String> {
        let ids: Vec<i64> = match &beam.past {
            Some(_) => vec![*beam.output.last().unwrap()],
            None => beam.output.clone(),
        };
        let ids_shape = [1i64, ids.len() as i64];
        let mask_shape = [1i64, attention_mask.len() as i64];
        let use_cache = [beam.past.is_some()];
        let use_cache_shape = [1i64];
        let empty: Vec<f32> = Vec::new();
        let dec_dims = [1i64, self.num_decoder_heads, 0, self.decoder_dim_kv];
        let enc_dims = [1i64, self.num_encoder_heads, 0, self.encoder_dim_kv];

        let mut names: Vec<String> = Vec::new();
        let mut out_names: Vec<String> = vec!["logits".into()];
        for i in 0..self.num_decoder_layers {
            for kind in ["decoder.key", "decoder.value", "encoder.key", "encoder.value"] {
                names.push(format!("past_key_values.{i}.{kind}"));
                out_names.push(format!("present.{i}.{kind}"));
            }
        }
        let mut inputs: Vec<(&str, OrtInput<'_>, &[i64])> = vec![
            ("input_ids", OrtInput::I64(&ids), &ids_shape),
            ("encoder_hidden_states", OrtInput::F32(&encoder_hidden.0), &encoder_hidden.1),
        ];
        if Self::has_input(&self.decoder, "use_cache_branch") {
            inputs.push(("use_cache_branch", OrtInput::Bool(&use_cache), &use_cache_shape));
        }
        if Self::has_input(&self.decoder, "encoder_attention_mask") {
            inputs.push(("encoder_attention_mask", OrtInput::I64(attention_mask), &mask_shape));
        }
        for (k, name) in names.iter().enumerate() {
            match &beam.past {
                Some(p) => {
                    let t = &p.tensors[k];
                    inputs.push((name.as_str(), OrtInput::F32(&t.0), &t.1));
                }
                None => {
                    let dims: &[i64] = if name.contains(".encoder.") { &enc_dims } else { &dec_dims };
                    inputs.push((name.as_str(), OrtInput::F32(&empty), dims));
                }
            }
        }
        let out_refs: Vec<&str> = out_names.iter().map(String::as_str).collect();
        let mut outs = self.decoder.run_typed(&inputs, &out_refs)?;
        let presents = outs.split_off(1);
        let (logits, dims) = outs.pop().ok_or("decoder returned no logits")?;
        let vocab = *dims.last().ok_or("bad logits dims")? as usize;
        let last = logits[logits.len() - vocab..].to_vec();
        // `getPastKeyValues`: with a past, the encoder entries keep the previous ones.
        let tensors = presents
            .into_iter()
            .enumerate()
            .map(|(k, t)| match &beam.past {
                Some(p) if names[k].contains(".encoder.") => p.tensors[k].clone(),
                _ => t,
            })
            .collect();
        Ok((last, Arc::new(Past { tensors })))
    }

    /// `BeamSearchSampler.sample` → `[tokenId, logProb]` × num_beams.
    fn sample(&self, logits: &[f32]) -> Vec<(i64, f64)> {
        let vocab = logits.len();
        let k = if self.gen.top_k > 0 { self.gen.top_k.min(vocab) } else { vocab };
        let logs: Vec<f64> = if self.gen.temperature > 0.0 {
            logits.iter().map(|&x| f64::from((f64::from(x) / self.gen.temperature) as f32)).collect()
        } else {
            logits.iter().map(|&x| f64::from(x)).collect()
        };
        // getTopItems: stable sort by value descending.
        let mut items: Vec<(usize, f64)> = logs.into_iter().enumerate().collect();
        items.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        items.truncate(k);
        // softmax
        let mut max = items[0].1;
        for it in items.iter().skip(1) {
            if it.1 > max {
                max = it.1;
            }
        }
        let exps: Vec<f64> = items.iter().map(|it| (it.1 - max).exp()).collect();
        let mut sum = 0.0f64;
        for e in &exps {
            sum += e;
        }
        (0..self.gen.num_beams)
            .filter(|&i| i < items.len())
            .map(|i| (items[i].0 as i64, (exps[i] / sum).ln()))
            .collect()
    }

    /// `NoBadWordsLogitsProcessor`.
    fn apply_bad_words(&self, input_ids: &[i64], logits: &mut [f32]) {
        for bad in &self.gen.bad_words_ids {
            let Some(&last) = bad.last() else { continue };
            let mut mark = true;
            let mut i = 1;
            while i < bad.len() && bad.len() < input_ids.len() {
                if bad[bad.len() - i - 1] != input_ids[input_ids.len() - i] {
                    mark = false;
                    break;
                }
                i += 1;
            }
            if mark {
                if let Some(v) = usize::try_from(last).ok().and_then(|i| logits.get_mut(i)) {
                    *v = f32::NEG_INFINITY;
                }
            }
        }
    }

    /// `model.generate(input_ids)` → best beam's token ids.
    fn generate(&self, input_ids: &[i64]) -> Result<Vec<i64>, String> {
        // prepareAttentionMask
        let attention_mask: Vec<i64> = match self.gen.pad_token_id {
            Some(pad) if input_ids.contains(&pad) && !self.gen.eos_token_ids.contains(&pad) => {
                input_ids.iter().map(|&x| i64::from(x != pad)).collect()
            }
            _ => vec![1; input_ids.len()],
        };
        // encoderForward (first runBeam)
        let ids_shape = [1i64, input_ids.len() as i64];
        let mut enc_inputs: Vec<(&str, OrtInput<'_>, &[i64])> = Vec::new();
        for name in self.encoder.input_names() {
            match name.as_str() {
                "input_ids" => enc_inputs.push(("input_ids", OrtInput::I64(input_ids), &ids_shape)),
                "attention_mask" => enc_inputs.push(("attention_mask", OrtInput::I64(&attention_mask), &ids_shape)),
                other => return Err(format!("Unsupported encoder input: {other}")),
            }
        }
        let mut enc = self.encoder.run_typed(&enc_inputs, &["last_hidden_state"])?;
        let encoder_hidden = enc.pop().ok_or("encoder returned no output")?;

        let mut beams = vec![Beam { output: self.gen.decoder_start.clone(), done: false, score: 0.0, past: None }];
        while beams.iter().any(|b| !b.done) {
            let mut newest: Vec<Beam> = Vec::new();
            for mut beam in beams {
                if beam.done {
                    newest.push(beam);
                    continue;
                }
                if let Some(max_len) = self.gen.max_length {
                    if beam.output.len() >= max_len {
                        beam.done = true;
                        newest.push(beam);
                        continue;
                    }
                }
                let (mut logits, past) = self.run_beam(&beam, &encoder_hidden, &attention_mask)?;
                self.apply_bad_words(&beam.output, &mut logits);
                for (token, log_prob) in self.sample(&logits) {
                    let mut output = beam.output.clone();
                    output.push(token);
                    newest.push(Beam {
                        output,
                        done: self.gen.eos_token_ids.contains(&token),
                        score: beam.score + log_prob,
                        past: Some(past.clone()),
                    });
                }
                beam.past = None;
            }
            newest.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
            newest.truncate(self.gen.num_beams);
            beams = newest;
        }
        Ok(beams.into_iter().next().map(|b| b.output).unwrap_or_default())
    }

    /// `translator(text)` → `translation_text`.
    pub fn translate(&self, text: &str) -> Result<String, String> {
        let ids = self.tokenizer.encode(text);
        let out = self.generate(&ids)?;
        Ok(self.tokenizer.decode(&out))
    }
}

// ---------------------------------------------------------------------------
// Runtime cache (`runtimes` / `loadingPromises` / `lastErrors`)
// ---------------------------------------------------------------------------

#[derive(Default)]
struct RtState {
    runtimes: HashMap<&'static str, Arc<OpusMtRuntime>>,
    loading: Vec<&'static str>,
    last_errors: HashMap<&'static str, String>,
}

fn state() -> &'static (Mutex<RtState>, Condvar) {
    static S: OnceLock<(Mutex<RtState>, Condvar)> = OnceLock::new();
    S.get_or_init(|| (Mutex::new(RtState::default()), Condvar::new()))
}

fn static_lang(lang: &str) -> Option<&'static str> {
    OPUS_MT_MODELS.iter().find(|(l, _)| *l == lang).map(|(l, _)| *l)
}

fn model_dir(cache_dir: &Path, model: &str) -> PathBuf {
    let mut p = cache_dir.to_path_buf();
    for part in model.split('/') {
        p.push(part);
    }
    p
}

/// Local (= cache dir) file, else downloaded into it.
fn ensure_model_files(cache_dir: &Path, model: &str) -> Result<PathBuf, String> {
    let dir = model_dir(cache_dir, model);
    for (file, required) in MODEL_FILES {
        let mut dest = dir.clone();
        for part in file.split('/') {
            dest.push(part);
        }
        if dest.is_file() {
            continue;
        }
        match download_hf_file(model, file, &dest) {
            Ok(()) => {}
            Err(e) if required => return Err(e),
            Err(_) => {}
        }
    }
    Ok(dir)
}

/// `hasDownloadedOpusModel(db, lang)`.
pub fn has_downloaded_opus_model(databases_root: &Path, lang: &str) -> bool {
    let Some(model) = opus_model_for(lang) else { return false };
    {
        let st = state().0.lock().unwrap_or_else(|e| e.into_inner());
        if st.runtimes.contains_key(lang) {
            return true;
        }
    }
    let cache_dir = model_cache_dir(databases_root);
    if !cache_dir.exists() {
        return false;
    }
    let token = model.trim_start_matches("Xenova/");
    let mut stack = vec![cache_dir];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let p = entry.path();
            if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                stack.push(p);
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if (name.ends_with(".onnx") || name.ends_with(".json")) && p.to_string_lossy().contains(token) {
                return true;
            }
        }
    }
    false
}

/// `loadOpusMtRuntime(db, lang)`: loaded once per language; a load in flight
/// is awaited; a failure is remembered and retried on the next call.
pub fn load_opus_mt_runtime(databases_root: &Path, lang: &str) -> Result<Arc<OpusMtRuntime>, String> {
    let lang = static_lang(lang).ok_or_else(|| format!("Unsupported opus-mt language: {lang}"))?;
    let model = opus_model_for(lang).unwrap();
    let (lock, cv) = state();
    let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        if let Some(rt) = st.runtimes.get(lang) {
            return Ok(rt.clone());
        }
        if !st.loading.contains(&lang) {
            break;
        }
        st = cv.wait(st).unwrap_or_else(|e| e.into_inner());
    }
    st.loading.push(lang);
    drop(st);
    let cache_dir = model_cache_dir(databases_root);
    let result = std::fs::create_dir_all(&cache_dir)
        .map_err(|e| e.to_string())
        .and_then(|_| ensure_model_files(&cache_dir, model))
        .and_then(|dir| OpusMtRuntime::load(&dir))
        .map(Arc::new);
    let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
    st.loading.retain(|l| *l != lang);
    let out = match result {
        Ok(rt) => {
            st.runtimes.insert(lang, rt.clone());
            st.last_errors.remove(lang);
            Ok(rt)
        }
        Err(e) => {
            st.last_errors.insert(lang, e.clone());
            Err(e)
        }
    };
    cv.notify_all();
    out
}

/// `translateWithOpusMt(db, lang, text)` → `(text, model)`.
pub fn translate_with_opus_mt(databases_root: &Path, lang: &str, text: &str) -> Result<(String, &'static str), String> {
    let model = opus_model_for(lang).ok_or_else(|| format!("Unsupported opus-mt language: {lang}"))?;
    let rt = load_opus_mt_runtime(databases_root, lang)?;
    let translated = js_trim(&rt.translate(text)?).to_string();
    Ok((if translated.is_empty() { text.to_string() } else { translated }, model))
}

/// `prefetchOpusMtModel(db, lang)`: best-effort background load.
pub fn prefetch_opus_mt_model(databases_root: &Path, lang: &str) {
    let Some(lang) = static_lang(lang) else { return };
    {
        let st = state().0.lock().unwrap_or_else(|e| e.into_inner());
        if st.runtimes.contains_key(lang) || st.loading.contains(&lang) {
            return;
        }
    }
    let root = databases_root.to_path_buf();
    std::thread::spawn(move || {
        let _ = load_opus_mt_runtime(&root, lang);
    });
}

/// `getOpusMtLastError(lang)`.
#[allow(dead_code)]
pub fn get_opus_mt_last_error(lang: &str) -> Option<String> {
    let st = state().0.lock().unwrap_or_else(|e| e.into_inner());
    st.last_errors.get(lang).cloned()
}

/// Tokenizer only (harness / diagnostics): `tokenizer(text).input_ids`.
#[allow(dead_code)]
pub fn tokenize_with_opus_mt(databases_root: &Path, lang: &str, text: &str) -> Result<Vec<i64>, String> {
    Ok(load_opus_mt_runtime(databases_root, lang)?.tokenizer.encode(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parity vs transformers.js: `MC_OPUS_FIX` = JSON
    /// `{dir, tok:[{text, ids, dec}], tr:[{text, out}]}` from
    /// `tokenizer(text, {padding, truncation}).input_ids`,
    /// `tokenizer.decode(ids, {skip_special_tokens})` and `translator(text)`.
    #[test]
    #[ignore]
    fn matches_transformers_js_fixture() {
        let fix = std::env::var("MC_OPUS_FIX").expect("MC_OPUS_FIX");
        let fix: Value = serde_json::from_str(&std::fs::read_to_string(fix).unwrap()).unwrap();
        let dir = Path::new(fix["dir"].as_str().unwrap());
        let mut bad = 0;
        let mut total = 0;
        let tok_only = std::env::var("MC_OPUS_TOK_ONLY").is_ok();
        let tok = if tok_only {
            let cfg: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("tokenizer_config.json")).unwrap()).unwrap();
            Some(MarianTokenizer::from_files(&std::fs::read_to_string(dir.join("tokenizer.json")).unwrap(), &cfg).unwrap())
        } else {
            None
        };
        let rt = if tok_only { None } else { Some(OpusMtRuntime::load(dir).unwrap()) };
        let t = tok.as_ref().unwrap_or_else(|| &rt.as_ref().unwrap().tokenizer);
        for c in fix["tok"].as_array().unwrap() {
            total += 1;
            let text = c["text"].as_str().unwrap();
            let want: Vec<i64> = c["ids"].as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect();
            let got = t.encode(text);
            let dec = t.decode(&want);
            if got != want || dec != c["dec"].as_str().unwrap() {
                bad += 1;
                eprintln!("TOK MISMATCH {text:?}\n  want {want:?}\n  got  {got:?}\n  dec want {:?} got {dec:?}", c["dec"]);
            }
        }
        if let Some(rt) = &rt {
            for c in fix["tr"].as_array().unwrap() {
                total += 1;
                let text = c["text"].as_str().unwrap();
                let got = js_trim(&rt.translate(text).unwrap()).to_string();
                if got != c["out"].as_str().unwrap() {
                    bad += 1;
                    eprintln!("TR MISMATCH {text:?}\n  want {:?}\n  got  {got:?}", c["out"]);
                }
            }
        }
        eprintln!("{} / {total} cases match", total - bad);
        assert_eq!(bad, 0);
    }
}

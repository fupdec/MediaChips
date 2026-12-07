//! Port of `api/services/embeddingModel.ts`: the path-parser text embedder
//! (`Xenova/all-MiniLM-L6-v2`, quantized ONNX) as transformers.js 2.17.2 runs
//! it through `pipeline('feature-extraction')` with
//! `{ pooling: 'mean', normalize: true }`.
//!
//! - Tokenizer: `BertNormalizer` (clean text, CJK padding by UTF-16 unit,
//!   lowercase + NFD accent strip) → `BertPreTokenizer` → `WordPiece` →
//!   `TemplateProcessing` `[CLS] $A [SEP]`, truncated to `model_max_length`.
//! - Model: one onnxruntime session (shared `OrtModel`), `last_hidden_state`.
//! - Pooling: `mean_pooling` (f64 sums stored into f32) then `normalize_(2, -1)`
//!   (f32 norm accumulator, as `Tensor.norm` on a Float32Array).
//! - Process-wide singleton with `loadingPromise` / `lastError` and the 500
//!   entry LRU text cache.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, LazyLock, Mutex, OnceLock};

use regex::Regex;
use serde_json::{json, Value};
use unicode_normalization::UnicodeNormalization;

use crate::services::clip_runtime::{download_hf_file, is_js_whitespace, js_trim, OrtInput, OrtModel};

pub const DEFAULT_MODEL: &str = "Xenova/all-MiniLM-L6-v2";
const MODEL_FILES: [&str; 4] = ["tokenizer.json", "tokenizer_config.json", "config.json", "onnx/model_quantized.onnx"];
const MAX_TEXT_EMBEDDING_CACHE_ENTRIES: usize = 500;

// ---------------------------------------------------------------------------
// Paths
// ---------------------------------------------------------------------------

/// `resolveProcessResourcesPath()`: `MEDIA_CHIPS_RESOURCES_PATH` (trimmed), or
/// the packaged app's resources dir (`MC_RESOURCES_PATH` in the Rust host).
pub(crate) fn resources_path() -> Option<PathBuf> {
    for key in ["MEDIA_CHIPS_RESOURCES_PATH", "MC_RESOURCES_PATH"] {
        if let Ok(v) = std::env::var(key) {
            let t = v.trim();
            if !t.is_empty() {
                return Some(PathBuf::from(t));
            }
        }
    }
    None
}

/// `getModelsRoot(db)` = `getModelCacheDir(db)`: bundled `<resources>/models`
/// when it exists, else `<path_databases>/models`.
pub fn model_cache_dir(databases_root: &Path) -> PathBuf {
    if let Some(res) = resources_path() {
        let bundled = res.join("models");
        if bundled.exists() {
            return bundled;
        }
    }
    databases_root.join("models")
}

/// `hasDownloadedModel(db)`: any `.onnx` / `.json` / `.txt` file under the dir.
pub fn has_downloaded_model(cache_dir: &Path) -> bool {
    if !cache_dir.exists() {
        return false;
    }
    let mut stack = vec![cache_dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                stack.push(entry.path());
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name.ends_with(".onnx") || name.ends_with(".json") || name.ends_with(".txt") {
                return true;
            }
        }
    }
    false
}

fn model_file_path(dir: &Path, file: &str) -> PathBuf {
    let mut p = dir.to_path_buf();
    for part in DEFAULT_MODEL.split('/').chain(file.split('/')) {
        p.push(part);
    }
    p
}

/// transformers.js with `localModelPath = cacheDir = <models>`: the local file,
/// else downloaded from the Hub into the same place.
fn resolve_model_file(cache_dir: &Path, file: &str) -> Result<PathBuf, String> {
    let p = model_file_path(cache_dir, file);
    if p.is_file() {
        return Ok(p);
    }
    download_hf_file(DEFAULT_MODEL, file, &p)?;
    Ok(p)
}

// ---------------------------------------------------------------------------
// Tokenizer (BertTokenizer as transformers.js runs it)
// ---------------------------------------------------------------------------

pub struct BertTokenizer {
    vocab: HashMap<String, i64>,
    added_tokens: Vec<String>,
    added_tokens_regex: Option<Regex>,
    unk_token: String,
    unk_id: i64,
    cls_id: i64,
    sep_id: i64,
    prefix: String,
    max_chars: usize,
    model_max_length: usize,
    lowercase: bool,
    strip_accents: Option<bool>,
    clean_text: bool,
    handle_chinese_chars: bool,
}

static CONTROL_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:\p{Cc}|\p{Cf}|\p{Co})$").unwrap());
const PUNCT: &str = r"\p{P}\x{21}-\x{2F}\x{3A}-\x{40}\x{5B}-\x{60}\x{7B}-\x{7E}";
const JS_WS_CLASS: &str =
    r"\t\n\x{0b}\x{0c}\r \x{a0}\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}\x{feff}";
static PRE_TOKENIZE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("[^{JS_WS_CLASS}{PUNCT}]+|[{PUNCT}]")).unwrap());

impl BertTokenizer {
    pub fn from_json(tokenizer: &Value, config: &Value) -> Result<Self, String> {
        let model = &tokenizer["model"];
        let vocab_obj = model["vocab"].as_object().ok_or("tokenizer.json: missing model.vocab")?;
        let mut vocab = HashMap::with_capacity(vocab_obj.len());
        for (k, v) in vocab_obj {
            vocab.insert(k.clone(), v.as_i64().unwrap_or(0));
        }
        let unk_token = model["unk_token"].as_str().unwrap_or("[UNK]").to_string();
        let unk_id = *vocab.get(&unk_token).unwrap_or(&100);
        let special = |name: &str, fallback: i64| -> i64 {
            tokenizer["post_processor"]["special_tokens"][name]["ids"][0]
                .as_i64()
                .or_else(|| vocab.get(name).copied())
                .unwrap_or(fallback)
        };
        let cls_id = special("[CLS]", 101);
        let sep_id = special("[SEP]", 102);
        // `added_tokens_regex`: `${lstrip?'\s*':''}(${escapeRegExp(content)})${rstrip?'\s*':''}` joined by `|`.
        let mut added_tokens = Vec::new();
        let mut alts = Vec::new();
        for t in tokenizer["added_tokens"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
            let Some(content) = t["content"].as_str() else { continue };
            let ws = |on: bool| if on { format!("[{JS_WS_CLASS}]*") } else { String::new() };
            alts.push(format!(
                "{}({}){}",
                ws(t["lstrip"].as_bool().unwrap_or(false)),
                regex::escape(content),
                ws(t["rstrip"].as_bool().unwrap_or(false))
            ));
            added_tokens.push(content.to_string());
        }
        let added_tokens_regex = if alts.is_empty() {
            None
        } else {
            Some(Regex::new(&alts.join("|")).map_err(|e| e.to_string())?)
        };
        let norm = &tokenizer["normalizer"];
        Ok(BertTokenizer {
            added_tokens,
            added_tokens_regex,
            unk_token,
            unk_id,
            cls_id,
            sep_id,
            prefix: model["continuing_subword_prefix"].as_str().unwrap_or("##").to_string(),
            max_chars: model["max_input_chars_per_word"].as_u64().unwrap_or(100) as usize,
            model_max_length: config["model_max_length"].as_u64().unwrap_or(512) as usize,
            lowercase: norm["lowercase"].as_bool().unwrap_or(false),
            strip_accents: norm["strip_accents"].as_bool(),
            clean_text: norm["clean_text"].as_bool().unwrap_or(false),
            handle_chinese_chars: norm["handle_chinese_chars"].as_bool().unwrap_or(false),
            vocab,
        })
    }

    fn is_control(c: char) -> bool {
        if matches!(c, '\t' | '\n' | '\r') {
            return false;
        }
        let mut buf = [0u8; 4];
        CONTROL_RE.is_match(c.encode_utf8(&mut buf))
    }

    /// `BertNormalizer.normalize(text)`.
    pub fn normalize(&self, text: &str) -> String {
        let mut text = text.to_string();
        if self.clean_text {
            let mut out = String::with_capacity(text.len());
            for c in text.chars() {
                if c == '\0' || c == '\u{FFFD}' || Self::is_control(c) {
                    continue;
                }
                out.push(if is_js_whitespace(c) { ' ' } else { c });
            }
            text = out;
        }
        if self.handle_chinese_chars {
            // Iterates UTF-16 code units: astral ideographs never match.
            let mut out = String::with_capacity(text.len());
            for c in text.chars() {
                let cp = c as u32;
                let cjk = (0x4E00..=0x9FFF).contains(&cp) || (0x3400..=0x4DBF).contains(&cp) || (0xF900..=0xFAFF).contains(&cp);
                if cjk {
                    out.push(' ');
                    out.push(c);
                    out.push(' ');
                } else {
                    out.push(c);
                }
            }
            text = out;
        }
        let strip = |t: String| -> String { t.nfd().filter(|c| !('\u{0300}'..='\u{036F}').contains(c)).collect() };
        if self.lowercase {
            text = text.to_lowercase();
            if self.strip_accents != Some(false) {
                text = strip(text);
            }
        } else if self.strip_accents == Some(true) {
            text = strip(text);
        }
        text
    }

    /// `BertPreTokenizer.pre_tokenize_text`.
    pub fn pre_tokenize(text: &str) -> Vec<String> {
        PRE_TOKENIZE_RE.find_iter(js_trim(text)).map(|m| m.as_str().to_string()).collect()
    }

    /// `WordPieceTokenizer.encode(tokens)`.
    fn word_piece(&self, tokens: &[String]) -> Vec<String> {
        let mut out = Vec::new();
        for token in tokens {
            let chars: Vec<char> = token.chars().collect();
            if chars.len() > self.max_chars {
                out.push(self.unk_token.clone());
                continue;
            }
            let mut unknown = false;
            let mut start = 0usize;
            let mut sub = Vec::new();
            while start < chars.len() {
                let mut end = chars.len();
                let mut current: Option<String> = None;
                while start < end {
                    let mut s: String = chars[start..end].iter().collect();
                    if start > 0 {
                        s = format!("{}{}", self.prefix, s);
                    }
                    if self.vocab.contains_key(&s) {
                        current = Some(s);
                        break;
                    }
                    end -= 1;
                }
                match current {
                    Some(s) => {
                        sub.push(s);
                        start = end;
                    }
                    None => {
                        unknown = true;
                        break;
                    }
                }
            }
            if unknown {
                out.push(self.unk_token.clone());
            } else {
                out.extend(sub);
            }
        }
        out
    }

    /// `tokenizer(text, { padding: true, truncation: true })` for one text:
    /// `input_ids` (attention mask is all ones, token types all zero).
    pub fn encode(&self, text: &str) -> Vec<i64> {
        // `text.split(added_tokens_regex).filter(x => x)`: gaps + captured groups.
        let mut sections: Vec<&str> = Vec::new();
        match &self.added_tokens_regex {
            None => sections.push(text),
            Some(re) => {
                let mut last = 0;
                for caps in re.captures_iter(text) {
                    let m = caps.get(0).unwrap();
                    sections.push(&text[last..m.start()]);
                    for g in caps.iter().skip(1).flatten() {
                        sections.push(g.as_str());
                    }
                    last = m.end();
                }
                sections.push(&text[last..]);
            }
        }
        let mut tokens = Vec::new();
        for x in sections.into_iter().filter(|x| !x.is_empty()) {
            if self.added_tokens.iter().any(|t| t == x) {
                tokens.push(x.to_string());
                continue;
            }
            let normalized = self.normalize(x);
            if normalized.is_empty() {
                continue;
            }
            tokens.extend(self.word_piece(&Self::pre_tokenize(&normalized)));
        }
        let mut ids = Vec::with_capacity(tokens.len() + 2);
        ids.push(self.cls_id);
        for t in &tokens {
            ids.push(*self.vocab.get(t).unwrap_or(&self.unk_id));
        }
        ids.push(self.sep_id);
        ids.truncate(self.model_max_length.max(1));
        ids
    }
}

// ---------------------------------------------------------------------------
// Extractor
// ---------------------------------------------------------------------------

pub struct Extractor {
    tokenizer: BertTokenizer,
    model: OrtModel,
}

impl Extractor {
    fn open(cache_dir: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(cache_dir).map_err(|e| e.to_string())?;
        let mut paths = Vec::new();
        for f in MODEL_FILES {
            paths.push(resolve_model_file(cache_dir, f)?);
        }
        let read_json = |p: &Path| -> Result<Value, String> {
            let text = std::fs::read_to_string(p).map_err(|e| e.to_string())?;
            serde_json::from_str(&text).map_err(|e| e.to_string())
        };
        let tokenizer = BertTokenizer::from_json(&read_json(&paths[0])?, &read_json(&paths[1])?)?;
        let model = OrtModel::open(&paths[3])?;
        Ok(Extractor { tokenizer, model })
    }

    /// `model(text, { pooling: 'mean', normalize: true })` → `output.data`.
    pub fn embed(&self, text: &str) -> Result<Vec<f32>, String> {
        let ids = self.tokenizer.encode(text);
        let n = ids.len();
        let mask = vec![1i64; n];
        let types = vec![0i64; n];
        let shape = [1i64, n as i64];
        let mut inputs: Vec<(&str, OrtInput<'_>, &[i64])> = Vec::new();
        for name in self.model.input_names() {
            match name.as_str() {
                "input_ids" => inputs.push(("input_ids", OrtInput::I64(&ids), &shape)),
                "attention_mask" => inputs.push(("attention_mask", OrtInput::I64(&mask), &shape)),
                "token_type_ids" => inputs.push(("token_type_ids", OrtInput::I64(&types), &shape)),
                _ => {}
            }
        }
        let out_name = if self.model.output_names().iter().any(|o| o == "last_hidden_state") {
            "last_hidden_state".to_string()
        } else {
            self.model.output_names().first().cloned().ok_or("model has no outputs")?
        };
        let mut outs = self.model.run_typed(&inputs, &[out_name.as_str()])?;
        let (data, dims) = outs.pop().ok_or("missing model output")?;
        if dims.len() != 3 {
            return Err(format!("unexpected output dims {dims:?}"));
        }
        let (seq, dim) = (dims[1] as usize, dims[2] as usize);
        Ok(mean_pool_normalize(&data, seq, dim))
    }
}

/// `mean_pooling` (all-ones mask) then `normalize_(2, -1)`, with the f32 / f64
/// rounding points of transformers.js.
pub fn mean_pool_normalize(data: &[f32], seq: usize, dim: usize) -> Vec<f32> {
    let mut pooled = vec![0f32; dim];
    for (k, slot) in pooled.iter_mut().enumerate() {
        let mut sum = 0f64;
        let mut count = 0f64;
        for j in 0..seq {
            count += 1.0;
            sum += data[k + j * dim] as f64;
        }
        *slot = (sum / count) as f32;
    }
    let mut acc = 0f32;
    for &v in &pooled {
        let v = v as f64;
        acc = (acc as f64 + v * v) as f32;
    }
    let norm = (acc as f64).sqrt() as f32;
    pooled.iter().map(|&v| (v as f64 / norm as f64) as f32).collect()
}

// ---------------------------------------------------------------------------
// Singleton (`extractor` / `loadingPromise` / `lastError`) + text cache
// ---------------------------------------------------------------------------

#[derive(Default)]
struct State {
    extractor: Option<Arc<Extractor>>,
    loading: bool,
    last_error: Option<String>,
}

fn state() -> &'static (Mutex<State>, Condvar) {
    static S: OnceLock<(Mutex<State>, Condvar)> = OnceLock::new();
    S.get_or_init(|| (Mutex::new(State::default()), Condvar::new()))
}

/// `loadModel(db)`.
pub fn load_model(databases_root: &Path) -> Result<Arc<Extractor>, String> {
    let (lock, cv) = state();
    let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        if let Some(e) = &st.extractor {
            return Ok(e.clone());
        }
        if !st.loading {
            break;
        }
        st = cv.wait(st).unwrap_or_else(|e| e.into_inner());
    }
    st.loading = true;
    drop(st);
    let result = Extractor::open(&model_cache_dir(databases_root)).map(Arc::new);
    let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
    st.loading = false;
    let out = match result {
        Ok(e) => {
            st.extractor = Some(e.clone());
            st.last_error = None;
            Ok(e)
        }
        Err(e) => {
            st.last_error = Some(e.clone());
            Err(e)
        }
    };
    cv.notify_all();
    out
}

/// Insertion-ordered LRU (`Map` delete + set; oldest key evicted past 500).
#[derive(Default)]
struct TextCache {
    map: HashMap<String, (u64, Arc<Vec<f32>>)>,
    order: std::collections::BTreeMap<u64, String>,
    seq: u64,
}

impl TextCache {
    fn touch(&mut self, key: &str, value: Arc<Vec<f32>>) {
        if let Some((old, _)) = self.map.remove(key) {
            self.order.remove(&old);
        }
        self.seq += 1;
        self.order.insert(self.seq, key.to_string());
        self.map.insert(key.to_string(), (self.seq, value));
        if self.map.len() <= MAX_TEXT_EMBEDDING_CACHE_ENTRIES {
            return;
        }
        if let Some((&k, _)) = self.order.iter().next() {
            if let Some(name) = self.order.remove(&k) {
                self.map.remove(&name);
            }
        }
    }
}

fn text_cache() -> &'static Mutex<TextCache> {
    static C: OnceLock<Mutex<TextCache>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(TextCache::default()))
}

/// `embedText(db, text)`: `String(text || '').trim().toLowerCase()`, cached.
pub fn embed_text(databases_root: &Path, text: &str) -> Result<Vec<f32>, String> {
    let normalized = js_trim(text).to_lowercase();
    {
        let mut cache = text_cache().lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, v)) = cache.map.get(&normalized) {
            let v = v.clone();
            cache.touch(&normalized, v.clone());
            return Ok((*v).clone());
        }
    }
    let model = load_model(databases_root)?;
    let embedding = model.embed(&normalized)?;
    text_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .touch(&normalized, Arc::new(embedding.clone()));
    Ok(embedding)
}

/// `getStatus(db, useML)` → `{ status, model[, path][, message] }`.
pub fn get_status(databases_root: &Path, use_ml: bool) -> Value {
    if !use_ml {
        return json!({ "status": "disabled", "model": DEFAULT_MODEL });
    }
    let cache = model_cache_dir(databases_root);
    let path = cache.to_string_lossy().into_owned();
    let st = state().0.lock().unwrap_or_else(|e| e.into_inner());
    if st.extractor.is_some() {
        return json!({ "status": "loaded", "model": DEFAULT_MODEL, "path": path });
    }
    if st.loading {
        return json!({ "status": "downloading", "model": DEFAULT_MODEL, "path": path });
    }
    if let Some(msg) = &st.last_error {
        return json!({ "status": "error", "model": DEFAULT_MODEL, "path": path, "message": msg });
    }
    drop(st);
    let status = if has_downloaded_model(&cache) { "downloaded" } else { "not_downloaded" };
    json!({ "status": status, "model": DEFAULT_MODEL, "path": path })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parity vs transformers.js: `MC_EMBED_FIX` = JSON
    /// `{dir, cases:[{text, ids, emb}]}` from `extractor.tokenizer(text).input_ids`
    /// and `extractor(text, {pooling:'mean', normalize:true}).data`.
    #[test]
    #[ignore]
    fn matches_transformers_js_fixture() {
        let fix = std::env::var("MC_EMBED_FIX").expect("MC_EMBED_FIX");
        let fix: Value = serde_json::from_str(&std::fs::read_to_string(fix).unwrap()).unwrap();
        let ex = Extractor::open(Path::new(fix["dir"].as_str().unwrap())).unwrap();
        let (mut bad, mut total, mut exact, mut max_diff) = (0, 0, 0, 0f64);
        for c in fix["cases"].as_array().unwrap() {
            total += 1;
            let text = c["text"].as_str().unwrap();
            let want: Vec<i64> = c["ids"].as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect();
            let got = ex.tokenizer.encode(text);
            if got != want {
                bad += 1;
                eprintln!("TOK MISMATCH {text:?}\n  want {want:?}\n  got  {got:?}");
                continue;
            }
            let Some(emb) = c["emb"].as_array() else { continue };
            let mine = ex.embed(text).unwrap();
            let mut d = 0f64;
            for (a, b) in mine.iter().zip(emb) {
                // serde_json's default float parse is not correctly rounded: snap to f32.
                d = d.max((*a as f64 - b.as_f64().unwrap() as f32 as f64).abs());
            }
            if d == 0.0 {
                exact += 1;
            }
            max_diff = max_diff.max(d);
            if d > 1e-4 || mine.len() != emb.len() {
                bad += 1;
                eprintln!("EMB MISMATCH {text:?} maxdiff {d}");
            }
        }
        eprintln!("{} / {total} cases match ({exact} embeddings bit-exact, max diff {max_diff:e})", total - bad);
        assert_eq!(bad, 0);
    }
}

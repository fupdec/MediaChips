//! `api/services/videoClipTagger.ts` + `videoClipTagDictionary.ts` — CLIP
//! zero-shot frame labels (`Xenova/clip-vit-base-patch32`, quantized), used for
//! the `clipModelStatus` / `downloadClipModel` routes and for CLIP-grounded auto
//! chapter titles (`labelFramesAtTimestamps`).
//!
//! The zero-shot classifier is a faithful port of transformers.js 2.17.2
//! `ZeroShotImageClassificationPipeline` on the combined `CLIPModel`
//! (`onnx/model_quantized.onnx`):
//! - texts = `"This is a photo of {}".replace('{}', label)`;
//! - `tokenizer(texts, {padding: true, truncation: true})` → ids padded to the
//!   longest text with `pad_token` (`<|endoftext|>`), attention mask 0 on pads;
//! - `processor(image)` = the CLIP image preprocessing already ported in
//!   `clip_preprocess` (`RawImage.read` + resize/crop/normalize);
//! - `logits_per_image[0]` → `softmax` with the Float32Array rounding points
//!   (`exp` stored as f32, f64 sum, quotient stored as f32);
//! - rows `{score, label}` sorted by score descending (stable).
//!
//! The dictionary (`video_clip_tag_dictionary.json`) is generated verbatim
//! from `videoClipTagDictionary.ts` (`tags` array: key / labels / prompts).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use serde_json::{json, Map, Value};

use crate::services::clip_preprocess::{self, ClipPreprocessConfig};
use crate::services::clip_runtime::{download_hf_file, js_trim, model_cache_dir, OrtInput, OrtModel};
use crate::services::clip_tokenizer::ClipTokenizer;
use crate::services::chip_recipe_catalog::project_root;
use crate::services::embedding_model::resources_path;
use crate::services::face_detect::format_timestamp;
use crate::services::ffmpeg;

pub const CLIP_MODEL: &str = "Xenova/clip-vit-base-patch32";
/// Approximate download size for progress / confirm copy.
pub const CLIP_MODEL_SIZE_MB: u64 = 150;

/// Files `pipeline('zero-shot-image-classification', CLIP_MODEL, {quantized})`
/// loads (tokenizer, config, processor, combined model).
const MODEL_FILES: [&str; 5] = [
    "tokenizer.json",
    "tokenizer_config.json",
    "config.json",
    "preprocessor_config.json",
    "onnx/model_quantized.onnx",
];

const HYPOTHESIS_TEMPLATE: &str = "This is a photo of {}";

// ---------------------------------------------------------------------------
// Dictionary (`videoClipTagDictionary.ts`)
// ---------------------------------------------------------------------------

pub struct ClipTag {
    pub key: String,
    pub labels: HashMap<String, String>,
    pub prompts: Vec<String>,
}

pub fn tags() -> &'static [ClipTag] {
    static TAGS: OnceLock<Vec<ClipTag>> = OnceLock::new();
    TAGS.get_or_init(|| {
        let raw: Value = serde_json::from_str(include_str!("video_clip_tag_dictionary.json"))
            .expect("video_clip_tag_dictionary.json");
        raw.as_array()
            .map(|a| {
                a.iter()
                    .map(|t| ClipTag {
                        key: t["key"].as_str().unwrap_or("").to_string(),
                        labels: t["labels"]
                            .as_object()
                            .map(|m| {
                                m.iter()
                                    .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string()))
                                    .collect()
                            })
                            .unwrap_or_default(),
                        prompts: t["prompts"]
                            .as_array()
                            .map(|p| p.iter().map(|s| s.as_str().unwrap_or("").to_string()).collect())
                            .unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// `getLocalizedLabel(tag, locale)` = `labels[locale] || labels.en || key`.
pub fn get_localized_label(tag: &ClipTag, locale: &str) -> String {
    for k in [locale, "en"] {
        if let Some(l) = tag.labels.get(k) {
            if !l.is_empty() {
                return l.clone();
            }
        }
    }
    tag.key.clone()
}

/// `getPromptEntries()` → `[(key, prompt)]` in dictionary order.
pub fn get_prompt_entries() -> Vec<(String, String)> {
    tags()
        .iter()
        .flat_map(|t| t.prompts.iter().map(move |p| (t.key.clone(), p.clone())))
        .collect()
}

// ---------------------------------------------------------------------------
// Directories
// ---------------------------------------------------------------------------

/// `getBundledModelsDir()`: `<resources>/models`, else the project `models/`.
fn bundled_models_dir() -> Option<PathBuf> {
    if let Some(res) = resources_path() {
        let p = res.join("models");
        if p.exists() {
            return Some(p);
        }
    }
    let p = project_root()?.join("models");
    p.exists().then_some(p)
}

fn model_file_path(dir: &Path, file: &str) -> PathBuf {
    let mut p = dir.to_path_buf();
    for part in CLIP_MODEL.split('/').chain(file.split('/')) {
        p.push(part);
    }
    p
}

/// `hasDownloadedModel(db)`: any `.onnx` / `.json` / `.txt` file under the
/// writable cache whose full path contains `clip-vit-base-patch32`.
pub fn has_downloaded_model(databases_root: &Path) -> bool {
    crate::services::clip_runtime::has_downloaded_clip_model(&model_cache_dir(databases_root))
}

/// transformers.js file resolution: `localModelPath` (bundled or cache), then
/// the cache, then a remote fetch cached under `<cacheDir>/<model>/<file>`.
/// Returns the path and the bytes downloaded (0 when already present).
fn resolve_model_file(local_dir: &Path, cache_dir: &Path, file: &str) -> Result<(PathBuf, u64), String> {
    let local = model_file_path(local_dir, file);
    if local.is_file() {
        return Ok((local, 0));
    }
    let cached = model_file_path(cache_dir, file);
    if cached.is_file() {
        return Ok((cached, 0));
    }
    download_hf_file(CLIP_MODEL, file, &cached)?;
    let size = std::fs::metadata(&cached).map(|m| m.len()).unwrap_or(0);
    Ok((cached, size))
}

// ---------------------------------------------------------------------------
// Classifier
// ---------------------------------------------------------------------------

pub struct Classifier {
    tokenizer: ClipTokenizer,
    pad_id: i64,
    preprocess: ClipPreprocessConfig,
    model: OrtModel,
}

/// `getToken('pad_token', 'eos_token')` of `tokenizer_config.json` (a string or
/// an AddedToken object `{content}`).
fn config_token(cfg: &Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        match &cfg[*k] {
            Value::String(s) => return Some(s.clone()),
            Value::Object(o) => {
                if let Some(s) = o.get("content").and_then(Value::as_str) {
                    return Some(s.to_string());
                }
            }
            _ => {}
        }
    }
    None
}

fn token_id_of(tok: &Value, token: &str) -> Option<i64> {
    if let Some(added) = tok["added_tokens"].as_array() {
        for t in added {
            if t["content"].as_str() == Some(token) {
                return t["id"].as_i64();
            }
        }
    }
    tok["model"]["vocab"][token].as_i64()
}

/// `softmax(Float32Array)` of transformers.js `utils/maths.js`.
pub fn softmax_f32(arr: &[f32]) -> Vec<f32> {
    if arr.is_empty() {
        return Vec::new();
    }
    let mut max = arr[0];
    for &v in &arr[1..] {
        if v > max {
            max = v;
        }
    }
    let exps: Vec<f32> = arr.iter().map(|&x| ((x as f64) - (max as f64)).exp() as f32).collect();
    let sum: f64 = exps.iter().fold(0f64, |acc, &v| acc + v as f64);
    exps.iter().map(|&x| ((x as f64) / sum) as f32).collect()
}

impl Classifier {
    fn open(cache_dir: &Path, on_downloaded: &mut dyn FnMut(u64)) -> Result<Self, String> {
        std::fs::create_dir_all(cache_dir).map_err(|e| e.to_string())?;
        let local_dir = bundled_models_dir().unwrap_or_else(|| cache_dir.to_path_buf());
        let mut paths = Vec::new();
        for f in MODEL_FILES {
            let (p, bytes) = resolve_model_file(&local_dir, cache_dir, f)?;
            if bytes > 0 {
                on_downloaded(bytes);
            }
            paths.push(p);
        }
        let read_json = |p: &Path| -> Result<Value, String> {
            let text = std::fs::read_to_string(p).map_err(|e| e.to_string())?;
            serde_json::from_str(&text).map_err(|e| e.to_string())
        };
        let tok = read_json(&paths[0])?;
        let cfg = read_json(&paths[1])?;
        let tokenizer = ClipTokenizer::from_json(&tok, &cfg)?;
        let pad_id = config_token(&cfg, &["pad_token", "eos_token"])
            .and_then(|t| token_id_of(&tok, &t))
            .unwrap_or(0);
        let preprocess = ClipPreprocessConfig::from_json(&read_json(&paths[3])?);
        let model = OrtModel::open(&paths[4])?;
        Ok(Self { tokenizer, pad_id, preprocess, model })
    }

    /// Padded `input_ids` + `attention_mask` (`[n, maxLen]`) for `texts`.
    pub fn tokenize_padded(&self, texts: &[String]) -> (Vec<i64>, Vec<i64>, usize) {
        let encoded: Vec<Vec<i64>> = texts.iter().map(|t| self.tokenizer.encode(t)).collect();
        let max_len = encoded.iter().map(Vec::len).max().unwrap_or(0);
        let mut ids = Vec::with_capacity(encoded.len() * max_len);
        let mut mask = Vec::with_capacity(encoded.len() * max_len);
        for e in &encoded {
            ids.extend_from_slice(e);
            mask.extend(std::iter::repeat(1i64).take(e.len()));
            ids.extend(std::iter::repeat(self.pad_id).take(max_len - e.len()));
            mask.extend(std::iter::repeat(0i64).take(max_len - e.len()));
        }
        (ids, mask, max_len)
    }

    /// `classifier(imagePath, candidateLabels)` → `[(score, label)]`, sorted by
    /// score descending (stable).
    pub fn classify(&self, image_path: &Path, labels: &[String]) -> Result<Vec<(f32, String)>, String> {
        if labels.is_empty() {
            return Ok(Vec::new());
        }
        let texts: Vec<String> = labels.iter().map(|l| HYPOTHESIS_TEMPLATE.replacen("{}", l, 1)).collect();
        let (ids, mask, max_len) = self.tokenize_padded(&texts);
        let text_shape = [labels.len() as i64, max_len as i64];
        let img = clip_preprocess::read_raw_image(image_path)?;
        let (pixels, pixel_shape) = clip_preprocess::preprocess(&img, &self.preprocess);
        let mut inputs: Vec<(&str, OrtInput<'_>, &[i64])> = Vec::new();
        for name in self.model.input_names() {
            match name.as_str() {
                "input_ids" => inputs.push(("input_ids", OrtInput::I64(&ids), &text_shape)),
                "attention_mask" => inputs.push(("attention_mask", OrtInput::I64(&mask), &text_shape)),
                "pixel_values" => inputs.push(("pixel_values", OrtInput::F32(&pixels), &pixel_shape)),
                _ => {}
            }
        }
        let mut outs = self.model.run_typed(&inputs, &["logits_per_image"])?;
        let (data, _dims) = outs.pop().ok_or("missing logits_per_image")?;
        let row = &data[..labels.len().min(data.len())];
        let probs = softmax_f32(row);
        let mut result: Vec<(f32, String)> =
            probs.into_iter().zip(labels.iter().cloned()).collect();
        result.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        Ok(result)
    }
}

// ---------------------------------------------------------------------------
// Singleton (`classifier` / `loadingPromise` / `lastError`)
// ---------------------------------------------------------------------------

#[derive(Default)]
struct State {
    classifier: Option<Arc<Classifier>>,
    loading: bool,
    last_error: Option<String>,
}

fn state() -> &'static (Mutex<State>, Condvar) {
    static S: OnceLock<(Mutex<State>, Condvar)> = OnceLock::new();
    S.get_or_init(|| (Mutex::new(State::default()), Condvar::new()))
}

fn is_loaded() -> bool {
    state().0.lock().unwrap_or_else(|e| e.into_inner()).classifier.is_some()
}

/// `loadModel(db, {onProgress})`; `on_downloaded` receives the bytes of each
/// file fetched remotely.
pub fn load_model(databases_root: &Path, on_downloaded: &mut dyn FnMut(u64)) -> Result<Arc<Classifier>, String> {
    let (lock, cv) = state();
    let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        if let Some(c) = &st.classifier {
            return Ok(c.clone());
        }
        if !st.loading {
            break;
        }
        st = cv.wait(st).unwrap_or_else(|e| e.into_inner());
    }
    st.loading = true;
    drop(st);
    let result = Classifier::open(&model_cache_dir(databases_root), on_downloaded).map(Arc::new);
    let mut st = lock.lock().unwrap_or_else(|e| e.into_inner());
    st.loading = false;
    let out = match result {
        Ok(c) => {
            st.classifier = Some(c.clone());
            st.last_error = None;
            Ok(c)
        }
        Err(e) => {
            st.last_error = Some(e.clone());
            Err(e)
        }
    };
    cv.notify_all();
    out
}

/// `getStatus(db, enabled = true)`.
pub fn get_status(databases_root: &Path) -> Value {
    let cache = model_cache_dir(databases_root);
    let path = cache.to_string_lossy().into_owned();
    let st = state().0.lock().unwrap_or_else(|e| e.into_inner());
    if st.classifier.is_some() {
        return json!({"status": "loaded", "model": CLIP_MODEL, "path": path});
    }
    if st.loading {
        return json!({"status": "loading", "model": CLIP_MODEL, "path": path});
    }
    if let Some(msg) = &st.last_error {
        return json!({"status": "error", "model": CLIP_MODEL, "path": path, "message": msg});
    }
    drop(st);
    let status = if has_downloaded_model(databases_root) { "downloaded" } else { "not_downloaded" };
    json!({"status": status, "model": CLIP_MODEL, "path": path})
}

/// `prepareClipModel(db)` → buffered status events, or the thrown message.
pub fn prepare_clip_model(databases_root: &Path) -> (Vec<Value>, Option<String>) {
    let mut events = Vec::new();
    let needs_download = !has_downloaded_model(databases_root) && !is_loaded();
    if !needs_download {
        return match load_model(databases_root, &mut |_| {}) {
            Ok(_) => (events, None),
            Err(e) => (events, Some(e)),
        };
    }
    let expected_bytes = CLIP_MODEL_SIZE_MB * 1024 * 1024;
    events.push(json!({
        "type": "status",
        "phase": "downloading_clip",
        "message": "Downloading visual search (CLIP)…",
        "percent": 0,
        "loaded": 0,
        "total": Value::Null,
        "etaSeconds": Value::Null,
        "sizeMb": CLIP_MODEL_SIZE_MB,
    }));
    let mut loaded = 0u64;
    if let Err(e) = load_model(databases_root, &mut |bytes| loaded += bytes) {
        return (events, Some(e));
    }
    let loaded = if loaded > 0 { loaded } else { expected_bytes };
    let total = loaded;
    let mut last = Map::new();
    last.insert("type".into(), json!("status"));
    last.insert("phase".into(), json!("downloading_clip"));
    last.insert("message".into(), json!("Downloading visual search (CLIP)… 100%"));
    last.insert("percent".into(), json!(100));
    last.insert("loaded".into(), json!(loaded));
    last.insert("total".into(), json!(total));
    last.insert("etaSeconds".into(), json!(0));
    last.insert("sizeMb".into(), json!(CLIP_MODEL_SIZE_MB));
    events.push(Value::Object(last));
    events.push(json!({
        "type": "status",
        "phase": "clip_ready",
        "message": "Visual search (CLIP) model downloaded.",
        "percent": 100,
        "sizeMb": CLIP_MODEL_SIZE_MB,
    }));
    (events, None)
}

/// `iteratePreparedModelDownload(prepareClipModel, getStatus, db)`.
pub fn iterate_prepared_model_download(databases_root: &Path) -> Vec<Value> {
    let (mut events, err) = prepare_clip_model(databases_root);
    if let Some(msg) = err {
        if msg == "aborted" {
            events.push(json!({"type": "aborted"}));
        } else {
            events.push(json!({"type": "error", "message": msg}));
        }
        return events;
    }
    events.push(json!({"type": "done", "percent": 100, "parsed": {"status": get_status(databases_root)}}));
    events
}

// ---------------------------------------------------------------------------
// Frame labels
// ---------------------------------------------------------------------------

pub struct ClipRow {
    pub key: String,
    pub score: f32,
}

/// `classifyFrame(model, frame, promptEntries, {topK, minScore})`.
fn classify_frame(
    model: &Classifier,
    frame_path: &Path,
    entries: &[(String, String)],
    top_k: usize,
    min_score: f64,
) -> Result<Vec<ClipRow>, String> {
    // `new Map(entries.map(e => [e.prompt, e.key]))`: a later duplicate wins.
    let mut prompt_to_key: HashMap<&str, &str> = HashMap::new();
    for (key, prompt) in entries {
        prompt_to_key.insert(prompt.as_str(), key.as_str());
    }
    let prompts: Vec<String> = entries.iter().map(|(_, p)| p.clone()).collect();
    let output = model.classify(frame_path, &prompts)?;
    // Insertion-ordered `Map` key → best row.
    let mut best: Vec<ClipRow> = Vec::new();
    for (score, label) in &output {
        let Some(key) = prompt_to_key.get(label.as_str()) else { continue };
        match best.iter_mut().find(|r| r.key == *key) {
            Some(cur) => {
                if *score > cur.score {
                    cur.score = *score;
                }
            }
            None => best.push(ClipRow { key: key.to_string(), score: *score }),
        }
    }
    best.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    Ok(best.into_iter().filter(|r| r.score as f64 >= min_score).take(top_k).collect())
}

fn make_temp_dir() -> Result<PathBuf, String> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("mediachips-chapter-labels-{}-{nanos:x}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// JS `String(label).trim().slice(0, 60)` (UTF-16 units).
fn trim_slice_60(s: &str) -> String {
    let t = js_trim(s);
    let mut units = 0usize;
    let mut out = String::new();
    for c in t.chars() {
        let n = c.len_utf16();
        if units + n > 60 {
            break;
        }
        units += n;
        out.push(c);
    }
    out
}

/// `labelFramesAtTimestamps(db, videoPath, timesSec, {locale, shouldStop,
/// minScore, onProgress})` → `None` when the model is unavailable or the run
/// is incomplete; per-frame failures are `None` entries.
pub fn label_frames_at_timestamps(
    databases_root: &Path,
    video_path: &str,
    times_sec: &[f64],
    locale: Option<&str>,
    min_score: Option<f64>,
    should_stop: &dyn Fn() -> bool,
    on_progress: &mut dyn FnMut(f64),
) -> Option<Vec<Option<(String, f32)>>> {
    let times: Vec<f64> = times_sec.iter().copied().filter(|t| t.is_finite() && *t >= 0.0).collect();
    if times.is_empty() {
        return Some(Vec::new());
    }
    if !has_downloaded_model(databases_root) && !is_loaded() {
        return None;
    }
    let model = load_model(databases_root, &mut |_| {}).ok()?;
    let tmp_dir = make_temp_dir().ok()?;
    let entries = get_prompt_entries();
    let locale = match locale {
        Some(l) if !l.is_empty() => l,
        _ => "en",
    };
    // `Number(options.minScore) || 0.18`.
    let min_score = match min_score {
        Some(v) if v != 0.0 && !v.is_nan() => v,
        _ => 0.18,
    };
    let tag_by_key: HashMap<&str, &ClipTag> = tags().iter().map(|t| (t.key.as_str(), t)).collect();
    let label_of = |key: &str| tag_by_key.get(key).map(|t| get_localized_label(t, locale)).unwrap_or_else(|| key.to_string());
    let mut results: Vec<Option<(String, f32)>> = Vec::new();
    let video = video_path.to_string();

    for index in 0..times.len() {
        if should_stop() {
            break;
        }
        on_progress(index as f64 / times.len().max(1) as f64);
        let start = times[index];
        let sample_at = match times.get(index + 1) {
            Some(&next) if next > start => (start + 1.5).min((start + next) / 2.0),
            _ => start + 1.5,
        };
        let output = tmp_dir.join(format!("ch_{index}.jpg"));
        let out_str = output.to_string_lossy().into_owned();
        let ts = format_timestamp(sample_at);
        let row = (|| -> Result<Option<(String, f32)>, String> {
            ffmpeg::extract_video_frame(&video, &out_str, Some(&ts), Some("scale=320:-1"), None)?;
            let rows = classify_frame(&model, &output, &entries, 2, min_score)?;
            let Some(first) = rows.first() else { return Ok(None) };
            let primary = label_of(&first.key);
            let mut label = primary.clone();
            if let Some(second) = rows.get(1) {
                if second.score as f64 >= min_score.max(0.22) {
                    let secondary = label_of(&second.key);
                    if !secondary.is_empty() && secondary != primary {
                        label = format!("{primary}, {secondary}");
                    }
                }
            }
            Ok(Some((trim_slice_60(&label), first.score)))
        })();
        results.push(row.unwrap_or(None));
    }

    on_progress(1.0);
    let _ = std::fs::remove_dir_all(&tmp_dir);
    (results.len() == times.len()).then_some(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parity vs transformers.js: `MC_CLIP_ZSFIX` = JSON `{dir, ids, mask,
    /// cases:[{image, prompts, rows:[{score,label}]}]}` produced by the
    /// `zero-shot-image-classification` pipeline.
    #[test]
    #[ignore]
    fn zero_shot_matches_transformers_js_fixture() {
        let fix = std::env::var("MC_CLIP_ZSFIX").expect("MC_CLIP_ZSFIX");
        let fix: Value = serde_json::from_str(&std::fs::read_to_string(fix).unwrap()).unwrap();
        let dir = Path::new(fix["dir"].as_str().unwrap());
        // `dir` = <models>/Xenova/clip-vit-base-patch32 → the cache root is <models>/..
        let cache_dir = dir.parent().unwrap().parent().unwrap();
        let clf = Classifier::open(cache_dir, &mut |_| {}).unwrap();
        let (ids, mask, _) = clf.tokenize_padded(&[
            "This is a photo of a".to_string(),
            "This is a photo of wild animal".to_string(),
        ]);
        let want_ids: Vec<i64> = fix["ids"].as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect();
        let want_mask: Vec<i64> = fix["mask"].as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect();
        assert_eq!(ids, want_ids);
        assert_eq!(mask, want_mask);
        let mut bad = 0;
        let mut max_diff = 0f64;
        let cases = fix["cases"].as_array().unwrap();
        for c in cases {
            let prompts: Vec<String> = c["prompts"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
            let got = clf.classify(Path::new(c["image"].as_str().unwrap()), &prompts).unwrap();
            let want = c["rows"].as_array().unwrap();
            assert_eq!(got.len(), want.len());
            let mut exact = true;
            for (g, w) in got.iter().zip(want) {
                let ws = w["score"].as_f64().unwrap() as f32;
                max_diff = max_diff.max((g.0 as f64 - ws as f64).abs());
                if g.1 != w["label"].as_str().unwrap() || g.0 != ws {
                    exact = false;
                }
            }
            if !exact {
                bad += 1;
                eprintln!("MISMATCH {} ({} prompts) top got={:?} want={}", c["image"], prompts.len(), &got[..2.min(got.len())], want[0]);
            }
        }
        eprintln!("cases={} bad={} maxDiff={max_diff:e}", cases.len(), bad);
        assert_eq!(bad, 0);
    }
}

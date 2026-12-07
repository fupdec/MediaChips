//! CLIP text → media semantic search, the Rust side of
//! `mediaClipEmbeddings.ts`'s `semanticSearchMedia` /
//! `listVisualSearchQuickSampleIds` and `semanticQueryTranslate.ts`'s language
//! detection.
//!
//! Translation: Node routes non-English queries through opus-mt
//! (`translateQueryToEnglish`). When the opus model for the detected language is
//! not downloaded yet (the default), Node kicks a background prefetch and
//! searches with the original text, untranslated — the behaviour ported here.
//! The opus-mt models themselves (prefetch + translate) are a later slice; the
//! detection (`sourceLang`) is exact.

use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;
use rusqlite::{params, types::ValueRef, Connection};
use serde_json::{json, Map, Value};

use crate::services::clip_embeddings::{list_preview_candidate_ids, needs_clip_embedding_upgrade, video_grid_path};
use crate::services::clip_runtime::{embed_clip_text, get_status, js_trim, CLIP_EMBEDDING_INDEX_KEY};
use crate::services::media_clip_similarity::{clamp_limit_f64, cosine, load_stored_embeddings};

const VIDEO_GRID_TILE_COUNT: usize = 9;

// ---------------------------------------------------------------------------
// semanticQueryTranslate: language detection
// ---------------------------------------------------------------------------

/// JS `\s` class contents (inside `[...]`).
const JS_WS: &str = r"\t\n\x0B\x0C\r \x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}";

struct LangRes {
    cyrillic: Regex,
    kana: Regex,
    han: Regex,
    es_marker: Regex,
    pt_marker: Regex,
    de_marker: Regex,
    fr_marker: Regex,
    latin: Regex,
    non_latin: Regex,
    en_words: Regex,
    es_words: Regex,
    de_words: Regex,
    fr_words: Regex,
    pt_words: Regex,
}

/// `/\b(words)\b/i` — JS non-unicode `\b` is the ASCII word boundary.
fn word_hint(words: &str) -> Regex {
    Regex::new(&format!(r"(?i)(?-u:\b)({words})(?-u:\b)")).unwrap()
}

fn lang_res() -> &'static LangRes {
    static R: OnceLock<LangRes> = OnceLock::new();
    R.get_or_init(|| LangRes {
        cyrillic: Regex::new(r"[\x{0400}-\x{04FF}]").unwrap(),
        kana: Regex::new(r"[\x{3040}-\x{30FF}]").unwrap(),
        han: Regex::new(r"[\x{3400}-\x{4DBF}\x{4E00}-\x{9FFF}\x{F900}-\x{FAFF}]").unwrap(),
        es_marker: Regex::new("[ñÑ¿¡]").unwrap(),
        pt_marker: Regex::new("[ãõÃÕ]").unwrap(),
        de_marker: Regex::new("[ßäöüÄÖÜ]").unwrap(),
        fr_marker: Regex::new("[àâæçèéêëîïôœùûüÿÀÂÆÇÈÉÊËÎÏÔŒÙÛÜŸ]").unwrap(),
        latin: Regex::new("[A-Za-zÀ-ÖØ-öø-ÿ]").unwrap(),
        non_latin: Regex::new(&format!(
            r"[^\x00-\x7F\x{{C0}}-\x{{24F}}\x{{1E00}}-\x{{1EFF}}{JS_WS}0-9\p{{P}}\p{{S}}]"
        ))
        .unwrap(),
        en_words: word_hint("the|and|with|from|for|woman|man|girl|boy|car|beach|wearing|hat|person|people|walking|sitting|standing|red|blue|green|black|white"),
        es_words: word_hint("mujer|hombre|niño|niña|playa|coche|sombrero|rojo|azul|los|las|dónde|también"),
        de_words: word_hint("der|die|das|und|mit|frau|mann|mädchen|junge|auto|strand|trägt|geht|sitzt|steht|grün|schwarz|weiß|eine|einer|einem|auf|am|im"),
        fr_words: word_hint("femme|homme|fille|garçon|voiture|plage|portant|personne|personnes|marche|assis|debout|rouge|bleu|vert|noir|blanc|dans|pour|sur|les|des|une"),
        pt_words: word_hint("mulher|homem|menino|menina|praia|carro|chapéu|pessoa|pessoas|vermelho|não|uma|dos|das|pelo|pela"),
    })
}

/// `normalizeAppLocale`: `String(locale || '').trim().toLowerCase()`.
fn normalize_app_locale(locale: Option<&str>) -> String {
    js_trim(locale.unwrap_or("")).to_lowercase()
}

/// `LOCALE_TO_SOURCE[normalizeAppLocale(locale)] || null`.
fn locale_source_lang(locale: Option<&str>) -> Option<&'static str> {
    match normalize_app_locale(locale).as_str() {
        "cn" => Some("zh"),
        "de" => Some("de"),
        "es" => Some("es"),
        "fr" => Some("fr"),
        "ja" => Some("ja"),
        "pt" => Some("pt"),
        "ru" => Some("ru"),
        _ => None,
    }
}

/// `looksEnglish(text)`.
pub fn looks_english(text: &str) -> bool {
    let r = lang_res();
    let t = js_trim(text);
    if t.is_empty() {
        return false;
    }
    if r.cyrillic.is_match(t) || r.kana.is_match(t) || r.han.is_match(t) {
        return false;
    }
    if r.es_marker.is_match(t) || r.pt_marker.is_match(t) {
        return false;
    }
    if r.de_marker.is_match(t) || r.fr_marker.is_match(t) {
        return false;
    }
    if !r.latin.is_match(t) {
        return false;
    }
    !r.non_latin.is_match(t)
}

fn detect_latin_source_lang(text: &str, locale: Option<&str>) -> Option<&'static str> {
    let r = lang_res();
    if r.es_marker.is_match(text) {
        return Some("es");
    }
    if r.pt_marker.is_match(text) {
        return Some("pt");
    }
    if text.contains('ß') {
        return Some("de");
    }
    let mut hints: Vec<&'static str> = Vec::new();
    if r.es_words.is_match(text) {
        hints.push("es");
    }
    if r.pt_words.is_match(text) {
        hints.push("pt");
    }
    if r.de_words.is_match(text) {
        hints.push("de");
    }
    if r.fr_words.is_match(text) {
        hints.push("fr");
    }
    if r.de_marker.is_match(text) && !hints.contains(&"de") {
        hints.push("de");
    }
    if r.fr_marker.is_match(text) && !hints.contains(&"fr") {
        hints.push("fr");
    }
    // `[...new Set(hints)]` — pushes are already unique.
    if r.en_words.is_match(text) {
        return Some("en");
    }
    if hints.len() == 1 {
        return Some(hints[0]);
    }
    if let Some(from) = locale_source_lang(locale) {
        if ["de", "es", "fr", "pt"].contains(&from) && (hints.is_empty() || hints.contains(&from)) {
            return Some(from);
        }
    }
    if hints.len() > 1 {
        return Some(hints[0]);
    }
    if looks_english(text) {
        return Some("en");
    }
    None
}

/// `detectSemanticQueryLang(text, appLocale)`.
pub fn detect_semantic_query_lang(text: &str, locale: Option<&str>) -> Option<&'static str> {
    let r = lang_res();
    let t = js_trim(text);
    if t.is_empty() {
        return None;
    }
    if r.cyrillic.is_match(t) {
        return Some("ru");
    }
    if r.kana.is_match(t) {
        return Some("ja");
    }
    if r.han.is_match(t) {
        return Some(if normalize_app_locale(locale) == "ja" { "ja" } else { "zh" });
    }
    if r.latin.is_match(t) {
        return detect_latin_source_lang(t, locale);
    }
    locale_source_lang(locale)
}

pub struct PreparedQuery {
    pub query: String,
    pub original_query: String,
    pub translated: bool,
    pub source_lang: Option<&'static str>,
}

/// `translateQueryToEnglish(db, text, { locale })`: opus-mt translation to
/// English when the model is on disk; otherwise (or on any failure) the
/// original query, untranslated, tagged with the detected language.
pub fn translate_query_to_english(databases_root: &Path, text: &str, locale: Option<&str>) -> PreparedQuery {
    let original = js_trim(text).to_string();
    if original.is_empty() {
        return PreparedQuery { query: String::new(), original_query: String::new(), translated: false, source_lang: None };
    }
    let source_lang = match detect_semantic_query_lang(&original, locale) {
        None => return PreparedQuery { query: original.clone(), original_query: original, translated: false, source_lang: None },
        Some("en") => {
            return PreparedQuery { query: original.clone(), original_query: original, translated: false, source_lang: Some("en") }
        }
        Some(l) => l,
    };
    let untranslated = |o: String| PreparedQuery { query: o.clone(), original_query: o, translated: false, source_lang: Some(source_lang) };
    if !crate::services::opus_mt::has_downloaded_opus_model(databases_root, source_lang) {
        crate::services::opus_mt::prefetch_opus_mt_model(databases_root, source_lang);
        return untranslated(original);
    }
    match crate::services::opus_mt::translate_with_opus_mt(databases_root, source_lang, &original) {
        Ok((t, _model)) => {
            let t = js_trim(&t);
            let query = if t.is_empty() { original.clone() } else { t.to_string() };
            let translated = query != original;
            PreparedQuery { query, original_query: original, translated, source_lang: Some(source_lang) }
        }
        Err(_) => untranslated(original),
    }
}

// ---------------------------------------------------------------------------
// semanticSearchMedia
// ---------------------------------------------------------------------------

pub struct SemanticSearchInput<'a> {
    pub query: &'a str,
    /// Already `Number(...)` and finite, or `None`.
    pub media_type_id: Option<f64>,
    /// Already finite and `> 0`, or `None` (default 500).
    pub limit: Option<f64>,
    pub locale: Option<&'a str>,
}

/// `countMissingEmbeddings(db, mediaTypeId)`.
fn count_missing_embeddings(conn: &Connection, media_type_id: Option<f64>) -> rusqlite::Result<i64> {
    let base = "SELECT COUNT(*) AS count FROM media m \
                INNER JOIN mediaTypes mt ON mt.id = m.mediaTypeId \
                WHERE mt.type IN ('video', 'image') ";
    let tail = "AND NOT EXISTS (SELECT 1 FROM mediaClipEmbeddings e WHERE e.mediaId = m.id AND e.model = ?1)";
    match type_filter(media_type_id) {
        Some(t) => conn.query_row(
            &format!("{base}AND m.mediaTypeId = ?2 {tail}"),
            params![CLIP_EMBEDDING_INDEX_KEY, t],
            |r| r.get(0),
        ),
        None => conn.query_row(&format!("{base}{tail}"), params![CLIP_EMBEDDING_INDEX_KEY], |r| r.get(0)),
    }
}

/// `mediaTypeId != null && Number.isFinite(Number(mediaTypeId)) && Number(mediaTypeId) > 0`.
fn type_filter(media_type_id: Option<f64>) -> Option<f64> {
    media_type_id.filter(|n| n.is_finite() && *n > 0.0)
}

/// JS `Number(value) || 0` for a raw sqlite value.
fn number_or_zero(v: ValueRef<'_>) -> f64 {
    let n = match v {
        ValueRef::Null => 0.0,
        ValueRef::Integer(i) => i as f64,
        ValueRef::Real(f) => f,
        ValueRef::Text(t) => {
            let s = String::from_utf8_lossy(t);
            let s = js_trim(&s);
            if s.is_empty() {
                0.0
            } else {
                s.parse::<f64>().unwrap_or(f64::NAN)
            }
        }
        ValueRef::Blob(_) => f64::NAN,
    };
    if n.is_nan() {
        0.0
    } else {
        n
    }
}

/// `loadVideoDurations(db, ids)`.
pub(crate) fn load_video_durations(conn: &Connection, ids: &[i64]) -> rusqlite::Result<std::collections::HashMap<i64, f64>> {
    let mut map = std::collections::HashMap::new();
    for chunk in ids.chunks(500) {
        let placeholders = vec!["?"; chunk.len()].join(",");
        let sql = format!("SELECT mediaId, duration FROM videoMetadata WHERE mediaId IN ({placeholders})");
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query(rusqlite::params_from_iter(chunk.iter()))?;
        while let Some(r) = rows.next()? {
            let id = number_or_zero(r.get_ref(0)?) as i64;
            map.insert(id, number_or_zero(r.get_ref(1)?));
        }
    }
    Ok(map)
}

/// `gridTileSeekSeconds(durationSec, tileIndex, 9)`.
pub(crate) fn grid_tile_seek_seconds(duration: f64, index: i64, count: i64) -> Option<i64> {
    if !duration.is_finite() || duration <= 0.0 {
        return None;
    }
    if index < 0 || count <= 0 || index >= count {
        return None;
    }
    let dur_slice = (duration / count as f64).trunc();
    let raw = (index as f64 + 0.5) * dur_slice;
    if !raw.is_finite() || raw < 0.0 {
        return None;
    }
    let seek = (raw + 1e-9).floor();
    let max_seek = (duration - 0.05).floor().max(0.0);
    Some(seek.min(max_seek) as i64)
}

fn base_result(
    ids: Vec<i64>,
    hits: Vec<Value>,
    seekable: usize,
    missing: i64,
    indexed: usize,
    preview: usize,
) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("ids".into(), json!(ids));
    m.insert("hits".into(), Value::Array(hits));
    m.insert("seekableCount".into(), json!(seekable));
    m.insert("missingEmbeddingsCount".into(), json!(missing));
    m.insert("indexedCount".into(), json!(indexed));
    m.insert("previewCandidatesCount".into(), json!(preview));
    m
}

fn put_meta(m: &mut Map<String, Value>, original: &str, search: &str, translated: bool, lang: Option<&str>, status: Value) {
    m.insert("originalQuery".into(), json!(original));
    m.insert("searchQuery".into(), json!(search));
    m.insert("translated".into(), json!(translated));
    m.insert("sourceLang".into(), json!(lang));
    m.insert("modelStatus".into(), status);
}

fn status_of(databases_root: &Path) -> Value {
    get_status(databases_root).get("status").cloned().unwrap_or(Value::Null)
}

/// `semanticSearchMedia(db, { query, mediaTypeId, limit, locale })`. Requires
/// `serde_json`'s `preserve_order` (key order is part of the response).
pub fn semantic_search_media(
    conn: &Connection,
    db_path: &str,
    databases_root: &Path,
    input: &SemanticSearchInput<'_>,
) -> Value {
    let text = js_trim(input.query).to_string();
    let model_status = status_of(databases_root);
    let loaded = (|| -> rusqlite::Result<_> {
        let missing = count_missing_embeddings(conn, input.media_type_id)?;
        let preview = list_preview_candidate_ids(conn, db_path)?.len();
        let tf = type_filter(input.media_type_id);
        let candidates = load_stored_embeddings(conn, tf, 0)?;
        Ok((missing, preview, candidates))
    })();
    let (missing, preview, candidates) = match loaded {
        Ok(v) => v,
        Err(e) => {
            let mut m = base_result(Vec::new(), Vec::new(), 0, 0, 0, 0);
            put_meta(&mut m, &text, &text, false, None, model_status);
            m.insert("error".into(), json!(e.to_string()));
            return Value::Object(m);
        }
    };
    let indexed = candidates.len();
    if text.is_empty() {
        let mut m = base_result(Vec::new(), Vec::new(), 0, missing, indexed, preview);
        put_meta(&mut m, &text, &text, false, None, model_status);
        return Value::Object(m);
    }
    let prepared = translate_query_to_english(databases_root, &text, input.locale);
    let meta_status = status_of(databases_root);
    let with_meta = |m: &mut Map<String, Value>, status: Value| {
        put_meta(
            m,
            &prepared.original_query,
            &prepared.query,
            prepared.translated,
            prepared.source_lang,
            status,
        )
    };

    let run = || -> Result<Option<Value>, String> {
        let q = embed_clip_text(databases_root, &prepared.query)?;
        if q.is_empty() {
            return Ok(None);
        }
        let limit = clamp_limit_f64(input.limit);
        // rankByMaxCosineSimilarityHits
        let mut scored: Vec<(i64, f64, usize, usize)> = candidates
            .iter()
            .map(|(id, emb)| {
                let (score, tile) = if emb.is_empty() {
                    (0.0, 0)
                } else {
                    let mut best = f64::NEG_INFINITY;
                    let mut tile = 0usize;
                    for (i, e) in emb.iter().enumerate() {
                        let s = cosine(&q, e);
                        if s > best {
                            best = s;
                            tile = i;
                        }
                    }
                    (if best.is_finite() { best } else { 0.0 }, tile)
                };
                (*id, score, tile, emb.len())
            })
            .filter(|s| s.1.is_finite())
            .collect();
        scored.sort_by(|a, b| {
            b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal).then(a.0.cmp(&b.0))
        });
        scored.truncate(limit);
        let ids: Vec<i64> = scored.iter().map(|s| s.0).collect();
        let durations = load_video_durations(conn, &ids).map_err(|e| e.to_string())?;
        let hits: Vec<Value> = scored
            .iter()
            .map(|&(id, _, tile, count)| {
                if count != VIDEO_GRID_TILE_COUNT {
                    return json!({ "id": id, "tileIndex": null, "time": null });
                }
                let dur = durations.get(&id).copied().unwrap_or(0.0);
                let time = grid_tile_seek_seconds(dur, tile as i64, VIDEO_GRID_TILE_COUNT as i64);
                json!({ "id": id, "tileIndex": tile, "time": time })
            })
            .collect();
        let seekable = hits
            .iter()
            .filter(|h| h["time"].as_i64().map(|t| t > 0).unwrap_or(false))
            .count();
        Ok(Some(Value::Object(base_result(ids, hits, seekable, missing, indexed, preview))))
    };

    match run() {
        Ok(Some(Value::Object(mut m))) => {
            with_meta(&mut m, meta_status);
            Value::Object(m)
        }
        Ok(_) => {
            let mut m = base_result(Vec::new(), Vec::new(), 0, missing, indexed, preview);
            with_meta(&mut m, meta_status);
            Value::Object(m)
        }
        Err(e) => {
            let mut m = base_result(Vec::new(), Vec::new(), 0, missing, indexed, preview);
            with_meta(&mut m, status_of(databases_root));
            m.insert("error".into(), json!(e));
            Value::Object(m)
        }
    }
}

// ---------------------------------------------------------------------------
// listVisualSearchQuickSampleIds
// ---------------------------------------------------------------------------

/// `clampVisualSearchQuickSampleSize(limit)` (`None` = `null`/`undefined`).
pub fn clamp_visual_search_quick_sample_size(limit: Option<f64>) -> i64 {
    match limit {
        None => 20,
        Some(n) if !n.is_finite() => 20,
        Some(n) => n.floor().max(10.0).min(50.0) as i64,
    }
}

/// `listVisualSearchQuickSampleIds(db, limit)`.
pub fn list_visual_search_quick_sample_ids(conn: &Connection, db_path: &str, limit: i64) -> rusqlite::Result<Vec<i64>> {
    let max = clamp_visual_search_quick_sample_size(Some(limit as f64));
    let scan = (max * 10).min(500);
    let mut stmt = conn.prepare(
        "SELECT m.id AS id FROM media m INNER JOIN mediaTypes mt ON mt.id = m.mediaTypeId \
         WHERE mt.type = 'video' ORDER BY m.id DESC LIMIT ?1",
    )?;
    let ids: Vec<i64> = stmt
        .query_map(params![scan], |r| Ok(number_or_zero(r.get_ref(0)?) as i64))?
        .collect::<rusqlite::Result<_>>()?;
    let mut missing_grid = Vec::new();
    let mut needs_upgrade = Vec::new();
    for id in ids {
        if id <= 0 {
            continue;
        }
        if db_path.is_empty() || !Path::new(&video_grid_path(db_path, id)).exists() {
            missing_grid.push(id);
        } else if needs_clip_embedding_upgrade(conn, db_path, id)? {
            needs_upgrade.push(id);
        }
        if missing_grid.len() as i64 >= max {
            break;
        }
    }
    missing_grid.extend(needs_upgrade);
    missing_grid.truncate(max as usize);
    Ok(missing_grid)
}

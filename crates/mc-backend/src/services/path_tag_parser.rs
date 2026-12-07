//! Path → tag parsing for `TasksTagging.controller.ts` (non-ML core):
//!
//! * `shared/pathParser/core.ts` — phrase extraction + tag index matcher
//! * `shared/pathParser/regexMeta.ts` — per-meta `pathRegex` extraction
//! * `api/services/pathTagMatcher.ts` / `pathRegexTagResolver.ts`
//! * `api/services/tagSuggesterPhrases.ts` + `tagSuggester.ts` — path tag
//!   suggestions (`useML` clustering goes through an injected embedder)
//! * `api/services/parseLibraryTagsPreview.ts` (+ helpers) — library preview
//!   iterator, status and apply
//! * `getParserSettings` from `taskControllerShared.ts`
//!
//! String lengths/slices follow JS UTF-16 semantics where the source uses them.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use rusqlite::Connection;
use serde_json::{json, Map, Value};
use unicode_normalization::UnicodeNormalization;

use crate::paths::js_trim;
use crate::repositories::{media as media_repo, meta as meta_repo, settings as settings_repo};
use crate::repositories::{tags as tags_repo, tags_in_media};
use crate::services::face_recognition::parse_boolean_setting;
use crate::services::js_re;
use crate::services::local_ai_assist::{tag_names_from_regex_match, unique_tag_names};
use crate::services::locale_collate::locale_compare;
use crate::services::path_tokenizer::tokenize_file_path_with_folders;
use crate::validation::{js_boolean, js_number_to_string, js_to_number};

type DbResult<T> = Result<T, String>;

fn db_err(e: rusqlite::Error) -> String {
    e.to_string()
}

fn len16(s: &str) -> usize {
    s.encode_utf16().count()
}

/// A JSON number from an f64 (integral values as integers).
pub(crate) fn num(f: f64) -> Value {
    if f.is_finite() && f.fract() == 0.0 && f.abs() < 9_007_199_254_740_992.0 {
        Value::from(f as i64)
    } else {
        serde_json::Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null)
    }
}

fn key3(a: f64, b: f64, c: f64) -> String {
    format!("{}:{}:{}", js_number_to_string(a), js_number_to_string(b), js_number_to_string(c))
}

/// `String(v)` for the scalar shapes these rows carry.
fn js_string(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => js_number_to_string(n.as_f64().unwrap_or(f64::NAN)),
        Value::Array(a) => a
            .iter()
            .map(|x| if x.is_null() { String::new() } else { js_string(x) })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}

/// `String(v || '')`.
fn str_or_empty(v: Option<&Value>) -> String {
    match v {
        Some(x) if js_boolean(x) => js_string(x),
        _ => String::new(),
    }
}

// ---------------------------------------------------------------------------
// Parser settings (`getParserSettings`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ParserSettings {
    pub use_ml: bool,
    // Read like Node's getParserSettings; no ported matcher consumes it yet.
    #[allow(dead_code)]
    pub similarity_threshold: f64,
    pub folder_weight: f64,
    pub cluster_threshold: f64,
    pub prefer_longest_match: bool,
    pub match_precision: f64,
}

/// `getParserSettings(overrides)`; `overrides` is a plain object (missing keys
/// and `null` fall back to the stored setting / default).
pub fn get_parser_settings(conn: &Connection, overrides: &Map<String, Value>) -> DbResult<ParserSettings> {
    let mut use_ml = Value::Bool(true);
    let mut similarity = json!(0.75);
    let mut folder_weight = json!(1.5);
    let mut cluster = json!(0.88);
    let mut prefer = Value::Bool(true);
    let mut precision = json!(0.5);
    for option in [
        "pathParser.useML",
        "pathParser.similarityThreshold",
        "pathParser.folderWeight",
        "pathParser.clusterThreshold",
        "pathParser.preferLongestMatch",
        "pathParser.matchPrecision",
    ] {
        let row = settings_repo::find_by_option(conn, option).map_err(db_err)?;
        if row.is_null() {
            continue;
        }
        let value = row.get("value").cloned().unwrap_or(Value::Null);
        let as_num = || num(js_to_number(&value));
        match option {
            "pathParser.useML" => use_ml = Value::Bool(parse_boolean_setting(&value, false)),
            "pathParser.preferLongestMatch" => prefer = Value::Bool(parse_boolean_setting(&value, false)),
            "pathParser.similarityThreshold" => similarity = as_num(),
            "pathParser.folderWeight" => folder_weight = as_num(),
            "pathParser.clusterThreshold" => cluster = as_num(),
            _ => precision = as_num(),
        }
    }
    // NaN settings survive as `Number(NaN)`; `num` maps them to null, so keep
    // the f64 path explicit for numeric fields.
    let pick = |key: &str, stored: &Value| -> Value {
        match overrides.get(key) {
            None | Some(Value::Null) => stored.clone(),
            Some(v) => v.clone(),
        }
    };
    let numeric = |key: &str, stored: &Value| -> f64 {
        match overrides.get(key) {
            None | Some(Value::Null) => {
                if stored.is_null() {
                    f64::NAN
                } else {
                    js_to_number(stored)
                }
            }
            Some(v) => js_to_number(v),
        }
    };
    Ok(ParserSettings {
        use_ml: parse_boolean_setting(&pick("useML", &use_ml), false),
        similarity_threshold: numeric("similarityThreshold", &similarity),
        folder_weight: numeric("folderWeight", &folder_weight),
        cluster_threshold: numeric("clusterThreshold", &cluster),
        prefer_longest_match: parse_boolean_setting(&pick("preferLongestMatch", &prefer), false),
        match_precision: numeric("matchPrecision", &precision),
    })
}

// ---------------------------------------------------------------------------
// core.ts — tokenization
// ---------------------------------------------------------------------------

const JS_WS: &str = r"[ \t\n\x{0b}\x{0c}\r\x{00a0}\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}\x{feff}]";
const CJK_CLASS: &str = r"\p{Ideographic}\p{scx=Han}\p{scx=Hiragana}\p{scx=Katakana}\p{scx=Hangul}\p{scx=Bopomofo}\p{scx=Yi}";

static CJK_CHAR_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("[{CJK_CLASS}]")).unwrap());
static CJK_RUN_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("[{CJK_CLASS}]+")).unwrap());
static CJK_ONLY_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("^[{CJK_CLASS}]+$")).unwrap());
static WS_SPLIT: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("{JS_WS}+")).unwrap());
static NON_LETTERS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\p{L}]+").unwrap());
static NON_NUMBERS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\p{N}]+").unwrap());
static CAMEL_LOWER_UPPER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"([a-z\x{0430}-\x{044f}\x{0451}])([A-Z\x{0410}-\x{042f}\x{0401}])").unwrap()
});
static CAMEL_UPPER_RUN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"([A-Z\x{0410}-\x{042f}\x{0401}]+)([A-Z\x{0410}-\x{042f}\x{0401}][a-z\x{0430}-\x{044f}\x{0451}])",
    )
    .unwrap()
});
static HASH_NUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"#([0-9]+)").unwrap());
static BRACKETS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[()\[\]{}]+").unwrap());
static PHRASE_DELIMITERS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[,;&+|/]+").unwrap());
static STRUCTURAL_DELIMITERS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[_\-.]+").unwrap());
static PAREN_GROUP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[(\[{]([^)\]}]+)[)\]}]").unwrap());
static NUMERIC_ONLY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^[0-9]+(?:(?:[\-_./]|{JS_WS})[0-9]+)*$")).unwrap());
static ALL_DIGITS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9]+$").unwrap());
static ZIP_MARKER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\.zip!/").unwrap());
static NOISE_PATTERNS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"^(?:19|20)[0-9]{2}$",
        r"^[0-9]{3,4}p$",
        r"^[0-9]+k$",
        r"^x26[45]$",
        r"^h26[45]$",
        r"^hevc$",
        r"^avc$",
        r"^aac$",
        r"^mp[34]$",
        r"^mkv$",
        r"^mov$",
        r"^webm$",
    ]
    .iter()
    .map(|p| Regex::new(p).unwrap())
    .collect()
});
static STOP_WORDS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    [
        "the", "there", "by", "at", "and", "so", "if", "than", "but", "about", "in", "on", "was", "for",
        "that", "said", "a", "or", "of", "to", "will", "be", "what", "get", "go", "think", "just",
        "every", "are", "it", "were", "had", "i", "very",
    ]
    .into_iter()
    .collect()
});

const CJK_MIN_TOKEN_LENGTH: usize = 2;

fn is_cjk_only(token: &str) -> bool {
    !token.is_empty() && CJK_ONLY_RE.is_match(token)
}

fn has_cjk_char(token: &str) -> bool {
    !token.is_empty() && CJK_CHAR_RE.is_match(token)
}

fn is_ascii_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// `.replace(/['’]s\b/g, '').replace(/['’]/g, '')`.
fn strip_apostrophes(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' || c == '\u{2019}' {
            if i + 1 < chars.len() && chars[i + 1] == 's' && !(i + 2 < chars.len() && is_ascii_word(chars[i + 2])) {
                i += 2;
                continue;
            }
            i += 1;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// `normalizeToken(value)`.
fn normalize_token(value: &str) -> String {
    let stripped: String = value.nfkd().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).collect();
    let raw = strip_apostrophes(&stripped.to_lowercase());
    let letters = NON_LETTERS.replace_all(&raw, "");
    if !letters.is_empty() {
        return letters.into_owned();
    }
    NON_NUMBERS.replace_all(&raw, "").into_owned()
}

fn split_camel_case(value: &str) -> String {
    let a = CAMEL_LOWER_UPPER.replace_all(value, "${1} ${2}");
    CAMEL_UPPER_RUN.replace_all(&a, "${1} ${2}").into_owned()
}

fn is_noise_token(token: &str, min_length: usize) -> bool {
    if token.is_empty() {
        return true;
    }
    let required = if is_cjk_only(token) { CJK_MIN_TOKEN_LENGTH } else { min_length };
    if len16(token) < required {
        return true;
    }
    if STOP_WORDS.contains(token) {
        return true;
    }
    NOISE_PATTERNS.iter().any(|re| re.is_match(token))
}

/// `tokenizeTagTerm(text)`.
fn tokenize_tag_term(text: &str) -> Vec<String> {
    let s = split_camel_case(text);
    let s = HASH_NUM.replace_all(&s, " ${1} ");
    let s = BRACKETS.replace_all(&s, " ");
    WS_SPLIT.split(&s).map(normalize_token).filter(|t| !t.is_empty()).collect()
}

fn split_phrase_parts(segment: &str) -> Vec<String> {
    let mut parts = Vec::new();
    for caps in PAREN_GROUP.captures_iter(segment) {
        for part in PHRASE_DELIMITERS.split(&caps[1]) {
            let t = js_trim(part);
            if !t.is_empty() {
                parts.push(t.to_string());
            }
        }
    }
    let rest = PAREN_GROUP.replace_all(segment, " ");
    for part in PHRASE_DELIMITERS.split(&rest) {
        let t = js_trim(part);
        if !t.is_empty() {
            parts.push(t.to_string());
        }
    }
    parts
}

fn split_structural_chunks(part: &str) -> Vec<String> {
    STRUCTURAL_DELIMITERS
        .split(part)
        .map(|p| js_trim(p).to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

fn is_numeric_only_chunk(text: &str) -> bool {
    NUMERIC_ONLY.is_match(js_trim(text))
}

fn is_joinable_structural_chunk(chunk: &str) -> bool {
    if chunk.is_empty() || is_numeric_only_chunk(chunk) {
        return false;
    }
    let tokens = tokenize_tag_term(chunk);
    tokens.len() == 1 && !is_noise_token(&tokens[0], 2)
}

fn phrase_key(tokens: &[String]) -> String {
    tokens.join("\u{1}")
}

#[derive(Debug, Clone)]
pub struct PathPhrase {
    pub tokens: Vec<String>,
    pub source: &'static str,
    pub raw: String,
    pub kind: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct PrecisionConfig {
    emit_subphrase_singles: bool,
    single_token_min_length: usize,
    folder_only_single_tokens: bool,
}

/// `resolveMatchPrecisionConfig({matchPrecision})`.
pub fn precision_config(match_precision: f64) -> PrecisionConfig {
    let precision = if match_precision.is_finite() { match_precision.clamp(0.0, 1.0) } else { 0.5 };
    // Math.round: halves round toward +Infinity.
    let rounded = (2.0 + (1.0 - precision) * 4.0 + 0.5).floor();
    PrecisionConfig {
        emit_subphrase_singles: precision >= 0.25,
        single_token_min_length: rounded.clamp(2.0, 6.0) as usize,
        folder_only_single_tokens: precision < 0.35,
    }
}

fn add_phrase(
    phrases: &mut Vec<PathPhrase>,
    seen: &mut HashSet<String>,
    raw: &str,
    source: &'static str,
    cfg: &PrecisionConfig,
) {
    if is_numeric_only_chunk(raw) {
        return;
    }
    let tokens = tokenize_tag_term(raw);
    if tokens.is_empty() {
        return;
    }
    let kind = if tokens.len() > 1 { "full" } else { "single" };
    let key = phrase_key(&tokens);
    if seen.insert(key) {
        phrases.push(PathPhrase { tokens: tokens.clone(), source, raw: js_trim(raw).to_string(), kind });
    }
    if tokens.len() > 1 {
        for len in 2..tokens.len() {
            for start in 0..=(tokens.len() - len) {
                let sub = &tokens[start..start + len];
                if sub.iter().any(|t| STOP_WORDS.contains(t.as_str())) {
                    continue;
                }
                if !seen.insert(phrase_key(sub)) {
                    continue;
                }
                phrases.push(PathPhrase { tokens: sub.to_vec(), source, raw: sub.join(" "), kind: "full" });
            }
        }
    }
    if tokens.len() > 1 && cfg.emit_subphrase_singles {
        for token in &tokens {
            if is_noise_token(token, cfg.single_token_min_length) || STOP_WORDS.contains(token.as_str()) {
                continue;
            }
            if !seen.insert(phrase_key(std::slice::from_ref(token))) {
                continue;
            }
            phrases.push(PathPhrase { tokens: vec![token.clone()], source, raw: token.clone(), kind: "subtoken" });
        }
        let last = &tokens[tokens.len() - 1];
        if ALL_DIGITS.is_match(last) && len16(last) >= 2 {
            let bridged = vec![tokens[0].clone(), last.clone()];
            if seen.insert(phrase_key(&bridged)) {
                let raw = format!("{} {}", tokens[0], last);
                phrases.push(PathPhrase { tokens: bridged, source, raw, kind: "full" });
            }
        }
    }
}

fn extract_phrases_from_segment(segment: &str, source: &'static str, cfg: &PrecisionConfig) -> Vec<PathPhrase> {
    let mut phrases = Vec::new();
    let mut seen = HashSet::new();
    let parts = split_phrase_parts(segment);
    for part in &parts {
        let chunks = split_structural_chunks(part);
        for chunk in &chunks {
            add_phrase(&mut phrases, &mut seen, chunk, source, cfg);
        }
        let mut run: Vec<&str> = Vec::new();
        for chunk in &chunks {
            if is_joinable_structural_chunk(chunk) {
                run.push(chunk);
                continue;
            }
            if run.len() >= 2 {
                add_phrase(&mut phrases, &mut seen, &run.join(" "), source, cfg);
            }
            run.clear();
        }
        if run.len() >= 2 {
            add_phrase(&mut phrases, &mut seen, &run.join(" "), source, cfg);
        }
    }
    let mut run: Vec<&str> = Vec::new();
    for part in &parts {
        if !STRUCTURAL_DELIMITERS.is_match(part) && is_joinable_structural_chunk(part) {
            run.push(part);
            continue;
        }
        if run.len() >= 2 {
            add_phrase(&mut phrases, &mut seen, &run.join(" "), source, cfg);
        }
        run.clear();
    }
    if run.len() >= 2 {
        add_phrase(&mut phrases, &mut seen, &run.join(" "), source, cfg);
    }
    phrases
}

/// `stripExtension(filePath)` (UTF-16 slicing).
fn strip_extension(file_path: &str) -> String {
    let normalized = file_path.replace('\\', "/");
    let base = normalized.rsplit('/').next().unwrap_or("");
    let base16: Vec<u16> = base.encode_utf16().collect();
    let dot = base16.iter().rposition(|&u| u == b'.' as u16);
    match dot {
        Some(d) if d > 0 => {
            let full: Vec<u16> = file_path.encode_utf16().collect();
            let cut = full.len() - (base16.len() - d);
            String::from_utf16_lossy(&full[..cut])
        }
        _ => file_path.to_string(),
    }
}

/// `extractPathPhrases(filePath, options).phrases`.
pub fn extract_path_phrases(file_path: &str, cfg: &PrecisionConfig) -> Vec<PathPhrase> {
    let zip = ZIP_MARKER.replace_all(&file_path.replace('\\', "/"), "/").into_owned();
    let without_ext = strip_extension(&zip);
    let mut segments: Vec<&str> = without_ext.split(['/', '\\']).filter(|s| !s.is_empty()).collect();
    let file_name = segments.pop().unwrap_or("");
    let mut phrases = Vec::new();
    for folder in &segments {
        phrases.extend(extract_phrases_from_segment(folder, "folder", cfg));
    }
    phrases.extend(extract_phrases_from_segment(file_name, "file", cfg));
    phrases
}

fn phrase_passes_precision(phrase: &PathPhrase, tag_tokens: &[String], cfg: &PrecisionConfig) -> bool {
    if tag_tokens.len() > 1 {
        return true;
    }
    let compact = tag_tokens.concat();
    if is_cjk_only(&compact) && len16(&compact) >= CJK_MIN_TOKEN_LENGTH {
        return true;
    }
    let token = match phrase.tokens.first() {
        Some(t) if !t.is_empty() => t,
        _ => return false,
    };
    if len16(token) < cfg.single_token_min_length {
        return false;
    }
    let kind = phrase.kind;
    if kind == "subtoken" && !cfg.emit_subphrase_singles {
        return false;
    }
    if cfg.folder_only_single_tokens {
        if kind == "subtoken" {
            return false;
        }
        if phrase.source == "file" {
            return kind == "single" && normalize_token(&phrase.raw) == *token;
        }
    }
    true
}

// ---------------------------------------------------------------------------
// core.ts — tag index + matching
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ParserTag {
    pub id: f64,
    pub meta_id: f64,
    pub name: Option<String>,
    pub synonyms: Option<String>,
}

impl ParserTag {
    pub fn from_row(row: &Value) -> Option<ParserTag> {
        let id = row.get("id")?;
        if id.is_null() {
            return None;
        }
        Some(ParserTag {
            id: js_to_number(id),
            meta_id: row.get("metaId").map(js_to_number).unwrap_or(f64::NAN),
            name: row.get("name").and_then(|v| v.as_str()).map(str::to_string),
            synonyms: row.get("synonyms").and_then(|v| v.as_str()).map(str::to_string),
        })
    }
}

fn get_tag_terms(tag: &ParserTag) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(n) = &tag.name {
        if !n.is_empty() {
            out.push(n.clone());
        }
    }
    for s in tag.synonyms.as_deref().unwrap_or("").split(',') {
        let t = js_trim(s);
        if !t.is_empty() {
            out.push(t.to_string());
        }
    }
    out
}

pub struct TagIndex {
    tags: Vec<ParserTag>,
    by_key: HashMap<String, Vec<(usize, Vec<String>)>>,
    has_cjk_tags: bool,
}

/// `buildTagPathIndex(tags)`.
pub fn build_tag_index(tags: Vec<ParserTag>) -> TagIndex {
    let mut reserved = HashSet::new();
    for tag in &tags {
        for term in get_tag_terms(tag) {
            let tokens = tokenize_tag_term(&term);
            if !tokens.is_empty() {
                reserved.insert(phrase_key(&tokens));
            }
        }
    }
    let mut by_key: HashMap<String, Vec<(usize, Vec<String>)>> = HashMap::new();
    let mut has_cjk_tags = false;
    for (idx, tag) in tags.iter().enumerate() {
        let mut groups: Vec<Vec<String>> = Vec::new();
        let mut seen = HashSet::new();
        for term in get_tag_terms(tag) {
            let tokens = tokenize_tag_term(&term);
            if !tokens.is_empty() && seen.insert(phrase_key(&tokens)) {
                groups.push(tokens.clone());
            }
            if tokens.len() > 1 {
                let compact = tokens.concat();
                if compact.is_empty() {
                    continue;
                }
                let ck = phrase_key(std::slice::from_ref(&compact));
                if reserved.contains(&ck) {
                    continue;
                }
                if seen.insert(ck) {
                    groups.push(vec![compact]);
                }
            }
        }
        for tag_tokens in groups {
            if !has_cjk_tags
                && tag_tokens.len() == 1
                && is_cjk_only(&tag_tokens[0])
                && len16(&tag_tokens[0]) >= CJK_MIN_TOKEN_LENGTH
            {
                has_cjk_tags = true;
            }
            by_key.entry(phrase_key(&tag_tokens)).or_default().push((idx, tag_tokens));
        }
    }
    TagIndex { tags, by_key, has_cjk_tags }
}

#[derive(Debug, Clone)]
pub struct PathTagMatch {
    pub tag_id: f64,
    pub meta_id: f64,
    pub media_id: f64,
    tag_tokens: Vec<String>,
}

fn collect_cjk_substring_keys(token: &str) -> Vec<String> {
    let mut keys = Vec::new();
    if !has_cjk_char(token) || len16(token) < CJK_MIN_TOKEN_LENGTH {
        return keys;
    }
    for m in CJK_RUN_RE.find_iter(token) {
        let run: Vec<u16> = m.as_str().encode_utf16().collect();
        if run.len() < CJK_MIN_TOKEN_LENGTH {
            continue;
        }
        let mut len = run.len();
        while len >= CJK_MIN_TOKEN_LENGTH {
            for start in 0..=(run.len() - len) {
                let sub = String::from_utf16_lossy(&run[start..start + len]);
                if sub == token {
                    continue;
                }
                keys.push(sub);
            }
            len -= 1;
        }
    }
    keys
}

fn push_index_matches(
    matches: &mut Vec<PathTagMatch>,
    phrase: &PathPhrase,
    index: &TagIndex,
    key: &str,
    media_id: f64,
    cfg: &PrecisionConfig,
) {
    let Some(entries) = index.by_key.get(key) else { return };
    for (idx, tag_tokens) in entries {
        if !phrase_passes_precision(phrase, tag_tokens, cfg) {
            continue;
        }
        let tag = &index.tags[*idx];
        matches.push(PathTagMatch { tag_id: tag.id, meta_id: tag.meta_id, media_id, tag_tokens: tag_tokens.clone() });
    }
}

fn is_shorter_prefix_of(shorter: &[String], longer: &[String]) -> bool {
    if shorter.len() < longer.len() && shorter.iter().zip(longer).all(|(a, b)| a == b) {
        return true;
    }
    let a = shorter.concat();
    let b = longer.concat();
    if len16(&a) >= len16(&b) || !is_cjk_only(&a) || !is_cjk_only(&b) {
        return false;
    }
    b.starts_with(&a)
}

fn match_key(m: &PathTagMatch) -> String {
    key3(m.media_id, m.meta_id, m.tag_id)
}

fn apply_longest_match(matches: Vec<PathTagMatch>, prefer_longest: bool) -> Vec<PathTagMatch> {
    if !prefer_longest || matches.len() < 2 {
        return matches;
    }
    let mut groups: Vec<(f64, Vec<PathTagMatch>)> = Vec::new();
    for m in matches {
        match groups.iter_mut().find(|(k, _)| k == &m.meta_id || (k.is_nan() && m.meta_id.is_nan())) {
            Some((_, g)) => g.push(m),
            None => groups.push((m.meta_id, vec![m])),
        }
    }
    let mut result = Vec::new();
    for (_, group) in groups {
        let mut sorted: Vec<&PathTagMatch> = group.iter().collect();
        sorted.sort_by(|a, b| {
            b.tag_tokens
                .len()
                .cmp(&a.tag_tokens.len())
                .then_with(|| len16(&b.tag_tokens.concat()).cmp(&len16(&a.tag_tokens.concat())))
        });
        let mut kept: Vec<&PathTagMatch> = Vec::new();
        for m in sorted {
            if !kept.iter().any(|e| is_shorter_prefix_of(&m.tag_tokens, &e.tag_tokens)) {
                kept.push(m);
            }
        }
        let mut kept_keys: HashSet<String> = kept.iter().map(|m| match_key(m)).collect();
        for m in &group {
            if kept_keys.remove(&match_key(m)) {
                result.push(m.clone());
            }
        }
    }
    result
}

fn dedupe_matches(matches: Vec<PathTagMatch>) -> Vec<PathTagMatch> {
    let mut seen = HashSet::new();
    matches.into_iter().filter(|m| seen.insert(match_key(m))).collect()
}

/// `matchPathToTagsFromPhrasesWithIndex(parsed, mediaId, index, options)`.
pub fn match_phrases(
    phrases: &[PathPhrase],
    media_id: f64,
    index: &TagIndex,
    cfg: &PrecisionConfig,
    prefer_longest: bool,
) -> Vec<PathTagMatch> {
    let mut matches = Vec::new();
    for phrase in phrases {
        push_index_matches(&mut matches, phrase, index, &phrase_key(&phrase.tokens), media_id, cfg);
        if !index.has_cjk_tags {
            continue;
        }
        let mut seen_sub = HashSet::new();
        for token in &phrase.tokens {
            for sub in collect_cjk_substring_keys(token) {
                if !seen_sub.insert(sub.clone()) {
                    continue;
                }
                push_index_matches(&mut matches, phrase, index, &sub, media_id, cfg);
            }
        }
    }
    dedupe_matches(apply_longest_match(matches, prefer_longest))
}

// ---------------------------------------------------------------------------
// regexMeta.ts + pathRegexTagResolver.ts
// ---------------------------------------------------------------------------

fn is_meta_truthy(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(true)) => true,
        Some(Value::Number(n)) => n.as_f64() == Some(1.0),
        Some(Value::String(s)) => s == "1" || s == "true" || s == "TRUE",
        _ => false,
    }
}

fn is_path_regex_meta_eligible(meta: &Value) -> bool {
    if matches!(meta.get("id"), None | Some(Value::Null)) {
        return false;
    }
    if str_or_empty(meta.get("type")) != "array" {
        return false;
    }
    if !is_meta_truthy(meta.get("parser")) {
        return false;
    }
    if js_trim(&str_or_empty(meta.get("pathRegex"))).is_empty() {
        return false;
    }
    match meta.get("pathRegexEnabled") {
        None | Some(Value::Null) => true,
        v => is_meta_truthy(v),
    }
}

#[derive(Debug, Clone)]
pub struct RegexExtract {
    pub meta_id: f64,
    pub tag_name: String,
    pub create_tags: bool,
}

/// `extractPathRegexTagNames(filePath, metas)`.
pub fn extract_path_regex_tag_names(file_path: &str, metas: &[Value]) -> Vec<RegexExtract> {
    let mut out = Vec::new();
    let normalized = file_path.replace('\\', "/");
    for meta in metas {
        if !is_path_regex_meta_eligible(meta) {
            continue;
        }
        let create_tags = match meta.get("pathRegexCreateTags") {
            None | Some(Value::Null) => true,
            v => is_meta_truthy(v),
        };
        let pattern = js_trim(&str_or_empty(meta.get("pathRegex"))).to_string();
        if js_re::compile(&pattern, "iu").is_none() {
            continue;
        }
        let template = match meta.get("pathRegexReplace") {
            None | Some(Value::Null) => String::new(),
            Some(v) => js_string(v),
        };
        let mut names = Vec::new();
        for mm in js_re::match_all(&pattern, "iu", &normalized) {
            names.extend(tag_names_from_regex_match(&mm, &template));
        }
        let meta_id = js_to_number(meta.get("id").unwrap_or(&Value::Null));
        for tag_name in unique_tag_names(names) {
            out.push(RegexExtract { meta_id, tag_name, create_tags });
        }
    }
    out
}

fn normalize_lookup(s: &str) -> String {
    js_trim(s).to_lowercase()
}

/// `getTagLookupTerms(tag)`.
fn tag_lookup_terms(tag: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let name = match tag.get("name") {
        None | Some(Value::Null) => String::new(),
        Some(v) => js_string(v),
    };
    out.push(normalize_lookup(&name));
    for s in str_or_empty(tag.get("synonyms")).split(',') {
        let t = js_trim(s);
        if !t.is_empty() {
            out.push(normalize_lookup(t));
        }
    }
    out.retain(|s| !s.is_empty());
    out
}

fn tags_matching_name<'a>(tags: &'a [Value], meta_id: f64, tag_name: &str) -> Vec<&'a Value> {
    let needle = normalize_lookup(tag_name);
    if needle.is_empty() {
        return Vec::new();
    }
    tags.iter()
        .filter(|t| t.get("metaId").map(js_to_number).unwrap_or(f64::NAN) == meta_id)
        .filter(|t| tag_lookup_terms(t).contains(&needle))
        .collect()
}

/// `findTagByNameOrSynonym(tags, metaId, tagName)`.
pub fn find_tag_by_name_or_synonym(tags: &[Value], meta_id: f64, tag_name: &str) -> Option<Value> {
    let m = tags_matching_name(tags, meta_id, tag_name);
    if m.len() == 1 {
        Some(m[0].clone())
    } else {
        None
    }
}

/// `hasAmbiguousTagName(tags, metaId, tagName)`.
pub fn has_ambiguous_tag_name(tags: &[Value], meta_id: f64, tag_name: &str) -> bool {
    tags_matching_name(tags, meta_id, tag_name).len() > 1
}

fn create_tag(conn: &Connection, meta_id: f64, name: &str, synonyms: Option<Value>) -> DbResult<Value> {
    let mut item = Map::new();
    item.insert("metaId".into(), num(meta_id));
    item.insert("name".into(), Value::String(name.to_string()));
    if let Some(s) = synonyms {
        item.insert("synonyms".into(), s);
    }
    let created = tags_repo::bulk_create(conn, &[item]).map_err(db_err)?;
    Ok(created.as_array().and_then(|a| a.first().cloned()).unwrap_or(Value::Null))
}

/// `resolvePathRegexTagExtracts(extracts, tags, {createTag})` → `(tagId, metaId)`.
fn resolve_path_regex_tag_extracts(
    conn: &Connection,
    extracts: &[RegexExtract],
    tags: &mut Vec<Value>,
) -> DbResult<Vec<(f64, f64)>> {
    let mut resolved = Vec::new();
    let mut seen = HashSet::new();
    for ex in extracts {
        let meta_id = ex.meta_id;
        let tag_name = js_trim(&ex.tag_name).to_string();
        if meta_id == 0.0 || meta_id.is_nan() || tag_name.is_empty() {
            continue;
        }
        let dedupe = format!("{}:{}", js_number_to_string(meta_id), normalize_lookup(&tag_name));
        if seen.contains(&dedupe) {
            continue;
        }
        let tag = match find_tag_by_name_or_synonym(tags, meta_id, &tag_name) {
            Some(t) => t,
            None => {
                if has_ambiguous_tag_name(tags, meta_id, &tag_name) || !ex.create_tags {
                    continue;
                }
                let t = create_tag(conn, meta_id, &tag_name, None)?;
                if matches!(t.get("id"), None | Some(Value::Null)) {
                    continue;
                }
                tags.push(t.clone());
                t
            }
        };
        let tag_id = js_to_number(tag.get("id").unwrap_or(&Value::Null));
        if tag_id == 0.0 || tag_id.is_nan() {
            continue;
        }
        seen.insert(dedupe);
        resolved.push((tag_id, meta_id));
    }
    Ok(resolved)
}

// ---------------------------------------------------------------------------
// parsePathTags
// ---------------------------------------------------------------------------

/// `parsePathTags` controller body (after validation). `paths` are the
/// validated `{path, mediaId, ...}` objects.
pub fn parse_path_tags(conn: &Connection, body: &Map<String, Value>) -> DbResult<Value> {
    let paths: Vec<Value> = body.get("paths").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let overrides = match body.get("settings") {
        Some(Value::Object(m)) => m.clone(),
        _ => Map::new(),
    };
    let settings = get_parser_settings(conn, &overrides)?;
    let metas = meta_repo::find_all(conn).map_err(db_err)?;
    let metas = metas.as_array().cloned().unwrap_or_default();
    let parser_metas: Vec<Value> =
        metas.iter().filter(|m| m.get("parser").map(js_boolean).unwrap_or(false)).cloned().collect();
    let parser_meta_ids: Vec<f64> =
        parser_metas.iter().map(|m| js_to_number(m.get("id").unwrap_or(&Value::Null))).collect();
    let requested: Option<Vec<f64>> = match body.get("metaIds") {
        Some(Value::Array(a)) if !a.is_empty() => Some(a.iter().map(js_to_number).collect()),
        _ => None,
    };
    let meta_ids: Vec<f64> = match &requested {
        Some(r) => parser_meta_ids.iter().copied().filter(|id| r.contains(id)).collect(),
        None => parser_meta_ids.clone(),
    };
    let int_ids: Vec<i64> = meta_ids.iter().map(|f| *f as i64).collect();
    let mut tags = tags_repo::find_by_meta_ids(conn, &int_ids).map_err(db_err)?;
    let regex_metas: Vec<Value> = parser_metas
        .iter()
        .filter(|m| match &requested {
            Some(r) => r.contains(&js_to_number(m.get("id").unwrap_or(&Value::Null))),
            None => true,
        })
        .cloned()
        .collect();

    let eligible: Vec<(String, f64)> = paths
        .iter()
        .filter(|item| {
            item.get("path").map(js_boolean).unwrap_or(false) && item.get("mediaId").map(js_boolean).unwrap_or(false)
        })
        .map(|item| (js_string(item.get("path").unwrap()), js_to_number(item.get("mediaId").unwrap())))
        .collect();

    // matchPathsToTags: filterEligibleTags (parser metas ∩ requested) + toParserTags.
    let parser_set: Vec<f64> = parser_meta_ids.clone();
    let eligible_tags: Vec<ParserTag> = tags
        .iter()
        .filter(|t| {
            let mid = t.get("metaId").map(js_to_number).unwrap_or(f64::NAN);
            parser_set.contains(&mid) && requested.as_ref().map(|r| r.contains(&mid)).unwrap_or(true)
        })
        .filter_map(ParserTag::from_row)
        .collect();
    let cfg = precision_config(settings.match_precision);
    let prefer = settings.prefer_longest_match;
    let index = build_tag_index(eligible_tags);

    let mut order: Vec<String> = Vec::new();
    let mut merged: HashMap<String, (f64, f64, f64)> = HashMap::new();
    let mut put = |key: String, v: (f64, f64, f64), order: &mut Vec<String>| {
        if merged.insert(key.clone(), v).is_none() {
            order.push(key);
        }
    };
    for (path, media_id) in &eligible {
        if path.is_empty() {
            continue;
        }
        let phrases = extract_path_phrases(path, &cfg);
        for m in match_phrases(&phrases, *media_id, &index, &cfg, prefer) {
            let falsy = |f: f64| f == 0.0 || f.is_nan();
            if falsy(m.media_id) || falsy(m.tag_id) || falsy(m.meta_id) {
                continue;
            }
            put(key3(m.media_id, m.meta_id, m.tag_id), (m.media_id, m.tag_id, m.meta_id), &mut order);
        }
    }
    for (path, media_id) in &eligible {
        let extracts = extract_path_regex_tag_names(path, &regex_metas);
        if extracts.is_empty() {
            continue;
        }
        for (tag_id, meta_id) in resolve_path_regex_tag_extracts(conn, &extracts, &mut tags)? {
            put(key3(*media_id, meta_id, tag_id), (*media_id, tag_id, meta_id), &mut order);
        }
    }
    Ok(Value::Array(
        order
            .iter()
            .map(|k| {
                let (m, t, me) = merged[k];
                json!({"mediaId": num(m), "tagId": num(t), "metaId": num(me)})
            })
            .collect(),
    ))
}

// ---------------------------------------------------------------------------
// parseLibraryTags status / preview / apply
// ---------------------------------------------------------------------------

fn parser_metas(conn: &Connection) -> DbResult<Vec<Value>> {
    let metas = meta_repo::find_all(conn).map_err(db_err)?;
    Ok(metas
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|m| m.get("parser").map(js_boolean).unwrap_or(false))
        .collect())
}

fn meta_name(m: &Value) -> String {
    str_or_empty(m.get("name"))
}

/// `getParseLibraryTagsStatus(db)`.
pub fn parse_library_tags_status(conn: &Connection) -> DbResult<Value> {
    let metas = parser_metas(conn)?;
    let list: Vec<Value> = metas
        .iter()
        .map(|m| json!({"id": num(js_to_number(m.get("id").unwrap_or(&Value::Null))), "name": meta_name(m)}))
        .collect();
    let ids: Vec<i64> = metas.iter().map(|m| js_to_number(m.get("id").unwrap_or(&Value::Null)) as i64).collect();
    let tags = tags_repo::find_by_meta_ids(conn, &ids).map_err(db_err)?;
    let total = media_repo::count_all(conn).map_err(db_err)?;
    Ok(json!({"totalMedia": total, "parserMetas": list, "parserTags": tags.len()}))
}

fn summary(total: usize, with_new: usize, new_tags: usize, proposed: usize, stopped: bool) -> Value {
    json!({
        "totalMedia": total,
        "mediaWithNewTags": with_new,
        "totalNewTags": new_tags,
        "totalProposedTags": proposed,
        "stopped": stopped,
    })
}

/// `iterateParseLibraryTagsPreview(db, {settings, shouldStop, mediaIds})`;
/// `emit` returns false once the client is gone (`shouldStop`).
pub fn iterate_parse_library_tags_preview(
    conn: &Connection,
    settings: &ParserSettings,
    media_ids: Option<Vec<f64>>,
    emit: &mut dyn FnMut(Value) -> bool,
) -> DbResult<()> {
    let metas = parser_metas(conn)?;
    let parser_ids: Vec<f64> = metas.iter().map(|m| js_to_number(m.get("id").unwrap_or(&Value::Null))).collect();
    if parser_ids.is_empty() {
        emit(json!({"type": "complete", "summary": summary(0, 0, 0, 0, false), "items": []}));
        return Ok(());
    }
    let mut meta_names: HashMap<String, String> = HashMap::new();
    for m in &metas {
        let id = js_number_to_string(js_to_number(m.get("id").unwrap_or(&Value::Null)));
        meta_names.insert(id, meta_name(m));
    }
    let int_ids: Vec<i64> = parser_ids.iter().map(|f| *f as i64).collect();
    let tags = tags_repo::find_by_meta_ids(conn, &int_ids).map_err(db_err)?;
    let mut tag_by_id: HashMap<String, Value> = HashMap::new();
    for t in &tags {
        tag_by_id.insert(js_number_to_string(js_to_number(t.get("id").unwrap_or(&Value::Null))), t.clone());
    }
    let ph = vec!["?"; int_ids.len()].join(", ");
    let mut current: HashSet<String> = HashSet::new();
    {
        let sql = format!("SELECT mediaId, tagId, metaId FROM tagsInMedia WHERE metaId IN ({ph})");
        let mut stmt = conn.prepare(&sql).map_err(db_err)?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(int_ids.iter()), |r| {
                Ok((r.get::<_, Option<f64>>(0)?, r.get::<_, Option<f64>>(1)?, r.get::<_, Option<f64>>(2)?))
            })
            .map_err(db_err)?;
        for row in rows {
            let (m, t, me) = row.map_err(db_err)?;
            current.insert(key3(m.unwrap_or(0.0), me.unwrap_or(0.0), t.unwrap_or(0.0)));
        }
    }
    let cfg = precision_config(settings.match_precision);
    let prefer = settings.prefer_longest_match;
    let index = build_tag_index(tags.iter().filter_map(ParserTag::from_row).collect());

    let mut all: Vec<(i64, Option<String>)> = Vec::new();
    {
        let mut stmt = conn.prepare("SELECT id, path FROM media ORDER BY id ASC").map_err(db_err)?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?))).map_err(db_err)?;
        for r in rows {
            all.push(r.map_err(db_err)?);
        }
    }
    let items_src: Vec<(i64, Option<String>)> = match media_ids {
        Some(ids) if !ids.is_empty() => {
            let set: Vec<f64> = ids.into_iter().filter(|id| id.is_finite() && *id > 0.0).collect();
            if set.is_empty() {
                all
            } else {
                all.into_iter().filter(|(id, _)| set.contains(&(*id as f64))).collect()
            }
        }
        _ => all,
    };
    let total = items_src.len();
    let mut items: Vec<Value> = Vec::new();
    let mut total_new = 0usize;
    let mut total_proposed = 0usize;

    for (processed, (media_id, path)) in items_src.iter().enumerate() {
        let file_path = path.clone().unwrap_or_default();
        let phrases = extract_path_phrases(&file_path, &cfg);
        let matches = match_phrases(&phrases, *media_id as f64, &index, &cfg, prefer);

        let mut seen_keys = HashSet::new();
        let mut tags_out: Vec<Value> = Vec::new();
        let mut new_count = 0usize;
        let mut any_new = false;
        let mut push = |tag_id: f64, meta_id: f64, tag_name: String, is_new: bool, will_create: bool| {
            let key = if will_create {
                format!("new:{}:{}", js_number_to_string(meta_id), js_trim(&tag_name).to_lowercase())
            } else {
                format!("id:{}:{}", js_number_to_string(meta_id), js_number_to_string(tag_id))
            };
            if !seen_keys.insert(key) {
                return;
            }
            if is_new {
                new_count += 1;
                any_new = true;
            }
            let meta_name = meta_names
                .get(&js_number_to_string(meta_id))
                .filter(|s| !s.is_empty())
                .cloned()
                .unwrap_or_else(|| js_number_to_string(meta_id));
            tags_out.push(json!({
                "tagId": num(tag_id),
                "metaId": num(meta_id),
                "tagName": tag_name,
                "metaName": meta_name,
                "isNew": is_new,
                "willCreate": will_create,
            }));
        };
        for m in &matches {
            let tag = tag_by_id.get(&js_number_to_string(m.tag_id));
            let name = match tag.and_then(|t| t.get("name")) {
                Some(v) if js_boolean(v) => js_string(v),
                _ => js_number_to_string(m.tag_id),
            };
            let key = key3(*media_id as f64, m.meta_id, m.tag_id);
            push(m.tag_id, m.meta_id, name, !current.contains(&key), false);
        }
        for ex in extract_path_regex_tag_names(&file_path, &metas) {
            let meta_id = ex.meta_id;
            if let Some(existing) = find_tag_by_name_or_synonym(&tags, meta_id, &ex.tag_name) {
                if !matches!(existing.get("id"), None | Some(Value::Null)) {
                    let tag_id = js_to_number(&existing["id"]);
                    let key = key3(*media_id as f64, meta_id, tag_id);
                    let name = match existing.get("name") {
                        Some(v) if js_boolean(v) => js_string(v),
                        _ => ex.tag_name.clone(),
                    };
                    push(tag_id, meta_id, name, !current.contains(&key), false);
                    continue;
                }
            }
            if !ex.create_tags || has_ambiguous_tag_name(&tags, meta_id, &ex.tag_name) {
                continue;
            }
            push(0.0, meta_id, ex.tag_name.clone(), true, true);
        }
        total_new += new_count;
        total_proposed += tags_out.len();

        if any_new {
            let item = json!({"mediaId": media_id, "path": file_path, "tags": tags_out});
            items.push(item.clone());
            if !emit(json!({"type": "item", "item": item})) {
                return Ok(());
            }
        }
        if processed == 0 || processed + 1 == total || processed % 100 == 0 {
            let ev = json!({"type": "progress", "processed": processed + 1, "total": total, "current": file_path});
            if !emit(ev) {
                return Ok(());
            }
        }
    }
    let with_new = items.len();
    emit(json!({
        "type": "complete",
        "summary": summary(total, with_new, total_new, total_proposed, false),
        "items": items,
    }));
    Ok(())
}

/// `applyParseLibraryTags(db, assignments)` over validated assignment objects.
pub fn apply_parse_library_tags(conn: &Connection, assignments: &[Value]) -> DbResult<Value> {
    let mut order: Vec<String> = Vec::new();
    let mut unique: HashMap<String, (i64, i64, i64)> = HashMap::new();
    let mut by_meta: HashMap<String, Vec<Value>> = HashMap::new();
    for item in assignments {
        let media_id = item.get("mediaId").map(js_to_number).unwrap_or(f64::NAN);
        let meta_id = item.get("metaId").map(js_to_number).unwrap_or(f64::NAN);
        let falsy = |f: f64| f == 0.0 || f.is_nan();
        if falsy(media_id) || falsy(meta_id) {
            continue;
        }
        let mut tag_id = match item.get("tagId") {
            Some(v) if js_boolean(v) => js_to_number(v),
            _ => 0.0,
        };
        let tag_name = js_trim(&str_or_empty(item.get("tagName"))).to_string();
        let will_create = item.get("willCreate").map(js_boolean).unwrap_or(false) || tag_id <= 0.0;
        if will_create {
            if tag_name.is_empty() {
                continue;
            }
            let mk = js_number_to_string(meta_id);
            if !by_meta.contains_key(&mk) {
                let list = tags_repo::find_by_meta_ids(conn, &[meta_id as i64]).map_err(db_err)?;
                by_meta.insert(mk.clone(), list);
            }
            let list = by_meta.get_mut(&mk).unwrap();
            let tag = match find_tag_by_name_or_synonym(list, meta_id, &tag_name) {
                Some(t) => t,
                None => {
                    if has_ambiguous_tag_name(list, meta_id, &tag_name) {
                        continue;
                    }
                    let synonyms = match item.get("synonyms") {
                        None | Some(Value::Null) => Value::Null,
                        Some(v) => {
                            let s = js_trim(&js_string(v)).to_string();
                            if s.is_empty() {
                                Value::Null
                            } else {
                                Value::String(s)
                            }
                        }
                    };
                    let t = create_tag(conn, meta_id, &tag_name, Some(synonyms))?;
                    list.push(t.clone());
                    t
                }
            };
            tag_id = js_to_number(tag.get("id").unwrap_or(&Value::Null));
        }
        if tag_id == 0.0 || tag_id.is_nan() {
            continue;
        }
        let key = key3(media_id, meta_id, tag_id);
        if unique.insert(key.clone(), (media_id as i64, tag_id as i64, meta_id as i64)).is_none() {
            order.push(key);
        }
    }
    if order.is_empty() {
        return Ok(json!({"applied": 0}));
    }
    let rows: Vec<(i64, i64, i64)> = order.iter().map(|k| unique[k]).collect();
    let mut applied = 0usize;
    for chunk in rows.chunks(500) {
        tags_in_media::bulk_create(conn, chunk).map_err(db_err)?;
        applied += chunk.len();
    }
    Ok(json!({"applied": applied}))
}

// ---------------------------------------------------------------------------
// tagSuggesterPhrases.ts + tagSuggester.ts
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Suggestion {
    pub word: String,
    pub occurrences: f64,
    pub sample: String,
    pub words: f64,
    pub docs: f64,
    pub cluster: Vec<String>,
}

struct Candidate {
    word: String,
    sample: String,
    words: f64,
    weight: f64,
}

/// `getCandidatePhrases(filePath, {folderWeight, maxWords})`.
fn get_candidate_phrases(file_path: &str, folder_weight: f64, max_words_opt: f64) -> Vec<Candidate> {
    let (tokens, folders) = tokenize_file_path_with_folders(file_path, folder_weight, 1.0);
    let mut group_order: Vec<String> = Vec::new();
    let mut grouped: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, t) in tokens.iter().enumerate() {
        let key = format!("{}:{}", t.source, t.segment);
        if !grouped.contains_key(&key) {
            group_order.push(key.clone());
        }
        grouped.entry(key).or_default().push(i);
    }
    // Math.min(Math.max(1, Number(maxWords || 3)), 3)
    let mw = if max_words_opt == 0.0 || max_words_opt.is_nan() { 3.0 } else { max_words_opt };
    let max_words = mw.max(1.0).min(3.0);
    let mut out = Vec::new();
    for key in &group_order {
        let entries = &grouped[key];
        let mut size = 1usize;
        while (size as f64) <= max_words {
            if entries.len() >= size {
                for i in 0..=(entries.len() - size) {
                    let pe: Vec<&_> = entries[i..i + size].iter().map(|&j| &tokens[j]).collect();
                    let word = pe.iter().map(|e| e.token.as_str()).collect::<Vec<_>>().join(" ");
                    let weight = pe.iter().fold(0.0, |s, e| s + e.weight) / size as f64;
                    out.push(Candidate { word, sample: pe[0].segment.clone(), words: size as f64, weight });
                }
            }
            size += 1;
        }
    }
    if max_words >= 2.0 && folders.len() >= 2 {
        let l = &folders[folders.len() - 2];
        let r = &folders[folders.len() - 1];
        let left: Vec<_> = tokens.iter().filter(|e| e.source == "folder" && &e.segment == l).collect();
        let right: Vec<_> = tokens.iter().filter(|e| e.source == "folder" && &e.segment == r).collect();
        if left.len() == 1 && right.len() == 1 {
            out.push(Candidate {
                word: format!("{} {}", left[0].token, right[0].token),
                sample: format!("{l}/{r}"),
                words: 2.0,
                weight: (left[0].weight + right[0].weight) / 2.0,
            });
        }
    }
    out
}

fn suggestion_score(s: &Suggestion) -> f64 {
    let words = if s.words.is_nan() || s.words == 0.0 { 1.0 } else { s.words }.max(1.0);
    let occ = if s.occurrences.is_nan() { 0.0 } else { s.occurrences };
    let docs = if s.docs.is_nan() || s.docs == 0.0 { 1.0 } else { s.docs }.max(1.0);
    let multi_doc = if words > 1.0 && docs >= 2.0 { 2.0 + 0.75 * (docs - 2.0).min(8.0) } else { 1.0 };
    let multi_base = if words > 1.0 { 2.5 + 0.5 * (words - 1.0) } else { 1.0 };
    let numeric = if words == 1.0 && ALL_DIGITS.is_match(&s.word) { 0.3 } else { 1.0 };
    occ * multi_base * multi_doc * numeric
}

/// `compareSuggestions(a, b)`.
fn compare_suggestions(a: &Suggestion, b: &Suggestion) -> Ordering {
    let d = suggestion_score(b) - suggestion_score(a);
    if d != 0.0 && !d.is_nan() {
        return if d > 0.0 { Ordering::Greater } else { Ordering::Less };
    }
    let w = |v: f64| if v == 0.0 || v.is_nan() { 1.0 } else { v };
    let wd = w(b.words) - w(a.words);
    if wd != 0.0 {
        return if wd > 0.0 { Ordering::Greater } else { Ordering::Less };
    }
    let dz = |v: f64| if v.is_nan() { 0.0 } else { v };
    let dd = dz(b.docs) - dz(a.docs);
    if dd != 0.0 {
        return if dd > 0.0 { Ordering::Greater } else { Ordering::Less };
    }
    locale_compare(&a.word, &b.word)
}

fn pick_top(mut candidates: Vec<Suggestion>, limit: f64) -> Vec<Suggestion> {
    let capped = if limit.is_nan() { 0.0 } else { limit.floor().max(0.0) };
    if capped == 0.0 || candidates.is_empty() {
        return Vec::new();
    }
    candidates.sort_by(compare_suggestions);
    candidates.truncate(capped.min(usize::MAX as f64) as usize);
    candidates
}

fn count_path_tokens(paths: &[String], folder_weight: f64, max_words: f64) -> Vec<Suggestion> {
    let mut order: Vec<String> = Vec::new();
    let mut map: HashMap<String, Suggestion> = HashMap::new();
    for path in paths {
        let mut seen_in_path = HashSet::new();
        for c in get_candidate_phrases(path, folder_weight, max_words) {
            let first_in_path = seen_in_path.insert(c.word.clone());
            match map.get_mut(&c.word) {
                Some(s) => {
                    s.occurrences += c.weight;
                    if first_in_path {
                        s.docs += 1.0;
                    }
                }
                None => {
                    order.push(c.word.clone());
                    map.insert(
                        c.word.clone(),
                        Suggestion {
                            word: c.word.clone(),
                            occurrences: c.weight,
                            sample: c.sample,
                            words: c.words,
                            docs: 1.0,
                            cluster: Vec::new(),
                        },
                    );
                }
            }
        }
    }
    let mut out: Vec<Suggestion> = order.into_iter().map(|w| map.remove(&w).unwrap()).collect();
    out.sort_by(compare_suggestions);
    out
}

/// `cleanComparable(value)` — `/[^a-zа-яё0-9]/giu` removed, then lowercased.
fn clean_comparable(value: &str) -> String {
    static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)[^a-z\x{0430}-\x{044f}\x{0451}0-9]").unwrap());
    RE.replace_all(value, "").to_lowercase()
}

/// `getTagLookupNames(tag)`.
fn tag_lookup_names(tag: &Value) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let primary = normalize_lookup(&match tag.get("name") {
        None | Some(Value::Null) => String::new(),
        Some(v) => js_string(v),
    });
    if !primary.is_empty() {
        names.push(primary);
    }
    if let Some(s) = tag.get("synonyms").filter(|v| js_boolean(v)) {
        for syn in js_string(s).split(',') {
            let n = normalize_lookup(syn);
            if !n.is_empty() && !names.contains(&n) {
                names.push(n);
            }
        }
    }
    names
}

fn filter_existing_tags(candidates: Vec<Suggestion>, tags: &[Value]) -> Vec<Suggestion> {
    let mut existing = HashSet::new();
    for tag in tags {
        for name in tag_lookup_names(tag) {
            existing.insert(clean_comparable(&name));
        }
    }
    candidates
        .into_iter()
        .filter(|c| {
            let n = normalize_lookup(&c.word);
            !n.is_empty() && !existing.contains(&clean_comparable(&n))
        })
        .collect()
}

fn filter_banned(candidates: Vec<Suggestion>, raw: &str) -> Vec<Suggestion> {
    if candidates.is_empty() || raw.is_empty() {
        return candidates;
    }
    let banned: Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(_) => return candidates,
    };
    let Some(list) = banned.as_array().filter(|a| !a.is_empty()) else { return candidates };
    let mut set = HashSet::new();
    for entry in list {
        let phrase = js_trim(&str_or_empty(Some(entry))).to_string();
        if !phrase.is_empty() {
            set.insert(clean_comparable(&phrase));
        }
    }
    candidates.into_iter().filter(|c| !set.contains(&clean_comparable(&c.word))).collect()
}

/// Inputs of `suggestTagsFromMedia` after the controller's merging.
pub struct SuggestOptions {
    /// `settings.limit` (raw value: `req.query.limit ?? req.body?.limit`).
    pub limit: Option<Value>,
    /// `req.body?.maxWords || 3`.
    pub max_words: f64,
    /// `req.body?.excludeExisting` (`None` = undefined).
    pub exclude_existing: Option<bool>,
}

/// Embedder used by the `useML` clustering branch (MiniLM sentence vectors).
pub type Embedder<'a> = dyn FnMut(&str) -> Result<Vec<f32>, String> + 'a;

fn cosine_similarity(a: &[f32], b: &[f32]) -> f64 {
    if a.is_empty() || b.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    let (mut dot, mut na, mut nb) = (0.0f64, 0.0f64, 0.0f64);
    for i in 0..a.len() {
        let (x, y) = (a[i] as f64, b[i] as f64);
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    if na == 0.0 || nb == 0.0 {
        return 0.0;
    }
    dot / (na.sqrt() * nb.sqrt())
}

fn cluster_candidates(
    candidates: Vec<Suggestion>,
    settings: &ParserSettings,
    embed: &mut Embedder<'_>,
) -> Result<Vec<Suggestion>, String> {
    if !settings.use_ml {
        return Ok(candidates
            .into_iter()
            .map(|mut c| {
                c.cluster = vec![c.word.clone()];
                c
            })
            .collect());
    }
    let threshold = if settings.cluster_threshold == 0.0 || settings.cluster_threshold.is_nan() {
        0.88
    } else {
        settings.cluster_threshold
    };
    struct Cl {
        s: Suggestion,
        best_occ: f64,
        embedding: Vec<f32>,
    }
    let mut clusters: Vec<Cl> = Vec::new();
    for c in candidates {
        let sample = if c.sample.is_empty() { c.word.clone() } else { c.sample.clone() };
        if c.words > 1.0 {
            clusters.push(Cl {
                s: Suggestion { sample, docs: if c.docs == 0.0 { 1.0 } else { c.docs }, cluster: vec![c.word.clone()], ..c.clone() },
                best_occ: c.occurrences,
                embedding: Vec::new(),
            });
            continue;
        }
        let embedding = embed(&c.word)?;
        let found = clusters
            .iter_mut()
            .find(|cl| cl.s.words == c.words && cosine_similarity(&embedding, &cl.embedding) >= threshold);
        match found {
            Some(cl) => {
                cl.s.occurrences += c.occurrences;
                cl.s.docs += c.docs;
                cl.s.cluster.push(c.word.clone());
                let best = if cl.best_occ == 0.0 || cl.best_occ.is_nan() { cl.best_occ } else { cl.best_occ };
                if c.occurrences > best {
                    cl.s.word = c.word.clone();
                    if !c.sample.is_empty() {
                        cl.s.sample = c.sample.clone();
                    }
                    cl.best_occ = c.occurrences;
                }
            }
            None => clusters.push(Cl {
                s: Suggestion { sample, docs: if c.docs == 0.0 { 1.0 } else { c.docs }, cluster: vec![c.word.clone()], ..c.clone() },
                best_occ: c.occurrences,
                embedding,
            }),
        }
    }
    let mut out: Vec<Suggestion> = clusters.into_iter().map(|c| c.s).collect();
    out.sort_by(compare_suggestions);
    Ok(out)
}

/// `suggestTagsFromMedia(db, media, {...settings, limit, maxWords, excludeExisting})`.
pub fn suggest_tags_from_media(
    conn: &Connection,
    paths: &[String],
    settings: &ParserSettings,
    opts: &SuggestOptions,
    embed: &mut Embedder<'_>,
) -> Result<Vec<Suggestion>, String> {
    // Math.max(1, Number(settings.limit || 1000))
    let raw_limit = match &opts.limit {
        Some(v) if js_boolean(v) => js_to_number(v),
        _ => 1000.0,
    };
    let limit = if raw_limit.is_nan() { f64::NAN } else { raw_limit.max(1.0) };
    let fw = if settings.folder_weight == 0.0 || settings.folder_weight.is_nan() { 1.5 } else { settings.folder_weight };
    let mut candidates = count_path_tokens(paths, fw, opts.max_words);
    if opts.exclude_existing != Some(false) {
        let tags = tags_repo::find_all_lookup(conn).map_err(db_err)?;
        candidates = filter_existing_tags(candidates, &tags);
    }
    let ban = settings_repo::find_by_option(conn, "tagSuggestionBanList").map_err(db_err)?;
    let ban_raw = str_or_empty(ban.get("value"));
    candidates = filter_banned(candidates, &ban_raw);
    let pool = if limit.is_nan() { f64::NAN } else { (limit * 4.0).max(limit) };
    candidates = pick_top(candidates, pool);
    let clustered = cluster_candidates(candidates, settings, embed)?;
    let mapped: Vec<Suggestion> = clustered
        .into_iter()
        .map(|mut s| {
            if s.docs == 0.0 || s.docs.is_nan() {
                s.docs = 1.0;
            }
            s
        })
        .collect();
    Ok(pick_top(mapped, limit))
}

/// The `{words, suggestions}` response body.
pub fn suggestions_response(list: &[Suggestion]) -> Value {
    let words: Vec<Value> = list
        .iter()
        .map(|s| {
            let occ = if s.occurrences.is_nan() || s.occurrences == 0.0 { 0.0 } else { s.occurrences };
            json!([s.word, num((occ + 0.5).floor())])
        })
        .collect();
    let suggestions: Vec<Value> = list
        .iter()
        .map(|s| {
            json!({
                "word": s.word,
                "occurrences": num(s.occurrences),
                "sample": s.sample,
                "words": num(s.words),
                "docs": num(s.docs),
                "cluster": s.cluster,
            })
        })
        .collect();
    json!({"words": words, "suggestions": suggestions})
}

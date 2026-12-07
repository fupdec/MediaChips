//! Port of `api/services/globalSearch.js` + its helper modules
//! (`globalSearchMerge.js`, `globalSearchScope.js`, `ftsQuery.js`,
//! `shared/globalSearchMatch.js`, `textContentIndex.buildContentSnippet`,
//! `utils/uniqueIds.js`) — the global-search engine behind the three
//! `POST /api/home/search*` endpoints.
//!
//! Output is byte-for-byte with the compiled Node: media rows are kept as
//! order-preserving `serde_json::Map`s and mutated with `insert`/`remove`
//! exactly where the JS spreads/deletes keys (`matchedTagIds`/`bookmark`/
//! `textContentBody` are always the LAST selected column, so `remove` never
//! reorders); tags emit through a fixed-order struct that drops
//! `matchedSynonyms`/`matchedBookmark` when absent, mirroring `JSON.stringify`
//! omitting `undefined`. FTS paths `ORDER BY bm25(...)`; LIKE paths have no
//! `ORDER BY` — both the Node oracle and this crate read the same seed DB so
//! identical SQL yields identical row order.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use regex::Regex;
use rusqlite::Connection;
use serde_json::{json, Map, Value};

use crate::services::home_media::MEDIA_NOT_IN_TRASH_SQL;
use crate::services::media_items_loader::{
    js_number_from_f64, js_number_of, js_value_to_string, number_finite_i64, query_all,
};
use crate::validation::type_name;

// ---------------------------------------------------------------------------
// SQL fragments (globalSearch.js / globalSearchScope.js)
// ---------------------------------------------------------------------------

const MEDIA_SEARCH_SELECT: &str = "SELECT media.id,\n            media.name,\n            media.mediaTypeId,\n            media.path,\n            COALESCE(videoMetadata.width, imageMetadata.width) AS width,\n            COALESCE(videoMetadata.height, imageMetadata.height) AS height";
const TAG_SEARCH_SELECT: &str = "SELECT tags.id,\n            tags.name,\n            tags.metaId,\n            tags.synonyms";

const PINNED_MEDIA_JOIN: &str = "INNER JOIN (\n       SELECT mediaId AS pinnedMediaId\n       FROM tagsInMedia\n       WHERE tagId IN (:pinnedTagIds)\n       GROUP BY mediaId\n       HAVING COUNT(DISTINCT tagId) = :pinnedTagCount\n     ) pinnedMedia ON pinnedMedia.pinnedMediaId = media.id";
const COOCCURRING_TAG_CLAUSE: &str = "AND tags.id IN (\n       SELECT DISTINCT tim.tagId\n       FROM tagsInMedia tim\n       WHERE tim.mediaId IN (\n         SELECT mediaId\n         FROM tagsInMedia\n         WHERE tagId IN (:pinnedTagIds)\n         GROUP BY mediaId\n         HAVING COUNT(DISTINCT tagId) = :pinnedTagCount\n       )\n     )\n     AND tags.id NOT IN (:pinnedTagIds)";

const GLOBAL_SEARCH_MAX_LIMIT: i64 = 200;
const GLOBAL_SEARCH_DEFAULT_LIMIT: i64 = 50;

// ---------------------------------------------------------------------------
// JS-faithful scalar helpers
// ---------------------------------------------------------------------------

/// `!!v` for the scalar shapes global search inspects.
fn value_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// `String(v || '')` — falsy (null / "" / 0 / false) → "".
fn js_string_or_empty(v: &Value) -> String {
    if value_truthy(v) {
        js_value_to_string(v)
    } else {
        String::new()
    }
}

/// `row.X == null ? null : String(row.X)` → `Value::Null` or `Value::String`.
fn string_or_null(v: Option<&Value>) -> Value {
    match v {
        None | Some(Value::Null) => Value::Null,
        Some(val) => Value::String(js_value_to_string(val)),
    }
}

/// `row.X == null ? null : Number(row.X)` → `Value::Null` or numeric
/// (`NaN` serializes as `null`, matching `JSON.stringify`).
fn number_or_null(v: Option<&Value>) -> Value {
    match v {
        None | Some(Value::Null) => Value::Null,
        Some(val) => js_number_from_f64(js_number_of(val).unwrap_or(f64::NAN)),
    }
}

// ---------------------------------------------------------------------------
// Tokenization + matching (shared/globalSearchMatch.js)
// ---------------------------------------------------------------------------

fn word_split_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[^\p{L}\p{N}]+").unwrap())
}
fn camel_lower_upper_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"([\p{Ll}\p{N}])(\p{Lu})").unwrap())
}
fn camel_upper_run_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(\p{Lu}+)(\p{Lu}\p{Ll})").unwrap())
}

/// `splitGlobalSearchTokens` — camelCase boundaries on both the spaced and raw
/// forms, lowercased, split on non-alphanumerics, deduped keeping first order.
fn split_global_search_tokens(text: &str) -> Vec<String> {
    if text.trim().is_empty() {
        return Vec::new();
    }
    let s1 = camel_lower_upper_re().replace_all(text, "${1} ${2}");
    let s2 = camel_upper_run_re().replace_all(&s1, "${1} ${2}");
    let lower_camel = s2.to_lowercase();
    let lower_src = text.to_lowercase();
    let mut tokens: Vec<String> = Vec::new();
    for part in word_split_re().split(&lower_camel) {
        if !part.is_empty() {
            tokens.push(part.to_string());
        }
    }
    for part in word_split_re().split(&lower_src) {
        if !part.is_empty() {
            tokens.push(part.to_string());
        }
    }
    let mut seen: HashSet<String> = HashSet::new();
    tokens.into_iter().filter(|t| seen.insert(t.clone())).collect()
}

/// `createGlobalSearchMatcher` — compile query parts once; every whitespace-
/// separated part must appear as a substring (CamelCase tokens as fallback).
fn create_global_search_matcher(raw_query: &str) -> impl Fn(&str) -> bool {
    let query = raw_query.trim().to_lowercase();
    let parts: Vec<String> = if query.is_empty() {
        Vec::new()
    } else {
        query.split_whitespace().map(str::to_string).collect()
    };
    move |name: &str| {
        if parts.is_empty() {
            return false;
        }
        let haystack = name.to_lowercase();
        if haystack.is_empty() {
            return false;
        }
        if parts.iter().all(|part| haystack.contains(part)) {
            return true;
        }
        // Case folding at CamelCase boundaries can differ from the full name
        // (for example Greek final sigma), so retain token matching as a fallback.
        let tokens = split_global_search_tokens(name);
        parts.iter().all(|part| {
            haystack.contains(part.as_str()) || tokens.iter().any(|t| t.contains(part.as_str()))
        })
    }
}

/// `matchesGlobalSearchName` — every query part either a substring of the
/// lowercased name, or a substring of some split token.
fn matches_global_search_name(name: &str, raw_query: &str) -> bool {
    create_global_search_matcher(raw_query)(name)
}

/// `parseSynonymList` — comma split, trim, drop empties.
fn parse_synonym_list(synonyms: &str) -> Vec<String> {
    synonyms
        .split(',')
        .map(|e| e.trim().to_string())
        .filter(|e| !e.is_empty())
        .collect()
}

/// `matchesGlobalSearchSynonyms` → (matched, matchedSynonyms).
fn matches_global_search_synonyms(synonyms: &str, raw_query: &str) -> (bool, Vec<String>) {
    let q = raw_query.trim().to_lowercase();
    if q.split_whitespace().next().is_none() {
        return (false, Vec::new());
    }
    let mut matched = Vec::new();
    for syn in parse_synonym_list(synonyms) {
        if matches_global_search_name(&syn, raw_query) {
            matched.push(syn);
        }
    }
    (!matched.is_empty(), matched)
}

struct ResolvedTagMatch {
    matched: bool,
    match_source: Option<String>,
    matched_synonyms: Vec<String>,
    matched_bookmark: Option<String>,
}

/// `resolveGlobalSearchTagMatch` — merges name / synonym / bookmark matches.
fn resolve_global_search_tag_match(
    name: &str,
    synonyms: &str,
    raw_query: &str,
    bookmark: Option<&str>,
) -> ResolvedTagMatch {
    let name_match = matches_global_search_name(name, raw_query);
    let (synonym_match, matched_synonyms) = matches_global_search_synonyms(synonyms, raw_query);
    let bookmark_text = bookmark.unwrap_or("");
    let bookmark_match = matches_global_search_name(bookmark_text, raw_query);
    if !name_match && !synonym_match && !bookmark_match {
        return ResolvedTagMatch {
            matched: false,
            match_source: None,
            matched_synonyms: Vec::new(),
            matched_bookmark: None,
        };
    }
    let mut sources: Vec<&str> = Vec::new();
    if name_match {
        sources.push("name");
    }
    if synonym_match {
        sources.push("synonym");
    }
    if bookmark_match {
        sources.push("bookmark");
    }
    let match_source = if sources.len() > 1 {
        "both".to_string()
    } else {
        sources[0].to_string()
    };
    ResolvedTagMatch {
        matched: true,
        match_source: Some(match_source),
        matched_synonyms,
        matched_bookmark: if bookmark_match {
            Some(bookmark_text.to_string())
        } else {
            None
        },
    }
}

// ---------------------------------------------------------------------------
// FTS match query (ftsQuery.js)
// ---------------------------------------------------------------------------

fn build_fts_match_query(raw: &str, allow_prefix: bool) -> Option<String> {
    let tokens: Vec<String> = raw
        .trim()
        .to_lowercase()
        .split_whitespace()
        .map(|t| t.replace('"', "\"\""))
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return None;
    }
    let parts: Vec<String> = tokens
        .iter()
        .map(|t| {
            if allow_prefix {
                format!("\"{t}\"*")
            } else {
                format!("\"{t}\"")
            }
        })
        .collect();
    Some(parts.join(" AND "))
}

fn build_tag_fts_match_query(raw: &str) -> Option<String> {
    let m = build_fts_match_query(raw, true)?;
    Some(format!("({{name}} : {m}) OR ({{synonyms}} : {m})"))
}

fn is_fts_search_available(conn: &Connection) -> bool {
    match query_all(
        conn,
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'media_fts' LIMIT 1",
        &Map::new(),
    ) {
        Ok(rows) => rows
            .first()
            .and_then(|r| r.as_object())
            .and_then(|o| o.get("name"))
            .map(value_truthy)
            .unwrap_or(false),
        Err(_) => false,
    }
}

// ---------------------------------------------------------------------------
// Snippet (textContentIndex.buildContentSnippet)
// ---------------------------------------------------------------------------

fn slice_chars(s: &str, start: usize, end: usize) -> String {
    s.chars().skip(start).take(end.saturating_sub(start)).collect()
}

fn char_index_of(hay: &str, needle: &str) -> Option<usize> {
    hay.find(needle).map(|b| hay[..b].chars().count())
}

fn build_content_snippet(content: &str, query: &str) -> String {
    const RADIUS: usize = 60;
    let text: String = content.split_whitespace().collect::<Vec<_>>().join(" ");
    let q = query.trim();
    if text.is_empty() {
        return String::new();
    }
    let text_len = text.chars().count();
    if q.is_empty() {
        return slice_chars(&text, 0, RADIUS * 2);
    }
    let lower = text.to_lowercase();
    let qlower = q.to_lowercase();
    let idx = match char_index_of(&lower, &qlower) {
        Some(i) => i,
        None => return slice_chars(&text, 0, RADIUS * 2),
    };
    let q_len = q.chars().count();
    let start = idx.saturating_sub(RADIUS);
    let end = (idx + q_len + RADIUS).min(text_len);
    format!(
        "{}{}{}",
        if start > 0 { "…" } else { "" },
        slice_chars(&text, start, end),
        if end < text_len { "…" } else { "" },
    )
}

// ---------------------------------------------------------------------------
// Limits / id normalization (globalSearchMerge.js, uniqueIds.js)
// ---------------------------------------------------------------------------

fn escape_like_pattern(v: &str) -> String {
    v.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

/// `needsUnicodeCaseFold`: SQLite LIKE folds case only for ASCII.
fn needs_unicode_case_fold(q: &str) -> bool {
    !q.is_ascii()
}

/// `likeSubjectSql`: wrap the column in mc_lower only for non-ASCII queries.
fn like_subject_sql(column: &str, q: &str) -> String {
    if needs_unicode_case_fold(q) {
        format!("mc_lower({column})")
    } else {
        column.to_string()
    }
}

/// `containsLikePattern`: `%query%`, lower-cased to pair with like_subject_sql.
fn contains_like_pattern(q: &str) -> String {
    if needs_unicode_case_fold(q) {
        format!("%{}%", escape_like_pattern(&q.to_lowercase()))
    } else {
        format!("%{}%", escape_like_pattern(q))
    }
}

fn normalize_search_limit(v: Option<&Value>) -> i64 {
    let n = match v {
        Some(val) => js_number_of(val).unwrap_or(f64::NAN),
        None => f64::NAN,
    };
    if !n.is_finite() || n <= 0.0 {
        return GLOBAL_SEARCH_DEFAULT_LIMIT;
    }
    (n.floor() as i64).min(GLOBAL_SEARCH_MAX_LIMIT)
}

/// `uniquePositiveIds` — `Number(raw)` finite & > 0, first-seen order, keeps
/// fractional positives.
fn unique_positive_ids(arr: &[Value]) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for raw in arr {
        let id = js_number_of(raw).unwrap_or(f64::NAN);
        if !id.is_finite() || id <= 0.0 {
            continue;
        }
        if out.iter().any(|&s| s == id) {
            continue;
        }
        out.push(id);
    }
    out
}

/// `normalizeSearchTagIds` — non-array → [].
fn normalize_search_tag_ids(v: Option<&Value>) -> Vec<f64> {
    match v {
        Some(Value::Array(arr)) => unique_positive_ids(arr),
        _ => Vec::new(),
    }
}

/// `/search/tags` controller `metaId == null || '' ? null : Number(metaId)`
/// then `normalizeMetaId` (`Number(null) === 0`). `None` => no scope clause.
pub fn resolve_search_tags_metaid(meta: Option<&Value>) -> Option<f64> {
    let is_null = matches!(meta, None | Some(Value::Null))
        || matches!(meta, Some(Value::String(s)) if s.is_empty());
    if is_null {
        return Some(0.0); // normalizeMetaId(null) = Number(null) = 0
    }
    let n = js_number_of(meta.unwrap()).unwrap_or(f64::NAN);
    if n.is_finite() {
        Some(n)
    } else {
        None
    }
}

fn pinned_replacements(repl: &mut Map<String, Value>, ids: &[f64]) {
    repl.insert(
        "pinnedTagIds".to_string(),
        Value::Array(ids.iter().map(|&f| js_number_from_f64(f)).collect()),
    );
    repl.insert("pinnedTagCount".to_string(), Value::from(ids.len() as i64));
}

fn tag_ids_array(ids: &[f64]) -> Value {
    Value::Array(ids.iter().map(|&f| js_number_from_f64(f)).collect())
}

// ---------------------------------------------------------------------------
// Enriched tag (globalSearchScope.enrichTagSearchRow)
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct EnrichedTag {
    id: f64,
    name: Value,     // Null | String
    meta_id: Value,  // Null | Number
    synonyms: Value, // Null | String
    match_source: String,
    matched_synonyms: Option<Vec<String>>,
    matched_bookmark: Option<String>,
}

fn tag_to_json(t: &EnrichedTag) -> Value {
    let mut m = Map::new();
    m.insert("id".to_string(), js_number_from_f64(t.id));
    m.insert("name".to_string(), t.name.clone());
    m.insert("metaId".to_string(), t.meta_id.clone());
    m.insert("synonyms".to_string(), t.synonyms.clone());
    m.insert("matchSource".to_string(), Value::String(t.match_source.clone()));
    if let Some(ms) = &t.matched_synonyms {
        m.insert(
            "matchedSynonyms".to_string(),
            Value::Array(ms.iter().map(|s| Value::String(s.clone())).collect()),
        );
    }
    if let Some(bm) = &t.matched_bookmark {
        m.insert("matchedBookmark".to_string(), Value::String(bm.clone()));
    }
    Value::Object(m)
}

fn enrich_tag_search_row(row: &Map<String, Value>, trimmed: &str) -> Option<EnrichedTag> {
    let name_v = row.get("name");
    let synonyms_v = row.get("synonyms");
    let bookmark_v = row.get("bookmark");
    let bookmark: Option<String> = match bookmark_v {
        None | Some(Value::Null) => None,
        Some(val) => Some(js_value_to_string(val)),
    };
    let name_str = js_string_or_empty(name_v.unwrap_or(&Value::Null)); // String(row.name||'')
    let synonyms_str = match synonyms_v {
        None | Some(Value::Null) => String::new(), // row.synonyms == null ? '' : String
        Some(val) => js_value_to_string(val),
    };
    let resolved =
        resolve_global_search_tag_match(&name_str, &synonyms_str, trimmed, bookmark.as_deref());
    if !resolved.matched || resolved.match_source.is_none() {
        return None;
    }
    Some(EnrichedTag {
        id: js_number_of(row.get("id").unwrap_or(&Value::Null)).unwrap_or(f64::NAN),
        name: string_or_null(name_v),
        meta_id: number_or_null(row.get("metaId")),
        synonyms: string_or_null(synonyms_v),
        match_source: resolved.match_source.unwrap(),
        matched_synonyms: if resolved.matched_synonyms.is_empty() {
            None
        } else {
            Some(resolved.matched_synonyms)
        },
        matched_bookmark: resolved.matched_bookmark,
    })
}

// ---------------------------------------------------------------------------
// Match-source combinators (globalSearchMerge.js)
// ---------------------------------------------------------------------------

fn combine_tag_match_sources(a: &str, b: &str) -> String {
    if a.is_empty() {
        return if b.is_empty() { "name".to_string() } else { b.to_string() };
    }
    if b.is_empty() {
        return a.to_string();
    }
    if a == b {
        return a.to_string();
    }
    "both".to_string()
}

fn combine_media_match_sources(a: &str, b: Option<&str>) -> String {
    if a.is_empty() {
        return match b {
            Some(s) if !s.is_empty() => s.to_string(),
            _ => "name".to_string(),
        };
    }
    match b {
        None => a.to_string(),
        Some(s) if s.is_empty() => a.to_string(),
        Some(s) if s == a => a.to_string(),
        Some(_) => "both".to_string(),
    }
}

// ---------------------------------------------------------------------------
// Tag scope clause (globalSearchScope.buildTagScopeClause)
// ---------------------------------------------------------------------------

/// `meta_id` is the already-resolved `normalizeMetaId` output (`None` => no
/// clause); `cooccur` / `exclude` are normalized positive-id lists.
fn build_tag_scope_clause(
    meta_id: Option<f64>,
    cooccur: &[f64],
    exclude: &[f64],
) -> (String, Map<String, Value>) {
    let mut replacements = Map::new();
    let mut parts: Vec<String> = Vec::new();
    if let Some(m) = meta_id {
        parts.push("AND tags.metaId = :metaId".to_string());
        replacements.insert("metaId".to_string(), js_number_from_f64(m));
    }
    if !cooccur.is_empty() {
        parts.push(COOCCURRING_TAG_CLAUSE.to_string());
        pinned_replacements(&mut replacements, cooccur);
    }
    if !exclude.is_empty() && cooccur.is_empty() {
        parts.push("AND tags.id NOT IN (:excludeTagIds)".to_string());
        replacements.insert("excludeTagIds".to_string(), tag_ids_array(exclude));
    }
    (parts.join("\n     "), replacements)
}

// ---------------------------------------------------------------------------
// Media search (raw ordered rows)
// ---------------------------------------------------------------------------

fn into_maps(rows: Vec<Value>) -> Vec<Map<String, Value>> {
    rows.into_iter()
        .filter_map(|v| match v {
            Value::Object(m) => Some(m),
            _ => None,
        })
        .collect()
}

fn media_select_bookmark() -> String {
    format!("{MEDIA_SEARCH_SELECT},\n            media.bookmark")
}
fn media_select_content() -> String {
    format!("{MEDIA_SEARCH_SELECT},\n            textContent.content AS textContentBody")
}
fn tag_select_bookmark() -> String {
    format!("{TAG_SEARCH_SELECT},\n            tags.bookmark")
}

fn pinned_join_sql(pinned: &[f64]) -> &'static str {
    if pinned.is_empty() {
        ""
    } else {
        PINNED_MEDIA_JOIN
    }
}

/// `searchMediaByName` — FTS then LIKE fallback, filtered by name match.
/// Returns raw ordered media rows (no `matchSource`).
pub fn search_media_by_name(
    conn: &Connection,
    query: &str,
    limit: Option<&Value>,
    pinned: &[f64],
) -> rusqlite::Result<Vec<Map<String, Value>>> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let sql_limit = normalize_search_limit(limit);
    let match_query = build_fts_match_query(trimmed, true);
    let join = pinned_join_sql(pinned);

    let mut rows: Vec<Map<String, Value>> = Vec::new();
    if let Some(mq) = &match_query {
        if is_fts_search_available(conn) {
            // Rank and limit IDs before fetching metadata for potentially thousands of hits.
            let sql = format!(
                "WITH matches AS MATERIALIZED (\n       SELECT media.id, bm25(media_fts) AS score\n       FROM media_fts\n                INNER JOIN media ON media.id = media_fts.rowid\n                {join}\n       WHERE media_fts MATCH :match\n         AND {MEDIA_NOT_IN_TRASH_SQL}\n       ORDER BY bm25(media_fts), media.id\n       LIMIT :limit\n     )\n     {MEDIA_SEARCH_SELECT}\n     FROM matches\n              INNER JOIN media ON media.id = matches.id\n              LEFT JOIN videoMetadata ON media.id = videoMetadata.mediaId\n              LEFT JOIN imageMetadata ON media.id = imageMetadata.mediaId\n     ORDER BY matches.score, matches.id"
            );
            let mut repl = Map::new();
            repl.insert("match".to_string(), Value::String(mq.clone()));
            repl.insert("limit".to_string(), Value::from(sql_limit));
            if !pinned.is_empty() {
                pinned_replacements(&mut repl, pinned);
            }
            if let Ok(r) = query_all(conn, &sql, &repl) {
                rows = into_maps(r);
            }
        }
    }
    if rows.is_empty() {
        let name_col = like_subject_sql("media.name", trimmed);
        let sql = format!(
            "{MEDIA_SEARCH_SELECT}\n     FROM media\n              {join}\n              LEFT JOIN videoMetadata ON media.id = videoMetadata.mediaId\n              LEFT JOIN imageMetadata ON media.id = imageMetadata.mediaId\n     WHERE {name_col} LIKE :pattern ESCAPE '\\'\n       AND {MEDIA_NOT_IN_TRASH_SQL}\n     LIMIT :limit"
        );
        let mut repl = Map::new();
        repl.insert(
            "pattern".to_string(),
            Value::String(contains_like_pattern(trimmed)),
        );
        repl.insert("limit".to_string(), Value::from(sql_limit));
        if !pinned.is_empty() {
            pinned_replacements(&mut repl, pinned);
        }
        rows = into_maps(query_all(conn, &sql, &repl)?);
    }
    let matches_name = create_global_search_matcher(trimmed);
    Ok(rows
        .into_iter()
        .filter(|m| {
            let name_str = js_string_or_empty(m.get("name").unwrap_or(&Value::Null));
            matches_name(&name_str)
        })
        .collect())
}

fn search_media_by_bookmark(
    conn: &Connection,
    query: &str,
    limit: Option<&Value>,
    pinned: &[f64],
) -> rusqlite::Result<Vec<Map<String, Value>>> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let sql_limit = normalize_search_limit(limit);
    let join = pinned_join_sql(pinned);
    let sel = media_select_bookmark();
    let bm_col = like_subject_sql("media.bookmark", trimmed);
    let sql = format!(
        "{sel}\n     FROM media\n              {join}\n              LEFT JOIN videoMetadata ON media.id = videoMetadata.mediaId\n              LEFT JOIN imageMetadata ON media.id = imageMetadata.mediaId\n     WHERE {bm_col} LIKE :pattern ESCAPE '\\'\n       AND {MEDIA_NOT_IN_TRASH_SQL}\n     LIMIT :limit"
    );
    let mut repl = Map::new();
    repl.insert(
        "pattern".to_string(),
        Value::String(contains_like_pattern(trimmed)),
    );
    repl.insert("limit".to_string(), Value::from(sql_limit));
    if !pinned.is_empty() {
        pinned_replacements(&mut repl, pinned);
    }
    let rows = into_maps(query_all(conn, &sql, &repl)?);
    let matches_bookmark = create_global_search_matcher(trimmed);
    let mut out = Vec::new();
    for mut m in rows {
        let bookmark = match m.get("bookmark") {
            None | Some(Value::Null) => String::new(),
            Some(v) => js_value_to_string(v),
        };
        if !matches_bookmark(&bookmark) {
            continue;
        }
        m.remove("bookmark");
        m.insert("matchSource".to_string(), Value::String("bookmark".to_string()));
        m.insert("matchedBookmark".to_string(), Value::String(bookmark));
        out.push(m);
    }
    Ok(out)
}

fn search_media_by_content(
    conn: &Connection,
    query: &str,
    limit: Option<&Value>,
    pinned: &[f64],
) -> rusqlite::Result<Vec<Map<String, Value>>> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let sql_limit = normalize_search_limit(limit);
    let join = pinned_join_sql(pinned);
    let sel = media_select_content();
    let content_col = like_subject_sql("textContent.content", trimmed);
    let sql = format!(
        "{sel}\n     FROM media\n              {join}\n              LEFT JOIN videoMetadata ON media.id = videoMetadata.mediaId\n              LEFT JOIN imageMetadata ON media.id = imageMetadata.mediaId\n              INNER JOIN textContent ON media.id = textContent.mediaId\n     WHERE {content_col} LIKE :pattern ESCAPE '\\'\n       AND {MEDIA_NOT_IN_TRASH_SQL}\n     LIMIT :limit"
    );
    let mut repl = Map::new();
    repl.insert(
        "pattern".to_string(),
        Value::String(contains_like_pattern(trimmed)),
    );
    repl.insert("limit".to_string(), Value::from(sql_limit));
    if !pinned.is_empty() {
        pinned_replacements(&mut repl, pinned);
    }
    let rows = into_maps(query_all(conn, &sql, &repl)?);
    let matches_content = create_global_search_matcher(trimmed);
    let mut out = Vec::new();
    for mut m in rows {
        let body = match m.get("textContentBody") {
            None | Some(Value::Null) => String::new(),
            Some(v) => js_value_to_string(v),
        };
        if !matches_content(&body) {
            continue;
        }
        m.remove("textContentBody");
        m.insert("matchSource".to_string(), Value::String("content".to_string()));
        m.insert(
            "matchedContent".to_string(),
            Value::String(build_content_snippet(&body, trimmed)),
        );
        out.push(m);
    }
    Ok(out)
}

/// matched-tag object emitted inside a media row by `searchMediaByTagIds`.
fn matched_tag_from_enriched(id: f64, tag: &EnrichedTag) -> Option<Value> {
    let name_is_empty = match &tag.name {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        _ => false,
    };
    if name_is_empty {
        return None;
    }
    let mut m = Map::new();
    m.insert("id".to_string(), js_number_from_f64(id));
    m.insert("name".to_string(), tag.name.clone());
    m.insert("metaId".to_string(), tag.meta_id.clone());
    m.insert("matchSource".to_string(), Value::String(tag.match_source.clone()));
    if let Some(ms) = &tag.matched_synonyms {
        if !ms.is_empty() {
            m.insert(
                "matchedSynonyms".to_string(),
                Value::Array(ms.iter().map(|s| Value::String(s.clone())).collect()),
            );
        }
    }
    if let Some(bm) = &tag.matched_bookmark {
        m.insert("matchedBookmark".to_string(), Value::String(bm.clone()));
    }
    Some(Value::Object(m))
}

fn search_media_by_tag_ids(
    conn: &Connection,
    tags: &[EnrichedTag],
    limit: Option<&Value>,
    require_all: &[f64],
) -> rusqlite::Result<Vec<Map<String, Value>>> {
    // uniqueTags: dedup by Number(tag.id) (finite), first-seen order, last value.
    let mut order: Vec<i64> = Vec::new();
    let mut by_id: HashMap<i64, EnrichedTag> = HashMap::new();
    for t in tags {
        if !t.id.is_finite() {
            continue;
        }
        let k = t.id as i64;
        if !by_id.contains_key(&k) {
            order.push(k);
        }
        by_id.insert(k, t.clone());
    }
    if order.is_empty() {
        return Ok(Vec::new());
    }
    let sql_limit = normalize_search_limit(limit);
    let tag_ids: Vec<f64> = order.iter().map(|k| by_id[k].id).collect();
    let join = pinned_join_sql(require_all);
    let sql = format!(
        "{MEDIA_SEARCH_SELECT},\n            GROUP_CONCAT(DISTINCT tagsInMedia.tagId) AS matchedTagIds\n     FROM media\n              {join}\n              INNER JOIN tagsInMedia ON tagsInMedia.mediaId = media.id\n              LEFT JOIN videoMetadata ON media.id = videoMetadata.mediaId\n              LEFT JOIN imageMetadata ON media.id = imageMetadata.mediaId\n     WHERE tagsInMedia.tagId IN (:tagIds)\n       AND {MEDIA_NOT_IN_TRASH_SQL}\n     GROUP BY media.id\n     LIMIT :limit"
    );
    let mut repl = Map::new();
    repl.insert("tagIds".to_string(), tag_ids_array(&tag_ids));
    repl.insert("limit".to_string(), Value::from(sql_limit));
    if !require_all.is_empty() {
        pinned_replacements(&mut repl, require_all);
    }
    let rows = into_maps(query_all(conn, &sql, &repl)?);
    let mut out = Vec::new();
    for mut m in rows {
        let raw = js_string_or_empty(m.get("matchedTagIds").unwrap_or(&Value::Null));
        let mut matched_tags: Vec<Value> = Vec::new();
        for part in raw.split(',') {
            let n = js_number_of(&Value::String(part.to_string())).unwrap_or(f64::NAN);
            if !n.is_finite() {
                continue;
            }
            if let Some(tag) = by_id.get(&(n as i64)) {
                if let Some(mt) = matched_tag_from_enriched(n, tag) {
                    matched_tags.push(mt);
                }
            }
        }
        m.remove("matchedTagIds");
        m.insert("matchSource".to_string(), Value::String("tag".to_string()));
        m.insert("matchedTags".to_string(), Value::Array(matched_tags));
        out.push(m);
    }
    Ok(out)
}

fn load_pinned_tag_summaries(
    conn: &Connection,
    tag_ids: &[f64],
) -> rusqlite::Result<Vec<Map<String, Value>>> {
    if tag_ids.is_empty() {
        return Ok(Vec::new());
    }
    let sql = format!("{TAG_SEARCH_SELECT}\n     FROM tags\n     WHERE id IN (:tagIds)");
    let mut repl = Map::new();
    repl.insert("tagIds".to_string(), tag_ids_array(tag_ids));
    Ok(into_maps(query_all(conn, &sql, &repl)?))
}

fn search_media_having_all_tag_ids(
    conn: &Connection,
    tag_ids: &[f64],
    limit: Option<&Value>,
) -> rusqlite::Result<Vec<Map<String, Value>>> {
    let sql_limit = normalize_search_limit(limit);
    let pinned_tags = load_pinned_tag_summaries(conn, tag_ids)?;
    let mut by_id: HashMap<i64, Map<String, Value>> = HashMap::new();
    for t in &pinned_tags {
        if let Some(k) = t.get("id").and_then(number_finite_i64) {
            by_id.entry(k).or_insert_with(|| t.clone());
        }
    }
    let sql = format!(
        "{MEDIA_SEARCH_SELECT}\n     FROM media\n              {PINNED_MEDIA_JOIN}\n              LEFT JOIN videoMetadata ON media.id = videoMetadata.mediaId\n              LEFT JOIN imageMetadata ON media.id = imageMetadata.mediaId\n     WHERE {MEDIA_NOT_IN_TRASH_SQL}\n     LIMIT :limit"
    );
    let mut repl = Map::new();
    pinned_replacements(&mut repl, tag_ids);
    repl.insert("limit".to_string(), Value::from(sql_limit));
    let rows = into_maps(query_all(conn, &sql, &repl)?);
    let mut out = Vec::new();
    for mut m in rows {
        let mut matched_tags: Vec<Value> = Vec::new();
        for &id in tag_ids {
            let tag = by_id.get(&(id as i64));
            let name_v = tag.and_then(|t| t.get("name"));
            let name = string_or_null(name_v);
            let empty = match &name {
                Value::Null => true,
                Value::String(s) => s.is_empty(),
                _ => false,
            };
            if empty {
                continue;
            }
            let mut tm = Map::new();
            tm.insert("id".to_string(), js_number_from_f64(id));
            tm.insert("name".to_string(), name);
            tm.insert("metaId".to_string(), number_or_null(tag.and_then(|t| t.get("metaId"))));
            tm.insert("matchSource".to_string(), Value::String("name".to_string()));
            matched_tags.push(Value::Object(tm));
        }
        m.insert("matchSource".to_string(), Value::String("tag".to_string()));
        m.insert("matchedTags".to_string(), Value::Array(matched_tags));
        out.push(m);
    }
    Ok(out)
}

fn search_cooccurring_tags(
    conn: &Connection,
    tag_ids: &[f64],
    limit: Option<&Value>,
) -> rusqlite::Result<Vec<EnrichedTag>> {
    let sql_limit = normalize_search_limit(limit);
    let clause = COOCCURRING_TAG_CLAUSE.replace("tags.id", "id");
    let sql = format!(
        "{TAG_SEARCH_SELECT}\n     FROM tags\n     WHERE 1 = 1\n     {clause}\n     LIMIT :limit"
    );
    let mut repl = Map::new();
    pinned_replacements(&mut repl, tag_ids);
    repl.insert("limit".to_string(), Value::from(sql_limit));
    let rows = into_maps(query_all(conn, &sql, &repl)?);
    Ok(rows
        .into_iter()
        .map(|m| EnrichedTag {
            id: js_number_of(m.get("id").unwrap_or(&Value::Null)).unwrap_or(f64::NAN),
            name: string_or_null(m.get("name")),
            meta_id: number_or_null(m.get("metaId")),
            synonyms: string_or_null(m.get("synonyms")),
            match_source: "name".to_string(),
            matched_synonyms: None,
            matched_bookmark: None,
        })
        .collect())
}

// ---------------------------------------------------------------------------
// Tag search (name / bookmark)
// ---------------------------------------------------------------------------

fn search_tags_by_name(
    conn: &Connection,
    query: &str,
    limit: Option<&Value>,
    meta_id: Option<f64>,
    cooccur: &[f64],
    exclude: &[f64],
) -> rusqlite::Result<Vec<EnrichedTag>> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let sql_limit = normalize_search_limit(limit);
    let match_query = build_tag_fts_match_query(trimmed);
    let (clause, scope_repl) = build_tag_scope_clause(meta_id, cooccur, exclude);

    let mut rows: Vec<Map<String, Value>> = Vec::new();
    if let Some(mq) = &match_query {
        if is_fts_search_available(conn) {
            let sql = format!(
                "{TAG_SEARCH_SELECT}\n     FROM tags_fts\n              INNER JOIN tags ON tags.id = tags_fts.rowid\n     WHERE tags_fts MATCH :match\n     {clause}\n     ORDER BY bm25(tags_fts)\n     LIMIT :limit"
            );
            let mut repl = Map::new();
            repl.insert("match".to_string(), Value::String(mq.clone()));
            repl.insert("limit".to_string(), Value::from(sql_limit));
            for (k, v) in &scope_repl {
                repl.insert(k.clone(), v.clone());
            }
            if let Ok(r) = query_all(conn, &sql, &repl) {
                rows = into_maps(r);
            }
        }
    }
    if rows.is_empty() {
        let meta_clause = clause.replace("tags.metaId", "metaId").replace("tags.id", "id");
        let name_col = like_subject_sql("name", trimmed);
        let syn_col = like_subject_sql("synonyms", trimmed);
        let sql = format!(
            "{TAG_SEARCH_SELECT}\n     FROM tags\n     WHERE ({name_col} LIKE :pattern ESCAPE '\\'\n        OR {syn_col} LIKE :pattern ESCAPE '\\')\n     {meta_clause}\n     LIMIT :limit"
        );
        let mut repl = Map::new();
        repl.insert(
            "pattern".to_string(),
            Value::String(contains_like_pattern(trimmed)),
        );
        repl.insert("limit".to_string(), Value::from(sql_limit));
        for (k, v) in &scope_repl {
            repl.insert(k.clone(), v.clone());
        }
        rows = into_maps(query_all(conn, &sql, &repl)?);
    }
    Ok(rows
        .iter()
        .filter_map(|m| enrich_tag_search_row(m, trimmed))
        .collect())
}

fn search_tags_by_bookmark(
    conn: &Connection,
    query: &str,
    limit: Option<&Value>,
    meta_id: Option<f64>,
    cooccur: &[f64],
    exclude: &[f64],
) -> rusqlite::Result<Vec<EnrichedTag>> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let sql_limit = normalize_search_limit(limit);
    let (clause, scope_repl) = build_tag_scope_clause(meta_id, cooccur, exclude);
    let meta_clause = clause.replace("tags.metaId", "metaId").replace("tags.id", "id");
    let sel = tag_select_bookmark();
    let bm_col = like_subject_sql("bookmark", trimmed);
    let sql = format!(
        "{sel}\n     FROM tags\n     WHERE {bm_col} LIKE :pattern ESCAPE '\\'\n     {meta_clause}\n     LIMIT :limit"
    );
    let mut repl = Map::new();
    repl.insert(
        "pattern".to_string(),
        Value::String(contains_like_pattern(trimmed)),
    );
    repl.insert("limit".to_string(), Value::from(sql_limit));
    for (k, v) in &scope_repl {
        repl.insert(k.clone(), v.clone());
    }
    let rows = into_maps(query_all(conn, &sql, &repl)?);
    Ok(rows
        .iter()
        .filter_map(|m| enrich_tag_search_row(m, trimmed))
        .collect())
}

// ---------------------------------------------------------------------------
// Merges (globalSearchMerge.js)
// ---------------------------------------------------------------------------

fn merge_tag_search_rows(
    primary: Vec<EnrichedTag>,
    secondary: Vec<EnrichedTag>,
    limit: Option<&Value>,
) -> Vec<EnrichedTag> {
    let sql_limit = normalize_search_limit(limit);
    let mut merged: Vec<EnrichedTag> = Vec::new();
    let mut by_id: HashMap<i64, usize> = HashMap::new();
    for row in primary {
        let key = row.id as i64;
        if by_id.contains_key(&key) {
            continue;
        }
        by_id.insert(key, merged.len());
        merged.push(row);
        if merged.len() as i64 >= sql_limit {
            return merged;
        }
    }
    for row in secondary {
        let key = row.id as i64;
        if let Some(&idx) = by_id.get(&key) {
            let existing = &mut merged[idx];
            existing.match_source =
                combine_tag_match_sources(&existing.match_source, &row.match_source);
            if let Some(ms) = &row.matched_synonyms {
                if !ms.is_empty() {
                    let mut set = existing.matched_synonyms.clone().unwrap_or_default();
                    for s in ms {
                        if !set.contains(s) {
                            set.push(s.clone());
                        }
                    }
                    existing.matched_synonyms = Some(set);
                }
            }
            if let Some(bm) = &row.matched_bookmark {
                if !bm.is_empty() {
                    existing.matched_bookmark = Some(bm.clone());
                }
            }
            continue;
        }
        if merged.len() as i64 >= sql_limit {
            break;
        }
        by_id.insert(key, merged.len());
        merged.push(row);
    }
    merged
}

fn dedup_matched_tags(existing: &[Value], next: &[Value]) -> Vec<Value> {
    let mut order: Vec<i64> = Vec::new();
    let mut map: HashMap<i64, Value> = HashMap::new();
    for tag in existing.iter().chain(next.iter()) {
        let k = tag
            .as_object()
            .and_then(|o| o.get("id"))
            .and_then(number_finite_i64)
            .unwrap_or(i64::MIN);
        if !map.contains_key(&k) {
            order.push(k);
        }
        map.insert(k, tag.clone());
    }
    order.into_iter().map(|k| map.remove(&k).unwrap()).collect()
}

fn merge_media_search_rows(
    primary: Vec<Map<String, Value>>,
    secondary: Vec<Map<String, Value>>,
    limit: Option<&Value>,
) -> Vec<Map<String, Value>> {
    let sql_limit = normalize_search_limit(limit);
    let mut merged: Vec<Map<String, Value>> = Vec::new();
    let mut by_id: HashMap<i64, usize> = HashMap::new();
    for mut next in primary {
        let id = match next.get("id").and_then(number_finite_i64) {
            Some(i) => i,
            None => continue,
        };
        if by_id.contains_key(&id) {
            continue;
        }
        let cur = next.get("matchSource").cloned().unwrap_or(Value::Null);
        let resolved = if value_truthy(&cur) {
            cur
        } else {
            Value::String("name".to_string())
        };
        next.insert("matchSource".to_string(), resolved);
        by_id.insert(id, merged.len());
        merged.push(next);
        if merged.len() as i64 >= sql_limit {
            return merged;
        }
    }
    for row in secondary {
        let id = match row.get("id").and_then(number_finite_i64) {
            Some(i) => i,
            None => continue,
        };
        if let Some(&idx) = by_id.get(&id) {
            let existing_tags: Vec<Value> = merged[idx]
                .get("matchedTags")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let next_tags: Vec<Value> = row
                .get("matchedTags")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let next_tags_len = next_tags.len();
            let combined = dedup_matched_tags(&existing_tags, &next_tags);
            merged[idx].insert("matchedTags".to_string(), Value::Array(combined));
            let a = merged[idx]
                .get("matchSource")
                .map(js_value_to_string)
                .unwrap_or_default();
            let b: Option<String> = match row.get("matchSource") {
                Some(v) if value_truthy(v) => Some(js_value_to_string(v)),
                _ => {
                    if next_tags_len > 0 {
                        Some("tag".to_string())
                    } else {
                        None
                    }
                }
            };
            let combined_ms = combine_media_match_sources(&a, b.as_deref());
            merged[idx].insert("matchSource".to_string(), Value::String(combined_ms));
            if let Some(Value::String(bm)) = row.get("matchedBookmark") {
                if !bm.is_empty() {
                    merged[idx].insert("matchedBookmark".to_string(), Value::String(bm.clone()));
                }
            }
            if let Some(Value::String(mc)) = row.get("matchedContent") {
                if !mc.is_empty() {
                    merged[idx].insert("matchedContent".to_string(), Value::String(mc.clone()));
                }
            }
            continue;
        }
        if merged.len() as i64 >= sql_limit {
            break;
        }
        let mut next = row;
        let cur = next.get("matchSource").cloned().unwrap_or(Value::Null);
        let resolved = if value_truthy(&cur) {
            cur
        } else {
            Value::String("tag".to_string())
        };
        next.insert("matchSource".to_string(), resolved);
        by_id.insert(id, merged.len());
        merged.push(next);
    }
    merged
}

// ---------------------------------------------------------------------------
// Public entry points (used by the controllers)
// ---------------------------------------------------------------------------

/// `String(q ?? query || '')` — `q` wins when present, else `query`.
pub fn body_query_string(obj: &Map<String, Value>) -> String {
    match obj.get("q").or_else(|| obj.get("query")) {
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    }
}

fn media_rows_to_json(rows: Vec<Map<String, Value>>) -> Value {
    Value::Array(rows.into_iter().map(Value::Object).collect())
}

fn tags_to_json(tags: &[EnrichedTag]) -> Value {
    Value::Array(tags.iter().map(tag_to_json).collect())
}

/// `searchGlobal` → `{ media, tags }`.
pub fn search_global(
    conn: &Connection,
    query: &str,
    limit: Option<&Value>,
    tag_ids: Option<&Value>,
    deep: bool,
) -> rusqlite::Result<Value> {
    let pinned = normalize_search_tag_ids(tag_ids);
    let trimmed = query.trim();

    if trimmed.is_empty() && pinned.is_empty() {
        return Ok(json!({ "media": [], "tags": [] }));
    }
    if trimmed.is_empty() {
        let media = search_media_having_all_tag_ids(conn, &pinned, limit)?;
        let tags = search_cooccurring_tags(conn, &pinned, limit)?;
        return Ok(json!({ "media": media_rows_to_json(media), "tags": tags_to_json(&tags) }));
    }

    // tagSearchOptions: metaId absent (no clause); excludeTagIds when pinned.
    let exclude: Vec<f64> = if pinned.is_empty() { Vec::new() } else { pinned.clone() };

    let media_by_name = search_media_by_name(conn, trimmed, limit, &pinned)?;
    let media_by_bookmark = if deep {
        search_media_by_bookmark(conn, trimmed, limit, &pinned)?
    } else {
        Vec::new()
    };
    let media_by_content = if deep {
        search_media_by_content(conn, trimmed, limit, &pinned)?
    } else {
        Vec::new()
    };
    let tags_by_name = search_tags_by_name(conn, trimmed, limit, None, &[], &exclude)?;
    let tags_by_bookmark = if deep {
        search_tags_by_bookmark(conn, trimmed, limit, None, &[], &exclude)?
    } else {
        Vec::new()
    };

    let tags = merge_tag_search_rows(tags_by_name, tags_by_bookmark, limit);
    let media_by_tags = search_media_by_tag_ids(conn, &tags, limit, &pinned)?;

    let m1 = merge_media_search_rows(media_by_name, media_by_bookmark, limit);
    let m2 = merge_media_search_rows(m1, media_by_content, limit);
    let media = merge_media_search_rows(m2, media_by_tags, limit);

    Ok(json!({ "media": media_rows_to_json(media), "tags": tags_to_json(&tags) }))
}

/// `searchMediaByName` wrapper for `POST /api/home/search/media` → `{ items }`.
pub fn search_media_items(
    conn: &Connection,
    query: &str,
    limit: Option<&Value>,
) -> rusqlite::Result<Value> {
    let rows = search_media_by_name(conn, query, limit, &[])?;
    Ok(media_rows_to_json(rows))
}

/// `searchTagsByName` wrapper for `POST /api/home/search/tags` → `{ items }`.
pub fn search_tags_items(
    conn: &Connection,
    query: &str,
    limit: Option<&Value>,
    meta_id: Option<f64>,
) -> rusqlite::Result<Value> {
    let tags = search_tags_by_name(conn, query, limit, meta_id, &[], &[])?;
    Ok(tags_to_json(&tags))
}

// ---------------------------------------------------------------------------
// Request validation (GlobalSearchRequestSchema + validateBody)
// ---------------------------------------------------------------------------

/// Reproduce `validateBody(GlobalSearchRequestSchema)` — issues in schema
/// declaration order, joined paths, exact zod messages. `Ok` carries the
/// validated object (passthrough keeps unknown keys).
pub fn validate_global_search(body: &Value) -> Result<Map<String, Value>, Vec<(String, String)>> {
    let obj = match body {
        Value::Object(m) => m,
        other => {
            return Err(vec![(
                "(root)".to_string(),
                format!("Expected object, received {}", type_name(other)),
            )]);
        }
    };
    let mut issues: Vec<(String, String)> = Vec::new();

    if let Some(v) = obj.get("q") {
        if !v.is_string() {
            issues.push(("q".to_string(), format!("Expected string, received {}", type_name(v))));
        }
    }
    if let Some(v) = obj.get("query") {
        if !v.is_string() {
            issues.push((
                "query".to_string(),
                format!("Expected string, received {}", type_name(v)),
            ));
        }
    }
    if let Some(v) = obj.get("limit") {
        if !(v.is_number() || v.is_string()) {
            issues.push(("limit".to_string(), "Invalid input".to_string()));
        }
    }
    if let Some(v) = obj.get("metaId") {
        if !(v.is_number() || v.is_string()) {
            issues.push(("metaId".to_string(), "Invalid input".to_string()));
        }
    }
    if let Some(v) = obj.get("tagIds") {
        match v {
            Value::Array(arr) => {
                for (i, el) in arr.iter().enumerate() {
                    if !(el.is_number() || el.is_string()) {
                        issues.push((format!("tagIds.{i}"), "Invalid input".to_string()));
                    }
                }
            }
            other => issues.push((
                "tagIds".to_string(),
                format!("Expected array, received {}", type_name(other)),
            )),
        }
    }
    if let Some(v) = obj.get("deep") {
        if !v.is_boolean() {
            issues.push((
                "deep".to_string(),
                format!("Expected boolean, received {}", type_name(v)),
            ));
        }
    }

    if issues.is_empty() {
        Ok(obj.clone())
    } else {
        Err(issues)
    }
}

/// `searchTagsByName(db, query, {limit})` rows as `(id, name, metaId)` for the
/// Local AI search assist (`buildSearchAssistCandidates`).
pub(crate) fn search_tags_by_name_basic(conn: &Connection, query: &str, limit: i64) -> rusqlite::Result<Vec<(f64, Value, Value)>> {
    let limit = Value::from(limit);
    Ok(search_tags_by_name(conn, query, Some(&limit), None, &[], &[])?
        .into_iter()
        .map(|t| (t.id, t.name, t.meta_id))
        .collect())
}

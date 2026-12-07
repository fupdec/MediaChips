//! Hybrid media similarity (CLIP + tags) and the Home "Similar" rail.
//!
//! Faithful ports of the Node services:
//!   * `mediaTagSimilarity.findSimilarByTags`      -> [`find_similar_by_tags`]
//!   * `mediaSimilarityRanking.jaccardSimilarity` / `mergeMediaSimilarityLists`
//!   * `mediaSeriesDiversity.mediaSeriesKey` / `diversifyIdsBySeriesKey`
//!   * `mediaHybridSimilarity.findSimilarHybrid`   -> [`find_similar_hybrid`]
//!   * `homeSimilar.getHomeSimilar`                -> [`get_home_similar`]
//!
//! Scores (RRF sums, cosine and Jaccard signals) stay `f64` and are written
//! with ryu-js so the JSON bodies match V8's `JSON.stringify` byte-for-byte.
//! The rail's seed order uses `ORDER BY RANDOM()` plus a `Math.random`-style
//! shuffle, so it is (like Node) non-deterministic when several seeds qualify.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use regex::Regex;
use rusqlite::types::Value as SqlValue;
use rusqlite::{named_params, params, Connection, OptionalExtension};
use serde_json::Value;

use crate::repositories::media::load_media_basics_by_ids;
use crate::services::clip_runtime::{is_js_whitespace, CLIP_EMBEDDING_INDEX_KEY};
use crate::services::home_media;
use crate::services::media_clip_similarity;

// --- jaccard / tags -----------------------------------------------------------

/// `jaccardSimilarity(shared, sizeA, sizeB)`.
fn jaccard_similarity(shared: f64, a: f64, b: f64) -> f64 {
    let s = shared.max(0.0);
    let l = a.max(0.0);
    let r = b.max(0.0);
    if s <= 0.0 || l <= 0.0 || r <= 0.0 {
        return 0.0;
    }
    let union = l + r - s;
    if union <= 0.0 {
        return 0.0;
    }
    (s / union).min(1.0)
}

pub struct TagHit {
    pub id: i64,
    pub shared_count: i64,
    #[allow(dead_code)]
    pub tag_count: i64,
    pub score: f64,
}

pub struct SimilarByTagsResult {
    pub has_tags: bool,
    pub hits: Vec<TagHit>,
}

/// `findSimilarByTags(db, seedId, { limit, minShared })` (limit clamp: fallback
/// 24, max 80).
pub fn find_similar_by_tags(
    conn: &Connection,
    seed_id: i64,
    limit: f64,
    min_shared: f64,
) -> rusqlite::Result<SimilarByTagsResult> {
    let limit = {
        let n = limit.floor();
        if !n.is_finite() || n <= 0.0 {
            24
        } else {
            n.min(80.0) as i64
        }
    };
    let min_shared = {
        let n = if min_shared.is_nan() || min_shared == 0.0 { 1.0 } else { min_shared };
        n.floor().max(1.0) as i64
    };
    let empty = SimilarByTagsResult { has_tags: false, hits: Vec::new() };
    if seed_id <= 0 {
        return Ok(empty);
    }
    let seed_tag_count: i64 = conn.query_row(
        "SELECT COUNT(DISTINCT tagId) AS count FROM tagsInMedia WHERE mediaId = ?1",
        params![seed_id],
        |r| r.get(0),
    )?;
    if seed_tag_count <= 0 {
        return Ok(empty);
    }
    let candidate_limit = (limit * 4).max(limit).min(200);
    let mut stmt = conn.prepare(
        "WITH seed_tags AS (
      SELECT DISTINCT tagId AS tagId
      FROM tagsInMedia
      WHERE mediaId = :seedId
    ),
    shared AS (
      SELECT
        tim.mediaId AS mediaId,
        COUNT(DISTINCT tim.tagId) AS shared
      FROM tagsInMedia tim
      INNER JOIN seed_tags st ON st.tagId = tim.tagId
      WHERE tim.mediaId != :seedId
      GROUP BY tim.mediaId
      HAVING COUNT(DISTINCT tim.tagId) >= :minShared
      ORDER BY COUNT(DISTINCT tim.tagId) DESC, tim.mediaId ASC
      LIMIT :candidateLimit
    )
    SELECT
      shared.mediaId AS mediaId,
      shared.shared AS shared,
      (
        SELECT COUNT(DISTINCT tim2.tagId)
        FROM tagsInMedia tim2
        WHERE tim2.mediaId = shared.mediaId
      ) AS tagCount
    FROM shared",
    )?;
    let rows = stmt.query_map(
        named_params! {
            ":seedId": seed_id,
            ":minShared": min_shared,
            ":candidateLimit": candidate_limit,
        },
        |r| {
            Ok((
                r.get::<_, Option<i64>>(0)?,
                r.get::<_, Option<i64>>(1)?,
                r.get::<_, Option<i64>>(2)?,
            ))
        },
    )?;
    let mut hits = Vec::new();
    for row in rows {
        let (media_id, shared, tag_count) = row?;
        let media_id = match media_id {
            Some(v) if v > 0 => v,
            _ => continue,
        };
        let shared = shared.unwrap_or(0);
        let tag_count = tag_count.unwrap_or(0);
        if shared <= 0 {
            continue;
        }
        hits.push(TagHit {
            id: media_id,
            shared_count: shared,
            tag_count,
            score: jaccard_similarity(shared as f64, seed_tag_count as f64, tag_count as f64),
        });
    }
    // Stable sort, same comparator as Node.
    hits.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(b.shared_count.cmp(&a.shared_count))
            .then(a.id.cmp(&b.id))
    });
    hits.truncate(limit as usize);
    Ok(SimilarByTagsResult { has_tags: true, hits })
}

// --- RRF fusion ---------------------------------------------------------------

/// One fused neighbor: `{ id, score, signals, [tileIndex] }`.
#[derive(Clone)]
pub struct HybridHit {
    pub id: i64,
    pub score: f64,
    /// Insertion-ordered `signals` object (`clip` before `tags`).
    pub signals: Vec<(&'static str, f64)>,
    pub tile_index: Option<i64>,
}

struct ListHit {
    id: i64,
    score: f64,
    tile_index: Option<i64>,
}

struct SimilarityList {
    signal: &'static str,
    weight: f64,
    hits: Vec<ListHit>,
}

/// `mergeMediaSimilarityLists(lists, { limit, excludeIds, minScoreRatio })`
/// with the default `rrfK` of 60 and no `minScore`.
fn merge_media_similarity_lists(
    lists: &[SimilarityList],
    limit: i64,
    exclude: &[f64],
    min_score_ratio: Option<f64>,
) -> Vec<HybridHit> {
    if limit <= 0 {
        return Vec::new();
    }
    let k = 60.0_f64;
    let exclude: Vec<f64> = exclude.iter().copied().filter(|v| v.is_finite() && *v > 0.0).collect();
    let mut order: Vec<i64> = Vec::new();
    let mut by_id: HashMap<i64, HybridHit> = HashMap::new();
    for list in lists {
        let w = if list.weight.is_finite() && list.weight > 0.0 { list.weight } else { 1.0 };
        for (index, hit) in list.hits.iter().enumerate() {
            let id = hit.id;
            if id <= 0 || exclude.iter().any(|e| *e == id as f64) {
                continue;
            }
            let rank = (index + 1) as f64;
            let rrf = w / (k + rank);
            let existing = by_id.entry(id).or_insert_with(|| {
                order.push(id);
                HybridHit { id, score: 0.0, signals: Vec::new(), tile_index: None }
            });
            existing.score += rrf;
            if hit.score.is_finite() {
                if let Some(slot) = existing.signals.iter_mut().find(|(s, _)| *s == list.signal) {
                    slot.1 = hit.score;
                } else {
                    existing.signals.push((list.signal, hit.score));
                }
            }
            if list.signal == "clip" && existing.tile_index.is_none() {
                if let Some(t) = hit.tile_index {
                    if t >= 0 {
                        existing.tile_index = Some(t);
                    }
                }
            }
        }
    }
    let mut ranked: Vec<HybridHit> = order.iter().map(|id| by_id.remove(id).unwrap()).collect();
    ranked.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.id.cmp(&b.id))
    });
    if let Some(ratio) = min_score_ratio {
        if ratio.is_finite() && ratio > 0.0 && !ranked.is_empty() {
            let floor = ranked[0].score * ratio.min(1.0);
            ranked.retain(|h| h.score >= floor);
        }
    }
    ranked.truncate(limit as usize);
    ranked
}

// --- series diversity -----------------------------------------------------------

/// JS `\s` (WhiteSpace + LineTerminator) as an explicit class.
const JS_WS: &str = r"\t\n\x0B\x0C\r \u{A0}\u{1680}\u{2000}-\u{200A}\u{2028}\u{2029}\u{202F}\u{205F}\u{3000}\u{FEFF}";

fn re_ext() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\.[^.]+$").unwrap())
}

fn re_part() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    // `/i` without `u`: ASCII-only case folding for these letters.
    R.get_or_init(|| {
        Regex::new(&format!(
            r"[{ws}._\-]+(?:[pP][aA][rR][tT]|[sS][cC][eE][nN][eE]|[pP][tT]|[sS][cC])[{ws}._\-]*[0-9]+$",
            ws = JS_WS
        ))
        .unwrap()
    })
}

fn re_num() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(&format!(r"[{ws}._\-]+[0-9]{{1,4}}$", ws = JS_WS)).unwrap())
}

fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_whitespace)
}

/// `String(v || '')` for a basics-row JSON field.
fn js_or_string(v: Option<&Value>) -> Option<String> {
    match v {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s.is_empty() => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Bool(false)) => None,
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => None,
        Some(Value::Number(n)) => Some(n.to_string()),
        Some(other) => Some(other.to_string()),
    }
}

/// `mediaSeriesKey({ basename, name, path })`.
pub fn media_series_key(basename: Option<&str>, name: Option<&str>, path: Option<&str>) -> String {
    let raw_src = basename.filter(|s| !s.is_empty()).or(name.filter(|s| !s.is_empty())).unwrap_or("");
    let raw = js_trim(raw_src);
    if raw.is_empty() {
        let p = path.unwrap_or("").replace('\\', "/");
        let leaf = p.split('/').filter(|s| !s.is_empty()).last().unwrap_or("");
        return if leaf.is_empty() { String::new() } else { media_series_key(Some(leaf), None, None) };
    }
    let stem_owned = re_ext().replace(raw, "").into_owned();
    let stem = js_trim(&stem_owned);
    if stem.is_empty() {
        return String::new();
    }
    let s1 = re_part().replace(stem, "").into_owned();
    let s2 = re_num().replace(&s1, "").into_owned();
    let stripped = js_trim(&s2);
    if stripped.is_empty() { stem.to_lowercase() } else { stripped.to_lowercase() }
}

fn row_series_key(row: &Value) -> String {
    let b = js_or_string(row.get("basename"));
    let n = js_or_string(row.get("name"));
    let p = js_or_string(row.get("path"));
    media_series_key(b.as_deref(), n.as_deref(), p.as_deref())
}

/// `diversifyIdsBySeriesKey(rankedIds, byId, { limit, reservedKeys })`.
fn diversify_ids_by_series_key(
    ranked_ids: &[i64],
    by_id: &HashMap<i64, Value>,
    limit: i64,
    reserved_keys: &[String],
) -> Vec<i64> {
    if limit <= 0 {
        return Vec::new();
    }
    let mut seen: HashSet<String> = reserved_keys
        .iter()
        .map(|k| js_trim(k).to_lowercase())
        .filter(|k| !k.is_empty())
        .collect();
    let mut out = Vec::new();
    for &id in ranked_ids {
        if out.len() as i64 >= limit {
            break;
        }
        let row = match by_id.get(&id) {
            Some(r) => r,
            None => continue,
        };
        let mut key = row_series_key(row);
        if key.is_empty() {
            key = format!("id:{id}");
        }
        if seen.contains(&key) {
            continue;
        }
        seen.insert(key);
        out.push(id);
    }
    out
}

// --- findSimilarHybrid ------------------------------------------------------------

pub struct HybridResult {
    pub seed_id: i64,
    pub has_signals: bool,
    pub has_embedding: bool,
    pub has_tags: bool,
    pub ids: Vec<i64>,
    pub hits: Vec<HybridHit>,
}

/// `clampLimit(limit)` (fallback 48, max 200); `None` = `undefined`.
fn clamp_hybrid_limit(limit: Option<f64>) -> i64 {
    let n = limit.unwrap_or(f64::NAN).floor();
    if !n.is_finite() || n <= 0.0 {
        48
    } else {
        n.min(200.0) as i64
    }
}

fn load_by_id(conn: &Connection, ids: &[i64]) -> rusqlite::Result<HashMap<i64, Value>> {
    let binds: Vec<SqlValue> = ids.iter().map(|i| SqlValue::Integer(*i)).collect();
    let rows = load_media_basics_by_ids(conn, &binds)?;
    let mut map = HashMap::new();
    for row in rows {
        if let Some(id) = row.get("id").and_then(|v| v.as_i64()) {
            map.insert(id, row);
        }
    }
    Ok(map)
}

/// `findSimilarHybrid(db, seedId, { limit, encodeSeedIfMissing, excludeIds })`
/// (default `minScoreRatio` 0.45). `encode` is the on-demand CLIP encode used by
/// `findSimilarByClip` on a seed miss.
pub fn find_similar_hybrid(
    conn: &Connection,
    seed_id: i64,
    limit: Option<f64>,
    encode_seed_if_missing: bool,
    exclude_ids: &[f64],
    encode: &dyn Fn(&Connection, i64),
) -> rusqlite::Result<HybridResult> {
    if seed_id <= 0 {
        return Ok(HybridResult {
            seed_id,
            has_signals: false,
            has_embedding: false,
            has_tags: false,
            ids: Vec::new(),
            hits: Vec::new(),
        });
    }
    let id = seed_id;
    let limit = clamp_hybrid_limit(limit);
    let fetch_limit = (limit * 3 + 1).min(80);
    let min_score_ratio = 0.45_f64;

    let has_clip_row = conn
        .query_row(
            "SELECT mediaId FROM mediaClipEmbeddings WHERE mediaId = ?1 AND model = ?2 LIMIT 1",
            params![id, CLIP_EMBEDDING_INDEX_KEY],
            |r| r.get::<_, Option<i64>>(0),
        )
        .optional()?
        .flatten()
        .is_some();

    let sqlite_path = conn
        .path()
        .map(|p| p.to_string())
        .unwrap_or_default();
    let db_path = crate::services::clip_search_index::library_folder_from_sqlite(&sqlite_path);
    let (clip_has_embedding, clip_hits) = if encode_seed_if_missing || has_clip_row {
        let r = media_clip_similarity::find_similar_by_clip(
            conn,
            &sqlite_path,
            &db_path,
            id,
            Some(fetch_limit),
            encode,
        )?;
        (r.has_embedding, r.hits)
    } else {
        (false, Vec::new())
    };
    let tags = find_similar_by_tags(conn, id, fetch_limit as f64, 1.0)?;

    let mut lists: Vec<SimilarityList> = Vec::new();
    if clip_has_embedding && !clip_hits.is_empty() {
        lists.push(SimilarityList {
            signal: "clip",
            weight: 1.0,
            hits: clip_hits
                .iter()
                .map(|h| ListHit { id: h.id, score: h.score, tile_index: h.tile_index })
                .collect(),
        });
    }
    if tags.has_tags && !tags.hits.is_empty() {
        lists.push(SimilarityList {
            signal: "tags",
            weight: 0.95,
            hits: tags
                .hits
                .iter()
                .map(|h| ListHit { id: h.id, score: h.score, tile_index: None })
                .collect(),
        });
    }
    if lists.is_empty() {
        return Ok(HybridResult {
            seed_id: id,
            has_signals: false,
            has_embedding: clip_has_embedding,
            has_tags: tags.has_tags,
            ids: Vec::new(),
            hits: Vec::new(),
        });
    }

    let mut excl: Vec<f64> = vec![id as f64];
    excl.extend(
        exclude_ids
            .iter()
            .copied()
            .filter(|e| e.is_finite() && *e > 0.0 && *e != id as f64),
    );
    let ranked = merge_media_similarity_lists(
        &lists,
        (limit * 5).max(24).min(120),
        &excl,
        Some(min_score_ratio),
    );
    if ranked.is_empty() {
        return Ok(HybridResult {
            seed_id: id,
            has_signals: true,
            has_embedding: clip_has_embedding,
            has_tags: tags.has_tags,
            ids: vec![id],
            hits: Vec::new(),
        });
    }
    let ranked_ids: Vec<i64> = ranked.iter().map(|h| h.id).collect();
    let mut all = vec![id];
    all.extend(&ranked_ids);
    let by_id = load_by_id(conn, &all)?;
    let seed_key = match by_id.get(&id) {
        Some(row) => row_series_key(row),
        None => String::new(),
    };
    let neighbor_ids = diversify_ids_by_series_key(&ranked_ids, &by_id, limit, &[seed_key]);
    let score_by_id: HashMap<i64, &HybridHit> = ranked.iter().map(|h| (h.id, h)).collect();
    let hits: Vec<HybridHit> = neighbor_ids
        .iter()
        .filter_map(|nid| score_by_id.get(nid).map(|h| (*h).clone()))
        .collect();
    let mut ids = vec![id];
    ids.extend(&neighbor_ids);
    Ok(HybridResult {
        seed_id: id,
        has_signals: true,
        has_embedding: clip_has_embedding,
        has_tags: tags.has_tags,
        ids,
        hits,
    })
}

// --- serialization ----------------------------------------------------------------

fn ecma(x: f64) -> String {
    let mut buf = ryu_js::Buffer::new();
    buf.format(x).to_string()
}

fn hit_json(h: &HybridHit) -> String {
    let signals: Vec<String> =
        h.signals.iter().map(|(k, v)| format!("\"{k}\":{}", ecma(*v))).collect();
    let mut s = format!("{{\"id\":{},\"score\":{},\"signals\":{{{}}}", h.id, ecma(h.score), signals.join(","));
    if let Some(t) = h.tile_index {
        s.push_str(&format!(",\"tileIndex\":{t}"));
    }
    s.push('}');
    s
}

/// Exact JSON body of the Node `similarHybrid` controller.
pub fn hybrid_response_json(r: &HybridResult) -> String {
    let ids: Vec<String> = r.ids.iter().map(|i| i.to_string()).collect();
    let hits: Vec<String> = r.hits.iter().map(hit_json).collect();
    format!(
        "{{\"seedId\":{},\"hasSignals\":{},\"hasEmbedding\":{},\"hasTags\":{},\"ids\":[{}],\"hits\":[{}]}}",
        r.seed_id,
        r.has_signals,
        r.has_embedding,
        r.has_tags,
        ids.join(","),
        hits.join(",")
    )
}

// --- homeSimilar --------------------------------------------------------------------

const SEED_CANDIDATE_LIMIT: i64 = 24;
const VIEWED_SEED_BIAS: f64 = 0.4;
const CONTINUE_EXCLUDE_LIMIT: i64 = 12;

#[derive(Clone)]
struct Seed {
    id: i64,
    name: Option<String>,
    basename: Option<String>,
    path: Option<String>,
    media_type_id: Option<i64>,
    reason: &'static str,
}

/// `Math.random()` stand-in: splitmix64 seeded from the clock + a counter.
pub(crate) fn js_random() -> f64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static STATE: AtomicU64 = AtomicU64::new(0);
    let mut cur = STATE.load(Ordering::Relaxed);
    if cur == 0 {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        cur = t | 1;
    }
    cur = cur.wrapping_add(0x9E37_79B9_7F4A_7C15);
    STATE.store(cur, Ordering::Relaxed);
    let mut z = cur;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

fn shuffle_copy(items: &[Seed]) -> Vec<Seed> {
    let mut next = items.to_vec();
    let mut i = next.len();
    while i > 1 {
        i -= 1;
        let j = ((js_random() * (i + 1) as f64).floor() as usize).min(i);
        next.swap(i, j);
    }
    next
}

/// `orderHomeSimilarSeeds(viewed, randomPool, { limit: 24, viewedBias: 0.4 })`.
fn order_home_similar_seeds(viewed: &[Seed], random_pool: &[Seed]) -> Vec<Seed> {
    let limit = SEED_CANDIDATE_LIMIT as usize;
    let vs = shuffle_copy(viewed);
    let rs = shuffle_copy(random_pool);
    let mut seen: HashSet<i64> = HashSet::new();
    let mut out = Vec::new();
    let (mut vi, mut ri) = (0usize, 0usize);
    while out.len() < limit {
        while vi < vs.len() && seen.contains(&vs[vi].id) {
            vi += 1;
        }
        while ri < rs.len() && seen.contains(&rs[ri].id) {
            ri += 1;
        }
        let have_v = vi < vs.len();
        let have_r = ri < rs.len();
        if !have_v && !have_r {
            break;
        }
        let take_v = have_v && (!have_r || js_random() < VIEWED_SEED_BIAS);
        let seed = if take_v {
            vi += 1;
            vs[vi - 1].clone()
        } else {
            ri += 1;
            rs[ri - 1].clone()
        };
        if seen.contains(&seed.id) {
            continue;
        }
        seen.insert(seed.id);
        out.push(seed);
    }
    out
}

const ELIGIBLE_SEED_WHERE: &str = "
  (
    EXISTS (
      SELECT 1 FROM mediaClipEmbeddings e
      WHERE e.mediaId = media.id AND e.model = :model
    )
    OR EXISTS (
      SELECT 1 FROM tagsInMedia t WHERE t.mediaId = media.id
    )
  )
";

fn nullable_string(v: Option<SqlValue>) -> Option<String> {
    match v {
        None | Some(SqlValue::Null) => None,
        Some(SqlValue::Text(s)) if s.is_empty() => None,
        Some(SqlValue::Text(s)) => Some(s),
        Some(SqlValue::Integer(i)) => Some(i.to_string()),
        Some(SqlValue::Real(f)) => Some(ecma(f)),
        Some(SqlValue::Blob(_)) => None,
    }
}

fn load_seed_candidates(conn: &Connection, sql: &str, reason: &'static str) -> rusqlite::Result<Vec<Seed>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(
        named_params! { ":model": CLIP_EMBEDDING_INDEX_KEY, ":limit": SEED_CANDIDATE_LIMIT },
        |r| {
            Ok(Seed {
                id: r.get::<_, i64>(0)?,
                name: nullable_string(r.get(1).ok()),
                basename: nullable_string(r.get(2).ok()),
                path: nullable_string(r.get(3).ok()),
                media_type_id: r.get::<_, Option<i64>>(4)?,
                reason,
            })
        },
    )?;
    rows.collect()
}

fn library_has_similar_signals(conn: &Connection) -> rusqlite::Result<bool> {
    let indexed: i64 = conn.query_row(
        "SELECT COUNT(*) AS count FROM mediaClipEmbeddings WHERE model = ?1",
        params![CLIP_EMBEDDING_INDEX_KEY],
        |r| r.get(0),
    )?;
    if indexed > 0 {
        return Ok(true);
    }
    let tagged: Option<i64> = conn
        .query_row("SELECT 1 AS ok FROM tagsInMedia LIMIT 1", [], |r| r.get(0))
        .optional()?;
    Ok(tagged == Some(1))
}

fn opt_str_json(v: &Option<String>) -> Value {
    v.as_ref().map(|s| Value::String(s.clone())).unwrap_or(Value::Null)
}

/// `toHomeItem(row, extra)` serialized: `{...row, tags:[], values:[], key, ...extra}`.
/// `extra` is pre-serialized `"k":v` pairs.
fn home_item_json(row: &Value, extra: &[String]) -> String {
    let mut obj = row.as_object().cloned().unwrap_or_default();
    let id_str = match row.get("id") {
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::String(s)) => s.clone(),
        _ => "undefined".to_string(),
    };
    obj.insert("tags".into(), Value::Array(Vec::new()));
    obj.insert("values".into(), Value::Array(Vec::new()));
    obj.insert("key".into(), Value::String(id_str));
    let base = serde_json::to_string(&Value::Object(obj)).unwrap();
    if extra.is_empty() {
        return base;
    }
    format!("{},{}}}", &base[..base.len() - 1], extra.join(","))
}

/// `parseGridTileIndex(value)` with the 9-tile grid.
fn parse_grid_tile_index(v: Option<i64>) -> Option<i64> {
    v.filter(|i| *i >= 0 && *i < 9)
}

fn build_similar_for_seed(
    conn: &Connection,
    mut seed: Seed,
    limit: f64,
    exclude_ids: &[f64],
) -> rusqlite::Result<Option<String>> {
    let noop = |_: &Connection, _: i64| {};
    let hybrid = find_similar_hybrid(conn, seed.id, Some(limit), false, exclude_ids, &noop)?;
    if !hybrid.has_signals || hybrid.hits.is_empty() {
        return Ok(None);
    }
    let neighbor_ids: Vec<i64> = hybrid.hits.iter().map(|h| h.id).collect();
    let mut all = vec![seed.id];
    all.extend(&neighbor_ids);
    let by_id = load_by_id(conn, &all)?;
    let score_by_id: HashMap<i64, &HybridHit> = hybrid.hits.iter().map(|h| (h.id, h)).collect();
    let seed_row = by_id.get(&seed.id);
    if let Some(row) = seed_row {
        let as_ns = |k: &str| match row.get(k) {
            Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
            Some(Value::Number(n)) => Some(n.to_string()),
            _ => None,
        };
        if let Some(v) = as_ns("name") {
            seed.name = Some(v);
        }
        if let Some(v) = as_ns("basename") {
            seed.basename = Some(v);
        }
        if let Some(v) = as_ns("path") {
            seed.path = Some(v);
        }
        if let Some(n) = row.get("mediaTypeId").and_then(|v| v.as_i64()) {
            seed.media_type_id = Some(n);
        }
    }
    let seed_item = match seed_row {
        Some(row) => home_item_json(row, &["\"isSeed\":true".to_string()]),
        None => "null".to_string(),
    };
    let mut items: Vec<String> = Vec::new();
    for nid in &neighbor_ids {
        let row = match by_id.get(nid) {
            Some(r) => r,
            None => continue,
        };
        let hit = score_by_id.get(nid);
        let tile = parse_grid_tile_index(hit.and_then(|h| h.tile_index));
        let mut extra = Vec::new();
        if let Some(t) = tile {
            extra.push(format!("\"semanticTileIndex\":{t}"));
        }
        if let Some(h) = hit {
            let signals: Vec<String> =
                h.signals.iter().map(|(k, v)| format!("\"{k}\":{}", ecma(*v))).collect();
            let mut sim = format!("{{\"score\":{},\"signals\":{{{}}}", ecma(h.score), signals.join(","));
            if let Some(t) = tile {
                sim.push_str(&format!(",\"tileIndex\":{t}"));
            }
            sim.push('}');
            extra.push(format!("\"similarity\":{sim}"));
        }
        items.push(home_item_json(row, &extra));
    }
    if items.is_empty() {
        return Ok(None);
    }
    let seed_json = serde_json::json!({
        "id": seed.id,
        "name": opt_str_json(&seed.name),
        "basename": opt_str_json(&seed.basename),
        "path": opt_str_json(&seed.path),
        "mediaTypeId": seed.media_type_id,
        "reason": seed.reason,
    });
    Ok(Some(format!(
        "{{\"seed\":{},\"seedItem\":{},\"items\":[{}]}}",
        serde_json::to_string(&seed_json).unwrap(),
        seed_item,
        items.join(",")
    )))
}

const EMPTY_HOME_SIMILAR: &str = "{\"seed\":null,\"seedItem\":null,\"items\":[]}";

/// `getHomeSimilar(db, { limit, excludeSeedId })` -> exact JSON body.
pub fn get_home_similar(
    conn: &Connection,
    limit: f64,
    exclude_seed_id: Option<f64>,
) -> rusqlite::Result<String> {
    // Math.min(Math.max(Number(limit) || 12, 1), 24)
    let base = if limit == 0.0 || limit.is_nan() { 12.0 } else { limit };
    let limit = base.max(1.0).min(24.0);
    if !library_has_similar_signals(conn)? {
        return Ok(EMPTY_HOME_SIMILAR.to_string());
    }
    let cw = home_media::get_continue_watching(conn, CONTINUE_EXCLUDE_LIMIT)?;
    let mut exclude_ids: Vec<f64> = cw
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|r| r.get("id").and_then(|v| v.as_f64()))
                .filter(|id| id.is_finite() && *id > 0.0)
                .collect()
        })
        .unwrap_or_default();
    if let Some(e) = exclude_seed_id {
        if e.is_finite() && e > 0.0 {
            exclude_ids.push(e);
        }
    }
    let excluded = |s: &Seed| exclude_ids.iter().any(|e| *e == s.id as f64);
    let viewed_sql = format!(
        "SELECT media.id, media.name, media.basename, media.path, media.mediaTypeId
    FROM media
    WHERE media.viewedAt IS NOT NULL
      AND media.viewedAt != ''
      AND {ELIGIBLE_SEED_WHERE}
    ORDER BY media.viewedAt DESC
    LIMIT :limit"
    );
    let random_sql = format!(
        "SELECT media.id, media.name, media.basename, media.path, media.mediaTypeId
    FROM media
    WHERE {ELIGIBLE_SEED_WHERE}
    ORDER BY RANDOM()
    LIMIT :limit"
    );
    let viewed: Vec<Seed> = load_seed_candidates(conn, &viewed_sql, "viewed")?
        .into_iter()
        .filter(|s| !excluded(s))
        .collect();
    let pool: Vec<Seed> = load_seed_candidates(conn, &random_sql, "any")?
        .into_iter()
        .filter(|s| !excluded(s))
        .collect();
    for candidate in order_home_similar_seeds(&viewed, &pool) {
        if let Some(body) = build_similar_for_seed(conn, candidate, limit, &exclude_ids)? {
            return Ok(body);
        }
    }
    Ok(EMPTY_HOME_SIMILAR.to_string())
}

//! Port of `shared/duplicateSimilarity.ts` (policy + pairwise evidence) and the
//! one-target search of `api/services/duplicateSimilarity.ts`
//! (`findSimilarityGroupForTarget`).
//!
//! Fixed evidence levels instead of tunable weights:
//! - exact: same byte size and oshash. The only level merged automatically.
//! - version: preview frames match while the files differ. Manual review only.
//! - pending: large files of exactly the same size whose fingerprint is not
//!   known yet. Never merged.

// Evidence/group fields are kept for the Maintenance similarity search port.
#![allow(dead_code)]

use std::collections::HashMap;

use rusqlite::{types::Value as SqlValue, Connection};
use serde_json::{json, Value};
use unicode_normalization::UnicodeNormalization;

use crate::repositories::settings;

pub const DUPLICATE_POLICY_SETTING: &str = "duplicateSimilarityPolicy";
pub const DEFAULT_SIZE_CANDIDATE_MIN_BYTES: i64 = 512 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strictness {
    Strict,
    Balanced,
    Loose,
}

impl Strictness {
    /// `VISUAL_STRICTNESS[...]` → (visualMinimum, minimumFrames).
    fn limits(self) -> (f64, usize) {
        match self {
            Strictness::Strict => (94.0, 8),
            Strictness::Balanced => (90.0, 7),
            Strictness::Loose => (85.0, 6),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Priority {
    Quality,
    Largest,
    Smallest,
    Oldest,
    Newest,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DuplicatePolicy {
    pub search_similar_videos: bool,
    pub visual_strictness: Strictness,
    pub priority: Priority,
    /// `files === 'keep'`.
    pub files_keep: bool,
    pub auto_merge: bool,
    pub size_candidate_min_bytes: i64,
}

impl Default for DuplicatePolicy {
    fn default() -> Self {
        Self {
            search_similar_videos: true,
            visual_strictness: Strictness::Balanced,
            priority: Priority::Quality,
            files_keep: true,
            auto_merge: false,
            size_candidate_min_bytes: DEFAULT_SIZE_CANDIDATE_MIN_BYTES,
        }
    }
}

/// JS `Number(x) > 0` for the legacy `weights.visual`.
fn js_number_positive(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f > 0.0),
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() {
                false
            } else {
                t.parse::<f64>().is_ok_and(|f| f > 0.0)
            }
        }
        _ => false,
    }
}

/// `parseDuplicatePolicy(raw)`: the current shape and the earlier weighted one.
pub fn parse_duplicate_policy(raw: &Value) -> DuplicatePolicy {
    let fallback = DuplicatePolicy::default();
    let parsed;
    let value = match raw {
        Value::String(s) => match serde_json::from_str::<Value>(s) {
            Ok(v) => {
                parsed = v;
                &parsed
            }
            Err(_) => return fallback,
        },
        other => other,
    };
    let Some(obj) = value.as_object() else { return fallback };
    let weights = obj.get("weights").and_then(Value::as_object);
    let legacy_minimum = obj.get("visualMinimum").and_then(Value::as_f64);
    let visual_strictness = match obj.get("visualStrictness").and_then(Value::as_str) {
        Some("strict") => Strictness::Strict,
        Some("balanced") => Strictness::Balanced,
        Some("loose") => Strictness::Loose,
        _ => match legacy_minimum {
            None => fallback.visual_strictness,
            Some(m) if m >= 93.0 => Strictness::Strict,
            Some(m) if m <= 86.0 => Strictness::Loose,
            Some(_) => Strictness::Balanced,
        },
    };
    let search_similar_videos = match obj.get("searchSimilarVideos") {
        Some(Value::Bool(b)) => *b,
        _ => match weights {
            Some(w) => js_number_positive(w.get("visual")),
            None => fallback.search_similar_videos,
        },
    };
    let priority = match obj.get("priority").and_then(Value::as_str) {
        Some("quality") => Priority::Quality,
        Some("largest") => Priority::Largest,
        Some("smallest") => Priority::Smallest,
        Some("oldest") => Priority::Oldest,
        Some("newest") => Priority::Newest,
        _ => fallback.priority,
    };
    let files_keep = obj.get("files").and_then(Value::as_str) != Some("delete");
    let size_candidate_min_bytes = match obj.get("sizeCandidateMinBytes").and_then(Value::as_f64) {
        Some(n) if n.is_finite() => n.round().max(0.0) as i64,
        _ => DEFAULT_SIZE_CANDIDATE_MIN_BYTES,
    };
    DuplicatePolicy {
        search_similar_videos,
        visual_strictness,
        priority,
        files_keep,
        auto_merge: obj.get("autoMerge") == Some(&Value::Bool(true)) && files_keep,
        size_candidate_min_bytes,
    }
}

/// `readDuplicatePolicy(db)`.
pub fn read_duplicate_policy(conn: &Connection) -> DuplicatePolicy {
    let row = settings::find_by_option(conn, DUPLICATE_POLICY_SETTING).unwrap_or(Value::Null);
    parse_duplicate_policy(row.get("value").unwrap_or(&Value::Null))
}

#[derive(Clone, Debug, Default)]
pub struct SimilarityItem {
    pub id: i64,
    pub media_type_id: Option<i64>,
    pub path: String,
    pub basename: Option<String>,
    pub filesize: Option<f64>,
    pub oshash: Option<String>,
    pub visual_hash: Option<String>,
    pub visual_hash_tiles: Option<String>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub created_at: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Exact,
    Version,
    Pending,
    None,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Exact => "exact",
            Level::Version => "version",
            Level::Pending => "pending",
            Level::None => "none",
        }
    }
}

#[derive(Clone, Debug)]
pub struct SimilarityEvidence {
    pub ids: (i64, i64),
    pub level: Level,
    pub score: f64,
    pub signals: [Option<f64>; 5],
    pub matching_frames: usize,
    pub eligible: bool,
}

impl SimilarityEvidence {
    pub fn to_json(&self) -> Value {
        let s = |i: usize| self.signals[i].map(Value::from).unwrap_or(Value::Null);
        json!({
            "ids": [self.ids.0, self.ids.1],
            "level": self.level.as_str(),
            "matchingFrames": self.matching_frames,
            "signals": { "path": s(0), "name": s(1), "size": s(2), "oshash": s(3), "visual": s(4) },
            "score": self.score,
            "eligible": self.eligible,
        })
    }
}

fn is_hash16(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `hashSimilarity(a, b)`: 100 * (64 - hamming) / 64 over two 64-bit hex hashes.
pub fn hash_similarity(a: Option<&str>, b: Option<&str>) -> Option<f64> {
    let (a, b) = (a?, b?);
    if !is_hash16(a) || !is_hash16(b) {
        return None;
    }
    let x = u64::from_str_radix(a, 16).ok()?;
    let y = u64::from_str_radix(b, 16).ok()?;
    let distance = (x ^ y).count_ones() as f64;
    Some(100.0 * (64.0 - distance) / 64.0)
}

fn filename(item: &SimilarityItem) -> String {
    let base = match item.basename.as_deref() {
        Some(b) if !b.is_empty() => b.to_string(),
        _ => item.path.rsplit(['\\', '/']).next().unwrap_or("").to_string(),
    };
    // `.replace(/\.[^.]+$/, '')`: drop the last extension (needs ≥1 char after the dot).
    let stem = match base.rfind('.') {
        Some(i) if i + 1 < base.len() => &base[..i],
        _ => &base[..],
    };
    stem.nfc().collect::<String>().to_lowercase()
}

/// `Number(x) || 0`.
fn num(x: Option<f64>) -> f64 {
    x.filter(|v| v.is_finite()).unwrap_or(0.0)
}

fn non_empty(s: &Option<String>) -> Option<&str> {
    s.as_deref().filter(|v| !v.is_empty())
}

/// `compareSimilarity(a, b, policy)`.
pub fn compare_similarity(a: &SimilarityItem, b: &SimilarityItem, policy: &DuplicatePolicy) -> SimilarityEvidence {
    let (visual_minimum, minimum_frames) = policy.visual_strictness.limits();
    let grid = hash_similarity(a.visual_hash.as_deref(), b.visual_hash.as_deref());
    let tiles_a: Vec<&str> = a.visual_hash_tiles.as_deref().unwrap_or("").split(':').collect();
    let tiles_b: Vec<&str> = b.visual_hash_tiles.as_deref().unwrap_or("").split(':').collect();
    let available: Vec<f64> = (0..9)
        .filter_map(|i| hash_similarity(tiles_a.get(i).copied(), tiles_b.get(i).copied()))
        .collect();
    let matching_frames = available.iter().filter(|v| **v >= visual_minimum).count();
    let frames_match = available.len() == 9 && matching_frames >= minimum_frames;
    let tile_score = frames_match.then(|| available.iter().sum::<f64>() / 9.0);
    let visual = if grid.is_none() && tile_score.is_none() {
        None
    } else {
        Some(grid.unwrap_or(0.0).max(tile_score.unwrap_or(0.0)))
    };
    let size_a = num(a.filesize);
    let size_b = num(b.filesize);
    let (fa, fb) = (filename(a), filename(b));
    let flag = |x: bool| if x { 100.0 } else { 0.0 };
    let path = (!a.path.is_empty() && !b.path.is_empty()).then(|| flag(a.path == b.path));
    let name = (!fa.is_empty() && !fb.is_empty()).then(|| flag(fa == fb));
    let size = (size_a > 0.0 && size_b > 0.0).then(|| flag(size_a == size_b));
    let oshash = match (non_empty(&a.oshash), non_empty(&b.oshash)) {
        (Some(x), Some(y)) => Some(flag(x == y && size_a == size_b)),
        _ => None,
    };
    let different_types = matches!((a.media_type_id, b.media_type_id), (Some(x), Some(y)) if x != y);
    let version_match =
        policy.search_similar_videos && (grid.is_some_and(|g| g >= visual_minimum) || frames_match);
    let pending = policy.size_candidate_min_bytes > 0
        && size == Some(100.0)
        && size_a >= policy.size_candidate_min_bytes as f64
        && oshash.is_none();
    let level = if different_types {
        Level::None
    } else if oshash == Some(100.0) {
        Level::Exact
    } else if version_match {
        Level::Version
    } else if pending {
        Level::Pending
    } else {
        Level::None
    };
    let score = match level {
        Level::Exact => 100.0,
        Level::Version => (visual.unwrap_or(0.0) * 10.0).round() / 10.0,
        _ => 0.0,
    };
    SimilarityEvidence {
        ids: (a.id, b.id),
        level,
        score,
        signals: [path, name, size, oshash, visual],
        matching_frames,
        eligible: matches!(level, Level::Exact | Level::Version),
    }
}

fn compare_original(a: &SimilarityItem, b: &SimilarityItem, priority: Priority) -> std::cmp::Ordering {
    let area = |x: &SimilarityItem| num(x.width) * num(x.height);
    let size = num(b.filesize) - num(a.filesize);
    let date = a.created_at.as_deref().unwrap_or("").cmp(b.created_at.as_deref().unwrap_or(""));
    let date_n = date as i32 as f64;
    let primary = match priority {
        Priority::Quality => area(b) - area(a),
        Priority::Largest => size,
        Priority::Smallest => -size,
        Priority::Oldest => date_n,
        Priority::Newest => -date_n,
    };
    let key = if primary != 0.0 && !primary.is_nan() {
        primary
    } else if size != 0.0 {
        size
    } else {
        (a.id - b.id) as f64
    };
    key.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
}

/// `pickSimilarityOriginal(items, priority)`.
pub fn pick_similarity_original(items: &[SimilarityItem], priority: Priority) -> Option<i64> {
    let mut sorted: Vec<&SimilarityItem> = items.iter().collect();
    sorted.sort_by(|a, b| compare_original(a, b, priority));
    sorted.first().map(|i| i.id)
}

#[derive(Clone, Debug)]
pub struct SimilarityGroup {
    pub original_id: i64,
    pub item_ids: Vec<i64>,
    pub similarity: Vec<SimilarityEvidence>,
    /// `[original, ...others]`, the rows the client shows side by side.
    pub similarity_items: Vec<SimilarityItem>,
}

fn opt_num_json(v: Option<f64>) -> Value {
    match v {
        Some(n) if n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 => json!(n as i64),
        Some(n) => serde_json::Number::from_f64(n).map(Value::Number).unwrap_or(Value::Null),
        None => Value::Null,
    }
}

impl SimilarityItem {
    /// The SQL row as Node returns it (same column order).
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "mediaTypeId": self.media_type_id,
            "path": self.path,
            "basename": self.basename,
            "filesize": opt_num_json(self.filesize),
            "oshash": self.oshash,
            "visualHash": self.visual_hash,
            "visualHashTiles": self.visual_hash_tiles,
            "width": opt_num_json(self.width),
            "height": opt_num_json(self.height),
            "createdAt": self.created_at,
        })
    }
}

impl SimilarityGroup {
    pub fn to_json(&self) -> Value {
        json!({
            "key": format!("similarity-{}", self.original_id),
            "originalId": self.original_id,
            "itemIds": self.item_ids,
            "similarity": self.similarity.iter().map(SimilarityEvidence::to_json).collect::<Vec<_>>(),
            "similarityItems": self.similarity_items.iter().map(SimilarityItem::to_json).collect::<Vec<_>>(),
        })
    }
}

/// `couldMatch`: cheap pre-filter before the full comparison.
fn could_match(a: &SimilarityItem, b: &SimilarityItem, policy: &DuplicatePolicy) -> bool {
    (non_empty(&a.oshash).is_some() && a.oshash == b.oshash && a.filesize == b.filesize)
        || (policy.search_similar_videos
            && ((non_empty(&a.visual_hash).is_some() && non_empty(&b.visual_hash).is_some())
                || (non_empty(&a.visual_hash_tiles).is_some() && non_empty(&b.visual_hash_tiles).is_some())))
}

pub enum LoadError {
    Db(rusqlite::Error),
    /// More than 5000 rows: `similarity_scope_too_large`.
    TooLarge,
}

impl From<rusqlite::Error> for LoadError {
    fn from(e: rusqlite::Error) -> Self {
        LoadError::Db(e)
    }
}

/// `loadSimilarityItems(db, mediaTypeId, mediaIds)`: bounded so the pairwise
/// pass stays tractable; filtered searches can always narrow a large library.
pub fn load_similarity_items(conn: &Connection, media_type_id: Option<f64>, media_ids: Option<&[i64]>) -> Result<Vec<SimilarityItem>, LoadError> {
    if media_ids.is_some_and(|ids| ids.is_empty()) {
        return Ok(Vec::new());
    }
    // `mediaTypeId || null`: 0 / NaN become null.
    let type_param = match media_type_id {
        Some(t) if t != 0.0 && !t.is_nan() => {
            if t.fract() == 0.0 && t.abs() < 9.2e18 {
                SqlValue::Integer(t as i64)
            } else {
                SqlValue::Real(t)
            }
        }
        _ => SqlValue::Null,
    };
    let ids_clause = media_ids
        .map(|ids| format!(" AND m.id IN ({})", ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",")))
        .unwrap_or_default();
    let rows = query_items(
        conn,
        &format!("SELECT {SIMILARITY_COLUMNS} WHERE m.deletedAt IS NULL AND (?1 IS NULL OR m.mediaTypeId = ?1){ids_clause} LIMIT 5001"),
        &[type_param],
    )?;
    if rows.len() > 5000 {
        return Err(LoadError::TooLarge);
    }
    Ok(rows)
}

/// `similarityGrouping` driven to the end: one original per step, every member
/// passes against its original (no transitive chains). `on_step(done, total)`
/// runs before the first step, after each step and at the end; returning
/// false cancels the search (`None`).
pub fn group_similarity_items(
    items: &[SimilarityItem],
    policy: &DuplicatePolicy,
    mut on_step: impl FnMut(usize, usize) -> bool,
) -> Option<Vec<SimilarityGroup>> {
    let total = items.len();
    if !on_step(0, total) {
        return None;
    }
    let mut order: Vec<usize> = (0..total).collect();
    order.sort_by(|&a, &b| compare_original(&items[a], &items[b], policy.priority));
    let index_of: HashMap<i64, usize> = items.iter().enumerate().map(|(i, it)| (it.id, i)).collect();
    // Pending flags in the original item order (`Map` insertion order).
    let mut pending = vec![true; total];
    let mut pending_count = total;
    let mut groups = Vec::new();
    for o in order {
        if !pending[o] {
            continue;
        }
        pending[o] = false;
        pending_count -= 1;
        let original = &items[o];
        let evidence: Vec<SimilarityEvidence> = (0..total)
            .filter(|&j| pending[j] && could_match(original, &items[j], policy))
            .map(|j| compare_similarity(original, &items[j], policy))
            .filter(|m| m.eligible)
            .collect();
        if !evidence.is_empty() {
            let mut item_ids = vec![original.id];
            let mut similarity_items = vec![original.clone()];
            for m in &evidence {
                item_ids.push(m.ids.1);
                if let Some(&j) = index_of.get(&m.ids.1) {
                    if pending[j] {
                        pending[j] = false;
                        pending_count -= 1;
                    }
                    similarity_items.push(items[j].clone());
                }
            }
            groups.push(SimilarityGroup { original_id: original.id, item_ids, similarity: evidence, similarity_items });
        }
        if !on_step(total - pending_count, total) {
            return None;
        }
    }
    if !on_step(total, total) {
        return None;
    }
    Some(groups)
}

/// Reusable across many targets in one pass: cards with a visual index, per media type.
#[derive(Default)]
pub struct SimilarityTargetCache {
    visual: HashMap<Option<i64>, Vec<SimilarityItem>>,
}

const SIMILARITY_COLUMNS: &str = "m.id, m.mediaTypeId, m.path, m.basename, m.filesize, m.oshash, \
    m.visualHash, m.visualHashTiles, COALESCE(v.width, i.width) AS width, \
    COALESCE(v.height, i.height) AS height, COALESCE(m.mediaCreatedAt, m.createdAt) AS createdAt FROM media m \
    LEFT JOIN videoMetadata v ON v.mediaId = m.id LEFT JOIN imageMetadata i ON i.mediaId = m.id";

const VISUAL_SQL: &str = "(m.visualHash IS NOT NULL OR m.visualHashTiles IS NOT NULL)";

fn opt_f64(v: SqlValue) -> Option<f64> {
    match v {
        SqlValue::Integer(i) => Some(i as f64),
        SqlValue::Real(f) => Some(f),
        SqlValue::Text(t) => t.trim().parse().ok(),
        _ => None,
    }
}

fn opt_text(v: SqlValue) -> Option<String> {
    match v {
        SqlValue::Text(t) => Some(t),
        SqlValue::Integer(i) => Some(i.to_string()),
        SqlValue::Real(f) => Some(f.to_string()),
        _ => None,
    }
}

fn query_items(conn: &Connection, sql: &str, params: &[SqlValue]) -> rusqlite::Result<Vec<SimilarityItem>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(params.iter()), |r| {
        Ok(SimilarityItem {
            id: r.get(0)?,
            media_type_id: r.get::<_, Option<i64>>(1)?,
            path: opt_text(r.get(2)?).unwrap_or_default(),
            basename: opt_text(r.get(3)?),
            filesize: opt_f64(r.get(4)?),
            oshash: opt_text(r.get(5)?),
            visual_hash: opt_text(r.get(6)?),
            visual_hash_tiles: opt_text(r.get(7)?),
            width: opt_f64(r.get(8)?),
            height: opt_f64(r.get(9)?),
            created_at: opt_text(r.get(10)?),
        })
    })?;
    rows.collect()
}

fn type_param(id: Option<i64>) -> SqlValue {
    id.map(SqlValue::Integer).unwrap_or(SqlValue::Null)
}

/// `findSimilarityGroupForTarget(db, targetId, cache)`.
pub fn find_similarity_group_for_target(
    conn: &Connection,
    target_id: i64,
    cache: Option<&mut SimilarityTargetCache>,
) -> rusqlite::Result<Option<SimilarityGroup>> {
    let policy = read_duplicate_policy(conn);
    let target = query_items(
        conn,
        &format!("SELECT {SIMILARITY_COLUMNS} WHERE m.id = ?1 AND m.deletedAt IS NULL"),
        &[SqlValue::Integer(target_id)],
    )?
    .into_iter()
    .next();
    let Some(target) = target else { return Ok(None) };

    let mut clauses: Vec<&str> = Vec::new();
    if non_empty(&target.oshash).is_some() {
        clauses.push("(m.oshash = ?3 AND m.filesize = ?4)");
    }
    let visual = policy.search_similar_videos
        && (non_empty(&target.visual_hash).is_some() || non_empty(&target.visual_hash_tiles).is_some());
    let has_cache = cache.is_some();
    if visual && !has_cache {
        clauses.push(VISUAL_SQL);
    }
    if clauses.is_empty() && !visual {
        return Ok(None);
    }
    let type_id = target.media_type_id;
    let mut order: Vec<i64> = Vec::new();
    let mut by_id: HashMap<i64, SimilarityItem> = HashMap::new();
    if !clauses.is_empty() {
        let sql = format!(
            "SELECT {SIMILARITY_COLUMNS} WHERE m.deletedAt IS NULL AND m.id != ?1 AND m.mediaTypeId IS ?2 AND ({})",
            clauses.join(" OR ")
        );
        let params = [
            SqlValue::Integer(target_id),
            type_param(type_id),
            target.oshash.clone().map(SqlValue::Text).unwrap_or(SqlValue::Null),
            target.filesize.map(SqlValue::Real).unwrap_or(SqlValue::Null),
        ];
        // Keep only the params the SQL references (rusqlite rejects unused ones).
        let used = if clauses.contains(&"(m.oshash = ?3 AND m.filesize = ?4)") { 4 } else { 2 };
        for row in query_items(conn, &sql, &params[..used])? {
            if by_id.insert(row.id, row.clone()).is_none() {
                order.push(row.id);
            }
        }
    }
    if visual {
        if let Some(cache) = cache {
            if !cache.visual.contains_key(&type_id) {
                let pool = query_items(
                    conn,
                    &format!("SELECT {SIMILARITY_COLUMNS} WHERE m.deletedAt IS NULL AND m.mediaTypeId IS ?1 AND {VISUAL_SQL}"),
                    &[type_param(type_id)],
                )?;
                cache.visual.insert(type_id, pool);
            }
            for row in &cache.visual[&type_id] {
                if row.id != target_id && !by_id.contains_key(&row.id) {
                    by_id.insert(row.id, row.clone());
                    order.push(row.id);
                }
            }
        }
    }
    let matches: Vec<SimilarityItem> = order
        .iter()
        .filter_map(|id| by_id.get(id))
        .filter(|item| compare_similarity(&target, item, &policy).eligible)
        .cloned()
        .collect();
    if matches.is_empty() {
        return Ok(None);
    }
    let mut members = vec![target.clone()];
    members.extend(matches);
    let preferred_id = pick_similarity_original(&members, policy.priority);
    let anchored_on = |original: &SimilarityItem| -> Option<SimilarityGroup> {
        let others: Vec<&SimilarityItem> = members.iter().filter(|i| i.id != original.id).collect();
        let similarity: Vec<SimilarityEvidence> =
            others.iter().map(|i| compare_similarity(original, i, &policy)).collect();
        similarity.iter().all(|m| m.eligible).then(|| SimilarityGroup {
            original_id: original.id,
            item_ids: std::iter::once(original.id).chain(others.iter().map(|i| i.id)).collect(),
            similarity,
            similarity_items: std::iter::once(original.clone()).chain(others.iter().map(|i| (*i).clone())).collect(),
        })
    };
    let preferred = members.iter().find(|i| Some(i.id) == preferred_id);
    let group = preferred
        .filter(|p| p.id != target.id)
        .and_then(&anchored_on)
        .or_else(|| anchored_on(&target));
    Ok(group)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_by_original_with_progress_and_cancel() {
        let items = vec![
            item(1, "C:/a/movie.mp4", 100.0, Some("aaaa")),
            item(2, "D:/b/movie.mp4", 100.0, Some("aaaa")),
            item(3, "C:/c/other.mp4", 50.0, Some("bbbb")),
        ];
        let policy = DuplicatePolicy::default();
        let mut steps = Vec::new();
        let groups = group_similarity_items(&items, &policy, |d, t| {
            steps.push((d, t));
            true
        })
        .unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].item_ids, vec![1, 2]);
        let json = groups[0].to_json();
        assert_eq!(json["key"], "similarity-1");
        assert_eq!(json["similarityItems"][1]["id"], 2);
        assert_eq!(json["similarityItems"][1]["filesize"], 100);
        assert_eq!(steps.first(), Some(&(0, 3)));
        assert_eq!(steps.last(), Some(&(3, 3)));
        assert!(group_similarity_items(&items, &policy, |d, _| d == 0).is_none());
    }

    fn item(id: i64, path: &str, size: f64, oshash: Option<&str>) -> SimilarityItem {
        SimilarityItem {
            id,
            media_type_id: Some(1),
            path: path.into(),
            filesize: Some(size),
            oshash: oshash.map(str::to_string),
            ..Default::default()
        }
    }

    #[test]
    fn parses_current_and_legacy_policies() {
        assert_eq!(parse_duplicate_policy(&Value::Null), DuplicatePolicy::default());
        assert_eq!(parse_duplicate_policy(&json!("not json")), DuplicatePolicy::default());
        let p = parse_duplicate_policy(&json!(r#"{"weights":{"visual":0},"visualMinimum":95,"files":"delete","autoMerge":true,"sizeCandidateMinBytes":10.6}"#));
        assert!(!p.search_similar_videos);
        assert_eq!(p.visual_strictness, Strictness::Strict);
        assert!(!p.files_keep);
        assert!(!p.auto_merge);
        assert_eq!(p.size_candidate_min_bytes, 11);
        let p = parse_duplicate_policy(&json!({"visualStrictness":"loose","priority":"oldest","autoMerge":true}));
        assert_eq!(p.visual_strictness, Strictness::Loose);
        assert_eq!(p.priority, Priority::Oldest);
        assert!(p.auto_merge);
    }

    #[test]
    fn levels_follow_shared_rules() {
        let policy = DuplicatePolicy::default();
        let a = item(1, "C:/a/Clip.mp4", 1000.0, Some("00000000000000ff"));
        let b = item(2, "D:/b/clip.MKV", 1000.0, Some("00000000000000ff"));
        let e = compare_similarity(&a, &b, &policy);
        assert_eq!(e.level, Level::Exact);
        assert_eq!(e.signals[1], Some(100.0));
        assert_eq!(e.signals[0], Some(0.0));
        assert!(e.eligible);

        let mut c = item(3, "x.mp4", 2000.0, None);
        c.visual_hash = Some("ffffffffffffffff".into());
        let mut d = item(4, "y.mp4", 3000.0, None);
        d.visual_hash = Some("fffffffffffffffe".into());
        let e = compare_similarity(&c, &d, &policy);
        assert_eq!(e.level, Level::Version);
        assert_eq!(e.score, 98.4);

        let big = DEFAULT_SIZE_CANDIDATE_MIN_BYTES as f64;
        let e = compare_similarity(&item(5, "p", big, None), &item(6, "q", big, None), &policy);
        assert_eq!(e.level, Level::Pending);
        assert!(!e.eligible);

        let mut other = b.clone();
        other.media_type_id = Some(2);
        assert_eq!(compare_similarity(&a, &other, &policy).level, Level::None);
    }

    #[test]
    fn original_by_priority() {
        let mut a = item(1, "a", 100.0, None);
        let mut b = item(2, "b", 200.0, None);
        a.created_at = Some("2020".into());
        b.created_at = Some("2021".into());
        let items = vec![a, b];
        assert_eq!(pick_similarity_original(&items, Priority::Largest), Some(2));
        assert_eq!(pick_similarity_original(&items, Priority::Smallest), Some(1));
        assert_eq!(pick_similarity_original(&items, Priority::Oldest), Some(1));
        assert_eq!(pick_similarity_original(&items, Priority::Newest), Some(2));
        // Quality ties on area → falls back to the larger file.
        assert_eq!(pick_similarity_original(&items, Priority::Quality), Some(2));
    }
}

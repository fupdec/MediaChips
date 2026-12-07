//! Port of `api/services/homeTagSpotlight.js` — the Home "tag spotlight"
//! (`GET /api/home/tag-spotlight`): one attention-worthy tag picked by weighted
//! random, with its profile gaps, actionable tips, sample media, co-occurring
//! tags, pinned values and nested tags.
//!
//! Pure SQL over `tags` + `meta` (+ `tagsInMedia` / `valuesInTags` / `tagsInTags`
//! / `pinnedMetas` / `media`). The only non-determinism is the weighted pick,
//! which Node draws from `Math.random()`; here the uniform `[0,1)` draw comes
//! from SQLite `random()`. Everything downstream of the pick is fully
//! determined by which candidate is selected — so for a single candidate the
//! whole response is deterministic, matching Node's `pickWeightedRandom`
//! (which always returns item 0 when there is exactly one item).
//!
//! The sample-media rows reuse `home_media::map_sample_media` (Node's
//! `mapSampleMedia` emits the identical shape over the identical projection).
//! Output key order mirrors the Node service exactly (serde_json `preserve_order`).

use rusqlite::params;
use rusqlite::types::Value as SqlValue;
use rusqlite::{Connection, Row};
use serde_json::{json, Map, Value};

use crate::services::home_media::{
    map_sample_media, sql_to_json, MEDIA_HOME_FROM, MEDIA_NOT_IN_TRASH_SQL, MEDIA_SAMPLE_SELECT,
};
use crate::services::media_items_loader::js_number_from_f64;

/// `isEnabledFlag(value)` = `value === true || value === 1 || value === '1'`.
/// SQLite has no boolean, so the raw-column value is `1` (INTEGER, or REAL from a
/// loosely typed store) or the string `"1"`.
fn is_enabled_flag(v: &SqlValue) -> bool {
    match v {
        SqlValue::Integer(1) => true,
        SqlValue::Real(f) => *f == 1.0,
        SqlValue::Text(s) => s == "1",
        _ => false,
    }
}

/// `isBlank(value)` = `value == null || String(value).trim() === ''`. A numeric
/// value stringifies to a non-empty token, so it is never blank.
fn is_blank(v: &SqlValue) -> bool {
    match v {
        SqlValue::Null => true,
        SqlValue::Text(s) => s.trim().is_empty(),
        _ => false,
    }
}

/// JS `Number(value)` over a better-sqlite3 cell: `null` → 0, INTEGER/REAL → the
/// number, TEXT → `Number(trim(s))` (`''` → 0, non-numeric → NaN).
fn js_number(v: &SqlValue) -> f64 {
    match v {
        SqlValue::Null => 0.0,
        SqlValue::Integer(n) => *n as f64,
        SqlValue::Real(f) => *f,
        SqlValue::Text(s) => {
            let t = s.trim();
            if t.is_empty() {
                0.0
            } else {
                t.parse::<f64>().unwrap_or(f64::NAN)
            }
        }
        SqlValue::Blob(_) => f64::NAN,
    }
}

/// JS truthiness test for a better-sqlite3 cell (so `!row.x` ⇔ `js_falsy(&x)`):
/// `null`, `0`/`NaN`, and the empty string are falsy; `"0"` and any other
/// non-empty string are truthy.
fn js_falsy(v: &SqlValue) -> bool {
    match v {
        SqlValue::Null => true,
        SqlValue::Integer(n) => *n == 0,
        SqlValue::Real(f) => *f == 0.0 || f.is_nan(),
        SqlValue::Text(s) => s.is_empty(),
        SqlValue::Blob(b) => b.is_empty(),
    }
}

/// `Number(x) || 0` rendered as JSON (an integer-valued float prints as integer).
fn number_or_zero(v: &SqlValue) -> Value {
    let n = js_number(v);
    let out = if n == 0.0 || n.is_nan() { 0.0 } else { n };
    js_number_from_f64(out)
}

/// One `loadCandidates` row. Pass-through columns are kept as raw `SqlValue` so
/// the output is byte-faithful; the aggregate counts are plain integers.
struct Candidate {
    id: i64,
    name: SqlValue,
    synonyms: SqlValue,
    rating: SqlValue,
    favorite: SqlValue,
    bookmark: SqlValue,
    country: SqlValue,
    color: SqlValue,
    views: SqlValue,
    viewed_at: SqlValue,
    meta_id: SqlValue,
    created_at: SqlValue,
    updated_at: SqlValue,
    meta_name: SqlValue,
    meta_icon: SqlValue,
    meta_synonyms: SqlValue,
    meta_bookmark: SqlValue,
    meta_country: SqlValue,
    meta_rating: SqlValue,
    meta_favorite: SqlValue,
    meta_color: SqlValue,
    media_count: i64,
    value_count: i64,
    nested_tag_count: i64,
    pinned_field_count: i64,
}

impl Candidate {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Candidate {
            id: row.get(0)?,
            name: row.get::<_, SqlValue>(1)?,
            synonyms: row.get::<_, SqlValue>(2)?,
            rating: row.get::<_, SqlValue>(3)?,
            favorite: row.get::<_, SqlValue>(4)?,
            bookmark: row.get::<_, SqlValue>(5)?,
            country: row.get::<_, SqlValue>(6)?,
            color: row.get::<_, SqlValue>(7)?,
            views: row.get::<_, SqlValue>(8)?,
            viewed_at: row.get::<_, SqlValue>(9)?,
            meta_id: row.get::<_, SqlValue>(10)?,
            created_at: row.get::<_, SqlValue>(11)?,
            updated_at: row.get::<_, SqlValue>(12)?,
            meta_name: row.get::<_, SqlValue>(13)?,
            meta_icon: row.get::<_, SqlValue>(14)?,
            meta_synonyms: row.get::<_, SqlValue>(15)?,
            meta_bookmark: row.get::<_, SqlValue>(16)?,
            meta_country: row.get::<_, SqlValue>(17)?,
            meta_rating: row.get::<_, SqlValue>(18)?,
            meta_favorite: row.get::<_, SqlValue>(19)?,
            meta_color: row.get::<_, SqlValue>(20)?,
            media_count: row.get(21)?,
            value_count: row.get(22)?,
            nested_tag_count: row.get(23)?,
            pinned_field_count: row.get(24)?,
        })
    }
}

/// `scoreTagSpotlightCandidate(row)` — higher = more likely to be spotlighted.
fn score_candidate(c: &Candidate) -> i64 {
    let mut score = 1i64;
    if c.media_count <= 0 {
        score += 8;
    }
    if js_falsy(&c.views) || js_falsy(&c.viewed_at) {
        score += 5;
    }
    if is_enabled_flag(&c.meta_synonyms) && is_blank(&c.synonyms) {
        score += 3;
    }
    if is_enabled_flag(&c.meta_bookmark) && is_blank(&c.bookmark) {
        score += 3;
    }
    if is_enabled_flag(&c.meta_country) && is_blank(&c.country) {
        score += 2;
    }
    if is_enabled_flag(&c.meta_rating) && !(js_number(&c.rating) > 0.0) {
        score += 2;
    }
    if is_enabled_flag(&c.meta_color) && is_blank(&c.color) {
        score += 1;
    }
    if c.pinned_field_count > 0 && c.value_count < c.pinned_field_count {
        score += 3;
    }
    if c.media_count > 0 && c.nested_tag_count <= 0 {
        score += 1;
    }
    score
}

/// `buildTagSpotlightGaps(row)`.
fn build_gaps(c: &Candidate) -> Vec<&'static str> {
    let mut gaps: Vec<&'static str> = Vec::new();
    if is_enabled_flag(&c.meta_synonyms) && is_blank(&c.synonyms) {
        gaps.push("synonyms");
    }
    if is_enabled_flag(&c.meta_bookmark) && is_blank(&c.bookmark) {
        gaps.push("bookmark");
    }
    if is_enabled_flag(&c.meta_country) && is_blank(&c.country) {
        gaps.push("country");
    }
    if is_enabled_flag(&c.meta_rating) && !(js_number(&c.rating) > 0.0) {
        gaps.push("rating");
    }
    if is_enabled_flag(&c.meta_color) && is_blank(&c.color) {
        gaps.push("color");
    }
    // Math.min(pinnedFieldCount, 1) == 1 whenever pinnedFieldCount > 0, so the
    // first branch fires only when there are no stored values at all.
    if c.pinned_field_count > 0 && c.value_count < c.pinned_field_count.min(1) {
        gaps.push("pinned_values");
    } else if c.pinned_field_count > 1 && c.value_count < div_ceil_2(c.pinned_field_count) {
        gaps.push("pinned_values");
    }
    if c.media_count > 0 && c.nested_tag_count <= 0 {
        gaps.push("nested_tags");
    }
    gaps
}

/// `Math.ceil(n / 2)` for `n >= 0`.
fn div_ceil_2(n: i64) -> i64 {
    (n + 1) / 2
}

/// `buildTagSpotlightTips(row, gaps)` — stable sort by priority, dedup by id
/// (keep first), keep the first six.
fn build_tips(c: &Candidate, gaps: &[&'static str]) -> Vec<Value> {
    let has = |g: &str| gaps.contains(&g);
    // (id, priority, action) in push order.
    let mut tips: Vec<(&'static str, i64, &'static str)> = Vec::new();
    if c.media_count <= 0 {
        tips.push(("no_media", 10, "open_media"));
        tips.push(("add_to_media", 20, "open_media"));
        tips.push(("delete_unused", 30, "delete"));
    }
    if js_falsy(&c.views) || js_falsy(&c.viewed_at) {
        tips.push(("view", 40, "open"));
    }
    if has("synonyms") {
        tips.push(("add_synonyms", 50, "edit"));
    }
    if has("bookmark") {
        tips.push(("add_bookmark", 55, "edit"));
    }
    if has("rating") {
        tips.push(("rate", 60, "edit"));
    }
    if has("pinned_values")
        || has("country")
        || has("color")
        || has("synonyms")
        || has("bookmark")
        || has("rating")
    {
        tips.push(("fill_info", 45, "edit"));
    }
    if c.media_count > 0 {
        tips.push(("explore_media", 80, "open_media"));
    }
    if has("nested_tags") || c.media_count > 0 {
        tips.push(("add_related_tags", 90, "edit"));
    }

    // Stable sort by priority (Array.prototype.sort is stable in V8).
    tips.sort_by_key(|t| t.1);

    let mut seen: Vec<&'static str> = Vec::new();
    let mut out: Vec<Value> = Vec::new();
    for (id, priority, action) in tips {
        if seen.contains(&id) {
            continue;
        }
        seen.push(id);
        let mut m = Map::new();
        m.insert("id".into(), Value::String(id.to_string()));
        m.insert("priority".into(), Value::from(priority));
        m.insert("action".into(), Value::String(action.to_string()));
        out.push(Value::Object(m));
        if out.len() == 6 {
            break;
        }
    }
    out
}

/// `pickWeightedRandom(candidates, scoreOf, random)` — index of the picked
/// candidate. `random_unit` is the `[0,1)` draw. Returns the last item as the
/// numeric-drift fallback, matching Node.
fn pick_weighted_random(candidates: &[Candidate], random_unit: f64) -> usize {
    let mut total = 0f64;
    let weights: Vec<f64> = candidates
        .iter()
        .map(|c| {
            let w = (score_candidate(c) as f64).max(1.0);
            total += w;
            w
        })
        .collect();
    let mut cursor = random_unit * total;
    for (i, w) in weights.iter().enumerate() {
        cursor -= w;
        if cursor <= 0.0 {
            return i;
        }
    }
    candidates.len() - 1
}

/// `loadCandidates(db, excludeTagId)`. `exclude` is the controller-resolved,
/// already-`Number()`-coerced value (a JS number that may be fractional), bound
/// as a SQLite REAL exactly as Node does, so a non-integer exclusion matches no
/// integer `tags.id` and filters nothing.
fn load_candidates(conn: &Connection, exclude: Option<f64>) -> rusqlite::Result<Vec<Candidate>> {
    let exclude_clause = if exclude.is_some() {
        "AND tags.id != ?1"
    } else {
        ""
    };
    let sql = format!(
        "
    SELECT
      tags.id AS id,
      tags.name AS name,
      tags.synonyms AS synonyms,
      tags.rating AS rating,
      tags.favorite AS favorite,
      tags.bookmark AS bookmark,
      tags.country AS country,
      tags.color AS color,
      tags.views AS views,
      tags.viewedAt AS viewedAt,
      tags.metaId AS metaId,
      tags.createdAt AS createdAt,
      tags.updatedAt AS updatedAt,
      meta.name AS metaName,
      meta.icon AS metaIcon,
      meta.synonyms AS metaSynonyms,
      meta.bookmark AS metaBookmark,
      meta.country AS metaCountry,
      meta.rating AS metaRating,
      meta.favorite AS metaFavorite,
      meta.color AS metaColor,
      (
        SELECT COUNT(*)
        FROM tagsInMedia tim
        INNER JOIN media ON media.id = tim.mediaId
        WHERE tim.tagId = tags.id
          AND {trash}
      ) AS mediaCount,
      (
        SELECT COUNT(*)
        FROM valuesInTags vit
        WHERE vit.tagId = tags.id
          AND vit.value IS NOT NULL
          AND TRIM(vit.value) != ''
      ) AS valueCount,
      (
        SELECT COUNT(*)
        FROM tagsInTags tit
        WHERE tit.parentTagId = tags.id
      ) AS nestedTagCount,
      (
        SELECT COUNT(*)
        FROM pinnedMetas pm
        WHERE pm.pinnedMetaId = tags.metaId
          AND COALESCE(pm.show, 1) = 1
      ) AS pinnedFieldCount
    FROM tags
    INNER JOIN meta ON meta.id = tags.metaId
    WHERE tags.metaId IS NOT NULL
      AND COALESCE(meta.hidden, 0) = 0
      AND meta.type = 'array'
      {exclude_clause}
  ",
        trash = MEDIA_NOT_IN_TRASH_SQL,
        exclude_clause = exclude_clause,
    );

    let mut stmt = conn.prepare(&sql)?;
    let rows = match exclude {
        Some(id) => stmt
            .query_map(params![id], Candidate::from_row)?
            .collect::<rusqlite::Result<Vec<Candidate>>>()?,
        None => stmt
            .query_map([], Candidate::from_row)?
            .collect::<rusqlite::Result<Vec<Candidate>>>()?,
    };
    Ok(rows)
}

/// `loadSampleMedia(db, tagId, limit)` — reuses `mapHomeItem`.
fn load_sample_media(conn: &Connection, tag_id: i64, limit: i64) -> rusqlite::Result<Vec<Value>> {
    let sql = format!(
        "{select}\n {from}\n INNER JOIN tagsInMedia ON tagsInMedia.mediaId = media.id\n WHERE tagsInMedia.tagId = ?1\n   AND {trash}\n ORDER BY (media.viewedAt IS NULL), media.viewedAt DESC, media.createdAt DESC, media.id DESC\n LIMIT ?2",
        select = MEDIA_SAMPLE_SELECT,
        from = MEDIA_HOME_FROM,
        trash = MEDIA_NOT_IN_TRASH_SQL,
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(params![tag_id, limit], map_sample_media)?
        .collect::<rusqlite::Result<Vec<Value>>>()?;
    Ok(rows)
}

/// `loadTagValues(db, tagId)` — `{ value, metaId }` rows.
fn load_tag_values(conn: &Connection, tag_id: i64) -> rusqlite::Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT value, metaId FROM valuesInTags WHERE tagId = ?1 AND value IS NOT NULL AND TRIM(value) != ''",
    )?;
    let rows = stmt
        .query_map([tag_id], |row| {
            let mut m = Map::new();
            m.insert("value".into(), sql_to_json(row.get::<_, SqlValue>(0)?));
            m.insert("metaId".into(), sql_to_json(row.get::<_, SqlValue>(1)?));
            Ok(Value::Object(m))
        })?
        .collect::<rusqlite::Result<Vec<Value>>>()?;
    Ok(rows)
}

/// `loadNestedTags(db, tagId)` — `{ tagId, metaId, name, color }` rows.
fn load_nested_tags(conn: &Connection, tag_id: i64) -> rusqlite::Result<Vec<Value>> {
    let mut stmt = conn.prepare(
        "SELECT\n      tags.id AS tagId,\n      tagsInTags.metaId AS metaId,\n      tags.name AS name,\n      tags.color AS color\n    FROM tagsInTags\n    INNER JOIN tags ON tags.id = tagsInTags.tagId\n    WHERE tagsInTags.parentTagId = ?1\n    ORDER BY tags.name COLLATE NOCASE ASC\n    LIMIT 12",
    )?;
    let rows = stmt
        .query_map([tag_id], |row| {
            let mut m = Map::new();
            m.insert("tagId".into(), sql_to_json(row.get::<_, SqlValue>(0)?));
            m.insert("metaId".into(), sql_to_json(row.get::<_, SqlValue>(1)?));
            m.insert("name".into(), sql_to_json(row.get::<_, SqlValue>(2)?));
            m.insert("color".into(), sql_to_json(row.get::<_, SqlValue>(3)?));
            Ok(Value::Object(m))
        })?
        .collect::<rusqlite::Result<Vec<Value>>>()?;
    Ok(rows)
}

/// `findCooccurringTags(db, tagId)` — no-media-type branch. `{ id, name, metaId,
/// color }` rows; `[]` when `tagId` is not a positive finite number.
fn find_cooccurring_tags(conn: &Connection, tag_id: i64) -> rusqlite::Result<Vec<Value>> {
    if tag_id <= 0 {
        return Ok(Vec::new());
    }
    let mut stmt = conn.prepare(
        "SELECT DISTINCT\n      tags.id AS id,\n      tags.name AS name,\n      tags.metaId AS metaId,\n      tags.color AS color\n    FROM tagsInMedia seed\n    INNER JOIN tagsInMedia other\n      ON other.mediaId = seed.mediaId\n      AND other.tagId != ?1\n    INNER JOIN tags ON tags.id = other.tagId\n    WHERE seed.tagId = ?1\n    ORDER BY tags.metaId ASC, tags.name COLLATE NOCASE ASC",
    )?;
    let rows = stmt
        .query_map([tag_id], |row| {
            let mut m = Map::new();
            m.insert("id".into(), sql_to_json(row.get::<_, SqlValue>(0)?));
            m.insert("name".into(), sql_to_json(row.get::<_, SqlValue>(1)?));
            m.insert("metaId".into(), sql_to_json(row.get::<_, SqlValue>(2)?));
            m.insert("color".into(), sql_to_json(row.get::<_, SqlValue>(3)?));
            Ok(Value::Object(m))
        })?
        .collect::<rusqlite::Result<Vec<Value>>>()?;
    Ok(rows)
}

/// `getHomeTagSpotlight(db, { excludeTagId })`. `exclude` is the controller-
/// resolved exclusion (`Some` only when finite and `> 0`). The controller never
/// overrides the sample/co-occurring limits, so they take their defaults of 6
/// (clamped 1..=12) and 8 (clamped 1..=16).
pub fn get_home_tag_spotlight(conn: &Connection, exclude: Option<f64>) -> rusqlite::Result<Value> {
    const SAMPLE_MEDIA_LIMIT: i64 = 6;
    const COOCCURRING_LIMIT: usize = 8;

    let candidates = load_candidates(conn, exclude)?;
    if candidates.is_empty() {
        // If exclude filtered everything out, retry without exclude.
        if exclude.is_some() {
            return get_home_tag_spotlight(conn, None);
        }
        return Ok(json!({ "tag": null }));
    }

    let random_unit: f64 =
        conn.query_row("SELECT (abs(random()) % 1000000000) / 1000000000.0", [], |r| {
            r.get(0)
        })?;
    let idx = pick_weighted_random(&candidates, random_unit);
    let picked = &candidates[idx];

    let gaps = build_gaps(picked);
    let tips = build_tips(picked, &gaps);

    let sample_media = if picked.media_count > 0 {
        load_sample_media(conn, picked.id, SAMPLE_MEDIA_LIMIT)?
    } else {
        Vec::new()
    };
    let mut cooccurring = find_cooccurring_tags(conn, picked.id)?;
    cooccurring.truncate(COOCCURRING_LIMIT);
    let values = load_tag_values(conn, picked.id)?;
    let nested_tags = load_nested_tags(conn, picked.id)?;

    let total_count: i64 = conn.query_row(
        "SELECT COUNT(*) AS count\n    FROM tags\n    INNER JOIN meta ON meta.id = tags.metaId\n    WHERE tags.metaId IS NOT NULL\n      AND COALESCE(meta.hidden, 0) = 0\n      AND meta.type = 'array'",
        [],
        |r| r.get(0),
    )?;
    // Number(totalTags?.count) || candidates.length
    let total_tags = if total_count != 0 {
        total_count
    } else {
        candidates.len() as i64
    };

    let gaps_json: Vec<Value> = gaps.iter().map(|g| Value::String(g.to_string())).collect();

    // tag --------------------------------------------------------------------
    let mut tag = Map::new();
    tag.insert("id".into(), Value::from(picked.id));
    tag.insert("name".into(), sql_to_json(picked.name.clone()));
    tag.insert("synonyms".into(), sql_to_json(picked.synonyms.clone()));
    tag.insert("rating".into(), number_or_zero(&picked.rating));
    tag.insert("favorite".into(), Value::Bool(is_enabled_flag(&picked.favorite)));
    tag.insert("bookmark".into(), sql_to_json(picked.bookmark.clone()));
    tag.insert("country".into(), sql_to_json(picked.country.clone()));
    tag.insert("color".into(), sql_to_json(picked.color.clone()));
    tag.insert("views".into(), number_or_zero(&picked.views));
    tag.insert("viewedAt".into(), sql_to_json(picked.viewed_at.clone()));
    tag.insert("metaId".into(), sql_to_json(picked.meta_id.clone()));
    tag.insert("createdAt".into(), sql_to_json(picked.created_at.clone()));
    tag.insert("updatedAt".into(), sql_to_json(picked.updated_at.clone()));
    tag.insert("values".into(), Value::Array(values));
    tag.insert("tags".into(), Value::Array(nested_tags));

    // meta -------------------------------------------------------------------
    let mut meta = Map::new();
    meta.insert("id".into(), sql_to_json(picked.meta_id.clone()));
    meta.insert("name".into(), sql_to_json(picked.meta_name.clone()));
    meta.insert("icon".into(), sql_to_json(picked.meta_icon.clone()));
    meta.insert("synonyms".into(), Value::Bool(is_enabled_flag(&picked.meta_synonyms)));
    meta.insert("bookmark".into(), Value::Bool(is_enabled_flag(&picked.meta_bookmark)));
    meta.insert("country".into(), Value::Bool(is_enabled_flag(&picked.meta_country)));
    meta.insert("rating".into(), Value::Bool(is_enabled_flag(&picked.meta_rating)));
    meta.insert("favorite".into(), Value::Bool(is_enabled_flag(&picked.meta_favorite)));
    meta.insert("color".into(), Value::Bool(is_enabled_flag(&picked.meta_color)));
    meta.insert("type".into(), Value::String("array".into()));

    // response ---------------------------------------------------------------
    let mut out = Map::new();
    out.insert("tag".into(), Value::Object(tag));
    out.insert("meta".into(), Value::Object(meta));
    out.insert("mediaCount".into(), Value::from(picked.media_count));
    out.insert("sampleMedia".into(), Value::Array(sample_media));
    out.insert("cooccurring".into(), Value::Array(cooccurring));
    out.insert("gaps".into(), Value::Array(gaps_json));
    out.insert("tips".into(), Value::Array(tips));
    out.insert("attentionScore".into(), Value::from(score_candidate(picked)));
    out.insert("totalTags".into(), Value::from(total_tags));

    Ok(Value::Object(out))
}

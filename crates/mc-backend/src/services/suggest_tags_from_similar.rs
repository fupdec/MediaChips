//! Port of `api/services/suggestTagsFromSimilar.ts` — suggest tags for a media
//! from the tags carried by its *visually* similar neighbors (the `visualHash`
//! nearest-neighbor set, NOT the CLIP embedding set), and optionally apply them.
//!
//! This is the portable member of the CLIP/embeddings controller bucket: it
//! reuses the already-ported `repositories::media::find_visual_similar_ids`
//! (paso 37), its output is float-free (only integers and strings), and its sole
//! side effect is the optional `apply` INSERT into `tagsInMedia`. The CLIP members
//! (`semanticSearch`, `similarByClip`, `similarHybrid`, `homeSimilar`) need the
//! CLIP model and/or emit computed float scores, so they stay deferred.
//!
//! The neighbor-tag frequency query mirrors the Node SQL verbatim:
//!
//!   SELECT tim.tagId, tim.metaId, tags.name, COUNT(DISTINCT tim.mediaId) AS count
//!     FROM tagsInMedia tim INNER JOIN tags ON tags.id = tim.tagId
//!    WHERE tim.mediaId IN (<neighborIds>)
//!      AND NOT EXISTS (SELECT 1 FROM tagsInMedia mine
//!                       WHERE mine.mediaId = <seedId>
//!                         AND mine.tagId = tim.tagId
//!                         AND mine.metaId = tim.metaId)
//!    GROUP BY tim.tagId, tim.metaId, tags.name
//!   HAVING COUNT(DISTINCT tim.mediaId) >= <minCount>
//!   ORDER BY COUNT(DISTINCT tim.mediaId) DESC, tags.name COLLATE NOCASE ASC
//!   LIMIT <tagLimit>
//!
//! On `apply`, each suggestion is INSERTed `ON CONFLICT DO NOTHING` (the NOT EXISTS
//! clause already excludes tags the seed owns, so every row is new); `applied`
//! counts the rows actually inserted, and the seed's `media.updatedAt` is touched
//! with the shared `now_iso` timestamp — exactly as the repo's `bulkCreate` +
//! `touchMediaUpdatedAt` do.

use rusqlite::{params, params_from_iter, Connection};
use serde_json::{json, Map, Value};

use crate::repositories::media::find_visual_similar_ids;
use crate::timestamps::now_iso;

/// Clamped options shared by both entry points (`forMedia` / `forMediaIds`).
pub struct SuggestOptions {
    pub neighbor_limit: Option<i64>,
    pub tag_limit: Option<i64>,
    pub min_count: Option<i64>,
    pub apply: bool,
}

/// `Math.max(1, Math.min(Number(options.neighborLimit) || 24, 80))`.
fn clamp_neighbor(v: Option<i64>) -> i64 {
    v.unwrap_or(24).min(80).max(1)
}

/// `Math.max(1, Math.min(Number(options.tagLimit) || 12, 40))`.
fn clamp_tag(v: Option<i64>) -> i64 {
    v.unwrap_or(12).min(40).max(1)
}

/// `Math.max(1, Number(options.minCount) || 1)`.
fn clamp_min_count(v: Option<i64>) -> i64 {
    v.unwrap_or(1).max(1)
}

/// `suggestTagsFromSimilarForMedia(db, mediaId, options)`.
pub fn suggest_for_media(
    conn: &Connection,
    media_id: i64,
    opts: &SuggestOptions,
) -> rusqlite::Result<Value> {
    let neighbor_limit = clamp_neighbor(opts.neighbor_limit);
    let tag_limit = clamp_tag(opts.tag_limit);
    let min_count = clamp_min_count(opts.min_count);

    // `!Number.isFinite(seedId) || seedId <= 0` — the controller already guards
    // the seedId path, but `forMediaIds` can reach here with any positive id; a
    // non-positive id returns the empty shape without touching the DB.
    if media_id <= 0 {
        return Ok(json!({
            "mediaId": media_id,
            "hasVisualHash": false,
            "neighborCount": 0,
            "suggestions": [],
            "applied": 0,
        }));
    }

    // `findVisualSimilarIds(db, seedId, { limit: neighborLimit + 1 })` then drop
    // the seed and slice to `neighborLimit` (the +1 absorbs the seed if present).
    let similar = find_visual_similar_ids(conn, media_id, (neighbor_limit + 1) as usize)?;
    let neighbor_ids: Vec<i64> = similar
        .ids
        .iter()
        .copied()
        .filter(|&id| id != media_id)
        .take(neighbor_limit as usize)
        .collect();

    if !similar.has_visual_hash || neighbor_ids.is_empty() {
        return Ok(json!({
            "mediaId": media_id,
            "hasVisualHash": similar.has_visual_hash,
            "neighborCount": neighbor_ids.len(),
            "suggestions": [],
            "applied": 0,
        }));
    }

    // Build the `IN (...)` placeholder list, then bind: neighborIds..., seedId
    // (NOT EXISTS), minCount (HAVING), tagLimit (LIMIT).
    let placeholders = vec!["?"; neighbor_ids.len()].join(", ");
    let sql = format!(
        "SELECT tim.tagId AS tagId, tim.metaId AS metaId, tags.name AS name, \
         COUNT(DISTINCT tim.mediaId) AS count \
         FROM tagsInMedia tim \
         INNER JOIN tags ON tags.id = tim.tagId \
         WHERE tim.mediaId IN ({placeholders}) \
         AND NOT EXISTS ( \
           SELECT 1 FROM tagsInMedia mine \
           WHERE mine.mediaId = ? AND mine.tagId = tim.tagId AND mine.metaId = tim.metaId \
         ) \
         GROUP BY tim.tagId, tim.metaId, tags.name \
         HAVING COUNT(DISTINCT tim.mediaId) >= ? \
         ORDER BY COUNT(DISTINCT tim.mediaId) DESC, tags.name COLLATE NOCASE ASC \
         LIMIT ?"
    );

    let mut bind: Vec<i64> = Vec::with_capacity(neighbor_ids.len() + 3);
    bind.extend_from_slice(&neighbor_ids);
    bind.push(media_id);
    bind.push(min_count);
    bind.push(tag_limit);

    let neighbor_ids_json: Value = Value::Array(neighbor_ids.iter().map(|&n| json!(n)).collect());

    let mut stmt = conn.prepare(&sql)?;
    let raw_rows = stmt.query_map(params_from_iter(bind.iter()), |row| {
        let tag_id: i64 = row.get("tagId")?;
        let meta_id: i64 = row.get("metaId")?;
        let name: Option<String> = row.get("name")?;
        let count: i64 = row.get("count")?;
        Ok((tag_id, meta_id, name.unwrap_or_default(), count))
    })?;

    let mut suggestions: Vec<Value> = Vec::new();
    // `.filter((row) => row.tagId > 0 && row.metaId > 0 && row.name)`.
    for r in raw_rows {
        let (tag_id, meta_id, name, count) = r?;
        if tag_id > 0 && meta_id > 0 && !name.is_empty() {
            let mut obj = Map::new();
            obj.insert("tagId".into(), json!(tag_id));
            obj.insert("metaId".into(), json!(meta_id));
            obj.insert("name".into(), Value::String(name));
            obj.insert("count".into(), json!(count));
            obj.insert("neighborIds".into(), neighbor_ids_json.clone());
            suggestions.push(Value::Object(obj));
        }
    }

    // `if (options.apply && suggestions.length)` — INSERT each suggestion; the
    // suggestions are unique per (tagId, metaId) and share the one seedId, so no
    // pre-dedup is needed. `inserted.length` == rows actually inserted.
    let mut applied: i64 = 0;
    if opts.apply && !suggestions.is_empty() {
        for s in &suggestions {
            let tag_id = s.get("tagId").and_then(Value::as_i64).unwrap_or(0);
            let meta_id = s.get("metaId").and_then(Value::as_i64).unwrap_or(0);
            let changes = conn.execute(
                "INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES (?, ?, ?) \
                 ON CONFLICT DO NOTHING",
                params![media_id, tag_id, meta_id],
            )?;
            if changes > 0 {
                applied += 1;
            }
        }
        // `touchMediaUpdatedAt(db, inserted.map(r => r.mediaId))`: only when rows
        // were inserted; all inserted rows carry the single seedId.
        if applied > 0 {
            let ts = now_iso(conn)?;
            conn.execute(
                "UPDATE media SET updatedAt = ? WHERE id = ?",
                params![ts, media_id],
            )?;
        }
    }

    Ok(json!({
        "mediaId": media_id,
        "hasVisualHash": true,
        "neighborCount": neighbor_ids.len(),
        "suggestions": suggestions,
        "applied": applied,
    }))
}

/// `suggestTagsFromSimilarForMediaIds(db, mediaIds, options)`. `uniquePositiveIds`
/// has already been reduced to a de-duplicated, positive, order-preserving list by
/// the controller's validation; this iterates it and aggregates the totals.
pub fn suggest_for_media_ids(
    conn: &Connection,
    media_ids: &[i64],
    opts: &SuggestOptions,
) -> rusqlite::Result<Value> {
    let mut items: Vec<Value> = Vec::with_capacity(media_ids.len());
    let mut applied_sum: i64 = 0;
    let mut suggested_sum: i64 = 0;
    for &id in media_ids {
        let item = suggest_for_media(conn, id, opts)?;
        applied_sum += item.get("applied").and_then(Value::as_i64).unwrap_or(0);
        suggested_sum += item
            .get("suggestions")
            .and_then(Value::as_array)
            .map(|a| a.len() as i64)
            .unwrap_or(0);
        items.push(item);
    }
    Ok(json!({
        "items": items,
        "applied": applied_sum,
        "suggested": suggested_sum,
    }))
}

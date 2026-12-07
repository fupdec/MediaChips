//! `listMediaDuplicateGroups` — a faithful port of
//! `api/services/mediaDuplicateGroups.ts`, backing `POST /api/Media/duplicateGroups`.
//!
//! Modes, selected by `duplicates_by`: exact (one `media` column), visual
//! (grid/tile/cover hashes with confidence + evidence), scene (same matched
//! TPDB scene, "possible") and similarity (oshash + visual policy, with
//! progress and cancellation). Each can be scoped to `mediaIds` (or filtered
//! ids) or anchored on one / several target cards.
//!
//! Pure DB + arithmetic: no filesystem, no model inference.

use rusqlite::types::Value as SqlValue;
use rusqlite::{Connection, ToSql};
use serde_json::{json, Value};

use crate::services::visual_hash as vh;

const MAX_GROUPS: usize = 1000;

/// `resolveDuplicateColumn`: map the request alias to a `media` column. Unknown
/// (and `filesize`) → `filesize`.
fn resolve_duplicate_column(duplicates_by: &str) -> &'static str {
    match duplicates_by {
        "path" => "path",
        "fingerprint" | "oshash" => "oshash",
        "visualHash" | "visual" => "visualHash",
        "contentHash" => "contentHash",
        _ => "filesize",
    }
}

/// `isVisualDuplicatesMode`.
fn is_visual_mode(duplicates_by: &str) -> bool {
    duplicates_by == "visualHash" || duplicates_by == "visual"
}

/// `Number(part)` for a CSV id component (trimmed empty → 0, numeric → value,
/// else NaN).
fn js_number(s: &str) -> f64 {
    let t = s.trim();
    if t.is_empty() {
        return 0.0;
    }
    crate::validation::js_string_to_number(t).unwrap_or(f64::NAN)
}

/// Emit a finite `Number` as JSON: an integral value as an integer (matching
/// `JSON.stringify` of an integer id), otherwise a float.
fn num_to_json(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 {
        json!(n as i64)
    } else {
        serde_json::Number::from_f64(n)
            .map(Value::Number)
            .unwrap_or(Value::Null)
    }
}

/// `parseGroupedIdCsv`: split on `,`, `Number()` each part, keep finite `> 0`,
/// dedup first-seen, preserving order.
fn parse_grouped_id_csv(value: &str) -> Vec<Value> {
    if value.is_empty() {
        return Vec::new();
    }
    let mut ids: Vec<Value> = Vec::new();
    let mut seen: std::collections::HashSet<u64> = std::collections::HashSet::new();
    for part in value.split(',') {
        let n = js_number(part);
        if !n.is_finite() || n <= 0.0 {
            continue;
        }
        if !seen.insert(n.to_bits()) {
            continue;
        }
        ids.push(num_to_json(n));
    }
    ids
}

/// Bind a media-type id the way better-sqlite3 does: an integral value as
/// INTEGER, a fractional one as REAL. (SQLite compares the two numerically, but
/// this mirrors the oracle's binding exactly.)
fn bind_type(media_type_id: f64) -> Box<dyn ToSql> {
    if media_type_id.fract() == 0.0 && media_type_id.abs() < 9.2e18 {
        Box::new(media_type_id as i64)
    } else {
        Box::new(media_type_id)
    }
}

/// `listExactDuplicateGroups`.
fn list_exact(
    conn: &Connection,
    duplicates_by: &str,
    media_type_id: Option<f64>,
) -> rusqlite::Result<Vec<Value>> {
    // `hasMediaTypeId = Number.isFinite(typeId) && typeId > 0`.
    let has_type = media_type_id.map(|v| v.is_finite() && v > 0.0).unwrap_or(false);
    let column = resolve_duplicate_column(duplicates_by);
    let value_not_empty = if column == "filesize" {
        "media.filesize > 0".to_string()
    } else {
        format!("media.{c} IS NOT NULL AND media.{c} != ''", c = column)
    };
    let type_clause = if has_type {
        "media.mediaTypeId = :mediaTypeId AND "
    } else {
        ""
    };
    let sql = format!(
        "SELECT CAST(dupVal AS TEXT) AS key, GROUP_CONCAT(id) AS idsCsv \
         FROM (SELECT media.id AS id, media.{column} AS dupVal FROM media \
         WHERE {type_clause}{value_not_empty}) AS scoped \
         GROUP BY dupVal HAVING COUNT(*) > 1 ORDER BY COUNT(*) DESC LIMIT {max}",
        column = column,
        type_clause = type_clause,
        value_not_empty = value_not_empty,
        max = MAX_GROUPS
    );

    let mut stmt = conn.prepare(&sql)?;
    let map_row = |row: &rusqlite::Row| {
        Ok((
            row.get::<_, Option<String>>(0)?,
            row.get::<_, Option<String>>(1)?,
        ))
    };
    let rows: Vec<(Option<String>, Option<String>)> = if has_type {
        let b = bind_type(media_type_id.unwrap());
        let out = stmt
            .query_map(&[(":mediaTypeId", b.as_ref())], map_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        out
    } else {
        stmt.query_map([], map_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };

    let mut groups = Vec::new();
    for (key_opt, csv_opt) in rows {
        let key = key_opt.unwrap_or_default();
        let item_ids = parse_grouped_id_csv(&csv_opt.unwrap_or_default());
        if !key.is_empty() && item_ids.len() >= 2 {
            groups.push(json!({ "key": key, "itemIds": item_ids }));
        }
    }
    Ok(groups)
}

// ---------------------------------------------------------------------------
// v3.2: candidate scopes, targets, scene and similarity modes.

const CHUNK: usize = 200;

/// Failure of a duplicate-groups search.
pub enum GroupsError {
    Db(rusqlite::Error),
    /// The similarity scope has more than 5000 rows.
    TooLarge,
    /// The client stopped waiting (similarity search only).
    Cancelled,
}

impl From<rusqlite::Error> for GroupsError {
    fn from(e: rusqlite::Error) -> Self {
        GroupsError::Db(e)
    }
}

/// `ListMediaDuplicateGroupsInput`. Ids are positive integers already
/// (`Number()` + finite/positive filtered by the controller).
#[derive(Default)]
pub struct DuplicateGroupsInput {
    pub duplicates_by: String,
    pub media_type_id: Option<f64>,
    pub media_ids: Option<Vec<i64>>,
    /// `Number(body.targetMediaId)` when finite and positive.
    pub target_media_id: Option<f64>,
    pub target_media_ids: Option<Vec<i64>>,
}

fn is_scene_mode(duplicates_by: &str) -> bool {
    duplicates_by == "scene"
}

/// `normalizeMediaIds`: drop non-positive ids and repeats, keep order.
fn normalize_ids(ids: &[i64]) -> Vec<i64> {
    let mut seen = std::collections::HashSet::new();
    ids.iter().copied().filter(|&id| id > 0 && seen.insert(id)).collect()
}

fn ids_sql(ids: &[i64]) -> String {
    ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
}

fn value_not_empty(alias: &str, column: &str) -> String {
    if column == "filesize" {
        format!("{alias}.filesize > 0")
    } else {
        format!("{alias}.{column} IS NOT NULL AND {alias}.{column} != ''")
    }
}

/// `String(value ?? '')` of a SQLite value.
fn sql_string(v: &SqlValue) -> String {
    match v {
        SqlValue::Null => String::new(),
        SqlValue::Integer(i) => i.to_string(),
        SqlValue::Real(f) => ryu_js::Buffer::new().format(*f).to_string(),
        SqlValue::Text(t) => t.clone(),
        SqlValue::Blob(_) => String::new(),
    }
}

fn sql_number(v: &SqlValue) -> f64 {
    match v {
        SqlValue::Integer(i) => *i as f64,
        SqlValue::Real(f) => *f,
        SqlValue::Text(t) => js_number(t),
        _ => f64::NAN,
    }
}

fn plain_group(key: String, item_ids: Vec<i64>) -> Value {
    json!({ "key": key, "itemIds": item_ids })
}

/// `{...group, itemIds: [lead, ...others]}` (key order kept).
fn with_lead_first(mut group: Value, lead: i64) -> Value {
    if let Some(ids) = group.get_mut("itemIds") {
        let mut list = vec![lead];
        list.extend(ids.as_array().into_iter().flatten().filter_map(Value::as_i64).filter(|&id| id != lead));
        *ids = json!(list);
    }
    group
}

fn group_ids(group: &Value) -> Vec<i64> {
    group.get("itemIds").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_i64).collect()
}

/// `listExactDuplicateGroupsAmongIds`.
fn list_exact_among_ids(conn: &Connection, duplicates_by: &str, media_ids: &[i64]) -> rusqlite::Result<Vec<Value>> {
    let column = resolve_duplicate_column(duplicates_by);
    let mut order: Vec<String> = Vec::new();
    let mut by_value: std::collections::HashMap<String, Vec<i64>> = std::collections::HashMap::new();
    for chunk in media_ids.chunks(CHUNK) {
        let sql = format!(
            "SELECT media.id AS id, media.{column} AS dupVal FROM media WHERE media.id IN ({}) AND {}",
            ids_sql(chunk),
            value_not_empty("media", column)
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, SqlValue>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (id, dup) in rows {
            if id <= 0 {
                continue;
            }
            let key = sql_string(&dup);
            if column == "filesize" {
                if sql_number(&dup) <= 0.0 || sql_number(&dup).is_nan() {
                    continue;
                }
            } else if key.is_empty() {
                continue;
            }
            match by_value.get_mut(&key) {
                Some(list) => list.push(id),
                None => {
                    order.push(key.clone());
                    by_value.insert(key, vec![id]);
                }
            }
        }
    }
    let mut groups: Vec<(String, Vec<i64>)> =
        order.into_iter().filter_map(|k| by_value.remove(&k).map(|ids| (k, ids))).filter(|(_, ids)| ids.len() >= 2).collect();
    groups.sort_by(|a, b| b.1.len().cmp(&a.1.len()));
    Ok(groups.into_iter().take(MAX_GROUPS).map(|(k, ids)| plain_group(k, ids)).collect())
}

/// `findVisualNearDuplicateIds(db, mediaTypeId, {candidateIds})`: every id in a
/// visual cluster, deduped and sorted ascending.
pub(crate) fn find_visual_near_duplicate_ids(
    conn: &Connection,
    media_type_id: Option<f64>,
    candidate_ids: Option<&[i64]>,
) -> rusqlite::Result<Vec<i64>> {
    let rows = load_visual_rows(conn, media_type_id, candidate_ids)?;
    let mut ids: Vec<i64> = vh::cluster_visual_matches(&rows).into_iter().flat_map(|c| c.ids).collect();
    ids.sort_unstable();
    ids.dedup();
    Ok(ids)
}

/// `loadVisualHashRows(db, mediaTypeId, candidateIds)` with the cover hash.
fn load_visual_rows(conn: &Connection, media_type_id: Option<f64>, candidate_ids: Option<&[i64]>) -> rusqlite::Result<Vec<vh::VisualRow>> {
    let map_row = |r: &rusqlite::Row| {
        Ok(vh::VisualRow {
            id: r.get(0)?,
            hash: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
            tiles: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
            thumbnail: r.get::<_, Option<String>>(3)?,
        })
    };
    const COLUMNS: &str = "SELECT m.id AS id, m.visualHash AS visualHash, m.visualHashTiles AS visualHashTiles, \
        m.visualHashThumbnail AS visualHashThumbnail FROM media m";
    const HAS_HASH: &str = "(COALESCE(m.visualHash, '') != '' OR COALESCE(m.visualHashThumbnail, '') != '')";
    if let Some(ids) = candidate_ids {
        let mut rows = Vec::new();
        for chunk in ids.chunks(CHUNK) {
            let sql = format!("{COLUMNS} WHERE m.id IN ({}) AND {HAS_HASH}", ids_sql(chunk));
            let mut stmt = conn.prepare(&sql)?;
            rows.extend(stmt.query_map([], map_row)?.collect::<rusqlite::Result<Vec<_>>>()?);
        }
        return Ok(rows);
    }
    let base = format!("{COLUMNS} INNER JOIN mediaTypes mt ON m.mediaTypeId = mt.id WHERE {HAS_HASH}");
    match media_type_id.filter(|t| t.is_finite()) {
        Some(t) => {
            let mut stmt = conn.prepare(&format!("{base} AND m.mediaTypeId = ?1"))?;
            let b = bind_type(t);
            let rows = stmt.query_map([b.as_ref()], map_row)?.collect();
            rows
        }
        None => {
            let mut stmt = conn.prepare(&format!("{base} AND mt.type = 'video'"))?;
            let rows = stmt.query_map([], map_row)?.collect();
            rows
        }
    }
}

/// `listVisualDuplicateGroups(db, mediaTypeId, mediaIds, targetMediaIds)`.
fn list_visual_groups(conn: &Connection, media_type_id: Option<f64>, media_ids: Option<&[i64]>, targets: Option<&[i64]>) -> rusqlite::Result<Vec<Value>> {
    if media_ids.is_some_and(|ids| ids.is_empty()) {
        return Ok(Vec::new());
    }
    let rows = load_visual_rows(conn, media_type_id, media_ids)?;
    let groups = vh::cluster_visual_matches(&rows)
        .into_iter()
        .filter(|c| targets.is_none_or(|t| c.ids.iter().any(|id| t.contains(id))))
        .take(MAX_GROUPS)
        .enumerate()
        .map(|(index, c)| {
            let key = if c.hash.is_empty() { format!("visual-{index}") } else { c.hash };
            let item_ids: Vec<i64> = c.ids.into_iter().filter(|&id| id > 0).collect();
            json!({ "key": key, "confidence": c.confidence, "matches": c.matches, "itemIds": item_ids })
        })
        .filter(|g| group_ids(g).len() >= 2)
        .collect();
    Ok(groups)
}

/// `groupSceneRows(rows, { scope, targets })`: files matched to the same scene
/// are "possible" duplicates, never bulk-merged.
fn group_scene_rows(rows: &[(String, i64)], scope: Option<&[i64]>, targets: Option<&[i64]>) -> Vec<Value> {
    let mut order: Vec<String> = Vec::new();
    let mut by_scene: std::collections::HashMap<String, Vec<i64>> = std::collections::HashMap::new();
    for (scene, id) in rows {
        if scene.is_empty() || *id <= 0 || scope.is_some_and(|s| !s.contains(id)) {
            continue;
        }
        match by_scene.get_mut(scene) {
            Some(list) => {
                if !list.contains(id) {
                    list.push(*id);
                }
            }
            None => {
                order.push(scene.clone());
                by_scene.insert(scene.clone(), vec![*id]);
            }
        }
    }
    let mut groups: Vec<(String, Vec<i64>)> = order
        .into_iter()
        .filter_map(|k| by_scene.remove(&k).map(|ids| (k, ids)))
        .filter(|(_, ids)| ids.len() >= 2)
        .filter(|(_, ids)| targets.is_none_or(|t| ids.iter().any(|id| t.contains(id))))
        .map(|(scene, mut ids)| {
            ids.sort_unstable();
            if let Some(lead) = targets.and_then(|t| ids.iter().copied().find(|id| t.contains(id))) {
                ids.retain(|&id| id != lead);
                ids.insert(0, lead);
            }
            (scene, ids)
        })
        .collect();
    groups.sort_by(|a, b| b.1.len().cmp(&a.1.len()));
    groups
        .into_iter()
        .take(MAX_GROUPS)
        .map(|(key, ids)| json!({ "key": key, "confidence": "possible", "itemIds": ids }))
        .collect()
}

/// `listSceneDuplicateGroups`.
fn list_scene_groups(conn: &Connection, media_type_id: Option<f64>, media_ids: Option<&[i64]>, targets: Option<&[i64]>) -> rusqlite::Result<Vec<Value>> {
    if media_ids.is_some_and(|ids| ids.is_empty()) {
        return Ok(Vec::new());
    }
    let typed = media_type_id.filter(|t| t.is_finite() && *t > 0.0);
    let sql = format!(
        "SELECT si.sceneId AS sceneId, si.mediaId AS id FROM sceneIdentifications si \
         JOIN media ON media.id = si.mediaId \
         WHERE si.provider = 'tpdb' AND si.status = 'matched' AND si.sceneId IS NOT NULL{}",
        if typed.is_some() { " AND media.mediaTypeId = ?1" } else { "" }
    );
    let mut stmt = conn.prepare(&sql)?;
    let map_row = |r: &rusqlite::Row| Ok((sql_string(&r.get::<_, SqlValue>(0)?), r.get::<_, Option<i64>>(1)?.unwrap_or(0)));
    let rows: Vec<(String, i64)> = match typed {
        Some(t) => {
            let b = bind_type(t);
            stmt.query_map([b.as_ref()], map_row)?.collect::<rusqlite::Result<_>>()?
        }
        None => stmt.query_map([], map_row)?.collect::<rusqlite::Result<_>>()?,
    };
    Ok(group_scene_rows(&rows, media_ids, targets))
}

fn resolve_type(type_id: Option<f64>) -> Option<f64> {
    type_id.filter(|t| t.is_finite() && *t > 0.0)
}

/// `listDuplicateGroupsForTarget`.
fn list_for_target(conn: &Connection, duplicates_by: &str, target_id: f64, media_type_id: Option<f64>) -> rusqlite::Result<Vec<Value>> {
    // A fractional id matches no row.
    if target_id.fract() != 0.0 {
        return Ok(Vec::new());
    }
    let target_id = target_id as i64;
    let row: Option<Option<f64>> = conn
        .query_row("SELECT media.mediaTypeId AS mediaTypeId FROM media WHERE media.id = ?1", [target_id], |r| {
            Ok(sql_number(&r.get::<_, SqlValue>(0)?))
        })
        .map(|n| Some(Some(n).filter(|n| !n.is_nan())))
        .or_else(|e| if matches!(e, rusqlite::Error::QueryReturnedNoRows) { Ok(None) } else { Err(e) })?;
    let Some(target_type) = row else { return Ok(Vec::new()) };
    let resolved = resolve_type(target_type.or(media_type_id));
    if duplicates_by == "similarity" {
        let group = crate::services::duplicate_similarity::find_similarity_group_for_target(conn, target_id, None)?;
        return Ok(group.map(|g| g.to_json()).into_iter().collect());
    }
    if is_visual_mode(duplicates_by) {
        return Ok(list_visual_groups(conn, resolved, None, Some(&[target_id]))?.into_iter().map(|g| with_lead_first(g, target_id)).collect());
    }
    if is_scene_mode(duplicates_by) {
        return list_scene_groups(conn, resolved, None, Some(&[target_id]));
    }
    let column = resolve_duplicate_column(duplicates_by);
    let sql = format!(
        "SELECT CAST(target.{column} AS TEXT) AS key, other.id AS id FROM media AS target \
         JOIN media AS other ON other.{column} = target.{column} AND other.mediaTypeId = target.mediaTypeId \
         WHERE target.id = ?1 AND {} ORDER BY other.id",
        value_not_empty("target", column)
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map([target_id], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, i64>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let item_ids = normalize_ids(&rows.iter().map(|(_, id)| *id).collect::<Vec<_>>());
    if item_ids.len() < 2 {
        return Ok(Vec::new());
    }
    let key = rows.first().and_then(|(k, _)| k.clone()).unwrap_or_else(|| target_id.to_string());
    Ok(vec![with_lead_first(plain_group(key, item_ids), target_id)])
}

/// `listDuplicateGroupsForTargets`: each card searched across its media type;
/// groups never share a card, so merging one keeps the others valid.
fn list_for_targets(conn: &Connection, duplicates_by: &str, target_ids: &[i64], media_type_id: Option<f64>) -> rusqlite::Result<Vec<Value>> {
    let mut type_by_target: std::collections::HashMap<i64, Option<f64>> = std::collections::HashMap::new();
    for chunk in target_ids.chunks(CHUNK) {
        let sql = format!("SELECT media.id AS id, media.mediaTypeId AS mediaTypeId FROM media WHERE media.id IN ({})", ids_sql(chunk));
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, SqlValue>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (id, t) in rows {
            type_by_target.insert(id, if matches!(t, SqlValue::Null) { None } else { Some(sql_number(&t)) });
        }
    }
    let existing: Vec<i64> = target_ids.iter().copied().filter(|id| type_by_target.contains_key(id)).collect();
    if existing.is_empty() {
        return Ok(Vec::new());
    }
    if existing.len() == 1 {
        return list_for_target(conn, duplicates_by, existing[0] as f64, media_type_id);
    }
    let mut groups: Vec<Value> = Vec::new();
    let mut used: std::collections::HashSet<i64> = std::collections::HashSet::new();
    let accept = |group: Value, groups: &mut Vec<Value>, used: &mut std::collections::HashSet<i64>| {
        let ids = group_ids(&group);
        if ids.len() < 2 || ids.iter().any(|id| used.contains(id)) {
            return;
        }
        used.extend(ids);
        groups.push(group);
    };
    if duplicates_by == "similarity" {
        let mut cache = crate::services::duplicate_similarity::SimilarityTargetCache::default();
        for &target in &existing {
            if used.contains(&target) {
                continue;
            }
            if let Some(group) = crate::services::duplicate_similarity::find_similarity_group_for_target(conn, target, Some(&mut cache))? {
                accept(group.to_json(), &mut groups, &mut used);
            }
        }
        return Ok(groups);
    }
    if is_scene_mode(duplicates_by) {
        return list_scene_groups(conn, media_type_id, None, Some(&existing));
    }
    if is_visual_mode(duplicates_by) {
        let mut buckets: Vec<(Option<f64>, Vec<i64>)> = Vec::new();
        for &id in &existing {
            let resolved = resolve_type(type_by_target.get(&id).copied().flatten().or(media_type_id));
            match buckets.iter_mut().find(|(t, _)| t.map(f64::to_bits) == resolved.map(f64::to_bits)) {
                Some((_, ids)) => ids.push(id),
                None => buckets.push((resolved, vec![id])),
            }
        }
        for (type_id, ids) in buckets {
            for group in list_visual_groups(conn, type_id, None, Some(&ids))? {
                let lead = group_ids(&group).into_iter().find(|id| ids.contains(id));
                let group = match lead {
                    Some(lead) => with_lead_first(group, lead),
                    None => group,
                };
                accept(group, &mut groups, &mut used);
            }
        }
        groups.truncate(MAX_GROUPS);
        return Ok(groups);
    }
    let column = resolve_duplicate_column(duplicates_by);
    let mut order: Vec<i64> = Vec::new();
    let mut by_target: std::collections::HashMap<i64, (String, Vec<i64>)> = std::collections::HashMap::new();
    for chunk in existing.chunks(CHUNK) {
        let sql = format!(
            "SELECT target.id AS targetId, CAST(target.{column} AS TEXT) AS key, other.id AS id FROM media AS target \
             JOIN media AS other ON other.{column} = target.{column} AND other.mediaTypeId = target.mediaTypeId \
             WHERE target.id IN ({}) AND {} ORDER BY target.id, other.id",
            ids_sql(chunk),
            value_not_empty("target", column)
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, i64>(2)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (target, key, id) in rows {
            if id <= 0 {
                continue;
            }
            match by_target.get_mut(&target) {
                Some((_, ids)) => ids.push(id),
                None => {
                    order.push(target);
                    by_target.insert(target, (key.unwrap_or_else(|| target.to_string()), vec![id]));
                }
            }
        }
    }
    for &target in &existing {
        let Some((key, ids)) = by_target.get(&target) else { continue };
        if used.contains(&target) {
            continue;
        }
        let mut item_ids = vec![target];
        item_ids.extend(ids.iter().copied().filter(|&id| id != target));
        accept(plain_group(key.clone(), item_ids), &mut groups, &mut used);
    }
    groups.truncate(MAX_GROUPS);
    Ok(groups)
}

/// `listMediaDuplicateGroups(db, input)` → `{ groups }`. `on_step(done,
/// total)` reports the similarity comparison; returning false cancels it.
pub fn list_media_duplicate_groups(
    conn: &Connection,
    input: &DuplicateGroupsInput,
    on_step: impl FnMut(usize, usize) -> bool,
) -> Result<Value, GroupsError> {
    let by = input.duplicates_by.as_str();
    if let Some(target) = input.target_media_id.filter(|t| t.is_finite() && *t > 0.0) {
        return Ok(json!({ "groups": list_for_target(conn, by, target, input.media_type_id)? }));
    }
    if let Some(targets) = &input.target_media_ids {
        return Ok(json!({ "groups": list_for_targets(conn, by, &normalize_ids(targets), input.media_type_id)? }));
    }
    let media_ids = input.media_ids.as_deref().map(normalize_ids);
    let ids = media_ids.as_deref();
    if by == "similarity" {
        use crate::services::duplicate_similarity as ds;
        let items = ds::load_similarity_items(conn, input.media_type_id, ids).map_err(|e| match e {
            ds::LoadError::Db(e) => GroupsError::Db(e),
            ds::LoadError::TooLarge => GroupsError::TooLarge,
        })?;
        let policy = ds::read_duplicate_policy(conn);
        let groups = ds::group_similarity_items(&items, &policy, on_step).ok_or(GroupsError::Cancelled)?;
        return Ok(json!({ "groups": groups.iter().map(ds::SimilarityGroup::to_json).collect::<Vec<_>>() }));
    }
    let groups = if is_scene_mode(by) {
        list_scene_groups(conn, input.media_type_id, ids, None)?
    } else if is_visual_mode(by) {
        list_visual_groups(conn, input.media_type_id, ids, None)?
    } else if let Some(ids) = ids {
        list_exact_among_ids(conn, by, ids)?
    } else {
        list_exact(conn, by, input.media_type_id)?
    };
    Ok(json!({ "groups": groups }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE mediaTypes (id INTEGER PRIMARY KEY, type TEXT);
             INSERT INTO mediaTypes VALUES (1, 'video'), (2, 'image');
             CREATE TABLE media (id INTEGER PRIMARY KEY, mediaTypeId INTEGER, path TEXT, filesize INTEGER, oshash TEXT,
               visualHash TEXT, visualHashTiles TEXT, visualHashThumbnail TEXT, contentHash TEXT);
             INSERT INTO media (id, mediaTypeId, path, filesize, visualHash, visualHashThumbnail) VALUES
               (1, 1, 'a', 10, 'ffffffff00000000', NULL), (2, 1, 'b', 10, 'ffffffff00000001', NULL),
               (3, 1, 'c', 20, '0f0f0f0f0f0f0f0f', '123456789abcdef0'), (4, 1, 'd', 20, NULL, '123456789abcdef1'),
               (5, 2, 'e', 10, NULL, NULL);
             CREATE TABLE sceneIdentifications (mediaId INTEGER, provider TEXT, status TEXT, sceneId TEXT);
             INSERT INTO sceneIdentifications VALUES (4, 'tpdb', 'matched', 's1'), (2, 'tpdb', 'matched', 's1'),
               (3, 'tpdb', 'pending', 's1');",
        )
        .unwrap();
        conn
    }

    fn run(conn: &Connection, input: DuplicateGroupsInput) -> Value {
        match list_media_duplicate_groups(conn, &input, |_, _| true) {
            Ok(v) => v["groups"].clone(),
            Err(_) => panic!("search failed"),
        }
    }

    fn input(by: &str) -> DuplicateGroupsInput {
        DuplicateGroupsInput { duplicates_by: by.into(), ..Default::default() }
    }

    #[test]
    fn exact_scopes_and_targets() {
        let conn = db();
        assert_eq!(run(&conn, input("filesize")), json!([{"key": "10", "itemIds": [1, 2, 5]}, {"key": "20", "itemIds": [3, 4]}]));
        let scoped = DuplicateGroupsInput { media_ids: Some(vec![4, 3, 3, 1]), ..input("filesize") };
        assert_eq!(run(&conn, scoped), json!([{"key": "20", "itemIds": [3, 4]}]));
        // Same media type only, target first.
        let target = DuplicateGroupsInput { target_media_id: Some(2.0), ..input("filesize") };
        assert_eq!(run(&conn, target), json!([{"key": "10", "itemIds": [2, 1]}]));
        let fractional = DuplicateGroupsInput { target_media_id: Some(2.5), ..input("filesize") };
        assert_eq!(run(&conn, fractional), json!([]));
        let targets = DuplicateGroupsInput { target_media_ids: Some(vec![2, 1, 4, 99]), ..input("filesize") };
        assert_eq!(run(&conn, targets), json!([{"key": "10", "itemIds": [2, 1]}, {"key": "20", "itemIds": [4, 3]}]));
    }

    #[test]
    fn visual_scene_and_target_lead() {
        let conn = db();
        let groups = run(&conn, input("visual"));
        assert_eq!(groups[0]["key"], "ffffffff00000000");
        assert_eq!(groups[0]["confidence"], "confident");
        assert_eq!(groups[1], json!({"key": "possible-4-3", "confidence": "possible",
            "matches": [{"confidence": "possible", "reason": "thumbnails", "ids": [4, 3]}], "itemIds": [4, 3]}));
        let target = DuplicateGroupsInput { target_media_id: Some(3.0), ..input("visual") };
        assert_eq!(run(&conn, target)[0]["itemIds"], json!([3, 4]));
        assert_eq!(run(&conn, input("scene")), json!([{"key": "s1", "confidence": "possible", "itemIds": [2, 4]}]));
        let target = DuplicateGroupsInput { target_media_id: Some(4.0), ..input("scene") };
        assert_eq!(run(&conn, target)[0]["itemIds"], json!([4, 2]));
        let empty = DuplicateGroupsInput { media_ids: Some(vec![]), ..input("scene") };
        assert_eq!(run(&conn, empty), json!([]));
    }
}

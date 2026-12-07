//! Media merge — a faithful port of `mergeMediaItems` / `mergeMediaItemsTx` from
//! `api/services/mediaMerge.js`, together with the remap helpers from
//! `api/services/mediaMergeRemap.js` and `api/utils/uniqueIds.js`.
//!
//! `merge_media_items` folds one or more source media items into a survivor
//! inside one transaction: tag links / playlist links are retargeted to the
//! survivor (deduped, PK collisions dropped), unique-metaId values are copied
//! (survivor wins), marks are moved onto the survivor (and near-duplicates
//! collapsed), faces are remapped, loser-only metadata rows are dropped, the
//! survivor's preset fields are folded, and the source rows are deleted. The
//! refreshed survivor is returned with the per-table migration counts and the
//! deleted source ids.
//!
//! After the transaction commits, the loser's on-disk generated assets are
//! cleaned up (`deleteMediaGeneratedAssets`) and — when `with_file` — the loser's
//! original file is unlinked. Neither step touches the DB or the returned result;
//! they are ported for on-disk parity with Node. `invalidateMediaDerivedCaches`
//! has no sidecar effect (no in-process cache) and is a no-op here.
//!
//! Validation failures surface as `MergeErr::Merge { status, message }`, rendered
//! by the controller as `{ message }` at `status` (matching `MediaMergeError`,
//! whose `name`/`status` are omitted by `sendControllerError`): 400 for the input
//! guards, 404 for "One or more media items were not found". Database errors
//! surface as `MergeErr::Db` -> 500.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use rusqlite::{Connection, Transaction};
use serde_json::{json, Map, Value};

use crate::repositories::media as repo;
use crate::repositories::media_types;
use crate::repositories::tag_merge::{js_number, unique_positive_ids, MergeErr};
use crate::services::{check_files_exist, local_asset_cleanup};
use crate::timestamps::now_iso;

fn merge_err(message: &str, status: u16) -> MergeErr {
    MergeErr::Merge {
        status,
        message: message.to_string(),
    }
}

fn in_clause(n: usize) -> String {
    (0..n).map(|_| "?".to_string()).collect::<Vec<_>>().join(", ")
}

/// A loser snapshot (taken before the transaction deletes the row) for the
/// post-commit on-disk cleanup: `deleteMediaGeneratedAssets` needs the media id
/// and its type key; the `with_file` unlink needs the original path.
struct Loser {
    id: i64,
    media_type_id: Option<i64>,
    path: Option<String>,
}

/// The preset fields `media` row needs for `foldMediaPresetFields`.
struct MediaRow {
    id: i64,
    media_type_id: Option<i64>,
    favorite: Option<i64>,
    rating: Option<i64>,
    views: Option<i64>,
    viewed_at: Option<String>,
    bookmark: Option<String>,
    created_at: Option<String>,
}

/// A survivor mark row for near-duplicate collapsing.
struct MarkRow {
    id: i64,
    type_: Option<String>,
    text: Option<String>,
    time: Option<i64>,
    end: Option<i64>,
    tag_id: Option<i64>,
}

/// `mergeMediaItems(db, input)`: the controller entry point. `lib_dir` is Node's
/// `db.path` (the library directory holding `db.sqlite` + `media/`); `None` skips
/// the on-disk asset cleanup, exactly as `if (db.path)` does.
pub fn merge_media_items(
    conn: &mut Connection,
    lib_dir: Option<&Path>,
    survivor_raw: &Value,
    source_ids_raw: &[Value],
    with_file: bool,
) -> Result<Value, MergeErr> {
    // --- wrapper-level guards (mergeMediaItems, before the transaction) -------
    let survivor_f = js_number(survivor_raw);
    let survivor_id = survivor_f as i64;
    let source_ids: Vec<i64> = unique_positive_ids(source_ids_raw)
        .into_iter()
        .filter(|id| *id != survivor_id)
        .collect();

    if !survivor_f.is_finite() || survivor_f <= 0.0 {
        return Err(merge_err("survivorId is required", 400));
    }
    if source_ids.is_empty() {
        return Err(merge_err("At least one source media item is required", 400));
    }

    // losers = SELECT * FROM media WHERE id IN sourceIds (snapshot before delete).
    let losers: Vec<Loser> = {
        let sql = format!(
            "SELECT id, mediaTypeId, \"path\" FROM media WHERE id IN ({})",
            in_clause(source_ids.len())
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(source_ids.iter()), |r| {
            Ok(Loser {
                id: r.get(0)?,
                media_type_id: r.get(1)?,
                path: r.get(2)?,
            })
        })?;
        let mut v = Vec::new();
        for row in rows {
            v.push(row?);
        }
        v
    };

    // --- the transaction (mergeMediaItemsTx) ---------------------------------
    let tx = conn.transaction()?;
    let result = merge_core(&tx, survivor_id, &source_ids)?;
    tx.commit()?;

    // --- post-commit: on-disk generated-asset cleanup per loser --------------
    if let Some(dir) = lib_dir {
        for loser in &losers {
            let media_type = match loser.media_type_id {
                Some(mt) if mt != 0 => match media_types::find_by_id(conn, mt)? {
                    Value::Object(o) => o
                        .get("type")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    _ => String::new(),
                },
                _ => String::new(),
            };
            local_asset_cleanup::delete_media_generated_assets(conn, dir, loser.id, &media_type)?;
        }
    }

    // --- post-commit: optional original-file unlink --------------------------
    if with_file {
        for loser in &losers {
            let file_path = loser.path.clone().unwrap_or_default();
            if file_path.is_empty() || check_files_exist::is_virtual_zip_path_raw(&file_path) {
                continue;
            }
            let _ = check_files_exist::unlink_resolved_path(&file_path);
        }
    }

    Ok(result)
}

/// `mergeMediaItemsTx(tx, input)` — the transaction-level core. `survivor_id` /
/// `source_ids` are the already-validated, unique, positive, survivor-excluded
/// ids from the wrapper; the inner guards here match the Node function's own.
fn merge_core(
    tx: &Transaction,
    survivor_id: i64,
    source_ids: &[i64],
) -> Result<Value, MergeErr> {
    // allIds = [survivor, ...sources]
    let mut all_ids: Vec<i64> = Vec::with_capacity(source_ids.len() + 1);
    all_ids.push(survivor_id);
    all_ids.extend(source_ids.iter().copied());

    // mediaRows = SELECT * FROM media WHERE id IN allIds (rowid order).
    let media_rows: Vec<MediaRow> = {
        let sql = format!(
            "SELECT id, mediaTypeId, favorite, rating, views, viewedAt, bookmark, createdAt \
             FROM media WHERE id IN ({}) ORDER BY id",
            in_clause(all_ids.len())
        );
        let mut stmt = tx.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(all_ids.iter()), |r| {
            Ok(MediaRow {
                id: r.get(0)?,
                media_type_id: r.get(1)?,
                favorite: r.get(2)?,
                rating: r.get(3)?,
                views: r.get(4)?,
                viewed_at: r.get(5)?,
                bookmark: r.get(6)?,
                created_at: r.get(7)?,
            })
        })?;
        let mut v = Vec::new();
        for row in rows {
            v.push(row?);
        }
        v
    };

    if media_rows.len() != all_ids.len() {
        return Err(merge_err("One or more media items were not found", 404));
    }

    // mediaTypeId = Number(mediaRows[0].mediaTypeId); must be finite > 0 and
    // shared by every row. `ORDER BY id` makes mediaRows[0] the lowest-id row,
    // matching drizzle's default rowid scan order.
    let media_type_f = media_rows[0]
        .media_type_id
        .map(|n| n as f64)
        .unwrap_or(f64::NAN);
    if !media_type_f.is_finite() || media_type_f <= 0.0 {
        return Err(merge_err("Media type is required", 400));
    }
    let media_type_id = media_rows[0].media_type_id.unwrap();
    for row in &media_rows {
        if row.media_type_id.unwrap_or(0) != media_type_id {
            return Err(merge_err(
                "All media items must belong to the same media type",
                400,
            ));
        }
    }

    // survivor + sources (sources in rowid order, survivor excluded).
    let survivor = media_rows
        .iter()
        .find(|r| r.id == survivor_id)
        .expect("survivor present (count matched)");
    let sources: Vec<&MediaRow> = media_rows.iter().filter(|r| r.id != survivor_id).collect();

    let mut migrated_tag_links: i64 = 0;
    let mut migrated_values: i64 = 0;
    let mut migrated_playlists: i64 = 0;

    let src_in = in_clause(source_ids.len());

    let _ = crate::repositories::automatic_tags::copy_automatic_tag_evidence(tx, "mediaId", source_ids, survivor_id);

    // --- tagsInMedia: union onto survivor ------------------------------------
    // tagLinks = SELECT (tagId, metaId) WHERE mediaId IN sources.
    let tag_links: Vec<(i64, i64)> = {
        let sql = format!(
            "SELECT tagId, metaId FROM tagsInMedia WHERE mediaId IN ({src_in})"
        );
        let mut stmt = tx.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(source_ids.iter()), |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
        })?;
        let mut v = Vec::new();
        for row in rows {
            v.push(row?);
        }
        v
    };
    if !tag_links.is_empty() {
        // remapMediaTagLinksToSurvivor: dedupe by (tagId, metaId), first-seen.
        let mut seen = HashSet::new();
        let mut rows: Vec<(i64, i64)> = Vec::new();
        for (tag_id, meta_id) in &tag_links {
            if seen.insert((*tag_id, *meta_id)) {
                rows.push((*tag_id, *meta_id));
            }
        }
        // INSERT ... ON CONFLICT DO NOTHING; changes() = actually-inserted count.
        let placeholders = (0..rows.len())
            .map(|_| "(?, ?, ?)")
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "INSERT INTO tagsInMedia (mediaId, tagId, metaId) VALUES {placeholders} \
             ON CONFLICT DO NOTHING"
        );
        let mut params: Vec<i64> = Vec::with_capacity(rows.len() * 3);
        for (tag_id, meta_id) in &rows {
            params.push(survivor_id);
            params.push(*tag_id);
            params.push(*meta_id);
        }
        let inserted = tx.execute(&sql, rusqlite::params_from_iter(params.iter()))? as i64;
        migrated_tag_links = if inserted != 0 { inserted } else { rows.len() as i64 };
        tx.execute(
            &format!("DELETE FROM tagsInMedia WHERE mediaId IN ({src_in})"),
            rusqlite::params_from_iter(source_ids.iter()),
        )?;
    }

    // --- valuesInMedia: survivor wins; copy missing metaIds only -------------
    let survivor_meta_ids: HashSet<i64> = {
        let mut stmt = tx.prepare("SELECT metaId FROM valuesInMedia WHERE mediaId = ?1")?;
        let rows = stmt.query_map([survivor_id], |r| r.get::<_, i64>(0))?;
        let mut set = HashSet::new();
        for row in rows {
            set.insert(row?);
        }
        set
    };
    // sourceValues = SELECT (metaId, value) WHERE mediaId IN sources (rowid order).
    let source_values: Vec<(i64, Option<String>)> = {
        let sql = format!(
            "SELECT metaId, value FROM valuesInMedia WHERE mediaId IN ({src_in})"
        );
        let mut stmt = tx.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(source_ids.iter()), |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?))
        })?;
        let mut v = Vec::new();
        for row in rows {
            v.push(row?);
        }
        v
    };
    // planMediaValuesToInsert: skip metaIds in survivor set or already seen;
    // first source value per metaId wins.
    let values_to_insert: Vec<(i64, Option<String>)> = {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for (meta_id, value) in &source_values {
            if survivor_meta_ids.contains(meta_id) || seen.contains(meta_id) {
                continue;
            }
            seen.insert(*meta_id);
            out.push((*meta_id, value.clone()));
        }
        out
    };
    if !values_to_insert.is_empty() {
        let placeholders = (0..values_to_insert.len())
            .map(|_| "(?, ?, ?)")
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "INSERT INTO valuesInMedia (mediaId, metaId, value) VALUES {placeholders} \
             ON CONFLICT DO NOTHING"
        );
        let mut stmt = tx.prepare(&sql)?;
        let mut params: Vec<rusqlite::types::Value> = Vec::with_capacity(values_to_insert.len() * 3);
        for (meta_id, value) in &values_to_insert {
            params.push(rusqlite::types::Value::Integer(survivor_id));
            params.push(rusqlite::types::Value::Integer(*meta_id));
            params.push(match value {
                Some(s) => rusqlite::types::Value::Text(s.clone()),
                None => rusqlite::types::Value::Null,
            });
        }
        let inserted = stmt.execute(rusqlite::params_from_iter(params.iter()))? as i64;
        migrated_values = inserted;
    }
    // valuesInMedia delete is unconditional (runs even when nothing was inserted).
    tx.execute(
        &format!("DELETE FROM valuesInMedia WHERE mediaId IN ({src_in})"),
        rusqlite::params_from_iter(source_ids.iter()),
    )?;

    // --- mediaInPlaylists ----------------------------------------------------
    // playlistLinks = SELECT (playlistId, order) WHERE mediaId IN sources.
    let playlist_links: Vec<(i64, Option<i64>)> = {
        let sql = format!(
            "SELECT playlistId, \"order\" FROM mediaInPlaylists WHERE mediaId IN ({src_in})"
        );
        let mut stmt = tx.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(source_ids.iter()), |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?))
        })?;
        let mut v = Vec::new();
        for row in rows {
            v.push(row?);
        }
        v
    };
    if !playlist_links.is_empty() {
        // remapPlaylistLinksToSurvivor: dedupe by playlistId keeping LAST value
        // (uniqueByKey keeps last), first-seen key order.
        let mut order_of: HashMap<i64, Option<i64>> = HashMap::new();
        let mut key_order: Vec<i64> = Vec::new();
        for (playlist_id, order) in &playlist_links {
            if !order_of.contains_key(playlist_id) {
                key_order.push(*playlist_id);
            }
            order_of.insert(*playlist_id, *order);
        }
        let rows: Vec<(i64, Option<i64>)> =
            key_order.iter().map(|pid| (*pid, order_of[pid])).collect();
        let placeholders = (0..rows.len())
            .map(|_| "(?, ?, ?)")
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "INSERT INTO mediaInPlaylists (mediaId, playlistId, \"order\") VALUES {placeholders} \
             ON CONFLICT DO NOTHING"
        );
        let mut stmt = tx.prepare(&sql)?;
        let mut params: Vec<rusqlite::types::Value> = Vec::with_capacity(rows.len() * 3);
        for (playlist_id, order) in &rows {
            params.push(rusqlite::types::Value::Integer(survivor_id));
            params.push(rusqlite::types::Value::Integer(*playlist_id));
            params.push(match order {
                Some(n) => rusqlite::types::Value::Integer(*n),
                None => rusqlite::types::Value::Null,
            });
        }
        let inserted = stmt.execute(rusqlite::params_from_iter(params.iter()))? as i64;
        migrated_playlists = if inserted != 0 { inserted } else { rows.len() as i64 };
        tx.execute(
            &format!("DELETE FROM mediaInPlaylists WHERE mediaId IN ({src_in})"),
            rusqlite::params_from_iter(source_ids.iter()),
        )?;
    }

    // --- marks: move to survivor, then collapse near-duplicates ---------------
    let migrated_marks = tx.execute(
        &format!("UPDATE marks SET mediaId = ?1 WHERE mediaId IN ({src_in})"),
        rusqlite::params_from_iter(
            std::iter::once(survivor_id).chain(source_ids.iter().copied()),
        ),
    )? as i64;

    let survivor_marks: Vec<MarkRow> = {
        let mut stmt = tx.prepare(
            "SELECT id, type, text, time, end, tagId FROM marks WHERE mediaId = ?1 ORDER BY id",
        )?;
        let rows = stmt.query_map([survivor_id], |r| {
            Ok(MarkRow {
                id: r.get(0)?,
                type_: r.get(1)?,
                text: r.get(2)?,
                time: r.get(3)?,
                end: r.get(4)?,
                tag_id: r.get(5)?,
            })
        })?;
        let mut v = Vec::new();
        for row in rows {
            v.push(row?);
        }
        v
    };
    let duplicate_mark_ids = plan_near_duplicate_mark_ids_to_delete(&survivor_marks, 1.5);
    if !duplicate_mark_ids.is_empty() {
        let del_in = in_clause(duplicate_mark_ids.len());
        tx.execute(
            &format!("DELETE FROM marks WHERE id IN ({del_in})"),
            rusqlite::params_from_iter(duplicate_mark_ids.iter()),
        )?;
    }

    // --- faces: remap onto survivor ------------------------------------------
    tx.execute(
        &format!("UPDATE faces SET mediaId = ?1 WHERE mediaId IN ({src_in})"),
        rusqlite::params_from_iter(
            std::iter::once(survivor_id).chain(source_ids.iter().copied()),
        ),
    )?;

    // --- drop loser-only metadata rows ---------------------------------------
    tx.execute(
        &format!("DELETE FROM videoMetadata WHERE mediaId IN ({src_in})"),
        rusqlite::params_from_iter(source_ids.iter()),
    )?;
    tx.execute(
        &format!("DELETE FROM imageMetadata WHERE mediaId IN ({src_in})"),
        rusqlite::params_from_iter(source_ids.iter()),
    )?;
    tx.execute(
        &format!("DELETE FROM textContent WHERE mediaId IN ({src_in})"),
        rusqlite::params_from_iter(source_ids.iter()),
    )?;

    // --- fold preset fields onto survivor ------------------------------------
    let folded = fold_media_preset_fields(survivor, &sources);
    let now = now_iso(tx)?;
    tx.execute(
        "UPDATE media SET favorite = ?1, rating = ?2, views = ?3, viewedAt = ?4, \
         bookmark = ?5, createdAt = ?6, updatedAt = ?7 WHERE id = ?8",
        rusqlite::params![
            if folded.favorite { 1_i64 } else { 0_i64 },
            folded.rating,
            folded.views,
            folded.viewed_at,
            folded.bookmark,
            folded.created_at,
            now,
            survivor_id,
        ],
    )?;

    // --- delete sources ------------------------------------------------------
    tx.execute(
        &format!("DELETE FROM media WHERE id IN ({src_in})"),
        rusqlite::params_from_iter(source_ids.iter()),
    )?;

    // updatedSurvivor = SELECT * FROM media WHERE id = survivor (drizzle shape).
    let updated_survivor = repo::find_by_id(tx, survivor_id)?.unwrap_or(Value::Null);

    let mut migrated = Map::new();
    migrated.insert("tagLinks".into(), json!(migrated_tag_links));
    migrated.insert("values".into(), json!(migrated_values));
    migrated.insert("marks".into(), json!(migrated_marks));
    migrated.insert("playlists".into(), json!(migrated_playlists));

    let mut out = Map::new();
    out.insert("survivor".into(), updated_survivor);
    out.insert(
        "deletedIds".into(),
        Value::Array(source_ids.iter().map(|id| json!(id)).collect()),
    );
    out.insert("migrated".into(), Value::Object(migrated));
    Ok(Value::Object(out))
}

/// Folded preset fields written back onto the survivor.
struct Folded {
    favorite: bool,
    rating: i64,
    views: i64,
    viewed_at: Option<String>,
    bookmark: Option<String>,
    created_at: String,
}

/// `foldMediaPresetFields(survivor, sources)`.
fn fold_media_preset_fields(survivor: &MediaRow, sources: &[&MediaRow]) -> Folded {
    // favorite = any truthy (drizzle boolean mode true <=> stored value == 1).
    let favorite = survivor.favorite == Some(1) || sources.iter().any(|r| r.favorite == Some(1));

    // rating = Math.max(0, ...all.map(Number(row.rating || 0))).
    let mut rating: i64 = 0;
    rating = rating.max(survivor.rating.unwrap_or(0));
    for r in sources {
        rating = rating.max(r.rating.unwrap_or(0));
    }

    // views = sum of Math.max(0, Number(row.views || 0)).
    let mut views: i64 = survivor.views.unwrap_or(0).max(0);
    for r in sources {
        views += r.views.unwrap_or(0).max(0);
    }

    // viewedAt: survivor.viewedAt ?? null, then the lexicographic max of the
    // non-empty source values (ASCII ISO strings; byte order == UTF-16 order).
    let mut viewed_at: Option<String> = survivor.viewed_at.clone();
    for r in sources {
        if let Some(v) = &r.viewed_at {
            if v.is_empty() {
                continue;
            }
            let replace = match &viewed_at {
                None => true,
                Some(cur) => cur.is_empty() || v.as_str() > cur.as_str(),
            };
            if replace {
                viewed_at = Some(v.clone());
            }
        }
    }

    // bookmark: survivor's un-trimmed value if it trims to non-empty, else the
    // first source bookmark that trims to non-empty (trimmed).
    let bookmark = match &survivor.bookmark {
        Some(s) if !s.trim().is_empty() => Some(s.clone()),
        _ => {
            let mut found: Option<String> = None;
            for r in sources {
                if let Some(b) = &r.bookmark {
                    let t = b.trim();
                    if !t.is_empty() {
                        found = Some(t.to_string());
                        break;
                    }
                }
            }
            found
        }
    };

    // createdAt: lexicographic min of the non-empty values across survivor +
    // sources; fallback to the survivor's own value.
    let survivor_created = survivor.created_at.clone().unwrap_or_default();
    let mut created_at = survivor_created.clone();
    for r in sources {
        let v = r.created_at.clone().unwrap_or_default();
        if v.is_empty() {
            continue;
        }
        if created_at.is_empty() || v.as_str() < created_at.as_str() {
            created_at = v;
        }
    }
    if created_at.is_empty() {
        created_at = survivor_created;
    }

    Folded {
        favorite,
        rating,
        views,
        viewed_at,
        bookmark,
        created_at,
    }
}

/// `planNearDuplicateMarkIdsToDelete(rows, windowSec)`: within each
/// `type:tagId` group, collapse marks within `window_sec` of each other, keeping
/// the richer one. Returns the ids to delete in first-marked order.
fn plan_near_duplicate_mark_ids_to_delete(rows: &[MarkRow], window_sec: f64) -> Vec<i64> {
    let mut to_delete: HashSet<i64> = HashSet::new();
    let mut to_delete_order: Vec<i64> = Vec::new();

    // Group by `${String(type||'')}:${tagId == null ? '' : Number(tagId)}`,
    // preserving first-seen group order (irrelevant to the result, but cheap).
    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
    let mut group_order: Vec<String> = Vec::new();
    for (idx, row) in rows.iter().enumerate() {
        let key = format!(
            "{}:{}",
            row.type_.as_deref().unwrap_or(""),
            match row.tag_id {
                Some(t) => t.to_string(),
                None => String::new(),
            }
        );
        if !groups.contains_key(&key) {
            group_order.push(key.clone());
        }
        groups.entry(key).or_default().push(idx);
    }

    let richness = |row: &MarkRow| -> i64 {
        let start = row.time.unwrap_or(0);
        let duration = match row.end {
            Some(end) => (end - start).max(0),
            None => 0,
        };
        let text_len = row
            .text
            .as_deref()
            .unwrap_or("")
            .trim()
            .encode_utf16()
            .count() as i64;
        (if duration > 0 { 1000 + duration } else { 0 })
            + (if text_len > 0 { 10 + text_len } else { 0 })
            + (if row.tag_id.is_some() { 1 } else { 0 })
    };

    for key in &group_order {
        let idxs = &groups[key];
        // Stable sort by time asc (ties keep rowid/select order).
        let mut sorted: Vec<usize> = idxs.clone();
        sorted.sort_by(|&a, &b| {
            let ta = rows[a].time.unwrap_or(0);
            let tb = rows[b].time.unwrap_or(0);
            ta.cmp(&tb)
        });
        for i in 0..sorted.len() {
            let id_i = rows[sorted[i]].id;
            if to_delete.contains(&id_i) {
                continue;
            }
            for j in (i + 1)..sorted.len() {
                let id_j = rows[sorted[j]].id;
                if to_delete.contains(&id_j) {
                    continue;
                }
                let ti = rows[sorted[i]].time.unwrap_or(0) as f64;
                let tj = rows[sorted[j]].time.unwrap_or(0) as f64;
                let gap = (tj - ti).abs();
                if gap > window_sec {
                    break;
                }
                if richness(&rows[sorted[i]]) >= richness(&rows[sorted[j]]) {
                    if to_delete.insert(id_j) {
                        to_delete_order.push(id_j);
                    }
                } else {
                    if to_delete.insert(id_i) {
                        to_delete_order.push(id_i);
                    }
                    break;
                }
            }
        }
    }

    to_delete_order
}

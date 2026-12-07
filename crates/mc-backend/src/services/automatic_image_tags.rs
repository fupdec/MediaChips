//! Port of `api/services/automaticImageTags.ts`.
//!
//! A conservative nearest-neighbor classifier over stored CLIP vectors using
//! existing human tag assignments as examples. Missing labels are not negative.

use std::collections::{HashMap, HashSet};

use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::repositories::{settings, tags_in_media};
use crate::services::change_history::with_change_operation;
use crate::services::media_clip_similarity::{find_similar_by_clip, SimilarByClipResult, CLIP_EMBEDDING_INDEX_KEY};
use crate::services::media_hybrid_similarity::media_series_key;
use crate::services::pro_access::can_use_pro_feature;
use crate::timestamps::now_iso;

pub const AUTOMATIC_TAG_SOURCE: &str = "automatic:image-tags";
pub const AUTOMATIC_TAG_SETTING: &str = "automaticImageTags";
const MIN_SIMILARITY: f64 = 0.9;
const MIN_EXAMPLES: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomaticImageTagsConfig {
    pub enabled: bool,
    pub meta_ids: Vec<i64>,
}

impl AutomaticImageTagsConfig {
    pub(crate) fn json_signature(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".into())
    }
}

/// `parseAutomaticImageTags(value)`.
pub fn parse_automatic_image_tags(value: Option<&str>) -> AutomaticImageTagsConfig {
    let raw = value.unwrap_or("");
    let parsed: serde_json::Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(_) => return AutomaticImageTagsConfig { enabled: false, meta_ids: vec![] },
    };
    let meta_ids: Vec<i64> = parsed
        .get("metaIds")
        .and_then(|v| v.as_array())
        .map(|arr| {
            let mut ids: Vec<i64> = arr
                .iter()
                .filter_map(|id| id.as_i64())
                .filter(|id| *id > 0)
                .collect();
            ids.sort_unstable();
            ids.dedup();
            ids.truncate(32);
            ids
        })
        .unwrap_or_default();
    let enabled = parsed.get("enabled").and_then(|v| v.as_bool()) == Some(true);
    AutomaticImageTagsConfig { enabled, meta_ids }
}

pub fn get_automatic_image_tags_config(conn: &Connection) -> AutomaticImageTagsConfig {
    let row = settings::find_by_option(conn, AUTOMATIC_TAG_SETTING).unwrap_or_default();
    let value = row.get("value").and_then(|v| v.as_str());
    parse_automatic_image_tags(value)
}

struct ImageRow {
    id: i64,
    path: Option<String>,
    name: Option<String>,
    basename: Option<String>,
    visual_hash: Option<String>,
}

fn load_image(conn: &Connection, id: i64) -> rusqlite::Result<Option<ImageRow>> {
    conn.query_row(
        "SELECT m.id, m.path, m.name, m.basename, m.visualHash
         FROM media m JOIN mediaTypes mt ON mt.id = m.mediaTypeId
         WHERE m.id = ?1 AND mt.type = 'image' AND COALESCE(m.deletedAt, '') = ''",
        [id],
        |r| {
            Ok(ImageRow {
                id: r.get(0)?,
                path: r.get(1)?,
                name: r.get(2)?,
                basename: r.get(3)?,
                visual_hash: r.get(4)?,
            })
        },
    )
    .optional()
}

fn eligible_metas(conn: &Connection, ids: &[i64]) -> rusqlite::Result<Vec<i64>> {
    let mut out = Vec::new();
    for id in ids {
        let ok: bool = conn
            .query_row(
                "SELECT 1 FROM meta WHERE id = ?1 AND type = 'array' \
                 AND COALESCE(categoryKind, 'generic') <> 'person' LIMIT 1",
                [id],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        if ok {
            out.push(*id);
        }
    }
    Ok(out)
}

/// A revision of human examples, not a training loop fed by our own predictions.
pub fn automatic_image_tags_signature(conn: &Connection, meta_ids: &[i64]) -> rusqlite::Result<String> {
    let history_revision: i64 = conn.query_row(
        "SELECT COALESCE(MAX(id), 0) FROM changeHistory
         WHERE source <> ?1 AND (field LIKE 'tag:%' OR entityType = 'tag' OR field IN ('mediaTypeId', 'name'))",
        [AUTOMATIC_TAG_SOURCE],
        |r| r.get(0),
    )?;
    let (index_revision, index_count): (String, i64) = conn.query_row(
        "SELECT COALESCE(MAX(e.updatedAt), '') AS revision, COUNT(*) AS count
         FROM mediaClipEmbeddings e
         JOIN media m ON m.id = e.mediaId AND COALESCE(m.deletedAt, '') = ''
         JOIN tagsInMedia t ON t.mediaId = m.id
         JOIN tags ON tags.id = t.tagId AND tags.metaId = t.metaId AND COALESCE(tags.deletedAt, '') = ''
         WHERE NOT EXISTS (
           SELECT 1 FROM automaticTagAssignments a WHERE a.mediaId = t.mediaId AND a.tagId = t.tagId
         )",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    Ok(serde_json::to_string(&json!([
        "v1",
        meta_ids,
        history_revision,
        index_revision,
        index_count
    ]))
    .unwrap_or_default())
}

#[derive(Clone, Copy)]
struct Assignment {
    media_id: i64,
    tag_id: i64,
    meta_id: i64,
}

fn load_human_assignments(conn: &Connection, media_id: i64) -> rusqlite::Result<Vec<Assignment>> {
    let mut stmt = conn.prepare(
        "SELECT t.mediaId, t.tagId, t.metaId FROM tagsInMedia t
         JOIN tags ON tags.id = t.tagId AND tags.metaId = t.metaId
         WHERE t.mediaId = ?1 AND COALESCE(tags.deletedAt, '') = '' AND NOT EXISTS (
           SELECT 1 FROM automaticTagAssignments a WHERE a.mediaId = t.mediaId AND a.tagId = t.tagId
         )",
    )?;
    let rows = stmt.query_map([media_id], |r| {
        Ok(Assignment {
            media_id: r.get(0)?,
            tag_id: r.get(1)?,
            meta_id: r.get(2)?,
        })
    })?;
    rows.collect()
}

/// Build predictions from CLIP neighbors (testable without a full index).
fn predictions_from_similar_hits(
    conn: &Connection,
    media_id: i64,
    meta_ids: &[i64],
    seed: &ImageRow,
    similar: &SimilarByClipResult,
) -> rusqlite::Result<Vec<(i64, i64, Vec<i64>)>> {
    let meta_set: HashSet<i64> = meta_ids.iter().copied().collect();
    let seed_key = media_series_key(
        seed.basename.as_deref(),
        seed.name.as_deref(),
        seed.path.as_deref(),
    );
    let mut series: HashSet<String> = HashSet::new();
    if !seed_key.is_empty() {
        series.insert(seed_key);
    }
    let mut hashes: HashSet<String> = seed
        .visual_hash
        .as_ref()
        .filter(|h| !h.is_empty())
        .cloned()
        .into_iter()
        .collect();

    let mut voters: HashMap<i64, Vec<Vec<Assignment>>> = HashMap::new();

    for hit in &similar.hits {
        if hit.id == media_id || !hit.score.is_finite() || hit.score < MIN_SIMILARITY {
            continue;
        }
        let Some(row) = load_image(conn, hit.id)? else { continue };
        let mut key = media_series_key(
            row.basename.as_deref(),
            row.name.as_deref(),
            row.path.as_deref(),
        );
        if key.is_empty() {
            key = format!("id:{}", row.id);
        }
        if series.contains(&key) {
            continue;
        }
        if let Some(ref h) = row.visual_hash {
            if !h.is_empty() && hashes.contains(h) {
                continue;
            }
        }
        let tags = load_human_assignments(conn, row.id)?;
        let relevant: Vec<Assignment> = tags
            .into_iter()
            .filter(|t| meta_set.contains(&t.meta_id))
            .collect();
        if relevant.is_empty() {
            continue;
        }
        series.insert(key);
        if let Some(ref h) = row.visual_hash {
            if !h.is_empty() {
                hashes.insert(h.clone());
            }
        }
        for meta_id in meta_ids {
            let group: Vec<Assignment> = relevant
                .iter()
                .copied()
                .filter(|t| t.meta_id == *meta_id)
                .collect();
            if group.is_empty() {
                continue;
            }
            let category = voters.entry(*meta_id).or_default();
            if category.len() < 12 {
                category.push(group);
            }
        }
    }

    let mut predictions: Vec<(i64, i64, Vec<i64>)> = Vec::new();
    for (meta_id, groups) in voters {
        if groups.len() < MIN_EXAMPLES {
            continue;
        }
        let first = &groups[0];
        for tag in first {
            if groups
                .iter()
                .all(|group| group.iter().any(|other| other.tag_id == tag.tag_id))
            {
                let neighbor_ids: Vec<i64> = groups
                    .iter()
                    .filter_map(|group| group.first().map(|a| a.media_id))
                    .collect();
                predictions.push((tag.tag_id, meta_id, neighbor_ids));
            }
        }
    }
    Ok(predictions)
}

fn tag_exists(conn: &Connection, media_id: i64, tag_id: i64, meta_id: i64) -> rusqlite::Result<bool> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM tagsInMedia WHERE mediaId = ?1 AND tagId = ?2 AND metaId = ?3 LIMIT 1",
            params![media_id, tag_id, meta_id],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

fn automatic_recorded(conn: &Connection, media_id: i64, tag_id: i64) -> rusqlite::Result<bool> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM automaticTagAssignments WHERE mediaId = ?1 AND tagId = ?2 LIMIT 1",
            params![media_id, tag_id],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

fn apply_predictions(
    conn: &Connection,
    media_id: i64,
    predictions: &[(i64, i64, Vec<i64>)],
) -> rusqlite::Result<i64> {
    if predictions.is_empty() {
        return Ok(0);
    }
    let created_at = now_iso(conn)?;
    with_change_operation(AUTOMATIC_TAG_SOURCE, || -> rusqlite::Result<i64> {
        let tx = conn.unchecked_transaction()?;
        let count = apply_predictions_tx(&tx, media_id, predictions, &created_at)?;
        tx.commit()?;
        Ok(count)
    })
}

fn apply_predictions_tx(
    tx: &Transaction,
    media_id: i64,
    predictions: &[(i64, i64, Vec<i64>)],
    created_at: &str,
) -> rusqlite::Result<i64> {
    let mut applied = 0i64;
    for (tag_id, meta_id, neighbor_ids) in predictions {
        if tag_exists(&tx, media_id, *tag_id, *meta_id)? || automatic_recorded(&tx, media_id, *tag_id)? {
            continue;
        }
        let inserted = tags_in_media::bulk_create(&tx, &[(media_id, *tag_id, *meta_id)])?;
        if inserted.as_array().map(|a| a.is_empty()).unwrap_or(true) {
            continue;
        }
        let neighbors_json = serde_json::to_string(neighbor_ids).unwrap_or_else(|_| "[]".into());
        tx.execute(
            "INSERT INTO automaticTagAssignments (mediaId, tagId, metaId, neighborIds, createdAt) \
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![media_id, tag_id, meta_id, neighbors_json, created_at],
        )?;
        applied += 1;
    }
    Ok(applied)
}

/// `applyAutomaticImageTags(db, mediaId, assertCurrent)`.
pub fn apply_automatic_image_tags(
    conn: &Connection,
    sqlite_path: &str,
    db_path: &str,
    media_id: i64,
    assert_current: &dyn Fn() -> Result<(), String>,
) -> Result<i64, String> {
    apply_automatic_image_tags_with_finder(
        conn,
        sqlite_path,
        db_path,
        media_id,
        assert_current,
        &|c, sp, dp, id| {
            find_similar_by_clip(c, sp, dp, id, Some(81), &|_, _| {})
                .map_err(|e| e.to_string())
        },
    )
}

pub(crate) fn apply_automatic_image_tags_with_finder(
    conn: &Connection,
    sqlite_path: &str,
    db_path: &str,
    media_id: i64,
    assert_current: &dyn Fn() -> Result<(), String>,
    find_similar: &dyn Fn(&Connection, &str, &str, i64) -> Result<SimilarByClipResult, String>,
) -> Result<i64, String> {
    let config = get_automatic_image_tags_config(conn);
    if !config.enabled || !can_use_pro_feature("ai_search") {
        return Ok(0);
    }
    let meta_ids = eligible_metas(conn, &config.meta_ids).map_err(|e| e.to_string())?;
    let Some(seed) = load_image(conn, media_id).map_err(|e| e.to_string())? else {
        return Ok(0);
    };
    if meta_ids.is_empty() {
        return Ok(0);
    }
    let signature = automatic_image_tags_signature(conn, &meta_ids).map_err(|e| e.to_string())?;
    let seed_index: Option<String> = conn
        .query_row(
            "SELECT updatedAt FROM mediaClipEmbeddings WHERE mediaId = ?1 AND model = ?2",
            params![media_id, CLIP_EMBEDDING_INDEX_KEY],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    let similar = find_similar(conn, sqlite_path, db_path, media_id)?;
    assert_current()?;
    if !similar.has_embedding {
        return Ok(0);
    }
    let current_config = get_automatic_image_tags_config(conn);
    if current_config.json_signature() != config.json_signature()
        || !can_use_pro_feature("ai_search")
        || automatic_image_tags_signature(conn, &meta_ids).map_err(|e| e.to_string())? != signature
    {
        return Ok(0);
    }
    let Some(current_seed) = load_image(conn, media_id).map_err(|e| e.to_string())? else {
        return Ok(0);
    };
    let current_index: Option<String> = conn
        .query_row(
            "SELECT updatedAt FROM mediaClipEmbeddings WHERE mediaId = ?1 AND model = ?2",
            params![media_id, CLIP_EMBEDDING_INDEX_KEY],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())?;
    if current_seed.path != seed.path || current_index != seed_index {
        return Ok(0);
    }

    let predictions =
        predictions_from_similar_hits(conn, media_id, &meta_ids, &seed, &similar).map_err(|e| e.to_string())?;
    apply_predictions(conn, media_id, &predictions).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::change_history::{install_change_history, with_change_operation};
    use crate::services::media_clip_similarity::{ClipHit, SimilarByClipResult};

    fn fixture_conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE mediaTypes (id INTEGER PRIMARY KEY, type TEXT);
             CREATE TABLE meta (id INTEGER PRIMARY KEY, type TEXT, name TEXT, categoryKind TEXT, createdAt TEXT, updatedAt TEXT);
             CREATE TABLE tags (id INTEGER PRIMARY KEY, name TEXT, metaId INTEGER, deletedAt TEXT, createdAt TEXT, updatedAt TEXT);
             CREATE TABLE media (
                id INTEGER PRIMARY KEY, path TEXT, name TEXT, basename TEXT, visualHash TEXT,
                mediaTypeId INTEGER, deletedAt TEXT, createdAt TEXT, updatedAt TEXT
             );
             CREATE TABLE tagsInMedia (mediaId INTEGER, tagId INTEGER, metaId INTEGER, PRIMARY KEY (mediaId, tagId, metaId));
             CREATE TABLE mediaClipEmbeddings (mediaId INTEGER PRIMARY KEY, embedding BLOB, dims INTEGER, model TEXT, updatedAt TEXT);
             CREATE TABLE automaticTagAssignments (
                mediaId INTEGER, tagId INTEGER, metaId INTEGER, neighborIds TEXT, createdAt TEXT,
                PRIMARY KEY (mediaId, tagId, metaId)
             );
             CREATE TABLE changeHistory (
                id INTEGER PRIMARY KEY AUTOINCREMENT, operationId TEXT, source TEXT, occurredAt TEXT,
                entityType TEXT, entityId INTEGER, field TEXT, beforeValue TEXT, afterValue TEXT
             );
             CREATE TABLE settings (id INTEGER PRIMARY KEY, option TEXT, value TEXT, createdAt TEXT, updatedAt TEXT);
             INSERT INTO mediaTypes(id,type) VALUES (1,'image');
             INSERT INTO meta(id,type,name,categoryKind,createdAt,updatedAt) VALUES (5,'array','Content','generic','now','now');
             INSERT INTO tags(id,name,metaId,createdAt,updatedAt) VALUES (10,'Forest',5,'now','now'), (11,'Owned',5,'now','now');
             INSERT INTO media(id,path,name,mediaTypeId,createdAt,updatedAt) VALUES
               (1,'/seed.jpg','Seed',1,'now','now'),
               (2,'/forest.jpg','Forest',1,'now','now'),
               (3,'/garden.jpg','Garden',1,'now','now'),
               (4,'/trees.jpg','Trees',1,'now','now');
             INSERT INTO tagsInMedia(mediaId,tagId,metaId) VALUES (1,11,5),(2,10,5),(3,10,5),(4,10,5);
             INSERT INTO mediaClipEmbeddings(mediaId,embedding,dims,model,updatedAt) VALUES (1,X'0000803F',1,'Xenova/clip-vit-base-patch32#tiles-v1','now');
             INSERT INTO settings(option,value,createdAt,updatedAt) VALUES ('automaticImageTags','{\"enabled\":true,\"metaIds\":[5]}','now','now');",
        )
        .unwrap();
        install_change_history(&conn).unwrap();
        conn
    }

    fn mock_hits(ids: &[i64]) -> SimilarByClipResult {
        SimilarByClipResult {
            seed_id: 1,
            has_embedding: true,
            seed_tile_count: 1,
            ids: std::iter::once(1).chain(ids.iter().copied()).collect(),
            hits: ids
                .iter()
                .map(|id| ClipHit {
                    id: *id,
                    score: 0.95,
                    tile_index: None,
                })
                .collect(),
        }
    }

    #[test]
    fn parse_rejects_malformed_settings() {
        assert_eq!(
            parse_automatic_image_tags(Some("invalid")),
            AutomaticImageTagsConfig { enabled: false, meta_ids: vec![] }
        );
        assert_eq!(
            parse_automatic_image_tags(Some("{\"enabled\":\"true\",\"metaIds\":[5,5,\"6\",0,-1,null]}")),
            AutomaticImageTagsConfig { enabled: false, meta_ids: vec![5] }
        );
    }

    #[test]
    fn signature_ignores_automatic_assignments() {
        let conn = fixture_conn();
        let before = automatic_image_tags_signature(&conn, &[5]).unwrap();
        with_change_operation(AUTOMATIC_TAG_SOURCE, || {
            conn.execute(
                "INSERT INTO automaticTagAssignments VALUES (4, 10, 5, '[2,3]', 'now')",
                [],
            )
            .unwrap();
        });
        assert_eq!(automatic_image_tags_signature(&conn, &[5]).unwrap(), before);
    }

    #[test]
    fn apply_adds_agreed_tags_and_records_evidence() {
        crate::services::pro_access::initialize(1);
        let conn = fixture_conn();
        let similar = mock_hits(&[2, 3, 4]);
        let finder = |_: &Connection, _: &str, _: &str, _: i64| Ok(similar.clone());
        let count = apply_automatic_image_tags_with_finder(
            &conn,
            "",
            "",
            1,
            &|| Ok(()),
            &finder,
        )
        .unwrap();
        assert_eq!(count, 1);
        let tags: Vec<i64> = conn
            .prepare("SELECT tagId FROM tagsInMedia WHERE mediaId = 1 ORDER BY tagId")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(tags, vec![10, 11]);
        let neighbors: String = conn
            .query_row(
                "SELECT neighborIds FROM automaticTagAssignments WHERE mediaId = 1 AND tagId = 10",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(neighbors, "[2,3,4]");
    }
}
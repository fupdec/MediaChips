//! Port of `api/services/editorTagSuggestions.ts` — tag chips for the media
//! editor from the tags carried by CLIP-similar neighbors.
//!
//! Read-only and index-only: the seed is never encoded on demand
//! (`findSimilarByClip(..., {encodeSeedIfMissing: false})`), so opening an
//! editor never starts model downloads or encoding. Neighbors below the
//! conservative `MIN_SIMILARITY` threshold are dropped, one neighbor is kept per
//! filename series (the seed's series excluded), at most 16, and a tag needs at
//! least two of those neighbors to be suggested.

use std::collections::{HashMap, HashSet};

use rusqlite::{params_from_iter, Connection, OptionalExtension};
use serde_json::{json, Value};

use crate::services::locale_collate::locale_compare;
use crate::services::media_clip_similarity::find_similar_by_clip;
use crate::services::media_hybrid_similarity::media_series_key;

/// Conservative starting threshold, not a calibrated probability of a correct tag.
const MIN_SIMILARITY: f64 = 0.75;
const NEIGHBOR_LIMIT: usize = 16;
const SUGGESTION_LIMIT: usize = 40;

struct Neighbor {
    id: i64,
    name: Option<String>,
    path: Option<String>,
    basename: Option<String>,
}

impl Neighbor {
    fn series_key(&self) -> String {
        media_series_key(self.basename.as_deref(), self.name.as_deref(), self.path.as_deref())
    }

    /// `row.name || row.basename || row.path.replace(/\\/g, '/').split('/').pop() || String(row.id)`.
    fn display_name(&self) -> String {
        if let Some(n) = self.name.as_deref().filter(|s| !s.is_empty()) {
            return n.to_string();
        }
        if let Some(b) = self.basename.as_deref().filter(|s| !s.is_empty()) {
            return b.to_string();
        }
        let path = self.path.as_deref().unwrap_or("").replace('\\', "/");
        let leaf = path.rsplit('/').next().unwrap_or("");
        if leaf.is_empty() {
            self.id.to_string()
        } else {
            leaf.to_string()
        }
    }
}

fn empty() -> Value {
    json!({"suggestions": [], "neighbors": []})
}

fn map_neighbor(r: &rusqlite::Row) -> rusqlite::Result<Neighbor> {
    Ok(Neighbor { id: r.get(0)?, name: r.get(1)?, path: r.get(2)?, basename: r.get(3)? })
}

fn placeholders(n: usize) -> String {
    vec!["?"; n].join(",")
}

/// `suggestEditorTagsFromSimilar(db, seedId)`.
pub fn suggest_editor_tags_from_similar(conn: &Connection, seed_id: i64) -> rusqlite::Result<Value> {
    if seed_id <= 0 {
        return Ok(empty());
    }
    let seed = conn
        .query_row(
            "SELECT id, name, path, basename FROM media \
             WHERE id = ?1 AND (media.deletedAt IS NULL OR media.deletedAt = '')",
            [seed_id],
            map_neighbor,
        )
        .optional()?;
    let Some(seed) = seed else { return Ok(empty()) };
    // `encodeSeedIfMissing: false`: a seed without a stored embedding has no hits.
    let sqlite_path = conn
        .path()
        .map(|p| p.to_string())
        .unwrap_or_default();
    let db_path = crate::services::clip_search_index::library_folder_from_sqlite(&sqlite_path);
    let similar = find_similar_by_clip(conn, &sqlite_path, &db_path, seed_id, Some(49), &|_, _| {})?;
    let hits: Vec<i64> = similar.hits.iter().filter(|h| h.score >= MIN_SIMILARITY).map(|h| h.id).collect();
    if hits.is_empty() {
        return Ok(empty());
    }
    let sql = format!(
        "SELECT id, name, path, basename FROM media \
         WHERE id IN ({}) AND (media.deletedAt IS NULL OR media.deletedAt = '')",
        placeholders(hits.len())
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows: Vec<Neighbor> = stmt.query_map(params_from_iter(hits.iter()), map_neighbor)?.collect::<rusqlite::Result<_>>()?;
    let mut by_id: HashMap<i64, Neighbor> = rows.into_iter().map(|r| (r.id, r)).collect();

    let mut series: HashSet<String> = HashSet::new();
    let seed_key = seed.series_key();
    if !seed_key.is_empty() {
        series.insert(seed_key);
    }
    let mut neighbors: Vec<Neighbor> = Vec::new();
    for id in &hits {
        let Some(row) = by_id.remove(id) else { continue };
        let mut key = row.series_key();
        if key.is_empty() {
            key = format!("id:{}", row.id);
        }
        if !series.insert(key) {
            continue;
        }
        neighbors.push(row);
        if neighbors.len() == NEIGHBOR_LIMIT {
            break;
        }
    }
    if neighbors.len() < 2 {
        return Ok(empty());
    }

    let neighbor_ids: Vec<i64> = neighbors.iter().map(|n| n.id).collect();
    let sql = format!(
        "SELECT DISTINCT tim.mediaId, tim.tagId, tim.metaId, tags.name \
         FROM tagsInMedia tim JOIN tags ON tags.id = tim.tagId \
         WHERE tim.mediaId IN ({}) AND (tags.deletedAt IS NULL OR tags.deletedAt = '') \
           AND tags.metaId = tim.metaId \
           AND NOT EXISTS (SELECT 1 FROM tagsInMedia mine \
             WHERE mine.mediaId = ? AND mine.tagId = tim.tagId AND mine.metaId = tim.metaId)",
        placeholders(neighbor_ids.len())
    );
    let mut args: Vec<i64> = neighbor_ids.clone();
    args.push(seed_id);
    let mut stmt = conn.prepare(&sql)?;
    let tags: Vec<(i64, i64, i64, Option<String>)> = stmt
        .query_map(params_from_iter(args.iter()), |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;

    struct Group {
        tag_id: i64,
        meta_id: i64,
        name: Option<String>,
        count: i64,
        neighbor_ids: Vec<i64>,
    }
    // Insertion-ordered groups (a JS `Map`), so the stable sort keeps SQL order on ties.
    let mut groups: Vec<Group> = Vec::new();
    let mut index: HashMap<(i64, i64), usize> = HashMap::new();
    for (media_id, tag_id, meta_id, name) in tags {
        let i = *index.entry((meta_id, tag_id)).or_insert_with(|| {
            groups.push(Group { tag_id, meta_id, name, count: 0, neighbor_ids: Vec::new() });
            groups.len() - 1
        });
        groups[i].neighbor_ids.push(media_id);
        groups[i].count += 1;
    }
    let mut suggestions: Vec<Group> = groups.into_iter().filter(|g| g.count >= 2).collect();
    suggestions.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| locale_compare(a.name.as_deref().unwrap_or(""), b.name.as_deref().unwrap_or("")))
    });
    suggestions.truncate(SUGGESTION_LIMIT);
    let contributors: HashSet<i64> = suggestions.iter().flat_map(|g| g.neighbor_ids.iter().copied()).collect();
    Ok(json!({
        "suggestions": suggestions
            .iter()
            .map(|g| json!({
                "tagId": g.tag_id,
                "metaId": g.meta_id,
                "name": g.name,
                "count": g.count,
                "neighborIds": g.neighbor_ids,
            }))
            .collect::<Vec<_>>(),
        "neighbors": neighbors
            .iter()
            .filter(|n| contributors.contains(&n.id))
            .map(|n| json!({"id": n.id, "name": n.display_name()}))
            .collect::<Vec<_>>(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::media_clip_similarity::CLIP_EMBEDDING_INDEX_KEY;
    use rusqlite::params;

    fn setup() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE media (id INTEGER PRIMARY KEY, name TEXT, path TEXT, basename TEXT, mediaTypeId INTEGER, deletedAt TEXT);
             CREATE TABLE mediaClipEmbeddings (mediaId INTEGER, model TEXT, embedding BLOB, dims INTEGER);
             CREATE TABLE tags (id INTEGER PRIMARY KEY, name TEXT, metaId INTEGER, deletedAt TEXT);
             CREATE TABLE tagsInMedia (mediaId INTEGER, tagId INTEGER, metaId INTEGER);",
        )
        .unwrap();
        c
    }

    fn add_media(c: &Connection, id: i64, base: &str, vec: [f32; 2]) {
        c.execute(
            "INSERT INTO media (id, name, path, basename, mediaTypeId) VALUES (?1, '', ?2, ?3, 1)",
            params![id, format!("C:\\v\\{base}"), base],
        )
        .unwrap();
        let blob: Vec<u8> = vec.iter().flat_map(|f| f.to_le_bytes()).collect();
        c.execute(
            "INSERT INTO mediaClipEmbeddings VALUES (?1, ?2, ?3, 2)",
            params![id, CLIP_EMBEDDING_INDEX_KEY, blob],
        )
        .unwrap();
    }

    fn tag(c: &Connection, media: i64, tag: i64) {
        c.execute("INSERT OR IGNORE INTO tags (id, name, metaId) VALUES (?1, ?2, 1)", params![tag, format!("t{tag}")]).unwrap();
        c.execute("INSERT INTO tagsInMedia VALUES (?1, ?2, 1)", params![media, tag]).unwrap();
    }

    #[test]
    fn suggests_tags_shared_by_two_close_neighbors() {
        let c = setup();
        add_media(&c, 1, "seed.mp4", [1.0, 0.0]);
        add_media(&c, 2, "alpha.mp4", [1.0, 0.0]);
        add_media(&c, 3, "bravo.mp4", [0.96, 0.28]);
        add_media(&c, 4, "far.mp4", [0.0, 1.0]);
        tag(&c, 2, 10);
        tag(&c, 3, 10);
        tag(&c, 4, 10);
        tag(&c, 4, 11);
        tag(&c, 2, 11);
        tag(&c, 2, 12);
        tag(&c, 3, 12);
        tag(&c, 1, 12); // the seed already has it
        let v = suggest_editor_tags_from_similar(&c, 1).unwrap();
        assert_eq!(
            v,
            json!({
                "suggestions": [{"tagId": 10, "metaId": 1, "name": "t10", "count": 2, "neighborIds": [2, 3]}],
                "neighbors": [{"id": 2, "name": "alpha.mp4"}, {"id": 3, "name": "bravo.mp4"}],
            })
        );
    }

    #[test]
    fn needs_a_stored_seed_and_two_neighbors() {
        let c = setup();
        c.execute("INSERT INTO media (id, name, path, basename) VALUES (1, 'x', 'p', 'x')", []).unwrap();
        assert_eq!(suggest_editor_tags_from_similar(&c, 1).unwrap(), empty());
        assert_eq!(suggest_editor_tags_from_similar(&c, 0).unwrap(), empty());
        assert_eq!(suggest_editor_tags_from_similar(&c, 99).unwrap(), empty());
        let c = setup();
        add_media(&c, 1, "seed.mp4", [1.0, 0.0]);
        add_media(&c, 2, "alpha.mp4", [1.0, 0.0]);
        tag(&c, 2, 10);
        assert_eq!(suggest_editor_tags_from_similar(&c, 1).unwrap(), empty());
    }
}

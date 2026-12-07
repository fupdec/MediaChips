//! In-memory CLIP embedding candidates (`clipSearchWorker.ts` search half).

use std::collections::HashMap;
use std::path::Path;

use rusqlite::{Connection, OpenFlags};

use crate::services::media_clip_similarity::{cosine, unpack_f32_embeddings, VIDEO_GRID_TILE_COUNT};

#[derive(Clone)]
struct Candidate {
    id: i64,
    media_type_id: Option<i64>,
    embeddings: Vec<Vec<f64>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClipSearchDiagnostics {
    pub full_loads: u32,
    pub delta_loads: u32,
    pub rows_read: u64,
}

#[derive(Clone, Debug)]
pub struct ClipSearchHit {
    pub id: i64,
    pub score: f64,
    pub tile_index: usize,
    pub tile_count: usize,
}

#[derive(Clone, Debug)]
pub struct ClipSearchResult {
    pub hits: Vec<ClipSearchHit>,
    pub indexed_count: usize,
    pub diagnostics: ClipSearchDiagnostics,
}

#[derive(Clone, Debug)]
pub enum ClipSearchOperation {
    Stats {
        media_type_id: Option<i64>,
    },
    Text {
        query: Vec<f64>,
        limit: usize,
        media_type_id: Option<i64>,
    },
    Pairwise {
        seed: Vec<Vec<f64>>,
        limit: usize,
        exclude_id: Option<i64>,
        media_type_id: Option<i64>,
    },
}

pub struct ClipSearchIndex {
    library: Option<String>,
    index: HashMap<i64, Candidate>,
    counts: HashMap<Option<i64>, usize>,
    diagnostics: ClipSearchDiagnostics,
}

impl Default for ClipSearchIndex {
    fn default() -> Self {
        Self::new()
    }
}

impl ClipSearchIndex {
    pub fn new() -> Self {
        Self {
            library: None,
            index: HashMap::new(),
            counts: HashMap::new(),
            diagnostics: ClipSearchDiagnostics::default(),
        }
    }

    pub fn clear(&mut self) {
        self.library = None;
        self.index.clear();
        self.counts.clear();
        self.diagnostics = ClipSearchDiagnostics::default();
    }

    fn remove(&mut self, id: i64) {
        if let Some(previous) = self.index.remove(&id) {
            let key = previous.media_type_id;
            if let Some(n) = self.counts.get_mut(&key) {
                *n = n.saturating_sub(1);
            }
        }
    }

    fn read_rows(&mut self, conn: &Connection, model: &str, ids: Option<&[i64]>) -> rusqlite::Result<()> {
        if let Some(list) = ids {
            for id in list {
                self.remove(*id);
            }
        }
        let sql = if ids.is_some() {
            let placeholders = vec!["?"; ids.unwrap().len()].join(",");
            format!(
                "SELECT e.mediaId, e.embedding, e.dims, m.mediaTypeId
                 FROM mediaClipEmbeddings e INNER JOIN media m ON m.id = e.mediaId
                 WHERE e.model = ?1 AND e.mediaId IN ({placeholders})"
            )
        } else {
            "SELECT e.mediaId, e.embedding, e.dims, m.mediaTypeId
             FROM mediaClipEmbeddings e INNER JOIN media m ON m.id = e.mediaId
             WHERE e.model = ?1"
                .into()
        };
        let mut stmt = conn.prepare(&sql)?;
        let map = |r: &rusqlite::Row| -> rusqlite::Result<(i64, Vec<u8>, i64, Option<i64>)> {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        };
        let rows: Vec<_> = if let Some(list) = ids {
            let mut params: Vec<rusqlite::types::Value> = vec![model.to_string().into()];
            params.extend(list.iter().map(|id| (*id).into()));
            stmt.query_map(rusqlite::params_from_iter(params), map)?
                .collect::<rusqlite::Result<_>>()?
        } else {
            stmt.query_map([model], map)?.collect::<rusqlite::Result<_>>()?
        };
        for (media_id, blob, dims, media_type_id) in rows {
            self.diagnostics.rows_read += 1;
            let embeddings = unpack_f32_embeddings(&blob, dims);
            if media_id <= 0 || !embeddings.iter().any(|v| !v.is_empty()) {
                continue;
            }
            let candidate = Candidate {
                id: media_id,
                media_type_id,
                embeddings,
            };
            self.index.insert(candidate.id, candidate);
            *self.counts.entry(media_type_id).or_insert(0) += 1;
        }
        Ok(())
    }

    fn sync(
        &mut self,
        library: &str,
        sqlite_file: &str,
        model: &str,
        full: bool,
        changed_ids: &[i64],
    ) -> rusqlite::Result<()> {
        let switched = self.library.as_deref() != Some(library);
        if !(switched || full || !changed_ids.is_empty()) {
            return Ok(());
        }
        if sqlite_file.is_empty() || sqlite_file == ":memory:" {
            return Err(rusqlite::Error::InvalidQuery);
        }
        let conn = Connection::open_with_flags(sqlite_file, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        conn.execute_batch("PRAGMA query_only = ON")?;
        if switched || full {
            self.index.clear();
            self.counts.clear();
            self.read_rows(&conn, model, None)?;
            self.diagnostics.full_loads += 1;
        } else {
            for chunk in changed_ids.chunks(500) {
                self.read_rows(&conn, model, Some(chunk))?;
            }
            self.diagnostics.delta_loads += 1;
        }
        self.library = Some(library.to_string());
        Ok(())
    }

    fn filtered_candidates<'a>(
        &'a self,
        media_type_id: Option<i64>,
        exclude_id: Option<i64>,
    ) -> impl Iterator<Item = &'a Candidate> {
        self.index.values().filter(move |row| {
            (media_type_id.is_none() || row.media_type_id == media_type_id)
                && exclude_id.map(|id| row.id != id).unwrap_or(true)
        })
    }

    fn rank_text(query: &[f64], candidates: &[&Candidate], limit: usize) -> Vec<ClipSearchHit> {
        if query.is_empty() || limit == 0 {
            return Vec::new();
        }
        let mut scored: Vec<ClipSearchHit> = candidates
            .iter()
            .filter_map(|c| {
                if c.embeddings.is_empty() {
                    return None;
                }
                let mut best = f64::NEG_INFINITY;
                let mut tile = 0usize;
                for (i, e) in c.embeddings.iter().enumerate() {
                    let s = cosine(query, e);
                    if s > best {
                        best = s;
                        tile = i;
                    }
                }
                let score = if best.is_finite() { best } else { 0.0 };
                if !score.is_finite() {
                    return None;
                }
                Some(ClipSearchHit {
                    id: c.id,
                    score,
                    tile_index: tile,
                    tile_count: c.embeddings.len(),
                })
            })
            .collect();
        scored.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.id.cmp(&b.id))
        });
        scored.truncate(limit);
        scored
    }

    fn rank_pairwise(seed: &[Vec<f64>], candidates: &[&Candidate], limit: usize) -> Vec<ClipSearchHit> {
        if seed.is_empty() || limit == 0 {
            return Vec::new();
        }
        let mut scored: Vec<ClipSearchHit> = candidates
            .iter()
            .filter_map(|c| {
                if c.embeddings.is_empty() {
                    return None;
                }
                let mut best = f64::NEG_INFINITY;
                let mut tile = 0usize;
                for s in seed {
                    for (j, e) in c.embeddings.iter().enumerate() {
                        let score = cosine(s, e);
                        if score > best {
                            best = score;
                            tile = j;
                        }
                    }
                }
                let score = if best.is_finite() { best } else { 0.0 };
                if !score.is_finite() {
                    return None;
                }
                Some(ClipSearchHit {
                    id: c.id,
                    score,
                    tile_index: tile,
                    tile_count: c.embeddings.len(),
                })
            })
            .collect();
        scored.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.id.cmp(&b.id))
        });
        scored.truncate(limit);
        scored
    }

    pub fn run(
        &mut self,
        library: &str,
        sqlite_file: &str,
        model: &str,
        full: bool,
        changed_ids: &[i64],
        operation: &ClipSearchOperation,
    ) -> rusqlite::Result<ClipSearchResult> {
        self.sync(library, sqlite_file, model, full, changed_ids)?;
        let diagnostics = self.diagnostics;
        match operation {
            ClipSearchOperation::Stats { media_type_id } => {
                let indexed_count = if media_type_id.is_none() {
                    self.index.len()
                } else {
                    self.counts.get(media_type_id).copied().unwrap_or(0)
                };
                Ok(ClipSearchResult {
                    hits: Vec::new(),
                    indexed_count,
                    diagnostics,
                })
            }
            ClipSearchOperation::Text {
                query,
                limit,
                media_type_id,
            } => {
                let list: Vec<&Candidate> = self.filtered_candidates(*media_type_id, None).collect();
                let indexed_count = list.len();
                let hits = Self::rank_text(query, &list, *limit);
                Ok(ClipSearchResult {
                    hits,
                    indexed_count,
                    diagnostics,
                })
            }
            ClipSearchOperation::Pairwise {
                seed,
                limit,
                exclude_id,
                media_type_id,
            } => {
                let list: Vec<&Candidate> = self
                    .filtered_candidates(*media_type_id, *exclude_id)
                    .collect();
                let indexed_count = list.len();
                let hits = Self::rank_pairwise(seed, &list, *limit);
                Ok(ClipSearchResult {
                    hits,
                    indexed_count,
                    diagnostics,
                })
            }
        }
    }
}

pub fn library_folder_from_sqlite(sqlite_path: &str) -> String {
    Path::new(sqlite_path)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn grid_match_tile_index(tile_count: usize, tile_index: usize) -> Option<i64> {
    if tile_count == VIDEO_GRID_TILE_COUNT {
        Some(tile_index as i64)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack(values: &[f32]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    #[test]
    fn delta_reload_updates_candidate() {
        let dir = std::env::temp_dir().join(format!("mc-clip-index-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sqlite = dir.join("db.sqlite");
        {
            let conn = Connection::open(&sqlite).unwrap();
            conn.execute_batch(
                "CREATE TABLE media (id INTEGER PRIMARY KEY, mediaTypeId INTEGER);
                 CREATE TABLE mediaClipEmbeddings (mediaId INTEGER PRIMARY KEY, embedding BLOB, dims INTEGER, model TEXT);",
            )
            .unwrap();
            conn.execute("INSERT INTO media VALUES (1, 1)", []).unwrap();
            conn.execute(
                "INSERT INTO mediaClipEmbeddings VALUES (1, ?, 2, 'm')",
                [pack(&[1.0, 0.0])],
            )
            .unwrap();
        }
        let mut index = ClipSearchIndex::new();
        let path = sqlite.to_string_lossy();
        index
            .run("1:m", &path, "m", true, &[], &ClipSearchOperation::Stats { media_type_id: None })
            .unwrap();
        {
            let conn = Connection::open(&sqlite).unwrap();
            conn.execute("INSERT INTO media VALUES (2, 1)", []).unwrap();
            conn.execute(
                "INSERT INTO mediaClipEmbeddings VALUES (2, ?, 2, 'm')",
                [pack(&[0.0, 1.0])],
            )
            .unwrap();
        }
        let stats = index
            .run("1:m", &path, "m", false, &[2], &ClipSearchOperation::Stats { media_type_id: None })
            .unwrap();
        assert_eq!(stats.indexed_count, 2);
        assert_eq!(stats.diagnostics.delta_loads, 1);
    }
}
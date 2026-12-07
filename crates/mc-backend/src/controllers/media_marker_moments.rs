//! POST /api/Media/similarMarkerMoments — port of `Media.similarMarkerMoments`
//! + `findSimilarMarkerMoments(db, tagId, rejected)` (mediaClipEmbeddings.ts).
//!
//! Uses the confirmed `meta` marks of a tag as CLIP seeds (at most one per
//! video, up to 12) and ranks every indexed 9-tile video grid frame by its best
//! cosine to a seed, minus half its best cosine to rejected frames. Frames near
//! an existing marker are skipped. Returns the 24 best moments.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use axum::body::Bytes;
use axum::extract::Query;
use axum::response::Response;
use rusqlite::Connection;
use serde_json::{json, Map, Value};

use crate::controllers::join_common::Issues;
use crate::controllers::tasks_video_preview::library_folder;
use crate::db;
use crate::http;
use crate::services::clip_runtime;
use crate::services::media_clip_similarity::{cosine, unpack_f32_embeddings, CLIP_EMBEDDING_INDEX_KEY, VIDEO_GRID_TILE_COUNT};
use crate::services::semantic_search::{grid_tile_seek_seconds, load_video_durations};
use crate::validation::type_name;

type Query_ = HashMap<String, String>;

const FALLBACK: &str = "Could not find similar marker moments.";

fn is_rejected_key(s: &str) -> bool {
    let Some((a, b)) = s.split_once(':') else { return false };
    !a.is_empty() && !b.is_empty() && a.bytes().all(|c| c.is_ascii_digit()) && b.bytes().all(|c| c.is_ascii_digit())
}

/// `z.object({tagId: int().positive(), rejected: array(string.regex).max(1000).default([])})`.
fn validate(body: &Value) -> Result<(i64, Vec<String>), Issues> {
    let obj = match body {
        Value::Object(m) => m,
        other => return Err(vec![("(root)".into(), format!("Expected object, received {}", type_name(other)))]),
    };
    let mut issues = Issues::new();
    let mut tag_id = 0;
    match obj.get("tagId") {
        None => issues.push(("tagId".into(), "Required".into())),
        Some(Value::Number(n)) => {
            let f = n.as_f64().unwrap_or(0.0);
            if f.fract() != 0.0 {
                issues.push(("tagId".into(), "Expected integer, received float".into()));
            }
            if f <= 0.0 {
                issues.push(("tagId".into(), "Number must be greater than 0".into()));
            }
            tag_id = f as i64;
        }
        Some(other) => issues.push(("tagId".into(), format!("Expected number, received {}", type_name(other)))),
    }
    let mut rejected = Vec::new();
    match obj.get("rejected") {
        None => {}
        Some(Value::Array(a)) => {
            if a.len() > 1000 {
                issues.push(("rejected".into(), "Array must contain at most 1000 element(s)".into()));
            }
            for (i, el) in a.iter().enumerate() {
                match el {
                    Value::String(s) if is_rejected_key(s) => rejected.push(s.clone()),
                    Value::String(_) => issues.push((format!("rejected.{i}"), "Invalid".into())),
                    other => issues.push((format!("rejected.{i}"), format!("Expected string, received {}", type_name(other)))),
                }
            }
        }
        Some(other) => issues.push(("rejected".into(), format!("Expected array, received {}", type_name(other)))),
    }
    if issues.is_empty() {
        Ok((tag_id, rejected))
    } else {
        Err(issues)
    }
}

struct Mark {
    id: i64,
    media_id: i64,
    time: f64,
    end: Option<f64>,
}

/// `bestPairwiseCosineSimilarity(seeds, [embedding]).score`.
fn best_score(seeds: &[Vec<f64>], embedding: &[f64]) -> f64 {
    if seeds.is_empty() || embedding.is_empty() {
        return 0.0;
    }
    let mut best = f64::NEG_INFINITY;
    for s in seeds {
        let score = cosine(s, embedding);
        if score > best {
            best = score;
        }
    }
    if best.is_finite() {
        best
    } else {
        0.0
    }
}

/// `loadStoredEmbeddings(db, null, true)` filtered to full 9-tile grids.
fn load_active_video_grids(conn: &Connection) -> rusqlite::Result<Vec<(i64, Vec<Vec<f64>>)>> {
    let mut stmt = conn.prepare(
        "SELECT e.mediaId, e.embedding, e.dims FROM mediaClipEmbeddings e \
         INNER JOIN media m ON m.id = e.mediaId \
         WHERE e.model = ?1 AND (m.deletedAt IS NULL OR m.deletedAt = '') AND EXISTS ( \
           SELECT 1 FROM videoMetadata v WHERE v.mediaId = m.id AND v.duration > 0)",
    )?;
    let rows = stmt.query_map([CLIP_EMBEDDING_INDEX_KEY], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?, r.get::<_, i64>(2)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, blob, dims) = row?;
        let embeddings = unpack_f32_embeddings(&blob, dims);
        if id > 0 && embeddings.iter().any(|e| !e.is_empty()) && embeddings.len() == VIDEO_GRID_TILE_COUNT {
            out.push((id, embeddings));
        }
    }
    Ok(out)
}

fn seek(durations: &HashMap<i64, f64>, id: i64, index: usize) -> Option<i64> {
    grid_tile_seek_seconds(durations.get(&id).copied().unwrap_or(0.0), index as i64, VIDEO_GRID_TILE_COUNT as i64)
}

/// JS `Number(s)` for a `\d+` string, as a media id key when it is a safe integer.
fn id_key(s: &str) -> Option<i64> {
    let f: f64 = s.parse().ok()?;
    (f <= 9_007_199_254_740_991.0).then_some(f as i64)
}

fn find_similar_marker_moments(
    conn: &Connection,
    db_path: &str,
    databases_root: &Path,
    tag_id: i64,
    rejected: &[String],
) -> Result<Value, String> {
    let e = |e: rusqlite::Error| e.to_string();
    let mut stmt = conn
        .prepare(
            "SELECT marks.id, marks.mediaId, marks.time, marks.\"end\" FROM marks \
             JOIN media ON media.id = marks.mediaId JOIN tags ON tags.id = marks.tagId \
             WHERE marks.tagId = ?1 AND marks.type = 'meta' \
               AND (marks.deletedAt IS NULL OR marks.deletedAt = '') \
               AND (media.deletedAt IS NULL OR media.deletedAt = '') \
               AND (tags.deletedAt IS NULL OR tags.deletedAt = '') \
             ORDER BY marks.id DESC",
        )
        .map_err(e)?;
    let marks: Vec<Mark> = stmt
        .query_map([tag_id], |r| {
            Ok(Mark { id: r.get(0)?, media_id: r.get(1)?, time: r.get::<_, f64>(2)?, end: r.get::<_, Option<f64>>(3)? })
        })
        .map_err(e)?
        .collect::<Result<_, _>>()
        .map_err(e)?;

    let status = clip_runtime::get_status(databases_root);
    let model_status = status.get("status").and_then(Value::as_str).unwrap_or("").to_string();
    let candidates = load_active_video_grids(conn).map_err(e)?;
    let ids: Vec<i64> = candidates.iter().map(|(id, _)| *id).collect();
    let durations = load_video_durations(conn, &ids).map_err(e)?;
    let by_id: HashMap<i64, &Vec<Vec<f64>>> = candidates.iter().map(|(id, emb)| (*id, emb)).collect();

    let indexed_frame = |media_id: i64, time: f64| -> Option<Vec<f64>> {
        let tiles = by_id.get(&media_id)?;
        tiles
            .iter()
            .enumerate()
            .find(|(i, _)| seek(&durations, media_id, *i).map(|s| s as f64) == Some(time))
            .map(|(_, t)| t.clone())
    };

    let mut seeds: Vec<Vec<f64>> = Vec::new();
    let mut source_videos: HashSet<i64> = HashSet::new();
    let mut marked_ranges: HashMap<i64, Vec<&Mark>> = HashMap::new();
    let use_thumbs = matches!(model_status.as_str(), "loaded" | "loading" | "downloaded");
    for mark in &marks {
        marked_ranges.entry(mark.media_id).or_default().push(mark);
        if source_videos.contains(&mark.media_id) || seeds.len() >= 12 {
            continue;
        }
        let mut seed = indexed_frame(mark.media_id, mark.time);
        if seed.is_none() && use_thumbs {
            let image = Path::new(db_path).join("media").join("videos").join("marks").join(format!("{}.jpg", mark.id));
            if image.exists() {
                seed = clip_runtime::embed_image_file(databases_root, &image.to_string_lossy()).ok();
            }
        }
        let Some(seed) = seed.filter(|s| !s.is_empty()) else { continue };
        seeds.push(seed);
        source_videos.insert(mark.media_id);
    }

    let mut response = Map::new();
    response.insert("markCount".into(), Value::from(marks.len()));
    response.insert("seedCount".into(), Value::from(seeds.len()));
    response.insert("modelStatus".into(), Value::String(model_status));
    response.insert("indexedCount".into(), Value::from(candidates.len()));
    if seeds.is_empty() {
        response.insert("hits".into(), json!([]));
        return Ok(Value::Object(response));
    }

    // `new Set(rejected)` keeps first-occurrence order; negatives walk it reversed.
    let mut excluded: Vec<&String> = Vec::new();
    let mut excluded_set: HashSet<&str> = HashSet::new();
    for key in rejected {
        if excluded_set.insert(key.as_str()) {
            excluded.push(key);
        }
    }
    let mut negatives: Vec<Vec<f64>> = Vec::new();
    for key in excluded.iter().rev() {
        let (a, b) = key.split_once(':').unwrap_or(("", ""));
        let time: f64 = b.parse().unwrap_or(f64::NAN);
        let media_id = id_key(a);
        // A currently confirmed marker overrides older negative feedback.
        let confirmed = media_id
            .and_then(|m| marked_ranges.get(&m))
            .is_some_and(|ranges| ranges.iter().any(|mk| time >= mk.time && time <= mk.end.unwrap_or(mk.time)));
        if confirmed {
            continue;
        }
        if let Some(frame) = media_id.and_then(|m| indexed_frame(m, time)) {
            negatives.push(frame);
        }
        if negatives.len() == 32 {
            break;
        }
    }

    let mut ranked: Vec<(i64, i64, f64)> = Vec::new();
    for (id, embeddings) in &candidates {
        let ranges = marked_ranges.get(id);
        let mut best: Option<(i64, i64, f64)> = None;
        for (index, embedding) in embeddings.iter().enumerate() {
            let Some(time) = seek(&durations, *id, index) else { continue };
            if excluded_set.contains(format!("{id}:{time}").as_str()) {
                continue;
            }
            let t = time as f64;
            if ranges.is_some_and(|r| r.iter().any(|mk| t >= mk.time - 2.0 && t <= mk.end.unwrap_or(mk.time) + 2.0)) {
                continue;
            }
            let positive = best_score(&seeds, embedding);
            let negative = if negatives.is_empty() { 0.0 } else { best_score(&negatives, embedding) };
            let score = positive - negative.max(0.0) * 0.5;
            if best.is_none_or(|b| score > b.2) {
                best = Some((*id, time, score));
            }
        }
        if let Some(b) = best {
            ranked.push(b);
        }
    }
    ranked.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal).then(a.0.cmp(&b.0)));
    ranked.truncate(24);

    let times_by_media: HashMap<i64, i64> = ranked.iter().map(|(id, t, _)| (*id, *t)).collect();
    let mut thumbnail_marks: HashMap<i64, i64> = HashMap::new();
    if !ranked.is_empty() && !db_path.is_empty() {
        let placeholders = vec!["?"; ranked.len()].join(",");
        let sql = format!(
            "SELECT id, mediaId, time FROM marks WHERE mediaId IN ({placeholders}) \
             AND (marks.deletedAt IS NULL OR marks.deletedAt = '') ORDER BY id DESC"
        );
        let mut stmt = conn.prepare(&sql).map_err(e)?;
        let rows: Vec<(i64, i64, f64)> = stmt
            .query_map(rusqlite::params_from_iter(ranked.iter().map(|r| r.0)), |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(e)?
            .collect::<Result<_, _>>()
            .map_err(e)?;
        for (mark_id, media_id, time) in rows {
            if times_by_media.get(&media_id).map(|t| *t as f64) != Some(time) || thumbnail_marks.contains_key(&media_id) {
                continue;
            }
            let thumb = Path::new(db_path).join("media").join("videos").join("marks").join(format!("{mark_id}.jpg"));
            if thumb.exists() {
                thumbnail_marks.insert(media_id, mark_id);
            }
        }
    }
    let hits: Vec<Value> = ranked
        .iter()
        .map(|(id, time, _)| match thumbnail_marks.get(id) {
            Some(mark_id) => json!({ "id": id, "time": time, "markId": mark_id }),
            None => json!({ "id": id, "time": time }),
        })
        .collect();
    response.insert("hits".into(), Value::Array(hits));
    Ok(Value::Object(response))
}

fn parse_body(bytes: &Bytes) -> Value {
    if bytes.is_empty() {
        return Value::Object(Map::new());
    }
    serde_json::from_slice(bytes).unwrap_or(Value::Object(Map::new()))
}

pub async fn similar_marker_moments(Query(q): Query<Query_>, body: Bytes) -> Response {
    let (tag_id, rejected) = match validate(&parse_body(&body)) {
        Ok(v) => v,
        Err(i) => return http::send_validation_error(i),
    };
    let path = q.get("path").cloned().unwrap_or_default();
    let res = tokio::task::spawn_blocking(move || -> Result<Value, String> {
        let conn = db::open_rw(&path).map_err(|e| e.to_string())?;
        let db_path = library_folder(&path);
        let root = Path::new(&db_path).parent().map(|p| p.to_path_buf()).unwrap_or_default();
        find_similar_marker_moments(&conn, &db_path, &root, tag_id, &rejected)
    })
    .await;
    match res {
        Ok(Ok(v)) => http::send_ok(&v),
        Ok(Err(msg)) => {
            eprintln!("{FALLBACK}: {msg}");
            http::send_server_error(FALLBACK)
        }
        Err(e) => {
            eprintln!("{FALLBACK}: {e}");
            http::send_server_error(FALLBACK)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation() {
        let e = validate(&json!({"tagId": -1.5, "rejected": ["1:2", "x", 3]})).unwrap_err();
        assert_eq!(
            e,
            vec![
                ("tagId".to_string(), "Expected integer, received float".to_string()),
                ("tagId".to_string(), "Number must be greater than 0".to_string()),
                ("rejected.1".to_string(), "Invalid".to_string()),
                ("rejected.2".to_string(), "Expected string, received number".to_string()),
            ]
        );
        assert_eq!(validate(&json!({"tagId": 3})).unwrap(), (3, vec![]));
    }

    #[test]
    fn best_score_ties_and_empty() {
        assert_eq!(best_score(&[], &[1.0]), 0.0);
        assert_eq!(best_score(&[vec![1.0, 0.0], vec![0.0, 1.0]], &[0.0, 1.0]), 1.0);
    }
}

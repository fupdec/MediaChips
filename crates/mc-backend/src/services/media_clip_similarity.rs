//! CLIP stored-embedding neighbor search — the `findSimilarByClip` path of
//! `api/services/mediaClipEmbeddings.ts`, plus the cosine ranking from
//! `api/services/clipEmbeddingMath.ts` (`cosineSimilarity`,
//! `bestPairwiseCosineSimilarity`, `rankByMaxPairwiseCosineSimilarityHits`) and
//! the per-tile unpacking (`unpackFloat32Embedding(s)`).
//!
//! On-demand encode: when the seed media has no stored embedding,
//! `findSimilarByClip` tries to create one from the preview image
//! (`upsertClipEmbeddingForMedia`, errors swallowed) and re-queries. The caller
//! passes that encode as `encode_on_miss` (the controller wires it to
//! `clip_embeddings::upsert_clip_embedding_for_media`).
//!
//! Float parity: the response `hits[].score` is a raw cosine `f64`. The
//! controller serializes it with `ryu-js` (ECMAScript `Number::toString`) as a
//! `RawValue`, so the bytes match V8's `JSON.stringify`.

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::value::RawValue;

use crate::services::clip_search_index::{grid_match_tile_index, ClipSearchOperation};
use crate::services::clip_search_runner::search_clip_index;

/// DB index key — must match `clipEmbeddingModel.ts`
/// (`CLIP_EMBEDDING_MODEL` + `#tiles-v1`). Rows written by any other model key
/// are ignored, exactly like the Node queries (`WHERE model = :model`).
pub const CLIP_EMBEDDING_INDEX_KEY: &str = "Xenova/clip-vit-base-patch32#tiles-v1";

/// `VIDEO_GRID_SPRITE.cols * rows` (3x3) from `shared/videoPreview.ts`. A match
/// against a candidate with exactly this many tiles carries a grid `tileIndex`;
/// anything else reports `tileIndex: null` (`clipGridMatchTileIndex`).
pub(crate) const VIDEO_GRID_TILE_COUNT: usize = 9;

const DEFAULT_LIMIT: i64 = 500;
const MAX_LIMIT: i64 = 1000;

/// A ranked neighbor (internal; `score` stays an `f64` until the controller
/// formats it with ryu-js).
#[derive(Clone)]
pub struct ClipHit {
    pub id: i64,
    pub score: f64,
    /// `null` unless the candidate had exactly 9 tiles (a video grid).
    pub tile_index: Option<i64>,
}

/// `findSimilarByClip` result (key order matches the Node object literal).
#[derive(Clone)]
pub struct SimilarByClipResult {
    pub seed_id: i64,
    pub has_embedding: bool,
    pub seed_tile_count: usize,
    pub ids: Vec<i64>,
    pub hits: Vec<ClipHit>,
}

impl SimilarByClipResult {
    fn empty(seed_id: i64) -> Self {
        SimilarByClipResult {
            seed_id,
            has_embedding: false,
            seed_tile_count: 0,
            ids: Vec::new(),
            hits: Vec::new(),
        }
    }
}

/// `unpackFloat32Embedding` + `unpackFloat32Embeddings(buffer, dims)`: read the
/// blob as little-endian `f32` (widened to `f64` exactly, as V8 reads them into
/// JS numbers), then split into per-tile vectors of `dims` each. A blob whose
/// byte length is not a multiple of 4 unpacks to nothing; a blob that does not
/// divide evenly by `dims` (or `dims <= 0`) is treated as one legacy vector.
pub(crate) fn unpack_f32_embeddings(blob: &[u8], dims: i64) -> Vec<Vec<f64>> {
    // unpackFloat32Embedding: `byteLength % 4 !== 0` -> [] ; empty -> [].
    if blob.is_empty() || blob.len() % 4 != 0 {
        return Vec::new();
    }
    let count = blob.len() / 4;
    let mut flat: Vec<f64> = Vec::with_capacity(count);
    for i in 0..count {
        let b = [blob[i * 4], blob[i * 4 + 1], blob[i * 4 + 2], blob[i * 4 + 3]];
        flat.push(f32::from_le_bytes(b) as f64);
    }
    // unpackFloat32Embeddings: `!flat.length` -> [].
    if flat.is_empty() {
        return Vec::new();
    }
    // `perVector <= 0 || flat.length % perVector !== 0` -> single legacy vector.
    if dims <= 0 || (flat.len() as i64) % dims != 0 {
        return vec![flat];
    }
    let per = dims as usize;
    flat.chunks(per).map(|c| c.to_vec()).collect()
}

/// `cosineSimilarity(a, b)` — a plain dot product assuming pre-normalized unit
/// vectors; `0` when lengths differ or either is empty. Accumulated in `f64` in
/// index order, matching V8's `dot += a[i] * b[i]`.
pub(crate) fn cosine(a: &[f64], b: &[f64]) -> f64 {
    if a.is_empty() || b.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    // v3.2: four independent accumulators summed `d0 + d1 + d2 + d3`, then the
    // tail — the same association order as V8, so scores match bit-for-bit.
    let n = a.len();
    let limit = n - (n % 4);
    let (mut d0, mut d1, mut d2, mut d3) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let mut i = 0;
    while i < limit {
        d0 += a[i] * b[i];
        d1 += a[i + 1] * b[i + 1];
        d2 += a[i + 2] * b[i + 2];
        d3 += a[i + 3] * b[i + 3];
        i += 4;
    }
    let mut dot = d0 + d1 + d2 + d3;
    while i < n {
        dot += a[i] * b[i];
        i += 1;
    }
    dot
}

/// `bestPairwiseCosineSimilarity(seed, candidate)` -> `(score, tileIndex)`: the
/// best cosine across any seed tile x any candidate tile, keeping the candidate
/// tile index `j` of the winner. Ties keep the first (lowest seed `i`, then
/// lowest `j`) via the strict `>` update, exactly as Node does.
#[allow(dead_code)]
fn best_pairwise(seed: &[Vec<f64>], candidate: &[Vec<f64>]) -> (f64, usize) {
    if seed.is_empty() || candidate.is_empty() {
        return (0.0, 0);
    }
    let mut best = f64::NEG_INFINITY;
    let mut tile_index = 0usize;
    for s in seed {
        for (j, c) in candidate.iter().enumerate() {
            let score = cosine(s, c);
            if score > best {
                best = score;
                tile_index = j;
            }
        }
    }
    let score = if best.is_finite() { best } else { 0.0 };
    (score, tile_index)
}

/// `clampLimit`: `Number(limit)`; non-finite or `<= 0` -> 500; else
/// `min(floor(n), 1000)`. Here `limit` is already a validated positive int (or
/// `None` when absent), so this reduces to `min(n, 1000)` / 500.
/// `clampLimit(limit)` for a raw JS number (`None` = absent → 500).
pub(crate) fn clamp_limit_f64(limit: Option<f64>) -> usize {
    match limit {
        Some(n) if n.is_finite() && n > 0.0 => n.floor().min(MAX_LIMIT as f64) as usize,
        _ => DEFAULT_LIMIT as usize,
    }
}

fn clamp_limit(limit: Option<i64>) -> i64 {
    match limit {
        Some(n) if n > 0 => n.min(MAX_LIMIT),
        _ => DEFAULT_LIMIT,
    }
}

/// `rankByMaxPairwiseCosineSimilarityHits(seed, candidates, limit)`: score every
/// candidate by its best pairwise tile match, drop non-finite scores, sort by
/// `score` DESC then `id` ASC (`b.score - a.score || a.id - b.id`), take `limit`.
#[allow(dead_code)]
fn rank(
    seed: &[Vec<f64>],
    candidates: &[(i64, Vec<Vec<f64>>)],
    limit: usize,
) -> Vec<ClipHit> {
    if seed.is_empty() || limit == 0 {
        return Vec::new();
    }
    struct Scored {
        id: i64,
        score: f64,
        tile_index: usize,
        tile_count: usize,
    }
    let mut scored: Vec<Scored> = candidates
        .iter()
        .map(|(id, emb)| {
            let (score, tile_index) = best_pairwise(seed, emb);
            Scored {
                id: *id,
                score,
                tile_index,
                tile_count: emb.len(),
            }
        })
        .filter(|s| s.score.is_finite())
        .collect();
    scored.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.id.cmp(&b.id))
    });
    scored.truncate(limit);
    scored
        .into_iter()
        .map(|s| ClipHit {
            id: s.id,
            score: s.score,
            // `clipGridMatchTileIndex(tileCount, tileIndex)`: only a 9-tile grid
            // reports an index; the winning `j` is always in range there.
            tile_index: if s.tile_count == VIDEO_GRID_TILE_COUNT {
                Some(s.tile_index as i64)
            } else {
                None
            },
        })
        .collect()
}

/// `loadStoredEmbeddings(db, mediaTypeId).filter(id !== seed)`: all CLIP rows for
/// the index key (optionally scoped to the seed's `mediaTypeId` when it is a
/// finite positive id), unpacked, dropping rows with no usable tile and the seed
/// itself. Candidate order is irrelevant — `rank` imposes a total (score, id)
/// order — so the query carries no `ORDER BY`, like Node's `queryAll`.
#[allow(dead_code)]
pub(crate) fn load_stored_embeddings(
    conn: &Connection,
    media_type_id: Option<f64>,
    seed_id: i64,
) -> rusqlite::Result<Vec<(i64, Vec<Vec<f64>>)>> {
    let use_type = matches!(media_type_id, Some(n) if n.is_finite() && n > 0.0);
    let sql = if use_type {
        "SELECT e.mediaId AS mediaId, e.embedding AS embedding, e.dims AS dims \
         FROM mediaClipEmbeddings e \
         INNER JOIN media m ON m.id = e.mediaId \
         WHERE e.model = ?1 AND m.mediaTypeId = ?2"
    } else {
        "SELECT e.mediaId AS mediaId, e.embedding AS embedding, e.dims AS dims \
         FROM mediaClipEmbeddings e \
         INNER JOIN media m ON m.id = e.mediaId \
         WHERE e.model = ?1"
    };
    let mut stmt = conn.prepare(sql)?;
    let map_row = |r: &rusqlite::Row| -> rusqlite::Result<(i64, Vec<u8>, i64)> {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
    };
    let raw: Vec<(i64, Vec<u8>, i64)> = if use_type {
        stmt.query_map(
            params![CLIP_EMBEDDING_INDEX_KEY, media_type_id.unwrap()],
            map_row,
        )?
        .collect::<rusqlite::Result<_>>()?
    } else {
        stmt.query_map(params![CLIP_EMBEDDING_INDEX_KEY], map_row)?
            .collect::<rusqlite::Result<_>>()?
    };
    let mut out = Vec::with_capacity(raw.len());
    for (id, blob, dims) in raw {
        if id <= 0 || id == seed_id {
            continue;
        }
        let embeddings = unpack_f32_embeddings(&blob, dims);
        if embeddings.iter().any(|e| !e.is_empty()) {
            out.push((id, embeddings));
        }
    }
    Ok(out)
}

/// `findSimilarByClip(db, seedId, { limit })`. `seed_id` arrives already
/// validated positive; `limit` is the validated optional neighbor cap.
pub fn find_similar_by_clip(
    conn: &Connection,
    sqlite_path: &str,
    db_path: &str,
    seed_id: i64,
    limit: Option<i64>,
    encode_on_miss: &dyn Fn(&Connection, i64),
) -> rusqlite::Result<SimilarByClipResult> {
    if seed_id <= 0 {
        return Ok(SimilarByClipResult::empty(seed_id));
    }
    let seed: Option<(Vec<u8>, i64)> = conn
        .query_row(
            "SELECT embedding, dims FROM mediaClipEmbeddings \
             WHERE mediaId = ?1 AND model = ?2 LIMIT 1",
            params![seed_id, CLIP_EMBEDDING_INDEX_KEY],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    // Node: on a miss it tries `upsertClipEmbeddingForMedia` (errors swallowed)
    // then re-queries.
    let seed = match seed {
        Some(v) => Some(v),
        None => {
            encode_on_miss(conn, seed_id);
            conn.query_row(
                "SELECT embedding, dims FROM mediaClipEmbeddings                  WHERE mediaId = ?1 AND model = ?2 LIMIT 1",
                params![seed_id, CLIP_EMBEDDING_INDEX_KEY],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
        }
    };
    let (blob, dims): (Vec<u8>, i64) = match seed {
        Some(v) => v,
        None => return Ok(SimilarByClipResult::empty(seed_id)),
    };
    let seed_embeddings = unpack_f32_embeddings(&blob, dims);
    if seed_embeddings.is_empty() {
        return Ok(SimilarByClipResult::empty(seed_id));
    }
    // `loadMediaPreviewRow(db, id)?.mediaTypeId ?? null`.
    let media_type_id: Option<i64> = conn
        .query_row(
            "SELECT mediaTypeId FROM media WHERE id = ?1 LIMIT 1",
            params![seed_id],
            |r| r.get::<_, Option<i64>>(0),
        )
        .optional()?
        .flatten();
    let cap = (clamp_limit(limit) - 1).max(0) as usize;
    let result = search_clip_index(
        conn,
        sqlite_path,
        db_path,
        CLIP_EMBEDDING_INDEX_KEY,
        ClipSearchOperation::Pairwise {
            seed: seed_embeddings.clone(),
            limit: cap,
            exclude_id: Some(seed_id),
            media_type_id,
        },
    )
    .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(std::io::Error::new(
        std::io::ErrorKind::Other,
        e.to_string(),
    ))))?;
    let hits: Vec<ClipHit> = result
        .hits
        .into_iter()
        .map(|h| ClipHit {
            id: h.id,
            score: h.score,
            tile_index: grid_match_tile_index(h.tile_count, h.tile_index),
        })
        .collect();
    let mut ids = Vec::with_capacity(hits.len() + 1);
    ids.push(seed_id);
    ids.extend(hits.iter().map(|h| h.id));
    Ok(SimilarByClipResult {
        seed_id,
        has_embedding: true,
        seed_tile_count: seed_embeddings.len(),
        ids,
        hits,
    })
}

// --- serialization -----------------------------------------------------------

/// `JSON.stringify(number)` for a finite `f64`: ECMAScript `Number::toString`
/// via ryu-js. Cosine scores are always finite (non-finite are filtered before
/// this point).
fn ecma_f64(x: f64) -> String {
    let mut buf = ryu_js::Buffer::new();
    buf.format_finite(x).to_string()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HitOut {
    id: i64,
    /// Raw number token (ryu-js output), serialized verbatim.
    score: Box<RawValue>,
    tile_index: Option<i64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ClipResponse<'a> {
    seed_id: i64,
    has_embedding: bool,
    seed_tile_count: usize,
    ids: &'a [i64],
    hits: Vec<HitOut>,
}

/// Serialize the result to the exact JSON body the Node controller emits, with
/// `score` formatted like V8. Field/key order matches the Node object literals.
pub fn response_json(r: &SimilarByClipResult) -> String {
    let hits: Vec<HitOut> = r
        .hits
        .iter()
        .map(|h| HitOut {
            id: h.id,
            score: RawValue::from_string(ecma_f64(h.score))
                .expect("ryu-js produces a valid JSON number"),
            tile_index: h.tile_index,
        })
        .collect();
    let resp = ClipResponse {
        seed_id: r.seed_id,
        has_embedding: r.has_embedding,
        seed_tile_count: r.seed_tile_count,
        ids: &r.ids,
        hits,
    };
    serde_json::to_string(&resp).expect("serializable")
}

//! BD-pure COUNT status readers ported from the Node backfill services
//! (`api/services/mediaFingerprintBackfill.js`, `videoCodecBackfill.js`,
//! `mediaCreatedBackfill.js`).
//!
//! Only the `get*BackfillStatus` readers live here — the ones whose entire body
//! is COUNT(*) queries over `media` / `mediaTypes` / `videoMetadata`. Their
//! stream engines (`iterate*Backfill`) touch hashing / ffmpeg / the filesystem
//! and stay in the deferred bucket. The sibling `visualHashBackfillStatus` and
//! `clipEmbeddingBackfillStatus` readers are also deferred: they probe the grid
//! JPEG directory / model status on disk, so they are not deterministic by
//! parity.
//!
//! Every value returned is a non-negative integer COUNT, so the JSON needs no
//! V8 float formatting; `json!` with `preserve_order` reproduces the JS object
//! literals' key order exactly.

use rusqlite::Connection;
use serde_json::{json, Value};

/// `countSql(db, whereExtra)` for the `media INNER JOIN mediaTypes` scope used
/// by the fingerprint / oshash readers:
/// `SELECT COUNT(*) FROM media m INNER JOIN mediaTypes mt ON m.mediaTypeId = mt.id WHERE 1 = 1 <extra>`.
/// `Number(row?.count || 0)` in Node: COUNT(*) always yields one non-negative
/// integer row, so this is just that integer.
fn count_media_with_type(conn: &Connection, where_extra: &str) -> rusqlite::Result<i64> {
    let sql = format!(
        "SELECT COUNT(*) AS count \
         FROM media m \
         INNER JOIN mediaTypes mt ON m.mediaTypeId = mt.id \
         WHERE 1 = 1 {where_extra}"
    );
    conn.query_row(&sql, [], |r| r.get::<_, i64>(0))
}

/// `OSHASH_SCOPE_SQL`: all media large enough for oshash.
const OSHASH_SCOPE: &str = "AND (m.filesize > 8)";
/// `PENDING_OSHASH_SQL`: in scope and missing an oshash.
const PENDING_OSHASH: &str = "AND (m.filesize > 8) AND (m.oshash IS NULL OR m.oshash = '')";

/// `getFingerprintBackfillStatus(db)`: oshash totals plus a nested `byKind`
/// breakdown. `contentHash` is retired, so its sub-counts are constant zeros.
pub fn get_fingerprint_backfill_status(conn: &Connection) -> rusqlite::Result<Value> {
    let oshash_total = count_media_with_type(conn, OSHASH_SCOPE)?;
    let oshash_pending = count_media_with_type(conn, PENDING_OSHASH)?;
    Ok(json!({
        "total": oshash_total,
        "pending": oshash_pending,
        "hashed": oshash_total - oshash_pending,
        "byKind": {
            "oshash": {
                "total": oshash_total,
                "pending": oshash_pending,
                "hashed": oshash_total - oshash_pending,
            },
            "contentHash": {
                "total": 0,
                "pending": 0,
                "hashed": 0,
            },
        },
    }))
}

/// `getContentHashBackfillStatus(_db)`: SHA-256 fingerprinting is retired, so
/// the reader ignores the DB and returns constant zeros.
pub fn get_content_hash_backfill_status() -> Value {
    json!({ "total": 0, "pending": 0, "hashed": 0 })
}

/// `getOshashBackfillStatus(db)`: the flat oshash scope/pending counts.
pub fn get_oshash_backfill_status(conn: &Connection) -> rusqlite::Result<Value> {
    let total = count_media_with_type(conn, OSHASH_SCOPE)?;
    let pending = count_media_with_type(conn, PENDING_OSHASH)?;
    Ok(json!({ "total": total, "pending": pending, "hashed": total - pending }))
}

/// `VIDEO_MEDIA_SQL` (already carries `WHERE mt.type = 'video'`), with an
/// optional extra pending filter appended.
fn count_video_media(conn: &Connection, pending_filter: &str) -> rusqlite::Result<i64> {
    let sql = format!(
        "SELECT COUNT(*) AS count \
         FROM media m \
         INNER JOIN mediaTypes mt ON m.mediaTypeId = mt.id \
         LEFT JOIN videoMetadata vm ON vm.mediaId = m.id \
         WHERE mt.type = 'video' {pending_filter}"
    );
    conn.query_row(&sql, [], |r| r.get::<_, i64>(0))
}

/// `getVideoCodecBackfillStatus(db)`: videos total vs. those still missing a
/// codec (missing videoMetadata row or empty `codec`).
pub fn get_video_codec_backfill_status(conn: &Connection) -> rusqlite::Result<Value> {
    let total = count_video_media(conn, "")?;
    let pending =
        count_video_media(conn, "AND (vm.mediaId IS NULL OR vm.codec IS NULL OR vm.codec = '')")?;
    Ok(json!({ "total": total, "pending": pending, "filled": total - pending }))
}

/// `getMediaCreatedBackfillStatus(db)`: all media (LEFT JOIN mediaTypes, no
/// WHERE) vs. those with a null/blank `mediaCreatedAt`. `filled` is clamped to
/// `Math.max(total - pending, 0)`.
pub fn get_media_created_backfill_status(conn: &Connection) -> rusqlite::Result<Value> {
    let total: i64 = conn.query_row(
        "SELECT COUNT(*) AS count \
         FROM media m \
         LEFT JOIN mediaTypes mt ON m.mediaTypeId = mt.id",
        [],
        |r| r.get(0),
    )?;
    let pending: i64 = conn.query_row(
        "SELECT COUNT(*) AS count \
         FROM media m \
         LEFT JOIN mediaTypes mt ON m.mediaTypeId = mt.id \
         WHERE 1=1 AND (m.mediaCreatedAt IS NULL OR TRIM(m.mediaCreatedAt) = '')",
        [],
        |r| r.get(0),
    )?;
    let filled = (total - pending).max(0);
    Ok(json!({ "total": total, "pending": pending, "filled": filled }))
}

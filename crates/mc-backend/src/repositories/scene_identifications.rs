//! Port of `packages/plugin-adult/src/server/sceneIdentifications.repository.ts`:
//! remembered ThePornDB lookup outcomes per media (`sceneIdentifications`).

use rusqlite::{params, Connection};
use serde_json::{json, Value};

pub struct IdentificationItem {
    pub media_id: i64,
    pub status: &'static str,
    pub scene_id: Option<String>,
    pub method: Option<String>,
    pub confidence: Option<f64>,
}

/// `upsertMany(items)`: one transaction, last write wins per (mediaId, provider).
pub fn upsert_many(conn: &Connection, provider: &str, items: &[IdentificationItem], checked_at: &str) -> rusqlite::Result<()> {
    if items.is_empty() {
        return Ok(());
    }
    let tx = conn.unchecked_transaction()?;
    {
        let mut stmt = tx.prepare(
            "INSERT INTO sceneIdentifications (mediaId, provider, status, sceneId, method, confidence, checkedAt)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(mediaId, provider) DO UPDATE SET
               status = excluded.status, sceneId = excluded.sceneId, method = excluded.method,
               confidence = excluded.confidence, checkedAt = excluded.checkedAt",
        )?;
        for it in items {
            stmt.execute(params![it.media_id, provider, it.status, it.scene_id, it.method, it.confidence, checked_at])?;
        }
    }
    tx.commit()
}

/// `findUnidentifiedMediaIds({provider, mediaTypeId, includeNotFound})`.
pub fn find_unidentified_media_ids(
    conn: &Connection,
    provider: &str,
    media_type_id: f64,
    include_not_found: bool,
) -> rusqlite::Result<Vec<i64>> {
    let skipped = if include_not_found { "('matched')" } else { "('matched', 'not_found')" };
    let sql = format!(
        "SELECT id FROM media WHERE mediaTypeId = ?1 AND NOT EXISTS (
           SELECT 1 FROM sceneIdentifications si
           WHERE si.mediaId = media.id AND si.provider = ?2 AND si.status IN {skipped}
         ) ORDER BY id"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![media_type_id, provider], |r| r.get::<_, i64>(0))?;
    rows.collect()
}

const CONFIDENCE_EDGES: [f64; 4] = [0.5, 0.7, 0.85, 0.95];

fn bucket(confidence: f64) -> usize {
    CONFIDENCE_EDGES.iter().position(|edge| confidence < *edge).unwrap_or(CONFIDENCE_EDGES.len())
}

/// `getStats({provider, mediaTypeId})`.
pub fn get_stats(conn: &Connection, provider: &str, media_type_id: Option<f64>) -> rusqlite::Result<Value> {
    let total: i64 = match media_type_id {
        Some(t) => conn.query_row("SELECT COUNT(*) FROM media WHERE mediaTypeId = ?1", [t], |r| r.get(0))?,
        None => conn.query_row("SELECT COUNT(*) FROM media", [], |r| r.get(0))?,
    };
    let mut sql = String::from(
        "SELECT si.status, si.method, si.confidence, si.checkedAt FROM sceneIdentifications si
         JOIN media ON media.id = si.mediaId WHERE si.provider = ?1",
    );
    if media_type_id.is_some() {
        sql.push_str(" AND media.mediaTypeId = ?2");
    }
    let mut stmt = conn.prepare(&sql)?;
    let map = |r: &rusqlite::Row| {
        Ok((
            r.get::<_, Option<String>>(0)?,
            r.get::<_, Option<String>>(1)?,
            r.get::<_, Option<f64>>(2)?,
            r.get::<_, Option<String>>(3)?,
        ))
    };
    let rows: Vec<_> = match media_type_id {
        Some(t) => stmt.query_map(params![provider, t], map)?.collect::<rusqlite::Result<_>>()?,
        None => stmt.query_map(params![provider], map)?.collect::<rusqlite::Result<_>>()?,
    };

    let (mut matched, mut not_found) = (0_i64, 0_i64);
    let mut by_method = [0_i64; 4]; // oshash, search, review, manual
    let mut conf_search = [0_i64; 5];
    let mut conf_review = [0_i64; 5];
    let mut last: Option<String> = None;
    for (status, method, confidence, checked_at) in rows {
        let at = checked_at.unwrap_or_default();
        // `if (!stats.lastCheckedAt || row.checkedAt > stats.lastCheckedAt)`
        if last.as_ref().is_none_or(|l| l.is_empty() || at > *l) {
            last = Some(at);
        }
        if status.as_deref() != Some("matched") {
            not_found += 1;
            continue;
        }
        matched += 1;
        let idx = match method.as_deref() {
            Some("oshash") => Some(0),
            Some("search") => Some(1),
            Some("review") => Some(2),
            Some("manual") => Some(3),
            _ => None,
        };
        if let Some(i) = idx {
            by_method[i] += 1;
        }
        if let Some(c) = confidence {
            match method.as_deref() {
                Some("search") => conf_search[bucket(c)] += 1,
                Some("review") => conf_review[bucket(c)] += 1,
                _ => {}
            }
        }
    }
    Ok(json!({
        "totalMedia": total,
        "matched": matched,
        "notFound": not_found,
        "byMethod": {"oshash": by_method[0], "search": by_method[1], "review": by_method[2], "manual": by_method[3]},
        "confidence": {"search": conf_search, "review": conf_review},
        "lastCheckedAt": last,
    }))
}

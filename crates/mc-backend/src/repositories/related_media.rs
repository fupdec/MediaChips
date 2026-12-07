//! `relatedMedia` table repository — a faithful port of
//! `api/db/repositories/relatedMedia.ts`.
//!
//! A manual relation between two media items, stored one row per pair with
//! `mediaIdA < mediaIdB`. `relateGroup` links every pair among the given ids
//! (a clique) and absorbs each id's existing related group (one hop pulls in
//! the whole component, since groups are stored as complete cliques).

use rusqlite::Connection;

use crate::timestamps::now_iso;

/// Normalize so a < b — one row per pair regardless of input order.
fn normalize_pair(a: i64, b: i64) -> (i64, i64) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

/// Dedupe preserving first-occurrence order (JS `[...new Set(x)]`).
fn dedupe_ordered(ids: &[i64]) -> Vec<i64> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for &id in ids {
        if seen.insert(id) {
            out.push(id);
        }
    }
    out
}

/// `relateGroup`: form the clique over the seeds plus their existing related
/// group, inserting every normalized pair (ON CONFLICT DO NOTHING). Inserts in
/// the same order the Node implementation does, so rows get rowids in the same
/// order.
pub fn relate_group(conn: &Connection, media_ids: &[i64]) -> rusqlite::Result<()> {
    let seed_ids = dedupe_ordered(media_ids);
    if seed_ids.len() < 2 {
        return Ok(());
    }

    // group = seeds, then ids pulled from existing links touching any seed.
    let mut group: Vec<i64> = seed_ids.clone();
    let mut in_group: std::collections::HashSet<i64> = group.iter().copied().collect();

    // Anonymous `?` placeholders, like drizzle's inArray; the seeds are bound
    // once per IN clause (twice total), matching Node.
    let ph = vec!["?"; seed_ids.len()].join(", ");
    let sql = format!(
        "SELECT mediaIdA, mediaIdB FROM relatedMedia WHERE mediaIdA IN ({ph}) OR mediaIdB IN ({ph})"
    );
    let mut params: Vec<i64> = seed_ids.clone();
    params.extend_from_slice(&seed_ids);
    let mut stmt = conn.prepare(&sql)?;
    let links: Vec<(i64, i64)> = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    for (a, b) in links {
        for id in [a, b] {
            if in_group.insert(id) {
                group.push(id);
            }
        }
    }

    // All pairs (i < j), normalized, in nested-loop order.
    let created_at = now_iso(conn)?;
    let mut rows: Vec<(i64, i64)> = Vec::new();
    for i in 0..group.len() {
        for j in (i + 1)..group.len() {
            rows.push(normalize_pair(group[i], group[j]));
        }
    }
    if rows.is_empty() {
        return Ok(());
    }

    // Multi-row INSERT ... ON CONFLICT DO NOTHING, rows in order.
    let tuples: Vec<String> = (0..rows.len()).map(|_| "(?, ?, ?)".to_string()).collect();
    let insert_sql = format!(
        "INSERT INTO relatedMedia (mediaIdA, mediaIdB, createdAt) VALUES {} ON CONFLICT DO NOTHING",
        tuples.join(", ")
    );
    let mut bind: Vec<rusqlite::types::Value> = Vec::with_capacity(rows.len() * 3);
    for (a, b) in &rows {
        bind.push(rusqlite::types::Value::Integer(*a));
        bind.push(rusqlite::types::Value::Integer(*b));
        bind.push(rusqlite::types::Value::Text(created_at.clone()));
    }
    conn.execute(&insert_sql, rusqlite::params_from_iter(bind.iter()))?;
    Ok(())
}

/// `unrelate`: delete the normalized pair.
pub fn unrelate(conn: &Connection, a: i64, b: i64) -> rusqlite::Result<()> {
    let (a, b) = normalize_pair(a, b);
    conn.execute(
        "DELETE FROM relatedMedia WHERE mediaIdA = ?1 AND mediaIdB = ?2",
        [a, b],
    )?;
    Ok(())
}

/// `findRelatedMediaIds`: all media ids related to `media_id`, in the query's
/// natural row order (no ORDER BY, matching Node).
pub fn find_related_media_ids(conn: &Connection, media_id: i64) -> rusqlite::Result<Vec<i64>> {
    let sql =
        "SELECT mediaIdA, mediaIdB FROM relatedMedia WHERE mediaIdA = ?1 OR mediaIdB = ?1";
    let mut stmt = conn.prepare(sql)?;
    let out: Vec<i64> = stmt
        .query_map([media_id], |r| {
            let a: i64 = r.get(0)?;
            let b: i64 = r.get(1)?;
            Ok(if a == media_id { b } else { a })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(out)
}

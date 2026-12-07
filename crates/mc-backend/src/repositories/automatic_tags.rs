//! `automaticTagAssignments` — mirrors `api/db/repositories/automaticTags.ts`.

use rusqlite::{params, Transaction};

/// Retain old identities for Undo, while ensuring merged predictions never become examples.
pub fn copy_automatic_tag_evidence(
    tx: &Transaction,
    field: &str,
    source_ids: &[i64],
    survivor_id: i64,
) -> rusqlite::Result<()> {
    if source_ids.is_empty() {
        return Ok(());
    }
    let column = match field {
        "mediaId" | "tagId" => field,
        _ => return Ok(()),
    };
    let placeholders = (0..source_ids.len())
        .map(|_| "?")
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "SELECT mediaId, tagId, metaId, neighborIds, createdAt FROM automaticTagAssignments \
         WHERE {column} IN ({placeholders})"
    );
    let mut stmt = tx.prepare(&sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(source_ids.iter()), |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
        ))
    })?;
    for row in rows {
        let (mut media_id, mut tag_id, meta_id, neighbor_ids, created_at) = row?;
        match column {
            "mediaId" => media_id = survivor_id,
            "tagId" => tag_id = survivor_id,
            _ => {}
        }
        let _ = tx.execute(
            "INSERT INTO automaticTagAssignments (mediaId, tagId, metaId, neighborIds, createdAt) \
             VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT DO NOTHING",
            params![media_id, tag_id, meta_id, neighbor_ids, created_at],
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    #[test]
    fn copy_retains_provenance_across_media_and_tag_merges() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE automaticTagAssignments (
                mediaId INTEGER NOT NULL,
                tagId INTEGER NOT NULL,
                metaId INTEGER NOT NULL,
                neighborIds TEXT NOT NULL,
                createdAt TEXT NOT NULL,
                PRIMARY KEY (mediaId, tagId, metaId)
            );
            INSERT INTO automaticTagAssignments VALUES
              (1, 10, 5, '[3,4,5]', 'now'),
              (2, 10, 5, '[6,7,8]', 'now');",
        )
        .unwrap();
        let tx = conn.unchecked_transaction().unwrap();
        copy_automatic_tag_evidence(&tx, "mediaId", &[1, 2], 3).unwrap();
        copy_automatic_tag_evidence(&tx, "tagId", &[10], 11).unwrap();
        tx.commit().unwrap();
        let mut stmt = conn
            .prepare("SELECT mediaId, tagId FROM automaticTagAssignments ORDER BY mediaId, tagId")
            .unwrap();
        let rows: Vec<(i64, i64)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(
            rows,
            vec![(1, 10), (1, 11), (2, 10), (2, 11), (3, 10), (3, 11)]
        );
    }
}
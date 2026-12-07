//! Cap the change-history journal and expose its size for Settings.
//!
//! Port of `api/db/changeHistoryRetention.ts`. Bulk edits write one journal row
//! per item and field, so large libraries would grow the history without bound.
//! Trim the oldest whole operations in the background above [`HISTORY_MAX_ROWS`]
//! (always keeping the newest operation), and support Clear history.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use rusqlite::Connection;
use serde_json::{json, Value};

/// Size budget for the change history journal (~100 MB at ~190 bytes/row).
pub const HISTORY_MAX_ROWS: i64 = 500_000;
/// Measured size of one journal row including both indexes.
pub const HISTORY_ROW_BYTES: i64 = 190;
/// Prune below the budget so the next few operations do not trigger another pass right away.
pub const HISTORY_PRUNE_TARGET: f64 = 0.9;
const PRUNE_BATCH: i64 = 20_000;
const PRUNE_DELAY: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryPlan {
    pub cutoff_id: i64,
    pub keep_operation_id: String,
}

/// Id span last found to hold nothing removable (keyed by db path).
fn settled_spans() -> &'static Mutex<HashMap<String, String>> {
    static S: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

fn journaled_paths() -> &'static Mutex<HashSet<String>> {
    static S: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashSet::new()))
}

fn prune_state() -> &'static Mutex<PruneState> {
    static S: OnceLock<Mutex<PruneState>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(PruneState { scheduled: false, pruning: false }))
}

struct PruneState {
    scheduled: bool,
    pruning: bool,
}

/// Register a library path whose journal should be trimmed in the background.
pub fn register_journaled_path(db_path: &str) {
    if db_path.is_empty() {
        return;
    }
    journaled_paths()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(db_path.to_string());
    schedule_history_prune();
}

/// Throttled, not debounced: a steady stream of requests must not postpone trimming forever.
pub fn schedule_history_prune() {
    let empty = journaled_paths()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_empty();
    if empty {
        return;
    }
    {
        let mut state = prune_state().lock().unwrap_or_else(|e| e.into_inner());
        if state.scheduled {
            return;
        }
        state.scheduled = true;
    }
    std::thread::spawn(|| {
        std::thread::sleep(PRUNE_DELAY);
        {
            let mut state = prune_state().lock().unwrap_or_else(|e| e.into_inner());
            state.scheduled = false;
        }
        prune_journaled_paths();
    });
}

fn prune_journaled_paths() {
    {
        let mut state = prune_state().lock().unwrap_or_else(|e| e.into_inner());
        if state.pruning {
            return;
        }
        state.pruning = true;
    }
    let paths: Vec<String> = journaled_paths()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .cloned()
        .collect();
    for path in paths {
        match crate::db::open_rw(&path) {
            Ok(conn) => match prune_change_history(&conn, &path, HISTORY_MAX_ROWS, PRUNE_BATCH) {
                Ok(removed) if removed > 0 => {
                    eprintln!("[history] Trimmed {removed} old change history rows");
                }
                Ok(_) => {}
                Err(e) => eprintln!("[history] Could not trim change history: {e}"),
            },
            Err(_) => {
                journaled_paths()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&path);
            }
        }
    }
    prune_state().lock().unwrap_or_else(|e| e.into_inner()).pruning = false;
}

/// Picks the oldest whole operations that push the journal over `max_rows`.
pub fn plan_history_prune(
    conn: &Connection,
    db_key: &str,
    max_rows: i64,
    target: f64,
) -> rusqlite::Result<Option<HistoryPlan>> {
    let (lo, hi): (Option<i64>, Option<i64>) = conn.query_row(
        "SELECT MIN(id) AS lo, MAX(id) AS hi FROM changeHistory",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let (Some(lo), Some(hi)) = (lo, hi) else {
        return Ok(None);
    };
    if hi - lo + 1 <= max_rows {
        return Ok(None);
    }
    let span = format!("{lo}:{hi}:{max_rows}");
    if settled_spans()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(db_key)
        == Some(&span)
    {
        return Ok(None);
    }
    let settle = || {
        settled_spans()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(db_key.to_string(), span.clone());
        Ok(None)
    };

    let count: i64 = conn.query_row("SELECT COUNT(*) AS count FROM changeHistory", [], |r| r.get(0))?;
    if count <= max_rows {
        return settle();
    }

    let keep = ((max_rows as f64) * target).floor().max(0.0) as i64;
    let newest_op: String = conn.query_row(
        "SELECT operationId FROM changeHistory WHERE id=?1",
        [hi],
        |r| r.get(0),
    )?;
    let overflow: Option<(i64, String)> = conn
        .query_row(
            "SELECT id, operationId FROM changeHistory ORDER BY id DESC LIMIT 1 OFFSET ?1",
            [keep],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((mut cutoff_id, overflow_op)) = overflow else {
        return settle();
    };

    if overflow_op != newest_op {
        cutoff_id = conn.query_row(
            "SELECT MAX(id) AS id FROM changeHistory WHERE operationId=?1",
            [&overflow_op],
            |r| r.get(0),
        )?;
    }
    let removable: bool = conn
        .query_row(
            "SELECT 1 FROM changeHistory WHERE id <= ?1 AND operationId != ?2 LIMIT 1",
            rusqlite::params![cutoff_id, newest_op],
            |_| Ok(true),
        )
        .optional()?
        .unwrap_or(false);
    if !removable {
        return settle();
    }
    Ok(Some(HistoryPlan {
        cutoff_id,
        keep_operation_id: newest_op,
    }))
}

/// Deletes one bounded batch of the plan (the newest operation is skipped).
pub fn prune_history_batch(conn: &Connection, plan: &HistoryPlan, batch: i64) -> rusqlite::Result<usize> {
    conn.execute(
        "DELETE FROM changeHistory WHERE id IN (
    SELECT id FROM changeHistory WHERE id <= ?1 AND operationId != ?2 ORDER BY id LIMIT ?3
  )",
        rusqlite::params![plan.cutoff_id, plan.keep_operation_id, batch],
    )
}

/// Trims the journal to its budget in small batches.
pub fn prune_change_history(
    conn: &Connection,
    db_key: &str,
    max_rows: i64,
    batch: i64,
) -> rusqlite::Result<usize> {
    let Some(plan) = plan_history_prune(conn, db_key, max_rows, HISTORY_PRUNE_TARGET)? else {
        return Ok(0);
    };
    let mut removed = 0usize;
    loop {
        let changes = prune_history_batch(conn, &plan, batch)?;
        removed += changes;
        if changes == 0 {
            break;
        }
        // Yield the CPU between batches on a large backlog.
        std::thread::yield_now();
    }
    Ok(removed)
}

/// Journal size for Settings. Bytes are estimated.
pub fn history_storage(conn: &Connection) -> rusqlite::Result<Value> {
    let count: i64 = conn.query_row("SELECT COUNT(*) AS count FROM changeHistory", [], |r| r.get(0))?;
    Ok(json!({
        "rows": count,
        "bytes": count * HISTORY_ROW_BYTES,
        "maxRows": HISTORY_MAX_ROWS,
    }))
}

/// Removes the whole journal on request, in batches. Only rows that existed when
/// the request came are removed; changes recorded while it runs stay.
pub fn clear_change_history(conn: &Connection, batch: i64) -> rusqlite::Result<usize> {
    let hi: Option<i64> = conn.query_row("SELECT MAX(id) AS hi FROM changeHistory", [], |r| r.get(0))?;
    let Some(hi) = hi else {
        return Ok(0);
    };
    let mut removed = 0usize;
    loop {
        let changes = conn.execute(
            "DELETE FROM changeHistory WHERE id IN (
    SELECT id FROM changeHistory WHERE id <= ?1 ORDER BY id LIMIT ?2
  )",
            rusqlite::params![hi, batch],
        )?;
        removed += changes;
        if changes == 0 {
            break;
        }
        std::thread::yield_now();
    }
    Ok(removed)
}

trait OptionalExt<T> {
    fn optional(self) -> rusqlite::Result<Option<T>>;
}

impl<T> OptionalExt<T> for rusqlite::Result<T> {
    fn optional(self) -> rusqlite::Result<Option<T>> {
        match self {
            Ok(v) => Ok(Some(v)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::change_history::HISTORY_TABLE_SQL;

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(HISTORY_TABLE_SQL).unwrap();
        conn.execute_batch(
            "CREATE INDEX change_history_operation_idx ON changeHistory(operationId, id)",
        )
        .unwrap();
        conn
    }

    fn insert(conn: &Connection, operation_id: &str, rows: i64) {
        let mut stmt = conn
            .prepare(
                "INSERT INTO changeHistory
      (operationId, source, occurredAt, entityType, entityId, field, beforeValue, afterValue)
      VALUES (?1, 'test', '2026', 'media', ?2, 'rating', '1', '2')",
            )
            .unwrap();
        for i in 1..=rows {
            stmt.execute(rusqlite::params![operation_id, i]).unwrap();
        }
    }

    fn counts(conn: &Connection) -> HashMap<String, i64> {
        let mut stmt = conn
            .prepare(
                "SELECT operationId, COUNT(*) AS n FROM changeHistory GROUP BY operationId ORDER BY operationId",
            )
            .unwrap();
        stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
            .unwrap()
            .map(|r| r.unwrap())
            .collect()
    }

    fn prune(conn: &Connection, max_rows: i64, batch: i64) -> usize {
        prune_change_history(conn, ":memory:", max_rows, batch).unwrap()
    }

    #[test]
    fn leaves_journal_within_budget_alone() {
        let conn = setup();
        insert(&conn, "a", 50);
        insert(&conn, "b", 50);
        assert!(plan_history_prune(&conn, ":memory:", 100, HISTORY_PRUNE_TARGET)
            .unwrap()
            .is_none());
        assert_eq!(prune(&conn, 100, 1000), 0);
        assert_eq!(counts(&conn).get("a"), Some(&50));
        assert_eq!(counts(&conn).get("b"), Some(&50));
    }

    #[test]
    fn drops_oldest_whole_operations() {
        let conn = setup();
        insert(&conn, "a", 40);
        insert(&conn, "b", 40);
        insert(&conn, "c", 40);
        insert(&conn, "d", 40);
        assert_eq!(prune(&conn, 100, 7), 80);
        assert_eq!(counts(&conn).get("c"), Some(&40));
        assert_eq!(counts(&conn).get("d"), Some(&40));
        assert!(!counts(&conn).contains_key("a"));
        assert!(!counts(&conn).contains_key("b"));
    }

    #[test]
    fn keeps_newest_operation_even_when_huge() {
        let conn = setup();
        insert(&conn, "old", 30);
        insert(&conn, "huge", 300);
        assert_eq!(prune(&conn, 100, 1000), 30);
        assert_eq!(counts(&conn).get("huge"), Some(&300));
        assert!(plan_history_prune(&conn, ":memory:", 100, HISTORY_PRUNE_TARGET)
            .unwrap()
            .is_none());
    }

    #[test]
    fn does_not_touch_newest_operation_rows() {
        let conn = setup();
        insert(&conn, "old", 60);
        insert(&conn, "newest", 5);
        insert(&conn, "older-tail", 60);
        insert(&conn, "newest", 5);
        assert_eq!(prune(&conn, 50, 1000), 120);
        assert_eq!(counts(&conn).get("newest"), Some(&10));
        assert_eq!(counts(&conn).len(), 1);
    }

    #[test]
    fn reports_journal_size() {
        let conn = setup();
        assert_eq!(
            history_storage(&conn).unwrap(),
            json!({"rows": 0, "bytes": 0, "maxRows": HISTORY_MAX_ROWS})
        );
        insert(&conn, "a", 25);
        assert_eq!(
            history_storage(&conn).unwrap(),
            json!({"rows": 25, "bytes": 25 * HISTORY_ROW_BYTES, "maxRows": HISTORY_MAX_ROWS})
        );
    }

    #[test]
    fn clears_in_batches_keeping_concurrent_writes() {
        let conn = setup();
        insert(&conn, "a", 25);
        insert(&conn, "b", 25);
        // Simulate clear with a mid-clear insert by clearing to a frozen hi, then inserting.
        let hi: i64 = conn
            .query_row("SELECT MAX(id) FROM changeHistory", [], |r| r.get(0))
            .unwrap();
        let mut removed = 0;
        let mut first = true;
        loop {
            let changes = conn
                .execute(
                    "DELETE FROM changeHistory WHERE id IN (
    SELECT id FROM changeHistory WHERE id <= ?1 ORDER BY id LIMIT ?2
  )",
                    rusqlite::params![hi, 10i64],
                )
                .unwrap();
            removed += changes;
            if first {
                insert(&conn, "during", 3);
                first = false;
            }
            if changes == 0 {
                break;
            }
        }
        assert_eq!(removed, 50);
        assert_eq!(counts(&conn).get("during"), Some(&3));
        assert_eq!(clear_change_history(&conn, PRUNE_BATCH).unwrap(), 3);
        assert_eq!(clear_change_history(&conn, PRUNE_BATCH).unwrap(), 0);
    }
}

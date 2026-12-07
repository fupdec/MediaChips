//! Shared entity-trash service — a faithful port of the pure-SQL parts of
//! `api/services/entityTrash.ts` and `shared/entityTrash.ts`, for the Playlist,
//! SavedFilter, and Mark trash lifecycle (soft-delete / restore / list / count /
//! expiry / hard-delete cascade).
//!
//! The Playlist and SavedFilter helpers are ported in full. The pure-DB Mark
//! helpers (`listTrashMarks` / `countTrashMarks` / `restoreTrashMarks`) and the
//! pure-DB Tag helpers (`listTrashTags` / `countTrashTags` / `restoreTrashTags`)
//! are ported here too, as is the Tag *soft-delete* path (`softDeleteTag`, with
//! its trash-name mangling via the `shared/entityTrash` helpers; the
//! `convertMetaMarksToBookmarksByTagId` cascade is driven from the controller).
//! The Mark and Tag *purge* selection helpers (`getTrashed*ForPurge`,
//! `listExpired*Ids`) are ported here; the hard-delete and its controller-side
//! cascade live in the respective controllers, and the filesystem asset cleanup
//! those purges also perform is deferred (this sidecar touches no disk).
//! `mapTrashRow`, `clampLimit`, `inTrashSql`, and `isPastTrashRetention` are
//! reproduced here.

use rusqlite::types::Value as SqlValue;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Map, Value};

use crate::timestamps::now_iso;

/// `shared/entityTrash.ts` ENTITY_TRASH_RETENTION_DAYS.
pub const ENTITY_TRASH_RETENTION_DAYS: i64 = 30;

/// `inTrashSql(alias)` — the "row is in trash" predicate for `table`.
fn in_trash(table: &str) -> String {
    format!("({table}.deletedAt IS NOT NULL AND {table}.deletedAt != '')")
}

/// `clampLimit(limit) = min(max(Number(limit) || 200, 1), 500)`. `limit` is the
/// already-`Number()`-coerced request value; JS `|| 200` turns 0/NaN into 200.
fn clamp_limit(limit: f64) -> i64 {
    let base = if limit == 0.0 || limit.is_nan() { 200.0 } else { limit };
    base.max(1.0).min(500.0) as i64
}

// --- date / retention -----------------------------------------------------

/// Days since 1970-01-01 for a proleptic-Gregorian date (Howard Hinnant's
/// algorithm) — matches the civil math used elsewhere in the crate.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as i64; // [0, 399]
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1; // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // [0, 146096]
    era * 146097 + doe - 719468
}

/// Parse a `nowIso()`-shaped UTC timestamp (`YYYY-MM-DDTHH:MM:SS(.sss)?Z`) to
/// epoch milliseconds. `Date.parse` agrees with this for that canonical ISO
/// form (the only form trash `deletedAt` ever holds). Returns `None` on a shape
/// it cannot read, mirroring `Date.parse` -> `NaN`.
pub(crate) fn iso_to_epoch_ms(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    // YYYY-MM-DDT HH:MM:SS
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || (b[10] != b'T' && b[10] != b' ') {
        return None;
    }
    let num = |a: usize, z: usize| -> Option<i64> { s.get(a..z)?.parse::<i64>().ok() };
    let year = num(0, 4)?;
    let month = num(5, 7)?;
    let day = num(8, 10)?;
    let hour = num(11, 13)?;
    let min = num(14, 16)?;
    let sec = num(17, 19)?;
    if b[13] != b':' || b[16] != b':' {
        return None;
    }
    let mut millis = 0i64;
    if b.len() > 19 && b[19] == b'.' {
        // up to 3 fractional digits
        let frac: String = s[20..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .take(3)
            .collect();
        if !frac.is_empty() {
            let padded = format!("{:0<3}", frac);
            millis = padded.parse::<i64>().ok()?;
        }
    }
    let days = days_from_civil(year, month, day);
    Some(
        (days * 86_400_000
            + hour * 3_600_000
            + min * 60_000
            + sec * 1000
            + millis) as f64,
    )
}

/// Current epoch milliseconds from SQLite's clock — the `Date.now()` analogue
/// used for the retention comparison. `2440587.5` is the Julian Day of the Unix
/// epoch.
pub(crate) fn now_epoch_ms(conn: &Connection) -> rusqlite::Result<f64> {
    conn.query_row(
        "SELECT (julianday('now') - 2440587.5) * 86400000.0",
        [],
        |r| r.get::<_, f64>(0),
    )
}

/// `isPastTrashRetention(deletedAt, nowMs, retentionDays)`.
pub(crate) fn is_past_trash_retention(deleted_at: &str, now_ms: f64, retention_days: i64) -> bool {
    if deleted_at.is_empty() {
        return false;
    }
    let deleted_ms = match iso_to_epoch_ms(deleted_at) {
        Some(m) => m,
        None => return false,
    };
    let max_age_ms = (retention_days.max(1) as f64) * 24.0 * 60.0 * 60.0 * 1000.0;
    now_ms - deleted_ms >= max_age_ms
}

// --- trash row mapping -----------------------------------------------------

/// `mapTrashRow(kind, row)` for a `(id, name, deletedAt, metaId, mediaId)`
/// select (in that column order). Preserves the `{kind,id,name,deletedAt,
/// metaId,mediaId}` key order.
fn map_trash_row(kind: &str, row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let id: i64 = row.get(0)?;
    let name: Option<String> = row.get(1)?;
    let deleted_at: Option<String> = row.get(2)?;
    let meta_id: Option<i64> = row.get(3)?;
    let media_id: Option<i64> = row.get(4)?;
    let mut obj = Map::new();
    obj.insert("kind".into(), Value::String(kind.to_string()));
    obj.insert("id".into(), Value::from(id));
    obj.insert(
        "name".into(),
        name.map(Value::String).unwrap_or(Value::Null),
    );
    obj.insert(
        "deletedAt".into(),
        Value::String(deleted_at.unwrap_or_default()),
    );
    obj.insert("metaId".into(), meta_id.map(Value::from).unwrap_or(Value::Null));
    obj.insert(
        "mediaId".into(),
        media_id.map(Value::from).unwrap_or(Value::Null),
    );
    Ok(Value::Object(obj))
}

fn list_trash_table(
    conn: &Connection,
    kind: &str,
    table: &str,
    select_sql: &str,
    limit: f64,
) -> rusqlite::Result<Vec<Value>> {
    let sql = format!(
        "SELECT {select_sql} FROM {table} WHERE {} ORDER BY deletedAt DESC LIMIT ?",
        in_trash(table)
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map([clamp_limit(limit)], |r| map_trash_row(kind, r))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn count_trash_table(conn: &Connection, table: &str) -> rusqlite::Result<i64> {
    let sql = format!(
        "SELECT COUNT(*) AS count FROM {table} WHERE {}",
        in_trash(table)
    );
    conn.query_row(&sql, [], |r| r.get::<_, i64>(0))
}

fn list_expired_ids(
    conn: &Connection,
    table: &str,
    now_ms: f64,
    retention_days: i64,
) -> rusqlite::Result<Vec<i64>> {
    let sql = format!(
        "SELECT id, deletedAt FROM {table} WHERE {}",
        in_trash(table)
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map([], |r| {
            let id: i64 = r.get(0)?;
            let deleted_at: Option<String> = r.get(1)?;
            Ok((id, deleted_at.unwrap_or_default()))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .filter(|(_, deleted_at)| is_past_trash_retention(deleted_at, now_ms, retention_days))
        .map(|(id, _)| id)
        .filter(|id| *id > 0)
        .collect())
}

/// `getTrashed<X>ForPurge(db, ids)` reduced to the ids that exist and are still
/// in trash, in SQLite result order (what the controller iterates to build
/// `deletedIds`). Empty input -> empty, matching the Node early return.
fn get_trashed_for_purge(
    conn: &Connection,
    table: &str,
    ids: &[i64],
) -> rusqlite::Result<Vec<i64>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let placeholders = ids.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
    let sql = format!(
        "SELECT id FROM {table} WHERE id IN ({placeholders}) AND {}",
        in_trash(table)
    );
    let params: Vec<SqlValue> = ids.iter().map(|id| SqlValue::Integer(*id)).collect();
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), |r| {
            r.get::<_, i64>(0)
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

// --- soft delete -----------------------------------------------------------

/// `softDeletePlaylist(db, id)`. `id` is already the finite-positive integer id
/// (`None` reproduces the `Number.isFinite(id) && id > 0` guard failing: a
/// no-op returning false).
pub fn soft_delete_playlist(conn: &Connection, id: Option<i64>) -> rusqlite::Result<bool> {
    soft_delete_row(conn, "playlists", id)
}

/// `softDeleteSavedFilter(db, id)`.
pub fn soft_delete_saved_filter(conn: &Connection, id: Option<i64>) -> rusqlite::Result<bool> {
    soft_delete_row(conn, "savedFilters", id)
}

/// `softDeleteMark(db, markId)` — unlike the playlist / saved-filter soft delete,
/// a mark carries no `updatedAt`, so it stamps `deletedAt` only
/// (`UPDATE marks SET deletedAt = ? WHERE id = ?`) and cannot reuse
/// `soft_delete_row`. `id` is the finite-positive integer guard reproduced from
/// `Number.isFinite(id) && id > 0`: `None` (a NaN / non-integer / non-positive
/// `Number(markId)`) is a no-op returning false, as is a missing row; an
/// already-trashed row returns true without rewriting.
pub fn soft_delete_mark(conn: &Connection, id: Option<i64>) -> rusqlite::Result<bool> {
    let id = match id {
        Some(n) if n > 0 => n,
        _ => return Ok(false),
    };
    let existing: Option<Option<String>> = conn
        .query_row("SELECT deletedAt FROM marks WHERE id = ? LIMIT 1", [id], |r| {
            r.get::<_, Option<String>>(0)
        })
        .optional()?;
    let deleted_at = match existing {
        None => return Ok(false),
        Some(d) => d,
    };
    if deleted_at.as_deref().map(|s| !s.is_empty()).unwrap_or(false) {
        return Ok(true);
    }
    let ts = now_iso(conn)?;
    conn.execute(
        "UPDATE marks SET deletedAt = ? WHERE id = ?",
        rusqlite::params![ts, id],
    )?;
    Ok(true)
}

fn soft_delete_row(conn: &Connection, table: &str, id: Option<i64>) -> rusqlite::Result<bool> {
    let id = match id {
        Some(n) if n > 0 => n,
        _ => return Ok(false),
    };
    let sql = format!("SELECT deletedAt FROM {table} WHERE id = ? LIMIT 1");
    let existing: Option<Option<String>> = conn
        .query_row(&sql, [id], |r| r.get::<_, Option<String>>(0))
        .optional()?;
    let deleted_at = match existing {
        None => return Ok(false),
        Some(d) => d,
    };
    // `if (row.deletedAt) return true` — a non-empty string means already trashed.
    if deleted_at.as_deref().map(|s| !s.is_empty()).unwrap_or(false) {
        return Ok(true);
    }
    let ts = now_iso(conn)?;
    let upd = format!("UPDATE {table} SET deletedAt = ?, updatedAt = ? WHERE id = ?");
    conn.execute(&upd, rusqlite::params![ts, ts, id])?;
    Ok(true)
}

// --- tag soft-delete (trash rename) ----------------------------------------

/// `shared/entityTrash.ts` TRASH_TAG_NAME_PREFIX.
const TRASH_TAG_NAME_PREFIX: &str = "__mediachips_trash__/";

/// `isTrashTagName(name) = String(name||'').startsWith(PREFIX)`.
fn is_trash_tag_name(name: &str) -> bool {
    name.starts_with(TRASH_TAG_NAME_PREFIX)
}

/// `buildTrashTagName(tagId, originalName)`:
/// `const safe = String(originalName || 'tag').replace(/[\\/]/g,'_').trim() || 'tag';`
/// `return `${PREFIX}${Number(tagId)}/${safe}`;`. Order matters: slash-replace,
/// then trim, then the `|| 'tag'` fallback.
fn build_trash_tag_name(tag_id: i64, original_name: &str) -> String {
    let base = if original_name.is_empty() {
        "tag".to_string()
    } else {
        original_name.to_string()
    };
    let replaced: String = base
        .chars()
        .map(|c| if c == '\\' || c == '/' { '_' } else { c })
        .collect();
    let trimmed = replaced.trim();
    let safe = if trimmed.is_empty() { "tag" } else { trimmed };
    format!("{TRASH_TAG_NAME_PREFIX}{tag_id}/{safe}")
}

/// `softDeleteTag(db, tagId)` — move a tag to trash by renaming it under the
/// trash prefix, stamping `deletedAt`, and detaching its children
/// (`parentTagId = NULL`, with no `updatedAt` bump on the children). Idempotent:
/// a row that is already deleted AND already carries a trash name returns `true`
/// without rewriting. `id` is the finite-positive integer guard reproduced from
/// `Number.isFinite(id) && id > 0`.
pub fn soft_delete_tag(conn: &Connection, id: i64) -> rusqlite::Result<bool> {
    if id <= 0 {
        return Ok(false);
    }
    let row: Option<(Option<String>, Option<String>, Option<String>)> = conn
        .query_row(
            "SELECT name, deletedAt, trashOriginalName FROM tags WHERE id = ? LIMIT 1",
            [id],
            |r| {
                Ok((
                    r.get::<_, Option<String>>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            },
        )
        .optional()?;
    let (name, deleted_at, trash_original) = match row {
        Some(t) => t,
        None => return Ok(false),
    };
    // `currentName = String(row.name || '')`.
    let current_name = name.unwrap_or_default();
    // `originalName = String(row.trashOriginalName || currentName || '')`.
    let original_name = {
        let t = trash_original.unwrap_or_default();
        if !t.is_empty() {
            t
        } else {
            current_name.clone()
        }
    };
    // `row.deletedAt` is truthy only for a non-empty string.
    let has_deleted = deleted_at.as_deref().map(|s| !s.is_empty()).unwrap_or(false);
    // `if (row.deletedAt && isTrashTagName(currentName)) return true`.
    if has_deleted && is_trash_tag_name(&current_name) {
        return Ok(true);
    }
    let trash_name = build_trash_tag_name(id, &original_name);
    // `deletedAt = row.deletedAt ? String(row.deletedAt) : nowIso()`.
    let deleted_val = if has_deleted {
        deleted_at.unwrap()
    } else {
        now_iso(conn)?
    };
    // Detach children (no updatedAt bump — matches the Node UPDATE).
    conn.execute(
        "UPDATE tags SET parentTagId = NULL WHERE parentTagId = ?",
        [id],
    )?;
    // `trashOriginalName = originalName || null`.
    let trash_orig: Option<String> = if original_name.is_empty() {
        None
    } else {
        Some(original_name)
    };
    conn.execute(
        "UPDATE tags SET deletedAt = ?, trashOriginalName = ?, name = ?, updatedAt = ? WHERE id = ?",
        rusqlite::params![deleted_val, trash_orig, trash_name, deleted_val, id],
    )?;
    Ok(true)
}

// --- restore ---------------------------------------------------------------

/// `restoreTrashPlaylists(db, ids)` -> restored ids (those that were in trash),
/// iterating `ids` in order.
pub fn restore_trash_playlists(conn: &Connection, ids: &[i64]) -> rusqlite::Result<Vec<i64>> {
    restore_trash_rows(conn, "playlists", ids)
}

/// `restoreTrashSavedFilters(db, ids)`.
pub fn restore_trash_saved_filters(conn: &Connection, ids: &[i64]) -> rusqlite::Result<Vec<i64>> {
    restore_trash_rows(conn, "savedFilters", ids)
}

/// `restoreTrashMarks(db, ids)` — unlike the playlist / saved-filter restore,
/// the mark restore clears `deletedAt` only and does NOT bump `updatedAt`
/// (`UPDATE marks SET deletedAt = NULL WHERE id = ?`), so it cannot reuse
/// `restore_trash_rows`. Iterates `ids` in order, restoring a row only if it is
/// currently in trash (Node's `if (!row?.deletedAt) continue` — a missing row,
/// NULL, or '' is falsy). `ids` are already the finite-positive integer ids.
pub fn restore_trash_marks(conn: &Connection, ids: &[i64]) -> rusqlite::Result<Vec<i64>> {
    let mut restored = Vec::new();
    for &id in ids {
        if id <= 0 {
            continue;
        }
        let deleted_at: Option<Option<String>> = conn
            .query_row(
                "SELECT deletedAt FROM marks WHERE id = ? LIMIT 1",
                [id],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?;
        let in_trash = matches!(deleted_at, Some(Some(ref s)) if !s.is_empty());
        if !in_trash {
            continue;
        }
        conn.execute("UPDATE marks SET deletedAt = NULL WHERE id = ?", [id])?;
        restored.push(id);
    }
    Ok(restored)
}

/// `restoreTrashTags(db, ids)` — the tag restore is bespoke: it only restores a
/// trashed tag when `trashOriginalName` is a non-blank string, skips the restore
/// when a *live* tag already holds that name (case/space-insensitive), and on
/// success writes `name = trashOriginalName`, clears `deletedAt` and
/// `trashOriginalName`, and bumps `updatedAt`. Iterates `ids` in order; `ids` are
/// already the finite-positive integer ids.
pub fn restore_trash_tags(conn: &Connection, ids: &[i64]) -> rusqlite::Result<Vec<i64>> {
    let mut restored = Vec::new();
    for &id in ids {
        if id <= 0 {
            continue;
        }
        // row = SELECT id, deletedAt, trashOriginalName, name ... (name unused)
        let row: Option<(Option<String>, Option<String>)> = conn
            .query_row(
                "SELECT deletedAt, trashOriginalName FROM tags WHERE id = ? LIMIT 1",
                [id],
                |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?)),
            )
            .optional()?;
        // `if (!row?.deletedAt) continue` — missing row / NULL / '' are all falsy.
        let (deleted_at, trash_original) = match row {
            Some(t) => t,
            None => continue,
        };
        let in_trash = deleted_at.as_deref().map(|s| !s.is_empty()).unwrap_or(false);
        if !in_trash {
            continue;
        }
        // originalName = String(row.trashOriginalName || '').trim(); skip if blank.
        let original_name = trash_original.unwrap_or_default().trim().to_string();
        if original_name.is_empty() {
            continue;
        }
        // conflict: a *live* tag (other than this one) with the same name, matched
        // case- and whitespace-insensitively (SQLite lower()/trim()).
        let conflict: Option<i64> = conn
            .query_row(
                "SELECT id FROM tags \
                 WHERE lower(trim(name)) = lower(trim(?1)) \
                   AND id != ?2 \
                   AND (deletedAt IS NULL OR deletedAt = '') \
                 LIMIT 1",
                rusqlite::params![original_name, id],
                |r| r.get::<_, i64>(0),
            )
            .optional()?;
        if conflict.is_some() {
            continue;
        }
        let updated_at = now_iso(conn)?;
        conn.execute(
            "UPDATE tags \
             SET name = ?1, deletedAt = NULL, trashOriginalName = NULL, updatedAt = ?2 \
             WHERE id = ?3",
            rusqlite::params![original_name, updated_at, id],
        )?;
        restored.push(id);
    }
    Ok(restored)
}

fn restore_trash_rows(conn: &Connection, table: &str, ids: &[i64]) -> rusqlite::Result<Vec<i64>> {
    let updated_at = now_iso(conn)?;
    let sel = format!("SELECT deletedAt FROM {table} WHERE id = ? LIMIT 1");
    let upd = format!("UPDATE {table} SET deletedAt = NULL, updatedAt = ? WHERE id = ?");
    let mut restored = Vec::new();
    for &id in ids {
        if id <= 0 {
            continue;
        }
        let deleted_at: Option<Option<String>> = conn
            .query_row(&sel, [id], |r| r.get::<_, Option<String>>(0))
            .optional()?;
        let in_trash = matches!(deleted_at, Some(Some(ref s)) if !s.is_empty());
        if !in_trash {
            continue;
        }
        conn.execute(&upd, rusqlite::params![updated_at, id])?;
        restored.push(id);
    }
    Ok(restored)
}

// --- list / count ----------------------------------------------------------

/// `listTrashPlaylists(db, limit)`.
pub fn list_trash_playlists(conn: &Connection, limit: f64) -> rusqlite::Result<Vec<Value>> {
    list_trash_table(
        conn,
        "playlist",
        "playlists",
        "id, name, deletedAt, NULL AS metaId, NULL AS mediaId",
        limit,
    )
}

/// `listTrashSavedFilters(db, limit)`.
pub fn list_trash_saved_filters(conn: &Connection, limit: f64) -> rusqlite::Result<Vec<Value>> {
    list_trash_table(
        conn,
        "savedFilter",
        "savedFilters",
        "id, name, deletedAt, metaId, NULL AS mediaId",
        limit,
    )
}

/// `listTrashMarks(db, limit)` — the trash name is
/// `COALESCE(text, type, '#' || id)`, which is never null.
pub fn list_trash_marks(conn: &Connection, limit: f64) -> rusqlite::Result<Vec<Value>> {
    list_trash_table(
        conn,
        "mark",
        "marks",
        "id, COALESCE(text, type, '#' || id) AS name, deletedAt, NULL AS metaId, mediaId",
        limit,
    )
}

/// `countTrashPlaylists(db)`.
pub fn count_trash_playlists(conn: &Connection) -> rusqlite::Result<i64> {
    count_trash_table(conn, "playlists")
}

/// `countTrashSavedFilters(db)`.
pub fn count_trash_saved_filters(conn: &Connection) -> rusqlite::Result<i64> {
    count_trash_table(conn, "savedFilters")
}

/// `countTrashMarks(db)`.
pub fn count_trash_marks(conn: &Connection) -> rusqlite::Result<i64> {
    count_trash_table(conn, "marks")
}

/// `listTrashTags(db, limit)` — the trash name is `COALESCE(trashOriginalName,
/// name)` (null only if both are null, which cannot happen for a trashed tag).
pub fn list_trash_tags(conn: &Connection, limit: f64) -> rusqlite::Result<Vec<Value>> {
    list_trash_table(
        conn,
        "tag",
        "tags",
        "id, COALESCE(trashOriginalName, name) AS name, deletedAt, metaId, NULL AS mediaId",
        limit,
    )
}

/// `countTrashTags(db)`.
pub fn count_trash_tags(conn: &Connection) -> rusqlite::Result<i64> {
    count_trash_table(conn, "tags")
}

// --- expiry ----------------------------------------------------------------

/// `listExpiredPlaylistIds(db)`.
pub fn list_expired_playlist_ids(conn: &Connection) -> rusqlite::Result<Vec<i64>> {
    let now_ms = now_epoch_ms(conn)?;
    list_expired_ids(conn, "playlists", now_ms, ENTITY_TRASH_RETENTION_DAYS)
}

/// `listExpiredSavedFilterIds(db)`.
pub fn list_expired_saved_filter_ids(conn: &Connection) -> rusqlite::Result<Vec<i64>> {
    let now_ms = now_epoch_ms(conn)?;
    list_expired_ids(conn, "savedFilters", now_ms, ENTITY_TRASH_RETENTION_DAYS)
}

/// `listExpiredTagIds(db)`.
pub fn list_expired_tag_ids(conn: &Connection) -> rusqlite::Result<Vec<i64>> {
    let now_ms = now_epoch_ms(conn)?;
    list_expired_ids(conn, "tags", now_ms, ENTITY_TRASH_RETENTION_DAYS)
}

/// `listExpiredMarkIds(db)`.
pub fn list_expired_mark_ids(conn: &Connection) -> rusqlite::Result<Vec<i64>> {
    let now_ms = now_epoch_ms(conn)?;
    list_expired_ids(conn, "marks", now_ms, ENTITY_TRASH_RETENTION_DAYS)
}

/// `getTrashedPlaylistsForPurge(db, ids)` ids.
pub fn get_trashed_playlists_for_purge(conn: &Connection, ids: &[i64]) -> rusqlite::Result<Vec<i64>> {
    get_trashed_for_purge(conn, "playlists", ids)
}

/// `getTrashedSavedFiltersForPurge(db, ids)` ids.
pub fn get_trashed_saved_filters_for_purge(
    conn: &Connection,
    ids: &[i64],
) -> rusqlite::Result<Vec<i64>> {
    get_trashed_for_purge(conn, "savedFilters", ids)
}

/// `getTrashedTagsForPurge(db, ids)` ids.
pub fn get_trashed_tags_for_purge(conn: &Connection, ids: &[i64]) -> rusqlite::Result<Vec<i64>> {
    get_trashed_for_purge(conn, "tags", ids)
}

/// `getTrashedMarksForPurge(db, ids)` ids.
pub fn get_trashed_marks_for_purge(conn: &Connection, ids: &[i64]) -> rusqlite::Result<Vec<i64>> {
    get_trashed_for_purge(conn, "marks", ids)
}

// --- hard delete cascade ---------------------------------------------------

/// `hardDeletePlaylistCascade(db, id)` — delete memberships then the row.
pub fn hard_delete_playlist_cascade(conn: &Connection, id: Option<i64>) -> rusqlite::Result<()> {
    let id = match id {
        Some(n) if n > 0 => n,
        _ => return Ok(()),
    };
    conn.execute("DELETE FROM mediaInPlaylists WHERE playlistId = ?", [id])?;
    conn.execute("DELETE FROM playlists WHERE id = ?", [id])?;
    Ok(())
}

/// `hardDeleteSavedFilterCascade(db, id)` — delete filter-row links, then the
/// rows' tag links and the rows themselves, then the saved filter.
pub fn hard_delete_saved_filter_cascade(conn: &Connection, id: Option<i64>) -> rusqlite::Result<()> {
    let id = match id {
        Some(n) if n > 0 => n,
        _ => return Ok(()),
    };
    let row_ids: Vec<i64> = {
        let mut stmt =
            conn.prepare("SELECT rowId FROM filterRowsInSavedFilters WHERE filterId = ?")?;
        let collected = stmt
            .query_map([id], |r| r.get::<_, Option<i64>>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        collected
            .into_iter()
            .flatten()
            .filter(|rid| *rid > 0)
            .collect()
    };
    conn.execute("DELETE FROM filterRowsInSavedFilters WHERE filterId = ?", [id])?;
    for row_id in row_ids {
        conn.execute("DELETE FROM tagsInFilterRows WHERE rowId = ?", [row_id])?;
        conn.execute("DELETE FROM filterRows WHERE id = ?", [row_id])?;
    }
    conn.execute("DELETE FROM savedFilters WHERE id = ?", [id])?;
    Ok(())
}

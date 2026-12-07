//! `folderPaths` repository — a faithful port of the subset of
//! `api/db/repositories/folderPaths.ts` that the TagsInFolder controller
//! depends on: `findByPath`, `findOrCreateByPath`, `findAllByPaths`,
//! `deleteById` and `remapPathFragment` (with its `applyRemappedPath` /
//! `mergeFolderOntoSurvivor` helpers).
//!
//! `remapPathPrefix`, `countAll` and `canonicalizePath` are not reachable from
//! the TagsInFolder routes and are deferred to the wave that ports WatchedFolder
//! (which also owns the `escapeLikePattern`-based prefix remap).

use rusqlite::Connection;

use crate::paths::canonicalize_folder_path;
use crate::timestamps::now_iso;

/// A `folderPaths` row reduced to the fields the callers use (`id`, `path`).
pub struct FolderRow {
    pub id: i64,
    pub path: String,
}

/// Errors surfaced by this repo. `Required` reproduces the
/// `throw new Error('Folder path is required')` in `findOrCreateByPath`, which
/// the controller's try/catch turns into a 500 `{ "message": "Folder path is
/// required" }` (a plain `Error` has no `.status`, so `sendControllerError`
/// uses `err.message`, not the controller's fallback string).
#[derive(Debug)]
pub enum FolderError {
    Sqlite(rusqlite::Error),
    Required,
}

impl From<rusqlite::Error> for FolderError {
    fn from(e: rusqlite::Error) -> Self {
        FolderError::Sqlite(e)
    }
}

impl FolderError {
    /// The `err.message` the controller would surface.
    pub fn message(&self) -> String {
        match self {
            FolderError::Required => "Folder path is required".into(),
            FolderError::Sqlite(e) => e.to_string(),
        }
    }
}

pub type FolderResult<T> = Result<T, FolderError>;

fn row_mapper(row: &rusqlite::Row) -> rusqlite::Result<FolderRow> {
    Ok(FolderRow {
        id: row.get(0)?,
        path: row.get(1)?,
    })
}

fn select_by_path(conn: &Connection, path: &str) -> FolderResult<Option<FolderRow>> {
    let mut stmt = conn.prepare("SELECT id, path FROM folderPaths WHERE path = ?1")?;
    match stmt.query_row([path], row_mapper) {
        Ok(r) => Ok(Some(r)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(FolderError::Sqlite(e)),
    }
}

/// `findByPath`: canonicalize; an empty canonical path yields `undefined` (None)
/// without a query, matching Node.
pub fn find_by_path(conn: &Connection, folder_path: &str) -> FolderResult<Option<FolderRow>> {
    let path = canonicalize_folder_path(folder_path);
    if path.is_empty() {
        return Ok(None);
    }
    select_by_path(conn, &path)
}

/// `findOrCreateByPath`: canonicalize (empty -> `Required`), return the existing
/// row, else insert ON CONFLICT DO NOTHING and return it, re-selecting if the
/// insert raced with another writer.
pub fn find_or_create_by_path(conn: &Connection, folder_path: &str) -> FolderResult<FolderRow> {
    let path = canonicalize_folder_path(folder_path);
    if path.is_empty() {
        return Err(FolderError::Required);
    }
    if let Some(row) = select_by_path(conn, &path)? {
        return Ok(row);
    }
    let ts = now_iso(conn)?;
    let mut stmt = conn.prepare(
        "INSERT INTO folderPaths (path, createdAt, updatedAt) VALUES (?1, ?2, ?3) \
         ON CONFLICT DO NOTHING RETURNING id, path",
    )?;
    match stmt.query_row((&path, &ts, &ts), row_mapper) {
        Ok(row) => Ok(row),
        Err(rusqlite::Error::QueryReturnedNoRows) => {
            // Raced: another writer inserted the same path first (`raced!`).
            select_by_path(conn, &path)?.ok_or(FolderError::Sqlite(
                rusqlite::Error::QueryReturnedNoRows,
            ))
        }
        Err(e) => Err(FolderError::Sqlite(e)),
    }
}

/// `findAllByPaths`: canonicalize + de-dup (Set insertion order) + drop empties,
/// then fetch in `BULK_INSERT_CHUNK_SIZE` (200) chunks via `path IN (...)`.
pub fn find_all_by_paths(conn: &Connection, paths: &[String]) -> FolderResult<Vec<FolderRow>> {
    let mut seen = std::collections::HashSet::new();
    let mut unique: Vec<String> = Vec::new();
    for p in paths {
        let c = canonicalize_folder_path(p);
        if c.is_empty() {
            continue;
        }
        if seen.insert(c.clone()) {
            unique.push(c);
        }
    }
    if unique.is_empty() {
        return Ok(Vec::new());
    }
    let mut out: Vec<FolderRow> = Vec::new();
    for chunk in unique.chunks(200) {
        let ph = vec!["?"; chunk.len()].join(", ");
        let sql = format!("SELECT id, path FROM folderPaths WHERE path IN ({ph})");
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(chunk.iter()), row_mapper)?;
        for r in rows {
            out.push(r?);
        }
    }
    Ok(out)
}

/// `deleteById`.
pub fn delete_by_id(conn: &Connection, id: i64) -> FolderResult<()> {
    conn.execute("DELETE FROM folderPaths WHERE id = ?1", [id])?;
    Ok(())
}

/// Every `folderPaths` row (`db.select().from(folderPaths).all()`), in the
/// table's default scan order. Callers that sort the final result (e.g.
/// `findAllWithTags`) do not depend on this order.
pub fn find_all(conn: &Connection) -> FolderResult<Vec<FolderRow>> {
    let mut stmt = conn.prepare("SELECT id, path FROM folderPaths")?;
    let rows = stmt.query_map([], row_mapper)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// JS `String.prototype.replace(searchString, replacement)` with STRING
/// arguments: replace only the FIRST occurrence, honoring the `$`-substitution
/// patterns a string replacement supports — `$$` -> `$`, `$&` -> the match,
/// `` $` `` -> the portion before the match, `$'` -> the portion after. A string
/// search has no capture groups, so `$n` / `$<name>` are left literal. A `$` at
/// the very end, or before any other character, is literal.
fn js_replace_first(haystack: &str, needle: &str, replacement: &str) -> String {
    let Some(idx) = haystack.find(needle) else {
        return haystack.to_string();
    };
    let before = &haystack[..idx];
    let after = &haystack[idx + needle.len()..];
    let chars: Vec<char> = replacement.chars().collect();
    let mut sub = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '$' && i + 1 < chars.len() {
            match chars[i + 1] {
                '$' => {
                    sub.push('$');
                    i += 2;
                    continue;
                }
                '&' => {
                    sub.push_str(needle);
                    i += 2;
                    continue;
                }
                '`' => {
                    sub.push_str(before);
                    i += 2;
                    continue;
                }
                '\'' => {
                    sub.push_str(after);
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        sub.push(chars[i]);
        i += 1;
    }
    format!("{before}{sub}{after}")
}

/// `mergeFolderOntoSurvivor`: copy the source folder's tag links onto the
/// survivor (ON CONFLICT DO NOTHING) and delete the source's links, then always
/// delete the source `folderPaths` row.
fn merge_folder_onto_survivor(
    conn: &Connection,
    source_id: i64,
    survivor_id: i64,
) -> FolderResult<()> {
    let links: Vec<(i64, i64)> = {
        let mut stmt =
            conn.prepare("SELECT tagId, metaId FROM tagsInFolders WHERE folderId = ?1")?;
        let mapped = stmt.query_map([source_id], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
        })?;
        let mut v = Vec::new();
        for r in mapped {
            v.push(r?);
        }
        v
    };
    if !links.is_empty() {
        {
            let mut ins = conn.prepare(
                "INSERT INTO tagsInFolders (folderId, tagId, metaId) VALUES (?1, ?2, ?3) \
                 ON CONFLICT DO NOTHING",
            )?;
            for (tag_id, meta_id) in &links {
                ins.execute(rusqlite::params![survivor_id, tag_id, meta_id])?;
            }
        }
        conn.execute("DELETE FROM tagsInFolders WHERE folderId = ?1", [source_id])?;
    }
    conn.execute("DELETE FROM folderPaths WHERE id = ?1", [source_id])?;
    Ok(())
}

/// `applyRemappedPath`: no-op for an empty or unchanged path; when the target
/// path already belongs to a different row, merge onto it; otherwise rename in
/// place. Returns whether anything changed.
fn apply_remapped_path(
    conn: &Connection,
    row: &FolderRow,
    next_path: &str,
    ts: &str,
) -> FolderResult<bool> {
    if next_path.is_empty() || next_path == row.path {
        return Ok(false);
    }
    if let Some(conflict) = select_by_path(conn, next_path)? {
        if conflict.id != row.id {
            merge_folder_onto_survivor(conn, row.id, conflict.id)?;
            return Ok(true);
        }
    }
    conn.execute(
        "UPDATE folderPaths SET path = ?1, updatedAt = ?2 WHERE id = ?3",
        rusqlite::params![next_path, ts, row.id],
    )?;
    Ok(true)
}

/// `remapPathFragment`: for every folder whose path contains `find` (literal,
/// case-sensitive, via `instr`), replace the first occurrence of `find` with
/// `replace`, canonicalize, and apply. Returns the number of rows changed.
pub fn remap_path_fragment(conn: &Connection, find: &str, replace: &str) -> FolderResult<i64> {
    if find.is_empty() {
        return Ok(0);
    }
    // Materialize the matches up front (Node calls `.all()`), so subsequent
    // merges/renames don't disturb the iteration.
    let rows: Vec<FolderRow> = {
        let mut stmt = conn.prepare("SELECT id, path FROM folderPaths WHERE instr(path, ?1) > 0")?;
        let mapped = stmt.query_map([find], row_mapper)?;
        let mut v = Vec::new();
        for r in mapped {
            v.push(r?);
        }
        v
    };
    let ts = now_iso(conn)?;
    let mut changed = 0i64;
    for row in rows {
        let next_raw = js_replace_first(&row.path, find, replace);
        let next_path = canonicalize_folder_path(&next_raw);
        if apply_remapped_path(conn, &row, &next_path, &ts)? {
            changed += 1;
        }
    }
    Ok(changed)
}

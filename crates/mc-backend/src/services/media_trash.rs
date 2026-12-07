//! Port of the soft-delete side of `api/services/mediaTrash.ts` used by
//! `Media.deleteOne` (and later Trash flows). `buildTrashPath` is from
//! `shared/mediaTrash.ts`.
//!
//! The list / restore / purge helpers already live in `repositories::media`
//! (the pure-DB trash endpoints); only `softDeleteMedia` is added here, since it
//! is the write `deleteOne` performs in its non-permanent branch.

use rusqlite::{Connection, OptionalExtension};

use crate::timestamps::now_iso;

/// `buildTrashPath(mediaId, basename)` (`shared/mediaTrash.ts`):
/// `__mediachips_trash__/<id>/<safeName>` where `safeName` is the basename with
/// path separators replaced by `_` (empty / missing → `item`).
pub fn build_trash_path(media_id: i64, basename: &str) -> String {
    let safe = if basename.is_empty() {
        "item".to_string()
    } else {
        basename.replace(['\\', '/'], "_")
    };
    format!("__mediachips_trash__/{media_id}/{safe}")
}

/// `softDeleteMedia(db, mediaId, { purgeFile })`: move a media row into Trash.
///
/// Returns `false` when no row matches, `true` when the row was already trashed
/// (no-op) or has now been soft-deleted. The row keeps its id but gets a
/// `deletedAt` stamp, its original path stored in `trashOriginalPath`, the
/// `trashPurgeFile` flag, and its live `path` replaced by the computed trash
/// path so it drops out of library queries.
pub fn soft_delete_media(
    conn: &Connection,
    media_id: i64,
    purge_file: bool,
) -> rusqlite::Result<bool> {
    // `Number.isFinite(id) && id > 0` — the caller already filtered, but keep the
    // guard so a stray id is a no-op `false` rather than a bad UPDATE.
    if media_id <= 0 {
        return Ok(false);
    }
    let row: Option<(Option<String>, Option<String>, Option<String>)> = conn
        .query_row(
            "SELECT path, basename, deletedAt FROM media WHERE id = ?1 LIMIT 1",
            [media_id],
            |r| {
                Ok((
                    r.get::<_, Option<String>>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            },
        )
        .optional()?;
    let (path, basename, deleted_at) = match row {
        Some(v) => v,
        None => return Ok(false),
    };
    // `if (row.deletedAt) return true` — a non-empty stamp means already trashed.
    if deleted_at.as_deref().map(|s| !s.is_empty()).unwrap_or(false) {
        return Ok(true);
    }
    let original_path = path.unwrap_or_default();
    // `row.basename == null || '' ? originalPath.split(/[\\/]/).pop() : basename`.
    let basename = match basename {
        Some(b) if !b.is_empty() => b,
        _ => original_path
            .rsplit(|c| c == '\\' || c == '/')
            .next()
            .unwrap_or("")
            .to_string(),
    };
    let trash_path = build_trash_path(media_id, &basename);
    let now = now_iso(conn)?;
    // `originalPath || null` — an empty original path stores NULL.
    let trash_original: Option<String> = if original_path.is_empty() {
        None
    } else {
        Some(original_path)
    };
    conn.execute(
        "UPDATE media \
         SET deletedAt = ?1, trashOriginalPath = ?2, trashPurgeFile = ?3, path = ?4, updatedAt = ?5 \
         WHERE id = ?6",
        rusqlite::params![
            now,
            trash_original,
            if purge_file { 1 } else { 0 },
            trash_path,
            now,
            media_id,
        ],
    )?;
    Ok(true)
}

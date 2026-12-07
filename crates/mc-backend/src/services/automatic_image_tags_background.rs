//! Port of `api/services/automaticImageTagsBackground.ts`.
//!
//! Small resumable batches; both the model and scanned results remain library-local.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection};

use crate::services::automatic_image_tags::{
    apply_automatic_image_tags, automatic_image_tags_signature, get_automatic_image_tags_config,
};
use crate::services::clip_embeddings::upsert_clip_embedding_for_media;
use crate::services::clip_runtime;
use crate::services::media_clip_similarity::CLIP_EMBEDDING_INDEX_KEY;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[derive(Default)]
struct IndexState {
    /// `(db_file, cursor, retry_after_ms)`.
    cursor: Option<(String, i64, i64)>,
}

fn index_state() -> &'static Mutex<IndexState> {
    static STATE: OnceLock<Mutex<IndexState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(IndexState::default()))
}

fn clip_model_ready(databases_root: &Path) -> bool {
    matches!(
        clip_runtime::get_status(databases_root)
            .get("status")
            .and_then(|v| v.as_str()),
        Some("loaded") | Some("downloaded")
    )
}

fn library_paths(db_file: &str) -> Option<(String, String, std::path::PathBuf)> {
    let sqlite_path = db_file.to_string();
    let db_path = crate::services::clip_search_index::library_folder_from_sqlite(&sqlite_path);
    let databases_root = Path::new(&db_path).parent()?.to_path_buf();
    Some((sqlite_path, db_path, databases_root))
}

/// Body of `tick()` after guards (for tests).
pub(crate) fn run_tick(
    conn: &Connection,
    db_file: &str,
    sqlite_path: &str,
    db_path: &str,
    databases_root: &Path,
    assert_current: &dyn Fn() -> Result<(), String>,
    track: &mut dyn FnMut(&dyn Fn() -> Result<i64, String>) -> Result<i64, String>,
) {
    let config = get_automatic_image_tags_config(conn);
    if !config.enabled || config.meta_ids.is_empty() || !crate::services::pro_access::can_use_pro_feature("ai_search")
    {
        return;
    }

    {
        let mut state = index_state().lock().unwrap_or_else(|p| p.into_inner());
        if state.cursor.as_ref().map(|(db, _, _)| db.as_str()) != Some(db_file) {
            state.cursor = Some((db_file.to_string(), 0, 0));
        }
    }

    let (index_cursor, index_retry_at) = {
        let state = index_state().lock().unwrap_or_else(|p| p.into_inner());
        state
            .cursor
            .as_ref()
            .filter(|(db, _, _)| db == db_file)
            .map(|(_, c, r)| (*c, *r))
            .unwrap_or((0, 0))
    };

    if now_ms() >= index_retry_at && clip_model_ready(databases_root) {
        let missing: Vec<i64> = conn
            .prepare(
                "SELECT m.id FROM media m JOIN mediaTypes mt ON mt.id = m.mediaTypeId
                 LEFT JOIN mediaClipEmbeddings e ON e.mediaId = m.id AND e.model = ?1
                 WHERE mt.type = 'image' AND COALESCE(m.deletedAt, '') = '' AND e.mediaId IS NULL AND m.id > ?2
                 ORDER BY m.id LIMIT 4",
            )
            .and_then(|mut stmt| {
                stmt.query_map(params![CLIP_EMBEDDING_INDEX_KEY, index_cursor], |r| r.get(0))?
                    .collect::<Result<Vec<_>, _>>()
            })
            .unwrap_or_default();
        if missing.is_empty() {
            let mut state = index_state().lock().unwrap_or_else(|p| p.into_inner());
            state.cursor = Some((db_file.to_string(), 0, now_ms() + 60_000));
        } else {
            for id in missing {
                if assert_current().is_err() {
                    return;
                }
                if !get_automatic_image_tags_config(conn).enabled
                    || !crate::services::pro_access::can_use_pro_feature("ai_search")
                {
                    return;
                }
                let _ = track(&|| {
                    upsert_clip_embedding_for_media(conn, db_path, databases_root, id)
                        .map(|opt| if opt.is_some() { 1 } else { 0 })
                        .map_err(|e| e.to_string())
                });
                if assert_current().is_err() {
                    return;
                }
                let mut state = index_state().lock().unwrap_or_else(|p| p.into_inner());
                state.cursor = Some((db_file.to_string(), id, index_retry_at));
            }
        }
    }

    let signature = match automatic_image_tags_signature(conn, &config.meta_ids) {
        Ok(s) => s,
        Err(_) => return,
    };
    let rows: Vec<(i64, String)> = conn
        .prepare(
            "SELECT m.id, e.updatedAt FROM media m
             JOIN mediaTypes mt ON mt.id = m.mediaTypeId
             JOIN mediaClipEmbeddings e ON e.mediaId = m.id AND e.model = ?1
             LEFT JOIN automaticTagScans s ON s.mediaId = m.id
             WHERE mt.type = 'image' AND COALESCE(m.deletedAt, '') = ''
               AND (s.mediaId IS NULL OR s.retryAfter <= ?2)
               AND (s.mediaId IS NULL OR s.signature <> ?3 OR s.embeddingUpdatedAt <> e.updatedAt)
             ORDER BY m.id LIMIT 4",
        )
        .and_then(|mut stmt| {
            stmt.query_map(params![CLIP_EMBEDDING_INDEX_KEY, now_ms(), signature], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?
            .collect()
        })
        .unwrap_or_default();

    for (id, embedding_updated) in rows {
        if assert_current().is_err() {
            return;
        }
        let current = get_automatic_image_tags_config(conn);
        if current.json_signature() != config.json_signature()
            || !crate::services::pro_access::can_use_pro_feature("ai_search")
        {
            return;
        }
        let scan_result = track(&|| apply_automatic_image_tags(conn, sqlite_path, db_path, id, assert_current));
        if assert_current().is_err() {
            return;
        }
        if scan_result.is_err() {
            let _ = conn.execute(
                "INSERT INTO automaticTagScans (mediaId, signature, embeddingUpdatedAt, retryAfter)
                 VALUES (?1, '', ?2, ?3)
                 ON CONFLICT(mediaId) DO UPDATE SET signature = excluded.signature,
                   embeddingUpdatedAt = excluded.embeddingUpdatedAt, retryAfter = excluded.retryAfter",
                params![id, embedding_updated, now_ms() + 60_000],
            );
            continue;
        }
        let _ = conn.execute(
            "INSERT INTO automaticTagScans (mediaId, signature, embeddingUpdatedAt, retryAfter)
             VALUES (?1, ?2, ?3, 0)
             ON CONFLICT(mediaId) DO UPDATE SET signature = excluded.signature,
               embeddingUpdatedAt = excluded.embeddingUpdatedAt, retryAfter = excluded.retryAfter",
            params![id, signature, embedding_updated],
        );
    }
}

fn running_flag() -> &'static AtomicBool {
    static RUNNING: AtomicBool = AtomicBool::new(false);
    &RUNNING
}

fn tick() {
    let Ok(_lease) = crate::services::library_maintenance::begin_library_operation() else {
        return;
    };
    if !crate::controllers::background_tasks::list_other_clients_heavy_kinds(None).is_empty()
        || !crate::services::pro_access::can_use_pro_feature("ai_search")
        || running_flag().swap(true, Ordering::SeqCst)
    {
        return;
    }
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            running_flag().store(false, Ordering::SeqCst);
        }
    }
    let _reset = Reset;
    if crate::services::library_maintenance::is_library_restoring() {
        return;
    }
    let Some(db_file) = crate::runtime::active_db() else { return };
    let Some((sqlite_path, db_path, databases_root)) = library_paths(&db_file) else {
        return;
    };
    let Ok(conn) = crate::db::open_rw(&db_file) else { return };
    let assert_current = || {
        if crate::runtime::active_db().as_deref() != Some(db_file.as_str()) {
            return Err("library_changed".into());
        }
        if crate::services::library_maintenance::is_library_restoring() {
            return Err("Automatic tagging stopped".into());
        }
        Ok(())
    };
    let mut track = |work: &dyn Fn() -> Result<i64, String>| {
        crate::controllers::background_tasks::track_background_work(
            "automaticImageTags",
            work,
            |r| r.as_ref().copied().unwrap_or(0) > 0,
        )
    };
    run_tick(
        &conn,
        &db_file,
        &sqlite_path,
        &db_path,
        &databases_root,
        &assert_current,
        &mut track,
    );
}

/// Background driver: first tick 19 s after launch, then every 10 s.
pub fn spawn_worker() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(19_000));
        loop {
            if !crate::services::library_compat::is_library_blocked() {
                tick();
            }
            std::thread::sleep(Duration::from_secs(10));
        }
    });
}

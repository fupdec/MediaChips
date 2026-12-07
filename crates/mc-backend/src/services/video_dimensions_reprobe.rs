//! Port of `api/services/videoDimensionsReprobe.ts`.
//!
//! One-time background pass that re-reads the stored size of local videos.
//! Older versions took the size from embedded cover art (a 4K file listed as
//! 720p) and ignored phone rotation (portrait clips stored as landscape).
//!
//! The `videoDimensionsReprobeV1` setting holds the last media id re-read, or
//! `'done'`. It lives in the library, so the pass resumes after a restart and
//! runs once per library (a restored backup starts over). Each re-read is a
//! `videoDimensions` unit of the Tasks panel (a missing file is not counted).
//!
//! `invalidateMediaDerivedCaches()` has no equivalent here: the Rust backend
//! keeps no in-process media list / grouping caches.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rusqlite::{params, Connection};

use crate::services::oshash_backfill::resolve_existing_path;

/// `VIDEO_DIMENSIONS_REPROBE_SETTING`.
pub const VIDEO_DIMENSIONS_REPROBE_SETTING: &str = "videoDimensionsReprobeV1";
const BATCH: i64 = 32;

/// Local, live videos that already have a stored size; remote files are left
/// for their own probes.
const NEXT_VIDEOS_SQL: &str = "
  SELECT m.id, m.path, vm.width, vm.height
  FROM media m
  INNER JOIN mediaTypes mt ON mt.id = m.mediaTypeId
  INNER JOIN videoMetadata vm ON vm.mediaId = m.id
  WHERE m.id > ?1 AND mt.type = 'video'
    AND instr(m.path, '://') = 0
    AND COALESCE(m.deletedAt, '') = ''
    AND vm.width > 0 AND vm.height > 0
  ORDER BY m.id
  LIMIT ?2
";

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VideoRow {
    pub id: i64,
    pub path: String,
    pub width: f64,
    pub height: f64,
}

/// `VideoDimensionsReprobeResult`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReprobeResult {
    Updated,
    Unchanged,
    Missing,
    Failed,
}

/// `ProbeDimensions`: the displayed `(width, height)` of a file, `Ok(None)`
/// when it has no usable video size, `Err` when the probe fails.
pub(crate) type ProbeDimensions<'a> = &'a dyn Fn(&str) -> Result<Option<(i64, i64)>, String>;

/// `probeDisplayDimensions(path)`: the primary video stream (cover art
/// skipped) with its rotation applied.
fn probe_display_dimensions(path: &str) -> Result<Option<(i64, i64)>, String> {
    let probe = crate::services::ffprobe::probe_json(path)?;
    let (width, height) = crate::services::ffprobe::get_video_stream_dimensions(&probe);
    Ok((width > 0.0 && height > 0.0).then_some((width as i64, height as i64)))
}

/// `reprobeVideoDimensions(db, row, probe)`: re-reads one video's size.
pub(crate) fn reprobe_video_dimensions(conn: &Connection, row: &VideoRow, probe: ProbeDimensions) -> ReprobeResult {
    let Some(resolved) = resolve_existing_path(&row.path) else { return ReprobeResult::Missing };
    let (width, height) = match probe(&resolved) {
        Ok(Some(size)) => size,
        Ok(None) | Err(_) => return ReprobeResult::Failed,
    };
    if width as f64 == row.width && height as f64 == row.height {
        return ReprobeResult::Unchanged;
    }
    match conn.execute(
        "UPDATE videoMetadata SET width = ?1, height = ?2 WHERE mediaId = ?3",
        params![width, height, row.id],
    ) {
        Ok(_) => ReprobeResult::Updated,
        // Node: a throwing `run` rejects the unit; count it as a failed re-read.
        Err(_) => ReprobeResult::Failed,
    }
}

fn next_videos(conn: &Connection, cursor: i64) -> rusqlite::Result<Vec<VideoRow>> {
    let mut stmt = conn.prepare(NEXT_VIDEOS_SQL)?;
    let rows = stmt.query_map(params![cursor, BATCH], |r| {
        Ok(VideoRow { id: r.get(0)?, path: r.get(1)?, width: r.get(2)?, height: r.get(3)? })
    })?;
    rows.collect()
}

/// `settings.findByOption(VIDEO_DIMENSIONS_REPROBE_SETTING)?.value`.
fn cursor_value(conn: &Connection) -> Option<String> {
    let row = crate::repositories::settings::find_by_option(conn, VIDEO_DIMENSIONS_REPROBE_SETTING).ok()?;
    row.get("value").and_then(|v| v.as_str()).map(str::to_string)
}

fn save_cursor(conn: &Connection, value: &str) {
    let _ = crate::repositories::settings::upsert_by_option(conn, VIDEO_DIMENSIONS_REPROBE_SETTING, Some(value));
}

/// What one batch did (for tests and the cache-invalidation hook).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BatchOutcome {
    /// The setting is (or just became) `'done'`.
    Done,
    /// A batch ran to the end; `changed` when any stored size was updated.
    Batch { changed: bool },
    /// Stopped early (library restore or switch); the cursor keeps the last row re-read.
    Aborted,
}

/// The body of `tick()` after its guards: one batch of up to 32 videos after
/// the stored cursor. `stop` is checked before each video (restore started);
/// `current` after each one (`pinned.assertCurrent()`).
pub(crate) fn run_batch(
    conn: &Connection,
    probe: ProbeDimensions,
    stop: &dyn Fn() -> bool,
    current: &dyn Fn() -> bool,
    track: &mut dyn FnMut(&dyn Fn() -> ReprobeResult) -> ReprobeResult,
) -> BatchOutcome {
    let cursor_value = cursor_value(conn);
    if cursor_value.as_deref() == Some("done") {
        return BatchOutcome::Done;
    }
    // `Number(cursorValue) || 0`.
    let cursor = cursor_value
        .as_deref()
        .and_then(crate::validation::js_string_to_number)
        .filter(|n| n.is_finite())
        .map(|n| n as i64)
        .unwrap_or(0);
    let Ok(rows) = next_videos(conn, cursor) else { return BatchOutcome::Aborted };
    if rows.is_empty() {
        save_cursor(conn, "done");
        return BatchOutcome::Done;
    }
    let mut changed = false;
    for row in &rows {
        if stop() {
            return BatchOutcome::Aborted;
        }
        let result = track(&|| reprobe_video_dimensions(conn, row, probe));
        if !current() {
            return BatchOutcome::Aborted;
        }
        if result == ReprobeResult::Updated {
            changed = true;
        }
        save_cursor(conn, &row.id.to_string());
    }
    BatchOutcome::Batch { changed }
}

fn running_flag() -> &'static AtomicBool {
    static RUNNING: AtomicBool = AtomicBool::new(false);
    &RUNNING
}

/// `tick()` of `createVideoDimensionsReprobe`.
fn tick() {
    // `runLibraryBackgroundTask`: skipped while a restore / import / compaction
    // holds the library; otherwise the batch holds a library lease.
    let Ok(_lease) = crate::services::library_maintenance::begin_library_operation() else { return };
    if !crate::controllers::background_tasks::list_other_clients_heavy_kinds(None).is_empty()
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
    let Some(db_file) = crate::runtime::active_db() else { return };
    let Ok(conn) = crate::db::open_rw(&db_file) else { return };
    let current = || crate::runtime::active_db().as_deref() == Some(db_file.as_str());
    let stop = crate::services::library_maintenance::is_library_restoring;
    let mut track = |work: &dyn Fn() -> ReprobeResult| {
        crate::controllers::background_tasks::track_background_work(
            "videoDimensions",
            work,
            |status| *status != ReprobeResult::Missing,
        )
    };
    // A `Batch { changed: true }` would call `invalidateMediaDerivedCaches()`
    // in Node; there are no such caches here.
    let _ = run_batch(&conn, &probe_display_dimensions, &stop, &current, &mut track);
}

/// Background driver: first tick 15.5 s after launch (after the fingerprint,
/// cloud metadata and NAS workers), then every 10 s.
pub fn spawn_worker() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(15_500));
        loop {
            if !crate::services::library_compat::is_library_blocked() {
                tick();
            }
            std::thread::sleep(Duration::from_secs(10));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};

    /// A temp directory removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("mc-video-dims-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn library(dir: &Path) -> (Connection, String) {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE mediaTypes (id INTEGER PRIMARY KEY, type TEXT);
             CREATE TABLE media (id INTEGER PRIMARY KEY, path TEXT, mediaTypeId INTEGER, deletedAt TEXT);
             CREATE TABLE videoMetadata (mediaId INTEGER, width INTEGER, height INTEGER);
             CREATE TABLE settings (id INTEGER PRIMARY KEY AUTOINCREMENT, option TEXT UNIQUE, value TEXT, createdAt TEXT, updatedAt TEXT);
             INSERT INTO mediaTypes VALUES (1, 'video'), (2, 'image');",
        )
        .unwrap();
        let file = dir.join("clip.mp4");
        std::fs::write(&file, b"x").unwrap();
        (conn, file.to_string_lossy().into_owned())
    }

    fn add(conn: &Connection, id: i64, path: &str, kind: i64, deleted: Option<&str>, size: Option<(i64, i64)>) {
        conn.execute("INSERT INTO media VALUES (?1, ?2, ?3, ?4)", params![id, path, kind, deleted]).unwrap();
        if let Some((w, h)) = size {
            conn.execute("INSERT INTO videoMetadata VALUES (?1, ?2, ?3)", params![id, w, h]).unwrap();
        }
    }

    fn size(conn: &Connection, id: i64) -> (i64, i64) {
        conn.query_row("SELECT width, height FROM videoMetadata WHERE mediaId = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
    }

    fn setting(conn: &Connection) -> Option<String> {
        cursor_value(conn)
    }

    #[test]
    fn reprobe_updates_only_changed_sizes() {
        let dir = TempDir::new("reprobe");
        let (conn, file) = library(dir.path());
        add(&conn, 1, &file, 1, None, Some((1280, 720)));
        let row = VideoRow { id: 1, path: file.clone(), width: 1280.0, height: 720.0 };
        let portrait = |_: &str| -> Result<Option<(i64, i64)>, String> { Ok(Some((2160, 3840))) };
        assert_eq!(reprobe_video_dimensions(&conn, &row, &portrait), ReprobeResult::Updated);
        assert_eq!(size(&conn, 1), (2160, 3840));
        let same = |_: &str| -> Result<Option<(i64, i64)>, String> { Ok(Some((1280, 720))) };
        assert_eq!(reprobe_video_dimensions(&conn, &row, &same), ReprobeResult::Unchanged);
        let none = |_: &str| -> Result<Option<(i64, i64)>, String> { Ok(None) };
        assert_eq!(reprobe_video_dimensions(&conn, &row, &none), ReprobeResult::Failed);
        let broken = |_: &str| -> Result<Option<(i64, i64)>, String> { Err("ffprobe failed".into()) };
        assert_eq!(reprobe_video_dimensions(&conn, &row, &broken), ReprobeResult::Failed);
        let missing = VideoRow { path: dir.path().join("gone.mp4").to_string_lossy().into_owned(), ..row };
        assert_eq!(reprobe_video_dimensions(&conn, &missing, &portrait), ReprobeResult::Missing);
    }

    #[test]
    fn batches_follow_the_cursor_and_finish_with_done() {
        let dir = TempDir::new("batches");
        let (conn, file) = library(dir.path());
        let missing = dir.path().join("gone.mp4").to_string_lossy().into_owned();
        // Eligible: 1 (changes), 3 (missing file), 40 (unchanged).
        add(&conn, 1, &file, 1, None, Some((1280, 720)));
        add(&conn, 3, &missing, 1, None, Some((640, 480)));
        add(&conn, 40, &file, 1, None, Some((3840, 2160)));
        // Never: remote, deleted, image, no stored size, zero size.
        add(&conn, 4, "nas://c/a.mp4", 1, None, Some((640, 480)));
        add(&conn, 5, &file, 1, Some("2026-01-01"), Some((640, 480)));
        add(&conn, 6, &file, 2, None, Some((640, 480)));
        add(&conn, 7, &file, 1, None, None);
        add(&conn, 8, &file, 1, None, Some((0, 0)));
        for id in 100..135 {
            add(&conn, id, &file, 1, None, Some((3840, 2160)));
        }
        let probed = RefCell::new(0);
        let probe = |_: &str| -> Result<Option<(i64, i64)>, String> {
            *probed.borrow_mut() += 1;
            Ok(Some((3840, 2160)))
        };
        let tracked = RefCell::new(Vec::new());
        let mut track = |work: &dyn Fn() -> ReprobeResult| {
            let result = work();
            tracked.borrow_mut().push(result);
            result
        };
        let never = || false;
        let always = || true;

        // First batch: 1, 3, 40 and 29 of the 35 filler rows.
        assert_eq!(run_batch(&conn, &probe, &never, &always, &mut track), BatchOutcome::Batch { changed: true });
        assert_eq!(tracked.borrow().len(), 32);
        assert_eq!(tracked.borrow()[..3], [ReprobeResult::Updated, ReprobeResult::Missing, ReprobeResult::Unchanged]);
        assert_eq!(size(&conn, 1), (3840, 2160));
        assert_eq!(size(&conn, 8), (0, 0));
        assert_eq!(setting(&conn).as_deref(), Some("128"));
        assert_eq!(*probed.borrow(), 31);

        // Second batch: the remaining 6 rows, nothing changed.
        assert_eq!(run_batch(&conn, &probe, &never, &always, &mut track), BatchOutcome::Batch { changed: false });
        assert_eq!(setting(&conn).as_deref(), Some("134"));
        // Third: no rows left -> 'done', and later ticks stop right away.
        assert_eq!(run_batch(&conn, &probe, &never, &always, &mut track), BatchOutcome::Done);
        assert_eq!(setting(&conn).as_deref(), Some("done"));
        let count = tracked.borrow().len();
        assert_eq!(run_batch(&conn, &probe, &never, &always, &mut track), BatchOutcome::Done);
        assert_eq!(tracked.borrow().len(), count);
    }

    #[test]
    fn restore_and_library_switch_abort_the_batch() {
        let dir = TempDir::new("abort");
        let (conn, file) = library(dir.path());
        add(&conn, 1, &file, 1, None, Some((1280, 720)));
        add(&conn, 2, &file, 1, None, Some((1280, 720)));
        let probe = |_: &str| -> Result<Option<(i64, i64)>, String> { Ok(Some((1920, 1080))) };
        let mut track = |work: &dyn Fn() -> ReprobeResult| work();

        // Restore started before the first row: nothing touched.
        let stop = || true;
        assert_eq!(run_batch(&conn, &probe, &stop, &|| true, &mut track), BatchOutcome::Aborted);
        assert_eq!(size(&conn, 1), (1280, 720));
        assert_eq!(setting(&conn), None);

        // The library switched during the first row: its cursor is not saved.
        assert_eq!(run_batch(&conn, &probe, &|| false, &|| false, &mut track), BatchOutcome::Aborted);
        assert_eq!(setting(&conn), None);

        // A numeric cursor resumes after the saved id.
        save_cursor(&conn, "1");
        let seen = RefCell::new(Vec::new());
        let mut record = |work: &dyn Fn() -> ReprobeResult| {
            seen.borrow_mut().push(());
            work()
        };
        assert_eq!(run_batch(&conn, &probe, &|| false, &|| true, &mut record), BatchOutcome::Batch { changed: true });
        assert_eq!(seen.borrow().len(), 1);
        assert_eq!(size(&conn, 2), (1920, 1080));
    }

    #[test]
    fn probes_display_size_of_a_rotated_clip_with_cover_art() {
        // Real ffmpeg/ffprobe run: a landscape clip with a 90 degree display
        // matrix plus an embedded cover picture. Skipped when ffmpeg is unavailable.
        let dir = TempDir::new("ffprobe");
        let ffmpeg = crate::services::ffmpeg::ffmpeg_binary();
        let run = |args: &[&str]| {
            std::process::Command::new(&ffmpeg)
                .args(["-hide_banner", "-loglevel", "error", "-y"])
                .args(args)
                .current_dir(dir.path())
                .status()
                .is_ok_and(|s| s.success())
        };
        let made = run(&["-f", "lavfi", "-i", "color=c=red:s=320x240:d=1", "-c:v", "libx264", "-pix_fmt", "yuv420p", "plain.mp4"])
            && run(&["-f", "lavfi", "-i", "color=c=blue:s=64x64", "-frames:v", "1", "cover.png"])
            && run(&[
                "-display_rotation", "90", "-i", "plain.mp4", "-i", "cover.png", "-map", "1", "-map", "0", "-c", "copy",
                "-c:v:0", "png", "-disposition:v:0", "attached_pic", "out.mp4",
            ]);
        if !made {
            return;
        }
        let out = dir.path().join("out.mp4");
        let size = probe_display_dimensions(&out.to_string_lossy()).unwrap();
        assert_eq!(size, Some((240, 320)));
    }
}

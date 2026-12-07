//! Functional port of `api/services/videoTrimService.ts`: the async video-trim
//! job subsystem (`startVideoTrim`, `getVideoTrimJob`, `cancelVideoTrim`,
//! `deleteTrimOriginal`) plus the `shared/playerTrim.ts` range helpers it uses.
//!
//! Node keeps two module-level `Map`s (`jobs` and `controllers`). Here a single
//! process-wide [`TrimState`] behind a `Mutex` holds the job snapshots (as ordered
//! JSON objects, so the serialized key order matches V8's object-insertion order)
//! and the per-job cancellation flags. The trim itself runs on a detached
//! `std::thread` that touches no database — only the filesystem and ffmpeg — which
//! mirrors the Node `void (async () => …)()` background task.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::paths::{win32_basename, win32_dirname, win32_join};
use crate::repositories::media as media_repo;
use crate::repositories::video_metadata as video_metadata_repo;
use crate::services::check_files_exist::{is_virtual_zip_path_raw, unlink_resolved_path, UnlinkOutcome};
use crate::services::ffmpeg;
use crate::services::ffprobe;
use crate::validation::{js_extname, js_string_non_null};

// ---------------------------------------------------------------------------
// Global job state (Node: `const jobs = new Map()`, `const controllers = …`)
// ---------------------------------------------------------------------------

struct TrimState {
    /// Job id → the job snapshot (a `Value::Object`, mutated in place so the key
    /// order follows insertion order exactly as the Node object does).
    jobs: HashMap<String, Value>,
    /// Job id → cancellation flag (the `AbortController` stand-in). Present only
    /// while the background task runs (Node deletes it in the `finally`).
    cancels: HashMap<String, Arc<AtomicBool>>,
}

fn state() -> &'static Mutex<TrimState> {
    static S: OnceLock<Mutex<TrimState>> = OnceLock::new();
    S.get_or_init(|| {
        Mutex::new(TrimState {
            jobs: HashMap::new(),
            cancels: HashMap::new(),
        })
    })
}

/// Apply `f` to the stored job object (no-op if the job has been dropped).
fn with_job<F: FnOnce(&mut Map<String, Value>)>(job_id: &str, f: F) {
    let mut st = state().lock().unwrap();
    if let Some(Value::Object(m)) = st.jobs.get_mut(job_id) {
        f(m);
    }
}

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

/// A JSON number that serializes the way `JSON.stringify` prints a JS number:
/// an integral value as an integer (`5`, not serde's `5.0`), everything else as
/// the shortest `f64` (serde's ryu output matches V8 for the finite decimals that
/// occur here).
fn js_number_value(f: f64) -> Value {
    if f.is_finite() && f.fract() == 0.0 && f.abs() < 9.007_199_254_740_992e15 {
        Value::from(f as i64)
    } else {
        Value::from(f)
    }
}

/// `randomUUID()` stand-in: a v4-shaped hex string. The value is only ever echoed
/// as the (harness-normalized) job id or used for a short-lived temp filename, so
/// cryptographic quality is irrelevant — it only has to be unique per call.
fn random_uuid() -> String {
    static CTR: AtomicU64 = AtomicU64::new(0);
    let c = CTR.fetch_add(1, Ordering::Relaxed);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    // splitmix64 over a seed mixing time + counter → 16 bytes.
    let mut z = t ^ c.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut next = || {
        z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut x = z;
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^ (x >> 31)
    };
    let a = next();
    let b = next();
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&a.to_le_bytes());
    bytes[8..].copy_from_slice(&b.to_le_bytes());
    bytes[6] = (bytes[6] & 0x0f) | 0x40; // version 4
    bytes[8] = (bytes[8] & 0x3f) | 0x80; // variant
    let h: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

/// `path.win32.parse(p)` → `(dir, name, ext)` for the absolute media paths this
/// module handles. `ext` keeps its leading dot (or is empty); `name` is the
/// basename with that extension removed.
fn win32_parse(p: &str) -> (String, String, String) {
    let dir = win32_dirname(p);
    let base = win32_basename(p);
    let ext = js_extname(&base).to_string();
    let name = if ext.is_empty() {
        base.clone()
    } else {
        base[..base.len() - ext.len()].to_string()
    };
    (dir, name, ext)
}

// ---------------------------------------------------------------------------
// shared/playerTrim.ts
// ---------------------------------------------------------------------------

const MIN_TRIM_SECONDS: f64 = 0.25;
const FULL_RANGE_EPSILON: f64 = 0.2;

/// `clampTrimValue(value, min, max)`.
fn clamp_trim_value(value: f64, min: f64, max: f64) -> f64 {
    if !value.is_finite() {
        return min;
    }
    max.min(value.max(min))
}

/// `Number(x) || 0` — NaN and ±0 collapse to 0.
fn num_or_zero(x: f64) -> f64 {
    if x.is_finite() && x != 0.0 {
        x
    } else {
        0.0
    }
}

struct TrimRange {
    start: f64,
    end: f64,
    duration: f64,
}

/// `normalizeTrimRange(startSeconds, endSeconds, durationSeconds)`.
fn normalize_trim_range(start_seconds: f64, end_seconds: f64, duration_seconds: f64) -> TrimRange {
    let duration = num_or_zero(duration_seconds).max(0.0);
    let start = clamp_trim_value(num_or_zero(start_seconds), 0.0, duration);
    let end = clamp_trim_value(num_or_zero(end_seconds), 0.0, duration);
    let lo = start.min(end);
    let hi = start.max(end);
    TrimRange {
        start: lo,
        end: hi,
        duration: (hi - lo).max(0.0),
    }
}

/// `isFullDurationTrim(startSeconds, endSeconds, durationSeconds)`.
fn is_full_duration_trim(start_seconds: f64, end_seconds: f64, duration_seconds: f64) -> bool {
    let range = normalize_trim_range(start_seconds, end_seconds, duration_seconds);
    if range.duration <= 0.0 {
        return true;
    }
    let source_duration = num_or_zero(duration_seconds);
    range.start <= FULL_RANGE_EPSILON
        && (source_duration - range.duration).abs() <= FULL_RANGE_EPSILON
}

/// `canApplyTrim(startSeconds, endSeconds, durationSeconds)`.
fn can_apply_trim(start_seconds: f64, end_seconds: f64, duration_seconds: f64) -> bool {
    let range = normalize_trim_range(start_seconds, end_seconds, duration_seconds);
    if range.duration < MIN_TRIM_SECONDS {
        return false;
    }
    !is_full_duration_trim(range.start, range.end, duration_seconds)
}

/// `allocateUniqueMediaPath(directory, stem, ext, fs.existsSync, path.join)`.
fn allocate_unique_media_path(directory: &str, stem: &str, ext: &str) -> String {
    let suffix = if ext.starts_with('.') || ext.is_empty() {
        ext.to_string()
    } else {
        format!(".{ext}")
    };
    let mut candidate = win32_join(&[directory, &format!("{stem}{suffix}")]);
    let mut index = 1;
    while Path::new(&candidate).exists() {
        index += 1;
        candidate = win32_join(&[directory, &format!("{stem}_{index}{suffix}")]);
    }
    candidate
}

/// `allocateTrimOutputPath(source)`.
fn allocate_trim_output_path(source: &str) -> String {
    let (dir, name, ext) = win32_parse(source);
    allocate_unique_media_path(&dir, &format!("{name}_TRIM"), &ext)
}

// ---------------------------------------------------------------------------
// startVideoTrim / processTrim
// ---------------------------------------------------------------------------

/// `String(media.path)` for a media row value.
fn media_path_string(media: &Value) -> String {
    match media.get("path") {
        None => "undefined".to_string(),
        Some(Value::Null) => "null".to_string(),
        Some(v) => js_string_non_null(v),
    }
}

/// `startVideoTrim(db, input)`: validate the media row, create a `queued` job,
/// register its cancellation flag, spawn the background trim, and return the job
/// snapshot (the `queued` state) synchronously.
pub fn start_video_trim(
    conn: &Connection,
    id: i64,
    path: &str,
    start_seconds: f64,
    end_seconds: f64,
) -> Result<Value, String> {
    let media = media_repo::find_by_id(conn, id).map_err(|e| e.to_string())?;
    let media = media.ok_or_else(|| format!("Media {id} not found"))?;
    if media_path_string(&media) != path {
        return Err(format!("Media path mismatch for {id}"));
    }
    if is_virtual_zip_path_raw(path) {
        return Err("Files inside ZIP archives cannot be trimmed".to_string());
    }

    let job_id = random_uuid();
    let created_at = crate::runtime::now_ms();

    let mut job = Map::new();
    job.insert("id".into(), Value::String(job_id.clone()));
    job.insert("status".into(), Value::String("queued".into()));
    job.insert("mediaId".into(), Value::from(id));
    job.insert("originalPath".into(), Value::String(path.to_string()));
    job.insert("startSeconds".into(), js_number_value(start_seconds));
    job.insert("endSeconds".into(), js_number_value(end_seconds));
    job.insert("progress".into(), Value::from(0));
    job.insert("createdAt".into(), Value::from(created_at));

    let cancel = Arc::new(AtomicBool::new(false));
    // Node invokes `void (async () => { await processTrim(job, signal) … })()`
    // synchronously; invoking the async arrow runs `processTrim`'s own
    // synchronous prefix — `job.status = 'running'; job.progress = 0` (and the
    // `existsSync`/zip guards, which only throw) — inline, because its first
    // `await` is `ffprobe(source)`. A synchronous throw there rejects the
    // promise and the `catch` that writes `error` runs on a later microtask. So
    // by the time the controller serializes the response the job is already
    // `running`, and the `queued` state is never observable externally. We
    // therefore apply that transition here, before returning the snapshot.
    let returned = {
        let mut st = state().lock().unwrap();
        st.jobs.insert(job_id.clone(), Value::Object(job));
        st.cancels.insert(job_id.clone(), cancel.clone());
        if let Some(Value::Object(m)) = st.jobs.get_mut(&job_id) {
            m.insert("status".into(), Value::String("running".into()));
            m.insert("progress".into(), Value::from(0));
        }
        st.jobs.get(&job_id).cloned().unwrap_or(Value::Null)
    };

    let bg_id = job_id.clone();
    let bg_original = path.to_string();
    std::thread::spawn(move || {
        run_trim_job(bg_id, bg_original, start_seconds, end_seconds, cancel);
    });

    Ok(returned)
}

/// The background task body: run `processTrim`, then apply the `catch`/`finally`
/// from Node's `void (async () => …)()` wrapper.
fn run_trim_job(job_id: String, original: String, start: f64, end: f64, cancel: Arc<AtomicBool>) {
    if let Err(error) = process_trim(&job_id, &original, start, end, &cancel) {
        let aborted = cancel.load(Ordering::SeqCst);
        let status = if aborted { "cancelled" } else { "error" };
        let mut message = error;
        if aborted && message == "Conversion cancelled" {
            message = "Trim cancelled".to_string();
        }
        with_job(&job_id, |job| {
            job.insert("status".into(), Value::String(status.into()));
            job.insert("error".into(), Value::String(message));
        });
    }
    // `finally { controllers.delete(job.id) }`.
    state().lock().unwrap().cancels.remove(&job_id);
}

/// `processTrim(job, signal)`.
fn process_trim(
    job_id: &str,
    original: &str,
    start_seconds: f64,
    end_seconds: f64,
    cancel: &Arc<AtomicBool>,
) -> Result<(), String> {
    with_job(job_id, |job| {
        job.insert("status".into(), Value::String("running".into()));
        job.insert("progress".into(), Value::from(0));
    });

    let source = original;
    if !Path::new(source).exists() {
        return Err("Source file not found".to_string());
    }
    if is_virtual_zip_path_raw(source) {
        return Err("Files inside ZIP archives cannot be trimmed".to_string());
    }

    // `probe = await ffprobe(source); sourceDuration = resolveFfprobeDuration(…)`.
    let source_duration = ffprobe::resolve_media_duration(source)?;
    // `if (!sourceDuration || sourceDuration <= 0) …` (NaN/0/neg).
    if source_duration.is_nan() || source_duration <= 0.0 {
        return Err("Source has no usable duration".to_string());
    }

    let range = normalize_trim_range(start_seconds, end_seconds, source_duration);
    if !can_apply_trim(range.start, range.end, source_duration) {
        return Err("Choose a start and end inside the video".to_string());
    }

    with_job(job_id, |job| {
        job.insert("startSeconds".into(), js_number_value(range.start));
        job.insert("endSeconds".into(), js_number_value(range.end));
    });

    let output = allocate_trim_output_path(source);
    let (out_dir, out_name, out_ext) = win32_parse(&output);
    let temp_ext = if out_ext.is_empty() { ".mp4" } else { &out_ext };
    let temp = win32_join(&[
        &out_dir,
        &format!(".mc-trim-{}{}", random_uuid(), temp_ext),
    ]);

    let result = match ffmpeg::trim_video_file(source, &temp, range.start, range.duration, cancel) {
        Ok(v) => v,
        Err(e) => {
            // `catch { if (fs.existsSync(temp)) try { fs.unlinkSync(temp) } catch {}; throw }`.
            if Path::new(&temp).exists() {
                let _ = std::fs::remove_file(&temp);
            }
            return Err(e);
        }
    };
    let (result_output, fallback) = result;

    let result_ext_raw = js_extname(&result_output);
    let result_ext = if result_ext_raw.is_empty() {
        out_ext.clone()
    } else {
        result_ext_raw.to_string()
    };
    let dest_path = if result_ext.to_lowercase() == out_ext.to_lowercase() {
        output.clone()
    } else {
        allocate_unique_media_path(&out_dir, &out_name, &result_ext)
    };

    std::fs::rename(&result_output, &dest_path).map_err(|e| e.to_string())?;

    with_job(job_id, |job| {
        job.insert("outputPath".into(), Value::String(dest_path));
        job.insert("fallback".into(), Value::from(fallback));
        job.insert("progress".into(), Value::from(100));
        job.insert("status".into(), Value::String("done".into()));
    });
    Ok(())
}

/// `getVideoTrimJob(id)` → the job snapshot or `null`.
pub fn get_video_trim_job(id: &str) -> Option<Value> {
    state().lock().unwrap().jobs.get(id).cloned()
}

/// `cancelVideoTrim(id)`: abort the controller if present. Returns `false` for an
/// unknown or already-finished job (its controller was removed in the `finally`).
pub fn cancel_video_trim(id: &str) -> bool {
    let st = state().lock().unwrap();
    match st.cancels.get(id) {
        Some(flag) => {
            flag.store(true, Ordering::SeqCst);
            true
        }
        None => false,
    }
}

// ---------------------------------------------------------------------------
// deleteTrimOriginal (synchronous)
// ---------------------------------------------------------------------------

/// `deleteTrimOriginal(db, { id, originalPath, trimmedPath })`: adopt the trimmed
/// file as the media's canonical file, deleting the original. Returns the result
/// payload `{ id, path, basename, name, ext, duration?, filesize }`.
pub fn delete_trim_original(
    conn: &Connection,
    id: i64,
    original_path_in: &str,
    trimmed_path_in: &str,
) -> Result<Value, String> {
    let media = media_repo::find_by_id(conn, id).map_err(|e| e.to_string())?;
    let media = media.ok_or_else(|| format!("Media {id} not found"))?;

    let current_path = media_path_string_or_empty(&media);
    let original_path = original_path_in.to_string();
    let trimmed_path = trimmed_path_in.to_string();

    if trimmed_path.is_empty() || !Path::new(&trimmed_path).exists() {
        return Err("Trimmed file not found".to_string());
    }
    if current_path != original_path && current_path != trimmed_path {
        return Err(format!("Media path mismatch for {id}"));
    }

    let parsed = crate::controllers::media::parse_media_file_path(&trimmed_path);
    let filesize = std::fs::metadata(&trimmed_path)
        .map_err(|e| e.to_string())?
        .len() as i64;
    let duration = ffprobe::resolve_media_duration(&trimmed_path)?;

    if !original_path.is_empty()
        && original_path != trimmed_path
        && Path::new(&original_path).exists()
    {
        let deleted = match unlink_resolved_path(&original_path) {
            UnlinkOutcome::Deleted => true,
            UnlinkOutcome::NotFound => false,
            UnlinkOutcome::Error(e) => return Err(e),
        };
        if !deleted && Path::new(&original_path).exists() {
            return Err("Original file could not be deleted".to_string());
        }
    }

    // `mediaRepo.updateById(id, { ...parsed, filesize, contentHash:'', oshash:'',
    //   visualHash:'', visualHashTiles:'' })` (not silent → bumps `updatedAt`).
    let mut update = parsed.clone();
    update.insert("filesize".into(), Value::from(filesize));
    update.insert("contentHash".into(), Value::String(String::new()));
    update.insert("oshash".into(), Value::String(String::new()));
    update.insert("visualHash".into(), Value::String(String::new()));
    update.insert("visualHashTiles".into(), Value::String(String::new()));
    media_repo::update_by_id(conn, id, &update, false)?;

    // `if (duration && duration > 0) videoMetadataRepo.updateByMediaId(id, {duration})`.
    if duration.is_finite() && duration > 0.0 {
        let mut vm = Map::new();
        vm.insert("duration".into(), js_number_value(duration));
        video_metadata_repo::update_by_media_id(conn, id, &vm).map_err(|e| e.to_string())?;
    }

    // `invalidateMediaDerivedCaches()` — the Rust backend holds no such process
    // cache, so there is nothing to invalidate.

    // Return `{ id, path, basename, name, ext, duration: duration || undefined,
    //   filesize }` in that key order. `duration || undefined` drops a 0/NaN.
    let mut out = Map::new();
    out.insert("id".into(), Value::from(id));
    out.insert("path".into(), parsed.get("path").cloned().unwrap_or(Value::Null));
    out.insert(
        "basename".into(),
        parsed.get("basename").cloned().unwrap_or(Value::Null),
    );
    out.insert("name".into(), parsed.get("name").cloned().unwrap_or(Value::Null));
    out.insert("ext".into(), parsed.get("ext").cloned().unwrap_or(Value::Null));
    if duration.is_finite() && duration != 0.0 {
        out.insert("duration".into(), js_number_value(duration));
    }
    out.insert("filesize".into(), Value::from(filesize));
    Ok(Value::Object(out))
}

/// `String(media.path || '')`.
fn media_path_string_or_empty(media: &Value) -> String {
    match media.get("path") {
        None | Some(Value::Null) => String::new(),
        Some(Value::Bool(false)) => String::new(),
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => String::new(),
        Some(Value::String(s)) if s.is_empty() => String::new(),
        Some(v) => js_string_non_null(v),
    }
}

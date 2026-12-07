//! Functional port of `api/services/videoConversionService.ts`: the async
//! video-conversion job subsystem (`startVideoConversion`, `getVideoConversionJob`,
//! `cancelVideoConversion`, `cancelAllVideoConversions`).
//!
//! Like `video_trim`, Node keeps two module-level `Map`s (`jobs` and
//! `controllers`); here a single process-wide [`ConvState`] behind a `Mutex` holds
//! the job snapshots (as ordered JSON objects, so the serialized key order matches
//! V8's insertion order) and the per-job cancellation flags. The conversion runs
//! on a detached `std::thread`.
//!
//! One difference from trim: when `deleteOriginal` succeeds for an item, Node's
//! background task writes the media row (`repo.updateById(item.id, parsed,
//! {silent: true})`). The background thread here cannot borrow the request's
//! connection, so it is given the sqlite path and opens its own read-write
//! connection for that single update.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::{Map, Value};

use crate::paths::{win32_basename, win32_join};
use crate::repositories::media as media_repo;
use crate::services::ffmpeg;
use crate::services::ffprobe;
use crate::validation::{js_extname, js_string_non_null, js_to_number};

// ---------------------------------------------------------------------------
// Options
// ---------------------------------------------------------------------------

/// The validated `ConversionOptionsRequestSchema`. `resolution` is `None` for
/// `'original'`, else the target height (one of 2160/1080/720/480).
pub struct ConvOptions {
    pub codec: String, // 'auto' | 'hevc' | 'h264'
    pub resolution: Option<i64>,
    pub quality: String, // 'economy' | 'balanced' | 'quality'
    pub destination: String,
    pub delete_original: bool,
}

// ---------------------------------------------------------------------------
// Global job state (Node: `const jobs = new Map()`, `const controllers = …`)
// ---------------------------------------------------------------------------

struct ConvState {
    jobs: HashMap<String, Value>,
    cancels: HashMap<String, Arc<AtomicBool>>,
}

fn state() -> &'static Mutex<ConvState> {
    static S: OnceLock<Mutex<ConvState>> = OnceLock::new();
    S.get_or_init(|| {
        Mutex::new(ConvState {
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

/// Apply `f` to the `idx`-th item object of the stored job (no-op if gone).
fn with_item<F: FnOnce(&mut Map<String, Value>)>(job_id: &str, idx: usize, f: F) {
    let mut st = state().lock().unwrap();
    if let Some(Value::Object(job)) = st.jobs.get_mut(job_id) {
        if let Some(Value::Array(items)) = job.get_mut("items") {
            if let Some(Value::Object(item)) = items.get_mut(idx) {
                f(item);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Small helpers (shared shape with video_trim)
// ---------------------------------------------------------------------------

/// `randomUUID()` stand-in: a v4-shaped hex string, unique per call (used only as
/// a harness-normalized job id and short-lived temp filenames).
pub(crate) fn random_uuid() -> String {
    static CTR: AtomicU64 = AtomicU64::new(0);
    let c = CTR.fetch_add(1, Ordering::Relaxed);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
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
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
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

/// `path.win32.parse(p).name`: the basename with its final extension removed.
fn parse_name(p: &str) -> String {
    let base = win32_basename(p);
    let ext = js_extname(&base);
    if ext.is_empty() {
        base
    } else {
        base[..base.len() - ext.len()].to_string()
    }
}

/// `Number(x) || 0` for a JSON field value — NaN/0/±0 collapse to 0.
fn number_field_or_zero(stream: &Value, key: &str) -> f64 {
    match stream.get(key) {
        None | Some(Value::Null) => 0.0,
        Some(v) => {
            let n = js_to_number(v);
            if n.is_finite() && n != 0.0 {
                n
            } else {
                0.0
            }
        }
    }
}

/// `readability` via `fs.accessSync(source, R_OK)` — on this platform a readable
/// file simply opens.
fn is_readable(path: &str) -> bool {
    std::fs::File::open(path).is_ok()
}

/// `writability` via `fs.accessSync(destination, W_OK)` for a directory: probe by
/// creating and removing a throwaway file inside it.
fn is_dir_writable(dir: &str) -> bool {
    let probe = win32_join(&[dir, &format!(".mc-wtest-{}", random_uuid())]);
    match std::fs::File::create(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

// ---------------------------------------------------------------------------
// Pure helpers ported verbatim from the service
// ---------------------------------------------------------------------------

/// `uniqueOutput(destination, source, codec)`: `<name>_<CODEC>.mp4` in
/// `destination`, with `_2`, `_3`, … appended on collision.
fn unique_output(destination: &str, source: &str, codec: &str) -> String {
    let stem = format!("{}_{}", parse_name(source), codec.to_uppercase());
    let mut candidate = win32_join(&[destination, &format!("{stem}.mp4")]);
    let mut n = 1;
    while Path::new(&candidate).exists() {
        n += 1;
        candidate = win32_join(&[destination, &format!("{stem}_{n}.mp4")]);
    }
    candidate
}

/// `estimateOutputSizeBytes(sourceSizeBytes, sourceHeight, resolution, codec,
/// quality)`. `codec` here is already the effective encode codec (`auto` mapped to
/// `h264`). `resolution` is `None` for `original`.
fn estimate_output_size_bytes(
    source_size_bytes: f64,
    source_height: f64,
    resolution: Option<i64>,
    codec: &str,
    quality: &str,
) -> i64 {
    let target_height = match resolution {
        None => source_height,
        Some(h) => source_height.min(h as f64),
    };
    let dimension_factor = if source_height > 0.0 {
        (target_height / source_height).powf(1.5).min(1.0)
    } else {
        1.0
    };
    let codec_factor = if codec == "hevc" { 0.62 } else { 0.82 };
    let quality_factor = match quality {
        "economy" => 0.72,
        "quality" => 1.35,
        _ => 1.0, // balanced
    };
    (source_size_bytes * dimension_factor * codec_factor * quality_factor)
        .round()
        .max(1.0) as i64
}

/// `validateOutput(filePath, probe, codec)`.
fn validate_output(file_path: &str, probe: &Value, codec: &str) -> Result<(), String> {
    let streams = probe.get("streams").and_then(|v| v.as_array());
    let find_stream = |kind: &str| -> Option<&Value> {
        streams.and_then(|arr| {
            arr.iter()
                .find(|s| s.get("codec_type").and_then(|v| v.as_str()) == Some(kind))
        })
    };
    let video = ffprobe::find_primary_video_stream(probe.get("streams"));
    let audio = find_stream("audio");

    // `String((probe.format)?.format_name || '')`.
    let format_name = match probe.get("format").and_then(|f| f.get("format_name")) {
        None | Some(Value::Null) => String::new(),
        Some(v) => js_string_non_null(v),
    };
    // `Number(probe.format?.duration)`.
    let duration = match probe.get("format").and_then(|f| f.get("duration")) {
        None => f64::NAN,
        Some(v) => js_to_number(v),
    };

    if !format_name.split(',').any(|p| p == "mp4") {
        return Err("Converted file is not an MP4".to_string());
    }
    let video_ok = video
        .and_then(|v| v.get("codec_name"))
        .and_then(|c| c.as_str())
        == Some(codec);
    if video.is_none() || !video_ok {
        return Err(format!("Converted file is not {codec}"));
    }
    if let Some(a) = audio {
        if a.get("codec_name").and_then(|c| c.as_str()) != Some("aac") {
            return Err("Converted audio is not AAC".to_string());
        }
    }
    let size_nonzero = std::fs::metadata(file_path).map(|m| m.len()).unwrap_or(0) != 0;
    if !duration.is_finite() || duration <= 0.0 || !size_nonzero {
        return Err("Converted file has no usable duration or size".to_string());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// startVideoConversion / processItem
// ---------------------------------------------------------------------------

/// `startVideoConversion(db, inputs, options)`: run the dead-code guards, create a
/// `queued` job, register its cancellation flag, apply the synchronous
/// `running` transition (see the trim-service note on why the HTTP response shows
/// `running`, never `queued`), spawn the background conversion, and return the
/// job snapshot.
pub fn start_video_conversion(
    inputs: Vec<(i64, String)>,
    options: ConvOptions,
    db_path: String,
) -> Result<Value, String> {
    // These mirror the `startVideoConversion` throws. The route schema already
    // enforces them, so they are effectively unreachable, but ported for fidelity.
    if inputs.is_empty() {
        return Err("At least one video is required".to_string());
    }
    if !matches!(options.codec.as_str(), "auto" | "hevc" | "h264") {
        return Err("Unsupported conversion codec".to_string());
    }
    match options.resolution {
        None => {}
        Some(h) if [2160, 1080, 720, 480].contains(&h) => {}
        _ => return Err("Unsupported conversion resolution".to_string()),
    }
    if !matches!(options.quality.as_str(), "economy" | "balanced" | "quality") {
        return Err("Unsupported conversion quality".to_string());
    }
    if !crate::paths::win32_is_absolute(&options.destination) {
        return Err("Destination must be an absolute path".to_string());
    }

    let job_id = random_uuid();
    let created_at = crate::runtime::now_ms();

    // items: inputs.map((i) => ({ ...i, status: 'queued', progress: 0 }))
    let mut items: Vec<Value> = Vec::with_capacity(inputs.len());
    for (id, path) in &inputs {
        let mut it = Map::new();
        it.insert("id".into(), Value::from(*id));
        it.insert("path".into(), Value::String(path.clone()));
        it.insert("status".into(), Value::String("queued".into()));
        it.insert("progress".into(), Value::from(0));
        items.push(Value::Object(it));
    }

    // job: { id, status: 'queued', items, createdAt }
    let mut job = Map::new();
    job.insert("id".into(), Value::String(job_id.clone()));
    job.insert("status".into(), Value::String("queued".into()));
    job.insert("items".into(), Value::Array(items));
    job.insert("createdAt".into(), Value::from(created_at));

    let cancel = Arc::new(AtomicBool::new(false));
    // Node's `void (async () => { job.status = 'running'; for (…) … })()` runs its
    // synchronous prefix inline before the start function returns: `job.status =
    // 'running'`, then the first iteration enters `processItem`, whose own
    // synchronous prefix (`item.status = 'running'; item.progress = 0`, plus the
    // existsSync/accessSync guards that only throw) runs up to its first `await`
    // (`ffprobe`). So the serialized response always shows the job `running` and
    // `items[0]` `running`; the rest stay `queued`. Apply that here before cloning
    // the snapshot.
    let returned = {
        let mut st = state().lock().unwrap();
        st.jobs.insert(job_id.clone(), Value::Object(job));
        st.cancels.insert(job_id.clone(), cancel.clone());
        if let Some(Value::Object(j)) = st.jobs.get_mut(&job_id) {
            j.insert("status".into(), Value::String("running".into()));
            if let Some(Value::Array(items)) = j.get_mut("items") {
                if let Some(Value::Object(first)) = items.get_mut(0) {
                    first.insert("status".into(), Value::String("running".into()));
                    first.insert("progress".into(), Value::from(0));
                }
            }
        }
        st.jobs.get(&job_id).cloned().unwrap_or(Value::Null)
    };

    let bg_id = job_id.clone();
    std::thread::spawn(move || {
        run_conversion_job(bg_id, inputs, options, db_path, cancel);
    });

    Ok(returned)
}

/// The background task body: the `for (const item of job.items)` loop plus the
/// final `job.status = aborted ? 'cancelled' : 'done'` and `controllers.delete`.
fn run_conversion_job(
    job_id: String,
    inputs: Vec<(i64, String)>,
    options: ConvOptions,
    db_path: String,
    cancel: Arc<AtomicBool>,
) {
    for (idx, (id, path)) in inputs.iter().enumerate() {
        // `if (controller.signal.aborted) { item.status = 'cancelled'; continue }`.
        if cancel.load(Ordering::SeqCst) {
            with_item(&job_id, idx, |it| {
                it.insert("status".into(), Value::String("cancelled".into()));
            });
            continue;
        }
        if let Err(error) = process_item(&job_id, idx, *id, path, &options, &db_path, &cancel) {
            let aborted = cancel.load(Ordering::SeqCst);
            let status = if aborted { "cancelled" } else { "error" };
            with_item(&job_id, idx, |it| {
                it.insert("status".into(), Value::String(status.into()));
                it.insert("error".into(), Value::String(error.clone()));
            });
        }
    }
    let final_status = if cancel.load(Ordering::SeqCst) {
        "cancelled"
    } else {
        "done"
    };
    with_job(&job_id, |j| {
        j.insert("status".into(), Value::String(final_status.into()));
    });
    state().lock().unwrap().cancels.remove(&job_id);
}

/// `processItem(db, job, item, options, signal)`.
#[allow(clippy::too_many_arguments)]
fn process_item(
    job_id: &str,
    idx: usize,
    item_id: i64,
    source: &str,
    options: &ConvOptions,
    db_path: &str,
    cancel: &Arc<AtomicBool>,
) -> Result<(), String> {
    // `item.status = 'running'; item.progress = 0`.
    with_item(job_id, idx, |it| {
        it.insert("status".into(), Value::String("running".into()));
        it.insert("progress".into(), Value::from(0));
    });

    if !Path::new(source).exists() {
        return Err("Source file not found".to_string());
    }
    if !is_readable(source) {
        return Err("Source file is not readable. On macOS, grant the server terminal or Node Full Disk Access / Files and Folders permission.".to_string());
    }

    // `probeInput(source)`: must have a video stream.
    let probe = ffprobe::probe_json(source)?;
    // `findPrimaryVideoStream` skips embedded cover art.
    let source_video = ffprobe::find_primary_video_stream(probe.get("streams"));
    if source_video.is_none() {
        return Err("Source is not a usable video".to_string());
    }

    // `resolveFfprobeDuration(source, probe.format?.duration)`.
    let duration = ffprobe::resolve_media_duration(source)?;
    if duration.is_nan() || duration <= 0.0 {
        return Err("Source has no usable duration".to_string());
    }

    // `estimateOutputSizeBytes(statSync(source).size, Number(sourceVideo?.height)
    //   || 0, resolution, codec === 'auto' ? 'h264' : codec, quality)`.
    let source_size = std::fs::metadata(source).map(|m| m.len()).unwrap_or(0) as f64;
    let source_height = source_video.map(|v| number_field_or_zero(v, "height")).unwrap_or(0.0);
    let estimate_codec = if options.codec == "auto" {
        "h264"
    } else {
        options.codec.as_str()
    };
    let estimated = estimate_output_size_bytes(
        source_size,
        source_height,
        options.resolution,
        estimate_codec,
        &options.quality,
    );
    with_item(job_id, idx, |it| {
        it.insert("estimatedSizeBytes".into(), Value::from(estimated));
    });

    // `fs.mkdirSync(destination, {recursive: true})` + `accessSync(…, W_OK)`.
    std::fs::create_dir_all(&options.destination).map_err(|e| e.to_string())?;
    if !is_dir_writable(&options.destination) {
        return Err("Destination folder is not writable. Check the folder permissions and macOS Files and Folders access.".to_string());
    }

    // `codecs = codec === 'auto' ? ['hevc','h264'] : [codec]`.
    let codecs: Vec<&str> = if options.codec == "auto" {
        vec!["hevc", "h264"]
    } else {
        vec![options.codec.as_str()]
    };
    let mut last_error: Option<String> = None;
    for attempt in 0..codecs.len() {
        let codec = codecs[attempt];
        let output = unique_output(&options.destination, source, codec);
        let temp = format!("{}.{}.part", output, random_uuid());

        let attempt_result: Result<(), String> = (|| {
            ffmpeg::convert_video_file(
                source,
                &temp,
                codec,
                options.resolution,
                &options.quality,
                Some(duration),
                cancel,
            )?;
            let out_probe = ffprobe::probe_json(&temp)?;
            validate_output(&temp, &out_probe, codec)?;
            std::fs::rename(&temp, &output).map_err(|e| e.to_string())?;

            // `if (options.deleteOriginal) { try unlink(source) … catch warning }`.
            let mut original_deleted = false;
            if options.delete_original {
                match std::fs::remove_file(source) {
                    Ok(()) => original_deleted = true,
                    Err(_) => {
                        with_item(job_id, idx, |it| {
                            it.insert(
                                "warning".into(),
                                Value::String(
                                    "Converted, but original could not be deleted".into(),
                                ),
                            );
                        });
                    }
                }
            }
            // `if (originalDeleted) { repo.updateById(item.id, parseMediaFilePath(
            //   output), {silent: true}); invalidateMediaDerivedCaches() }`.
            if original_deleted {
                if let Ok(conn) = crate::db::open_rw(db_path) {
                    let parsed = crate::controllers::media::parse_media_file_path(&output);
                    let _ = media_repo::update_by_id(&conn, item_id, &parsed, true);
                }
            }

            let out_size = std::fs::metadata(&output).map(|m| m.len()).unwrap_or(0) as i64;
            let fallback = attempt > 0;
            let output_for_item = output.clone();
            let codec_owned = codec.to_string();
            with_item(job_id, idx, |it| {
                it.insert("outputPath".into(), Value::String(output_for_item));
                it.insert("outputSizeBytes".into(), Value::from(out_size));
                it.insert("codec".into(), Value::String(codec_owned));
                it.insert("fallback".into(), Value::Bool(fallback));
                it.insert("progress".into(), Value::from(100));
                it.insert("status".into(), Value::String("done".into()));
            });
            Ok(())
        })();

        match attempt_result {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_error = Some(e.clone());
                // `if (fs.existsSync(temp)) fs.unlinkSync(temp)`.
                if Path::new(&temp).exists() {
                    let _ = std::fs::remove_file(&temp);
                }
                // `if (signal.aborted) throw Error('Conversion cancelled')`.
                if cancel.load(Ordering::SeqCst) {
                    return Err("Conversion cancelled".to_string());
                }
                // `if (attempt + 1 >= codecs.length) throw error`.
                if attempt + 1 >= codecs.len() {
                    return Err(e);
                }
            }
        }
    }
    Err(last_error.unwrap_or_else(|| "Conversion failed".to_string()))
}

// ---------------------------------------------------------------------------
// getVideoConversionJob / cancelVideoConversion / cancelAllVideoConversions
// ---------------------------------------------------------------------------

/// `getVideoConversionJob(id)` → the job snapshot or `null`.
pub fn get_video_conversion_job(id: &str) -> Option<Value> {
    state().lock().unwrap().jobs.get(id).cloned()
}

/// `cancelVideoConversion(id)`: abort if the controller is still present. Returns
/// `false` for an unknown or already-finished job.
pub fn cancel_video_conversion(id: &str) -> bool {
    let st = state().lock().unwrap();
    match st.cancels.get(id) {
        Some(flag) => {
            flag.store(true, Ordering::SeqCst);
            true
        }
        None => false,
    }
}

/// `cancelAllVideoConversions()`: abort every live controller, returning the count.
pub fn cancel_all_video_conversions() -> i64 {
    let st = state().lock().unwrap();
    let mut cancelled = 0i64;
    for flag in st.cancels.values() {
        flag.store(true, Ordering::SeqCst);
        cancelled += 1;
    }
    cancelled
}

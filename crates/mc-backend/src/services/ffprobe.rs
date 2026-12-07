//! ffprobe-backed media-metadata engine — the functional port of the Node
//! backend's `api/utils/ffmpeg.ts` + `api/utils/ffprobeMath.ts` +
//! `api/services/videoMetadataProbe.ts` + `api/services/audioId3Tags.ts` +
//! `api/services/mediaSystemDates.ts`.
//!
//! It shells out to the `ffprobe` binary (resolved from `FFPROBE_PATH`, the
//! bundled `ffprobe-static`, or the system `PATH`) exactly as the Node backend
//! does, and reproduces the numeric coercions (`Number(...)`, finite checks,
//! frame-rate parsing, bitrate estimation) and the creation-time resolution
//! (ffprobe tags → filesystem birthtime/mtime) that the Node metadata path
//! applies. Pure arithmetic + process I/O: no ffmpeg *decoding* is done here.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, UNIX_EPOCH};

use regex::Regex;
use serde_json::Value;

use crate::validation::{js_string_non_null, js_string_to_number, js_to_number};

// ---------------------------------------------------------------------------
// Returned metadata shapes
// ---------------------------------------------------------------------------

/// `probeVideoMetadata` result. `width`/`height`/`codec`/`fps` are `None` when
/// the corresponding ffprobe field was absent/invalid (the Node object omits
/// the key, and the drizzle write then omits the column).
pub struct VideoMeta {
    pub duration: i64,
    pub bitrate: i64,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub codec: Option<String>,
    pub fps: Option<i64>,
}

/// `getAudioMetadata` result. `bitrate`/`codec` are `None` when absent; the
/// id3 fields are `None` for a missing/blank tag (the Node controller writes
/// `title || null`, i.e. the column is set to NULL — represented here by
/// writing `Value::Null` for a `None` id3 field at the call site).
pub struct AudioMeta {
    pub duration: i64,
    pub bitrate: Option<i64>,
    pub codec: Option<String>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
}

// ---------------------------------------------------------------------------
// Binary resolution (api/utils/ffmpegPaths.ts)
// ---------------------------------------------------------------------------

fn platform_triplet() -> (&'static str, &'static str, &'static str) {
    let plat = if cfg!(target_os = "windows") {
        "win32"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    };
    let arch = if cfg!(target_arch = "x86_64") {
        "x64"
    } else if cfg!(target_arch = "aarch64") {
        "arm64"
    } else if cfg!(target_arch = "x86") {
        "ia32"
    } else {
        "x64"
    };
    let ext = if cfg!(target_os = "windows") {
        ".exe"
    } else {
        ""
    };
    (plat, arch, ext)
}

/// `resolveBundledBinary`: look for `node_modules/ffprobe-static/bin/{plat}/
/// {arch}/ffprobe{ext}` under a few candidate roots, preferring an
/// `app.asar.unpacked` copy, like Electron's packaged layout.
fn bundled_ffprobe() -> Option<PathBuf> {
    let (plat, arch, ext) = platform_triplet();
    let rel = format!("node_modules/ffprobe-static/bin/{plat}/{arch}/ffprobe{ext}");
    // Native separators, so error messages quoting the binary path match Node's
    // `path.join` output (`...\node_modules\ffprobe-static\...` on Windows).
    let rel = rel.replace('/', std::path::MAIN_SEPARATOR_STR);

    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(f) = std::env::var("MC_APP_FOLDER") {
        if !f.is_empty() {
            roots.push(PathBuf::from(f));
        }
    }
    if let Some(res) = crate::services::embedding_model::resources_path() {
        roots.push(res);
    }
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd);
    }
    if let Ok(exe) = std::env::current_exe() {
        // Walk a few ancestors of the executable, covering `resources/app` and
        // the repo root in dev builds.
        let mut cur = exe.parent();
        let mut hops = 0;
        while let Some(dir) = cur {
            roots.push(dir.to_path_buf());
            hops += 1;
            if hops >= 6 {
                break;
            }
            cur = dir.parent();
        }
    }

    for root in roots {
        // Prefer the `app.asar.unpacked` location when the root is inside an asar.
        let unpacked = {
            let s = root.to_string_lossy().replace("app.asar", "app.asar.unpacked");
            PathBuf::from(s).join(&rel)
        };
        if unpacked.is_file() {
            return Some(unpacked);
        }
        let direct = root.join(&rel);
        if direct.is_file() {
            return Some(direct);
        }
    }
    None
}

/// `getFfprobePath()`: `FFPROBE_PATH` if it exists on disk, else the bundled
/// static binary, else the bare name `ffprobe` (resolved via `PATH`).
pub(crate) fn ffprobe_binary() -> PathBuf {
    if let Ok(p) = std::env::var("FFPROBE_PATH") {
        if !p.is_empty() && Path::new(&p).exists() {
            return PathBuf::from(p);
        }
    }
    if let Some(b) = bundled_ffprobe() {
        return b;
    }
    PathBuf::from("ffprobe")
}

// ---------------------------------------------------------------------------
// Process runner (api/utils/ffmpeg.ts runProcess)
// ---------------------------------------------------------------------------

/// `runProcess(binary, args)`: resolve `{stdout, stderr}` on exit code 0, else
/// an error built from the last meaningful stderr lines (progress lines
/// filtered out), falling back to `"{binary} exited with code {code}"`.
pub(crate) fn run_process(binary: &Path, args: &[&str]) -> Result<(String, String), String> {
    let output = Command::new(binary)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| e.to_string())?;

    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();

    if output.status.success() {
        return Ok((stdout, stderr));
    }

    let meaningful: Vec<&str> = stderr
        .split('\n')
        .map(|l| l.trim_end_matches('\r').trim())
        .filter(|l| !l.is_empty())
        .filter(|l| {
            !(l.starts_with("frame=") || l.contains("out_time_") || l.starts_with("progress="))
        })
        .collect();
    let detail = if meaningful.is_empty() {
        String::new()
    } else {
        let start = meaningful.len().saturating_sub(8);
        meaningful[start..].join("\n")
    };

    if !detail.is_empty() {
        Err(detail)
    } else {
        match output.status.code() {
            Some(c) => Err(format!("{} exited with code {}", binary.display(), c)),
            None => Err(format!("{} exited with code null", binary.display())),
        }
    }
}

// ---------------------------------------------------------------------------
// ffprobe invocation + payload reading
// ---------------------------------------------------------------------------

/// `ffprobe(path)`: `-v quiet -print_format json -show_format -show_streams`,
/// then `JSON.parse`. The JS `normalizeFfprobePayload` numeric coercions are
/// applied at each read site below rather than reshaping the whole object.
fn ffprobe(path: &str) -> Result<Value, String> {
    // Non-filesystem inputs (stream URLs) and missing files skip the cache.
    let Some((key, signature)) = probe_cache_key(path) else {
        return ffprobe_uncached(path);
    };
    if let Some(hit) = probe_cache_get(&key, &signature) {
        return Ok(hit);
    }
    let result = ffprobe_uncached(path)?;
    probe_cache_put(key, signature, result.clone());
    Ok(result)
}

// ---------------------------------------------------------------------------
// createFileProbeCache (api/utils/fileProbeCache.ts)
// ---------------------------------------------------------------------------

/// Node reuses one ffprobe result per file across import, system dates,
/// thumbnails and grids (120 s TTL, 256 entries, keyed by the resolved path and
/// invalidated when the file's size/timestamps change). Without it, adding one
/// video ran ffprobe three times (metadata, created-at, thumbnail seek).
/// Errors are not cached, matching Node.
const PROBE_CACHE_TTL: Duration = Duration::from_secs(120);
const PROBE_CACHE_MAX_ENTRIES: usize = 256;

struct ProbeCacheEntry {
    signature: String,
    expires: Instant,
    result: Value,
}

/// Insertion-ordered like the JS `Map`, so eviction drops the oldest entry.
fn probe_cache() -> &'static Mutex<Vec<(PathBuf, ProbeCacheEntry)>> {
    static CACHE: OnceLock<Mutex<Vec<(PathBuf, ProbeCacheEntry)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(Vec::new()))
}

fn system_time_nanos(t: std::io::Result<std::time::SystemTime>) -> u128 {
    t.ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// `(path.resolve(filePath), signature)`, or `None` when `stat` fails.
fn probe_cache_key(path: &str) -> Option<(PathBuf, String)> {
    let meta = std::fs::metadata(path).ok()?;
    let key = std::path::absolute(path).unwrap_or_else(|_| PathBuf::from(path));
    let signature = format!(
        "{}:{}:{}",
        meta.len(),
        system_time_nanos(meta.modified()),
        system_time_nanos(meta.created()),
    );
    Some((key, signature))
}

fn probe_cache_get(key: &Path, signature: &str) -> Option<Value> {
    let cache = probe_cache().lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    cache
        .iter()
        .find(|(k, e)| k == key && e.signature == signature && e.expires > now)
        .map(|(_, e)| e.result.clone())
}

fn probe_cache_put(key: PathBuf, signature: String, result: Value) {
    let mut cache = probe_cache().lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    cache.retain(|(k, e)| e.expires > now && *k != key);
    while cache.len() >= PROBE_CACHE_MAX_ENTRIES {
        cache.remove(0);
    }
    cache.push((
        key,
        ProbeCacheEntry {
            signature,
            expires: now + PROBE_CACHE_TTL,
            result,
        },
    ));
}

fn ffprobe_uncached(path: &str) -> Result<Value, String> {
    let bin = ffprobe_binary();
    let (stdout, _stderr) = run_process(
        &bin,
        &[
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
            path,
        ],
    )?;
    serde_json::from_str(&stdout).map_err(|e| e.to_string())
}

/// The raw `-show_format -show_streams` JSON, exposed for the video-conversion
/// service's `probeInput`/`validateOutput` (which inspect `streams[].codec_type`,
/// `codec_name`, `height` and `format.format_name`/`duration`). Node calls
/// `ffprobe()` then `normalizeFfprobePayload`, but the only fields read here are
/// passed through unchanged by that normalization, so the raw payload is
/// equivalent once the same `Number(...)` coercions are applied at the call site.
pub fn probe_json(path: &str) -> Result<Value, String> {
    ffprobe(path)
}

/// `format.duration` normalization: `null`/`''`/absent → 0, else `Number(raw)`;
/// a non-finite result → 0.
pub(crate) fn normalize_duration(v: Option<&Value>) -> f64 {
    let raw = match v {
        Some(x) => x,
        None => return 0.0,
    };
    let d = match raw {
        Value::Null => 0.0,
        Value::String(s) if s.is_empty() => 0.0,
        other => js_to_number(other),
    };
    if d.is_finite() {
        d
    } else {
        0.0
    }
}

/// `bit_rate`/`size` normalization: `null`/`''`/absent → `undefined`, else
/// `Number(raw)` when finite.
fn number_finite_opt(v: Option<&Value>) -> Option<f64> {
    let raw = v?;
    match raw {
        Value::Null => None,
        Value::String(s) if s.is_empty() => None,
        other => {
            let n = js_to_number(other);
            if n.is_finite() {
                Some(n)
            } else {
                None
            }
        }
    }
}

/// width/height/nb_frames normalization: `value != null ? Number(value) :
/// undefined`.
fn number_present_opt(v: Option<&Value>) -> Option<f64> {
    let raw = v?;
    if raw.is_null() {
        return None;
    }
    Some(js_to_number(raw))
}

// ---------------------------------------------------------------------------
// ffprobeMath.ts
// ---------------------------------------------------------------------------

/// `isUsableDuration(d)`: a finite number ≥ 1.
pub(crate) fn is_usable_duration(d: f64) -> bool {
    d.is_finite() && d >= 1.0
}

fn fraction_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(\d+(?:\.\d+)?)/(\d+(?:\.\d+)?)$").unwrap())
}

/// `parseFrameRate(rate)`: numeric → value if finite > 0; string → `num/den`
/// for an `N/D` form (both finite > 0), else `Number(text)` when finite > 0.
fn parse_frame_rate(rate: Option<&Value>) -> Option<f64> {
    let raw = rate?;
    match raw {
        Value::Null => None,
        Value::Number(n) => {
            let f = n.as_f64()?;
            if f.is_finite() && f > 0.0 {
                Some(f)
            } else {
                None
            }
        }
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                return None;
            }
            if let Some(caps) = fraction_re().captures(t) {
                if let (Ok(num), Ok(den)) =
                    (caps[1].parse::<f64>(), caps[2].parse::<f64>())
                {
                    if den > 0.0 && num > 0.0 && num.is_finite() && den.is_finite() {
                        return Some(num / den);
                    }
                }
            }
            let v = js_string_to_number(t)?;
            if v.is_finite() && v > 0.0 {
                Some(v)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// `resolveStreamFps(stream, dur)`: `ceil(avg||r frame rate)`, else
/// `ceil(nb_frames/dur)` when both are finite > 0.
pub(crate) fn resolve_stream_fps(stream: &Value, dur: f64) -> Option<i64> {
    let from_rate = parse_frame_rate(stream.get("avg_frame_rate"))
        .or_else(|| parse_frame_rate(stream.get("r_frame_rate")));
    if let Some(r) = from_rate {
        return Some(r.ceil() as i64);
    }
    let frames = number_present_opt(stream.get("nb_frames"))?;
    if frames.is_finite() && frames > 0.0 && dur.is_finite() && dur > 0.0 {
        return Some((frames / dur).ceil() as i64);
    }
    None
}

/// `estimateBitrate(size, dur)`: `round(size*8/dur)` when size finite > 0 and
/// dur usable.
fn estimate_bitrate(size: Option<f64>, dur: f64) -> Option<i64> {
    let s = size?;
    if !s.is_finite() || s <= 0.0 || !is_usable_duration(dur) {
        return None;
    }
    Some((s * 8.0 / dur).round() as i64)
}

/// JS truthiness of a JSON value (`Boolean(value)`).
fn js_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// `isAttachedPictureStream(stream)`: embedded cover art is reported as a video
/// stream (`disposition.attached_pic`); it is not the video itself.
pub(crate) fn is_attached_picture_stream(stream: &Value) -> bool {
    stream
        .get("disposition")
        .and_then(|d| d.get("attached_pic"))
        .is_some_and(js_truthy)
}

/// `findPrimaryVideoStream(streams)`: the first video stream that is not cover
/// art, else the first video stream. MP4/MKV files with cover art often list a
/// small JPEG/PNG "video" stream first, which made a 4K file show up as 720p.
pub(crate) fn find_primary_video_stream(streams: Option<&Value>) -> Option<&Value> {
    let streams = streams.and_then(Value::as_array)?;
    let is_video = |s: &&Value| s.get("codec_type").and_then(Value::as_str) == Some("video");
    streams
        .iter()
        .filter(is_video)
        .find(|s| !is_attached_picture_stream(s))
        .or_else(|| streams.iter().find(is_video))
}

/// `Number(value)` for an optional JSON value (`undefined` → `NaN`).
fn js_number_of(v: Option<&Value>) -> f64 {
    v.map(js_to_number).unwrap_or(f64::NAN)
}

/// `getStreamRotation(stream)`: rotation in degrees from the display matrix
/// (`side_data_list[].rotation`, newer ffprobe) or the legacy `tags.rotate`.
pub(crate) fn get_stream_rotation(stream: Option<&Value>) -> f64 {
    let Some(stream) = stream else { return 0.0 };
    if let Some(side_data) = stream.get("side_data_list").and_then(Value::as_array) {
        for entry in side_data {
            let rotation = js_number_of(entry.get("rotation"));
            if rotation.is_finite() && rotation != 0.0 {
                return rotation;
            }
        }
    }
    let tagged = js_number_of(stream.get("tags").and_then(|t| t.get("rotate")));
    if tagged.is_finite() {
        tagged
    } else {
        0.0
    }
}

/// `Math.round(x)`: halves round toward +Infinity.
fn js_math_round(x: f64) -> f64 {
    let floor = x.floor();
    if x - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }
}

/// `getStreamDisplayDimensions(stream)`: width/height as the video is shown.
/// Phones store portrait clips as landscape frames plus a 90° rotation, which
/// players (and thumbnails) apply, so the stored size follows it.
/// Values are `Number(x) || 0` (NaN → 0).
pub(crate) fn get_stream_display_dimensions(stream: Option<&Value>) -> (f64, f64) {
    let or_zero = |n: f64| if n.is_nan() { 0.0 } else { n };
    let width = or_zero(js_number_of(stream.and_then(|s| s.get("width"))));
    let height = or_zero(js_number_of(stream.and_then(|s| s.get("height"))));
    let quarter_turns = js_math_round(get_stream_rotation(stream) / 90.0);
    if quarter_turns.abs() % 2.0 == 1.0 {
        (height, width)
    } else {
        (width, height)
    }
}

/// `getVideoStreamDimensions(probe)` without the aspect ratio: the primary video
/// stream's display size when both sides are `> 0`, else `(0, 0)`.
pub(crate) fn get_video_stream_dimensions(probe: &Value) -> (f64, f64) {
    let (width, height) = get_stream_display_dimensions(find_primary_video_stream(probe.get("streams")));
    if width > 0.0 && height > 0.0 {
        (width, height)
    } else {
        (0.0, 0.0)
    }
}

/// `pickLastPtsFromCsv(stdout)`: the max finite `pts_time` (≥ 0) across the
/// first CSV field of every non-empty line, or `None`.
fn pick_last_pts_from_csv(stdout: &str) -> Option<f64> {
    let mut best: Option<f64> = None;
    for line in stdout.split('\n') {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let first = trimmed.split(',').next().unwrap_or("").trim();
        if let Some(v) = js_string_to_number(first) {
            if v.is_finite() && v >= 0.0 {
                best = Some(match best {
                    Some(b) if b >= v => b,
                    _ => v,
                });
            }
        }
    }
    best
}

/// `ffprobeDurationFromPackets(path)`: last packet pts of the first video
/// stream that is not cover art (`V:0`), falling back to the first audio stream (`a:0`).
fn ffprobe_duration_from_packets(path: &str) -> Option<f64> {
    let bin = ffprobe_binary();
    let read = |spec: &str| -> Option<f64> {
        let (stdout, _) = run_process(
            &bin,
            &[
                "-v",
                "error",
                "-select_streams",
                spec,
                "-show_entries",
                "packet=pts_time",
                "-of",
                "csv=p=0",
                "-read_intervals",
                "99%",
                path,
            ],
        )
        .ok()?;
        pick_last_pts_from_csv(&stdout)
    };
    // `V` skips attached pictures (cover art) that some MP4/MKV files store first.
    if let Some(v) = read("V:0") {
        return Some(v);
    }
    read("a:0")
}

/// `resolveFfprobeDuration(path, formatDuration)`: the format duration if
/// usable, else the packet-derived duration (`NaN` when unavailable).
pub(crate) fn resolve_ffprobe_duration(path: &str, format_duration: f64) -> f64 {
    if is_usable_duration(format_duration) {
        return format_duration;
    }
    ffprobe_duration_from_packets(path).unwrap_or(f64::NAN)
}

/// `resolveThumbnailSeekSeconds(duration, seekRatio)`:
/// `const n = Number(duration || 0); if (!isFinite(n) || n <= 0.1) return 1;`
/// `return Math.min(Math.max(n*seekRatio, 0), Math.max(n-0.1, 0));`
fn resolve_thumbnail_seek_seconds(duration: f64, seek_ratio: f64) -> f64 {
    // `duration || 0`: NaN/0 → 0.
    let n = if duration == 0.0 || duration.is_nan() {
        0.0
    } else {
        duration
    };
    if !n.is_finite() || n <= 0.1 {
        return 1.0;
    }
    let seek = (n * seek_ratio).max(0.0);
    let cap = (n - 0.1).max(0.0);
    seek.min(cap)
}

/// `extractVideoThumbnail`'s seek computation: `let seekSeconds = 1; try { const
/// { format } = await ffprobe(input); const duration = await
/// resolveFfprobeDuration(input, format.duration); seekSeconds =
/// resolveThumbnailSeekSeconds(duration, seekRatio); } catch {}`.
///
/// Any probe failure (or a missing `format`, which throws in JS when its
/// `.duration` is read) leaves `seekSeconds` at the default `1`.
pub(crate) fn thumbnail_seek_seconds(path: &str, seek_ratio: f64) -> f64 {
    let info = match ffprobe(path) {
        Ok(v) => v,
        Err(_) => return 1.0,
    };
    // JS destructures `{ format }` then reads `format.duration`; a missing
    // `format` throws → the catch leaves the default `1`.
    let format = match info.get("format") {
        Some(f) => f,
        None => return 1.0,
    };
    let format_duration = normalize_duration(format.get("duration"));
    let duration = resolve_ffprobe_duration(path, format_duration);
    resolve_thumbnail_seek_seconds(duration, seek_ratio)
}

/// `const probe = await ffprobe(path); resolveFfprobeDuration(path,
/// probe.format?.duration)` as used by `createTestVideoSegment`. An ffprobe
/// failure propagates as `Err` (Node: the rejected promise bubbles to the
/// controller's `try/catch` → `sendBadRequest(error.message)`). The resolved
/// value is `NaN` when neither the container nor the packet scan yields a
/// usable duration.
pub fn resolve_media_duration(path: &str) -> Result<f64, String> {
    let probe = ffprobe(path)?;
    let format_duration = normalize_duration(probe.get("format").and_then(|f| f.get("duration")));
    Ok(resolve_ffprobe_duration(path, format_duration))
}

// ---------------------------------------------------------------------------
// probeVideoMetadata / getAudioMetadata
// ---------------------------------------------------------------------------

/// `probeVideoMetadata(path)` → `None` when the duration is not usable.
pub fn probe_video_metadata(path: &str) -> Option<VideoMeta> {
    let info = ffprobe(path).ok()?;
    let format = info.get("format");
    let format_duration = normalize_duration(format.and_then(|f| f.get("duration")));
    let resolved = resolve_ffprobe_duration(path, format_duration);
    if !is_usable_duration(resolved) {
        return None;
    }
    let duration = resolved.floor() as i64;

    let mut width = None;
    let mut height = None;
    let mut codec = None;
    let mut fps = None;
    // `findPrimaryVideoStream` skips embedded cover art; the size is the
    // displayed one (rotation applied).
    if let Some(stream) = find_primary_video_stream(info.get("streams")) {
        let (stream_width, stream_height) = get_stream_display_dimensions(Some(stream));
        width = Some(stream_width)
            .filter(|w| w.is_finite() && *w > 0.0)
            .map(|w| w as i64);
        height = Some(stream_height)
            .filter(|h| h.is_finite() && *h > 0.0)
            .map(|h| h as i64);
        codec = stream
            .get("codec_name")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        fps = resolve_stream_fps(stream, resolved);
    }

    let bit_rate = number_finite_opt(format.and_then(|f| f.get("bit_rate")));
    let size = number_finite_opt(format.and_then(|f| f.get("size")));
    let bitrate = match bit_rate {
        Some(b) if b.is_finite() && b > 0.0 => b as i64,
        _ => estimate_bitrate(size, resolved).unwrap_or(0),
    };

    Some(VideoMeta {
        duration,
        bitrate,
        width,
        height,
        codec,
        fps,
    })
}

/// `VideoGrid.getVideoInfo(path)` → `{ duration, aspectRatio }`, used by the
/// contact-sheet generator. `duration` is the normalized `format.duration`
/// (always a finite number, as Node runs the ffprobe payload through
/// `normalizeFfprobePayload`). `aspectRatio` is `getVideoStreamDimensions`:
/// the primary video stream's display `width/height` when both are `> 0`, else the
/// reference `16/9`. An ffprobe failure propagates as `Err` (Node: the
/// rejected promise bubbles up to `createGrid`'s `sendAsClientError`).
pub fn probe_grid_video_info(path: &str) -> Result<(f64, f64), String> {
    let info = ffprobe(path)?;
    let format = info.get("format");
    let duration = normalize_duration(format.and_then(|f| f.get("duration")));

    // getVideoStreamDimensions(info, 16/9).
    let (width, height) = get_video_stream_dimensions(&info);
    let aspect_ratio = if width > 0.0 && height > 0.0 {
        width / height
    } else {
        16.0 / 9.0
    };

    Ok((duration, aspect_ratio))
}

/// `getAudioMetadata(path)` → `None` when the duration is not usable.
pub fn probe_audio_metadata(path: &str) -> Option<AudioMeta> {
    let info = ffprobe(path).ok()?;
    let format = info.get("format");
    let format_duration = normalize_duration(format.and_then(|f| f.get("duration")));
    let resolved = resolve_ffprobe_duration(path, format_duration);
    if !is_usable_duration(resolved) {
        return None;
    }
    let duration = resolved.floor() as i64;

    let mut codec = None;
    if let Some(streams) = info.get("streams").and_then(|s| s.as_array()) {
        for stream in streams {
            if stream.get("codec_type").and_then(|v| v.as_str()) == Some("audio") {
                codec = stream
                    .get("codec_name")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                break;
            }
        }
    }

    let bitrate = number_finite_opt(format.and_then(|f| f.get("bit_rate"))).map(|b| b as i64);
    let tags = format.and_then(|f| f.get("tags"));
    let title = pick_ffprobe_tag(tags, &["title", "TIT2"]);
    let artist = pick_ffprobe_tag(
        tags,
        &["artist", "album_artist", "albumartist", "TPE1", "TPE2"],
    );
    let album = pick_ffprobe_tag(tags, &["album", "TALB"]);

    Some(AudioMeta {
        duration,
        bitrate,
        codec,
        title,
        artist,
        album,
    })
}

// ---------------------------------------------------------------------------
// audioId3Tags.ts
// ---------------------------------------------------------------------------

fn js_string_or_empty(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        _ => js_string_non_null(v),
    }
}

/// `pickFfprobeTag(tags, keys)`: first non-empty trimmed value whose key
/// matches (case-insensitively) one of `keys`, in `keys` order.
fn pick_ffprobe_tag(tags: Option<&Value>, keys: &[&str]) -> Option<String> {
    let obj = match tags {
        Some(Value::Object(m)) => m,
        _ => return None,
    };
    for wanted in keys {
        let w = wanted.to_lowercase();
        for (raw_key, raw_value) in obj.iter() {
            if raw_key.to_lowercase() != w {
                continue;
            }
            let value = js_string_or_empty(raw_value);
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// mediaSystemDates.ts — creation-time resolution for video/audio
// ---------------------------------------------------------------------------

fn exif_dt_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(\d{4}):(\d{2}):(\d{2})[ T](\d{2}):(\d{2}):(\d{2})").unwrap()
    })
}

fn iso_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"^(\d{4})-(\d{2})-(\d{2})(?:[T ](\d{2}):(\d{2})(?::(\d{2})(?:\.(\d+))?)?\s*(Z|z|[+-]\d{2}:?\d{2})?)?$",
        )
        .unwrap()
    })
}

/// Inverse of Hinnant `civil_from_days`: days since 1970-01-01 for (y, m, d).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400; // [0, 399]
    let mp = if m > 2 { m - 3 } else { m + 9 }; // [0, 11]
    let doy = (153 * mp + 2) / 5 + d - 1; // [0, 365]
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; // [0, 146096]
    era * 146_097 + doe - 719_468
}

/// `new Date(ms).toISOString()`: milliseconds → day count + time-of-day → civil
/// date. Shared with `services::plex`; duplicated to keep the module
/// self-contained.
fn js_date_to_iso(ms: f64) -> Option<String> {
    if !ms.is_finite() || ms.abs() > 8.64e15 {
        return None;
    }
    let ms_int = ms.trunc() as i64;
    let day_ms: i64 = 86_400_000;
    let days = ms_int.div_euclid(day_ms);
    let tod = ms_int.rem_euclid(day_ms);
    let millis = tod % 1000;
    let secs = (tod / 1000) % 60;
    let mins = (tod / 60_000) % 60;
    let hours = tod / 3_600_000;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { year + 1 } else { year };

    let year_str = if (0..=9999).contains(&y) {
        format!("{:04}", y)
    } else if y < 0 {
        format!("-{:06}", -y)
    } else {
        format!("+{:06}", y)
    };

    Some(format!(
        "{}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        year_str, m, d, hours, mins, secs, millis
    ))
}

/// `if (!Number.isFinite(ms) || ms <= 0) return null; return toISOString()`.
fn finalize_ms(ms: f64) -> Option<String> {
    if !ms.is_finite() || ms <= 0.0 {
        return None;
    }
    js_date_to_iso(ms)
}

/// `toIsoDateString(value)` for a millisecond number (FS birthtime/mtime):
/// `value > 1e12 ? value : value*1000`.
fn to_iso_date_string_ms(value: f64) -> Option<String> {
    let ms = if value > 1e12 { value } else { value * 1000.0 };
    finalize_ms(ms)
}

/// `Date.parse(raw)` for the ISO-8601 forms ffprobe emits (`creation_time`).
/// A missing time → UTC midnight; no offset → treated as UTC; `.fff...`
/// fractional seconds are truncated to milliseconds.
pub(crate) fn parse_date_ms(s: &str) -> Option<f64> {
    let caps = iso_re().captures(s)?;
    let y: i64 = caps.get(1)?.as_str().parse().ok()?;
    let mo: i64 = caps.get(2)?.as_str().parse().ok()?;
    let d: i64 = caps.get(3)?.as_str().parse().ok()?;
    let h: i64 = caps.get(4).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
    let mi: i64 = caps.get(5).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
    let sec: i64 = caps.get(6).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
    let millis: i64 = caps
        .get(7)
        .map(|m| {
            let frac = m.as_str();
            let mut d3: String = frac.chars().take(3).collect();
            while d3.len() < 3 {
                d3.push('0');
            }
            d3.parse().unwrap_or(0)
        })
        .unwrap_or(0);

    let days = days_from_civil(y, mo, d);
    let mut ms = days * 86_400_000 + h * 3_600_000 + mi * 60_000 + sec * 1000 + millis;

    if let Some(off) = caps.get(8) {
        let o = off.as_str();
        if o != "Z" && o != "z" {
            let sign = if o.starts_with('-') { -1 } else { 1 };
            let digits: String = o.chars().filter(|c| c.is_ascii_digit()).collect();
            if digits.len() >= 4 {
                let oh: i64 = digits[..2].parse().unwrap_or(0);
                let om: i64 = digits[2..4].parse().unwrap_or(0);
                // local = UTC + offset  ⇒  UTC = local − offset.
                ms -= sign * (oh * 3_600_000 + om * 60_000);
            }
        }
    }

    Some(ms as f64)
}

/// `toIsoDateString(value)` for a string value: EXIF `YYYY:MM:DD HH:MM:SS`
/// (UTC) first, else `Date.parse`.
fn to_iso_date_string_str(value: Option<&str>) -> Option<String> {
    let raw = value?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(caps) = exif_dt_re().captures(trimmed) {
        let y: i64 = caps[1].parse().ok()?;
        let mo: i64 = caps[2].parse().ok()?;
        let d: i64 = caps[3].parse().ok()?;
        let h: i64 = caps[4].parse().ok()?;
        let mi: i64 = caps[5].parse().ok()?;
        let s: i64 = caps[6].parse().ok()?;
        let days = days_from_civil(y, mo, d);
        let ms = days * 86_400_000 + h * 3_600_000 + mi * 60_000 + s * 1000;
        return finalize_ms(ms as f64);
    }
    let ms = parse_date_ms(trimmed)?;
    finalize_ms(ms)
}

/// `parseFfprobeCreationTags(tags)` = `toIsoDateString(pickFfprobeTag(tags,
/// CREATION_KEYS))`.
fn parse_ffprobe_creation_tags(tags: Option<&Value>) -> Option<String> {
    let picked = pick_ffprobe_tag(
        tags,
        &[
            "creation_time",
            "com.apple.quicktime.creationdate",
            "MediaCreateDate",
            "date",
            "TDRC",
        ],
    );
    to_iso_date_string_str(picked.as_deref())
}

/// `readEmbeddedMediaCreatedAtFromProbe(path)`: creation tags from the format,
/// then from each stream; `None` on ffprobe failure.
fn read_embedded_media_created_at_from_probe(path: &str) -> Option<String> {
    let info = ffprobe(path).ok()?;
    if let Some(iso) = parse_ffprobe_creation_tags(info.get("format").and_then(|f| f.get("tags")))
    {
        return Some(iso);
    }
    if let Some(streams) = info.get("streams").and_then(|s| s.as_array()) {
        for stream in streams {
            if let Some(iso) = parse_ffprobe_creation_tags(stream.get("tags")) {
                return Some(iso);
            }
        }
    }
    None
}

/// `readFsCreatedAtFallback(path)`: birthtime if valid, else mtime.
fn read_fs_created_at_fallback(path: &str) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if let Ok(created) = meta.created() {
        if let Ok(dur) = created.duration_since(std::time::UNIX_EPOCH) {
            let ms = dur.as_millis() as f64;
            if ms.is_finite() && ms > 0.0 {
                if let Some(iso) = to_iso_date_string_ms(ms) {
                    return Some(iso);
                }
            }
        }
    }
    if let Ok(modified) = meta.modified() {
        if let Ok(dur) = modified.duration_since(std::time::UNIX_EPOCH) {
            let ms = dur.as_millis() as f64;
            if ms.is_finite() && ms > 0.0 {
                return to_iso_date_string_ms(ms);
            }
        }
    }
    None
}

/// `resolveMediaCreatedAt(path, 'video' | 'audio')`: embedded probe tags, then
/// the filesystem fallback. (The image/zip-EXIF branch is unused by the
/// metadata-backfill endpoints, which never write `mediaCreatedAt` for images.)
pub fn resolve_media_created_at_av(path: &str) -> Option<String> {
    if let Some(iso) = read_embedded_media_created_at_from_probe(path) {
        return Some(iso);
    }
    read_fs_created_at_fallback(path)
}

/// EXIF `YYYY:MM:DD HH:MM:SS` interpreted as **local** wall-clock time, then
/// converted to a UTC epoch-ms. This mirrors exifr's date reviver, which builds
/// `new Date(y, mo-1, d, H, M, S)` (milliseconds 0) in the machine timezone;
/// `toIsoDateString` then takes the `instanceof Date` branch (`getTime()`), so
/// the UTC `Date.UTC(...)` branch of `to_iso_date_string_str` is NOT used for
/// images. Returns `None` for a non-matching/invalid date.
fn exif_local_datetime_to_epoch_ms(raw: &str) -> Option<i64> {
    let caps = exif_dt_re().captures(raw.trim())?;
    let y: i32 = caps[1].parse().ok()?;
    let mo: u8 = caps[2].parse().ok()?;
    let d: u8 = caps[3].parse().ok()?;
    let h: u8 = caps[4].parse().ok()?;
    let mi: u8 = caps[5].parse().ok()?;
    let s: u8 = caps[6].parse().ok()?;
    let month = time::Month::try_from(mo).ok()?;
    let date = time::Date::from_calendar_date(y, month, d).ok()?;
    let tm = time::Time::from_hms(h, mi, s).ok()?;
    let pdt = time::PrimitiveDateTime::new(date, tm);
    // Local offset at (approximately) this instant. On Windows `time` reads the
    // OS timezone soundly even in a multi-threaded process (as `now_local` does
    // in `services::backup_archive`); fall back to UTC if it is unavailable.
    let offset =
        time::UtcOffset::local_offset_at(pdt.assume_utc()).unwrap_or(time::UtcOffset::UTC);
    let odt = pdt.assume_offset(offset);
    Some(odt.unix_timestamp() * 1000)
}

/// `readEmbeddedImageCreatedAtFromBuffer(buffer)` /
/// `readEmbeddedImageCreatedAt(path)`:
/// `pickFirstIsoDate(exif.DateTimeOriginal, exif.CreateDate, exif.DateTimeDigitized)`.
/// exifr maps tag 0x9003 → `DateTimeOriginal` and 0x9004 → `CreateDate`, and
/// never emits a separate `DateTimeDigitized` key, so the effective pick order
/// is 0x9003 then 0x9004. kamadak-exif exposes those two as
/// `Tag::DateTimeOriginal` and `Tag::DateTimeDigitized`. Each value is revived
/// from local wall-clock time (see `exif_local_datetime_to_epoch_ms`).
fn read_embedded_image_created_at_from_bytes(bytes: &[u8]) -> Option<String> {
    let reader = exif::Reader::new();
    let mut cursor = std::io::Cursor::new(bytes);
    let ex = reader.read_from_container(&mut cursor).ok()?;
    for tag in [exif::Tag::DateTimeOriginal, exif::Tag::DateTimeDigitized] {
        if let Some(field) = ex.get_field(tag, exif::In::PRIMARY) {
            if let exif::Value::Ascii(ref parts) = field.value {
                if let Some(first) = parts.first() {
                    let raw = String::from_utf8_lossy(first);
                    let trimmed = raw.trim_end_matches('\0').trim();
                    if !trimmed.is_empty() {
                        if let Some(ms) = exif_local_datetime_to_epoch_ms(trimmed) {
                            if let Some(iso) = finalize_ms(ms as f64) {
                                return Some(iso);
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

fn read_embedded_image_created_at(path: &str) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    read_embedded_image_created_at_from_bytes(&bytes)
}

/// Full `resolveMediaCreatedAt(path, kind)`: a virtual-zip path uses the
/// embedded image date only for `image` (no FS fallback); otherwise the
/// embedded date (image EXIF, or video/audio probe tags) then the filesystem
/// birthtime/mtime fallback.
pub fn resolve_media_created_at(path: &str, kind: &str) -> Option<String> {
    use crate::services::zip_gallery;
    if zip_gallery::is_virtual_zip_path(path) {
        if kind == "image" {
            let entry = zip_gallery::read_zip_entry_buffer(path)?;
            return read_embedded_image_created_at_from_bytes(&entry.buffer);
        }
        return None;
    }
    let embedded = match kind {
        "image" => read_embedded_image_created_at(path),
        "video" | "audio" => read_embedded_media_created_at_from_probe(path),
        _ => None,
    };
    if embedded.is_some() {
        return embedded;
    }
    read_fs_created_at_fallback(path)
}

#[cfg(test)]
mod tests {
    #[test]
    fn probe_cache_reuses_a_result_until_the_file_changes() {
        let dir = std::env::temp_dir().join(format!("mc-probe-cache-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("clip.mp4");
        std::fs::write(&file, b"abc").unwrap();
        let path = file.to_str().unwrap();

        let (key, sig) = super::probe_cache_key(path).unwrap();
        assert!(super::probe_cache_get(&key, &sig).is_none());
        super::probe_cache_put(key.clone(), sig.clone(), serde_json::json!({"format": {"duration": "7"}}));
        assert_eq!(
            super::probe_cache_get(&key, &sig),
            Some(serde_json::json!({"format": {"duration": "7"}}))
        );

        // A different size gives a new signature, so the old entry is ignored.
        std::fs::write(&file, b"abcdef").unwrap();
        let (key2, sig2) = super::probe_cache_key(path).unwrap();
        assert_eq!(key2, key);
        assert_ne!(sig2, sig);
        assert!(super::probe_cache_get(&key2, &sig2).is_none());

        assert!(super::probe_cache_key(dir.join("missing.mp4").to_str().unwrap()).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    use super::*;
    use serde_json::json;

    #[test]
    fn primary_video_stream_skips_cover_art() {
        let streams = json!([
            {"index": 0, "codec_type": "audio"},
            {"index": 1, "codec_type": "video", "width": 1280, "height": 720, "disposition": {"attached_pic": 1}},
            {"index": 2, "codec_type": "video", "width": 3840, "height": 2160, "disposition": {"attached_pic": 0}}
        ]);
        assert_eq!(find_primary_video_stream(Some(&streams)).unwrap()["index"], json!(2));
        let only_cover = json!([{"index": 0, "codec_type": "video", "disposition": {"attached_pic": true}}]);
        assert_eq!(find_primary_video_stream(Some(&only_cover)).unwrap()["index"], json!(0));
        assert!(find_primary_video_stream(Some(&json!([{"codec_type": "audio"}]))).is_none());
        assert!(find_primary_video_stream(None).is_none());
    }

    #[test]
    fn rotation_prefers_the_display_matrix_then_the_tag() {
        assert_eq!(get_stream_rotation(None), 0.0);
        let side = json!({"side_data_list": [{"side_data_type": "x"}, {"rotation": -90}], "tags": {"rotate": "180"}});
        assert_eq!(get_stream_rotation(Some(&side)), -90.0);
        assert_eq!(get_stream_rotation(Some(&json!({"side_data_list": [{"rotation": 0}], "tags": {"rotate": "270"}}))), 270.0);
        assert_eq!(get_stream_rotation(Some(&json!({"tags": {"rotate": "abc"}}))), 0.0);
        assert_eq!(get_stream_rotation(Some(&json!({"side_data_list": [{"rotation": "90"}]}))), 90.0);
    }

    #[test]
    fn display_dimensions_swap_on_odd_quarter_turns() {
        let s = |rotation: f64| json!({"width": "1920", "height": 1080, "side_data_list": [{"rotation": rotation}]});
        assert_eq!(get_stream_display_dimensions(Some(&s(90.0))), (1080.0, 1920.0));
        assert_eq!(get_stream_display_dimensions(Some(&s(-90.0))), (1080.0, 1920.0));
        assert_eq!(get_stream_display_dimensions(Some(&s(270.0))), (1080.0, 1920.0));
        assert_eq!(get_stream_display_dimensions(Some(&s(180.0))), (1920.0, 1080.0));
        // Math.round(45/90) = 1, Math.round(-45/90) = -0.
        assert_eq!(get_stream_display_dimensions(Some(&s(45.0))), (1080.0, 1920.0));
        assert_eq!(get_stream_display_dimensions(Some(&s(-45.0))), (1920.0, 1080.0));
        assert_eq!(get_stream_display_dimensions(None), (0.0, 0.0));
        assert_eq!(get_stream_display_dimensions(Some(&json!({"width": "x"}))), (0.0, 0.0));
    }

    #[test]
    fn video_stream_dimensions_use_the_primary_stream() {
        let probe = json!({"streams": [
            {"codec_type": "video", "width": 600, "height": 600, "disposition": {"attached_pic": 1}},
            {"codec_type": "video", "width": 1920, "height": 1080, "tags": {"rotate": "90"}}
        ]});
        assert_eq!(get_video_stream_dimensions(&probe), (1080.0, 1920.0));
        assert_eq!(get_video_stream_dimensions(&json!({"streams": [{"codec_type": "video", "width": 1920}]})), (0.0, 0.0));
        assert_eq!(get_video_stream_dimensions(&json!({})), (0.0, 0.0));
    }

    #[test]
    fn js_round_matches_math_round() {
        assert_eq!(js_math_round(0.5), 1.0);
        assert_eq!(js_math_round(-0.5), 0.0);
        assert_eq!(js_math_round(-1.5), -1.0);
        assert_eq!(js_math_round(2.4), 2.0);
    }
}

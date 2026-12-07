//! Port of the live transcode layer (`api/services/transcode/*`, the
//! `transcodeManager` the Node server builds in `app/server.ts`).
//!
//! Covered, mirroring the Node modules one-to-one:
//!   * `transcodeSettings.ts`  — [`get_transcode_settings`] (global config.json
//!     keys `transcodeUnsupportedFormats` / `transcodeMaxHeight` /
//!     `transcodeCacheMaxGb`, like `readGlobalConfigString(global.serverConfig)`),
//!     [`is_transcode_enabled`], [`get_max_height`], [`parse_max_height_override`].
//!   * `codecCompatibility.ts` — container / codec allow-lists + `analyzeProbeResult`.
//!   * `mp4BoxProbe.ts` + `mp4ContainerLayout.ts` — the pathological-MP4 layout scan.
//!   * `playbackPlanResolve.ts` — missing / direct plans (the original is always
//!     exposed; the client asks for conversion after a native failure).
//!   * `transcodeService.ts` — `analyzePlayability` (with its 500-entry LRU),
//!     `getPlaybackPlan`, `resolveStreamPath`, `streamLive`, `stopLiveStream`,
//!     `stopAllLiveStreams`, `getTranscodeStatus`, cache stats / clear.
//!   * `transcodeCache.ts` + `remuxCache.ts` — sha256 cache keys, meta JSON,
//!     stats / clear / trim, and the background progressive remux
//!     (`ffmpeg -c copy -movflags +faststart`).
//!   * `liveStreamFfmpegArgs.ts` + `liveStreamTranscode.ts` — the ffmpeg fMP4
//!     argv and the per-file session registry (409 on a duplicate within 5 s,
//!     superseding other sessions of the same file, kill on client disconnect).
//!
//! Not ported (scheduling only, no observable result): the ffprobe / remux
//! concurrency limiters (`runWithFfprobeLimit` / `runWithRemuxLimit`) and the
//! playability in-flight promise de-dupe (two concurrent first probes of the
//! same file both run ffprobe and store the same result).

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Read;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Mutex, OnceLock};
use std::task::{Context, Poll};
use std::time::UNIX_EPOCH;

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::paths::win32_join;
use crate::services::{config_file, ffmpeg, ffprobe};
use crate::validation::js_to_number;

// ---------------------------------------------------------------------------
// JS number helpers
// ---------------------------------------------------------------------------

/// `String(n)` for a finite f64 (V8 `Number.prototype.toString`).
pub(crate) fn js_num_str(n: f64) -> String {
    if n.is_nan() {
        return "NaN".into();
    }
    if n.is_infinite() {
        return if n > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    ryu_js::Buffer::new().format_finite(n).to_string()
}

/// A JSON number that serializes like `JSON.stringify(n)` (integral → no `.0`).
pub(crate) fn js_num_value(n: f64) -> Value {
    if !n.is_finite() {
        return Value::Null;
    }
    if n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 {
        return Value::from(n as i64);
    }
    serde_json::Number::from_f64(n)
        .map(Value::Number)
        .unwrap_or(Value::Null)
}

fn now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as f64)
        .unwrap_or(0.0)
}

/// `path.extname(p).toLowerCase()` (win32 semantics: last segment, last dot not
/// leading).
fn ext_lower(p: &str) -> String {
    let base = p.rsplit(['\\', '/']).next().unwrap_or("");
    match base.rfind('.') {
        Some(i) if i > 0 => base[i..].to_lowercase(),
        _ => String::new(),
    }
}

// ---------------------------------------------------------------------------
// transcodeSettings.ts
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct TranscodeSettings {
    pub transcode_unsupported_formats: String,
    pub transcode_max_height: String,
    pub transcode_cache_max_gb: String,
}

const DEFAULT_UNSUPPORTED: &str = "1";
const DEFAULT_MAX_HEIGHT: &str = "1080";
const DEFAULT_CACHE_MAX_GB: &str = "5";

/// `getTranscodeSettings(db)` with `global.serverConfig` set (always the case in
/// the running server): `readGlobalConfigString(config, key)` — the config value
/// when it is a string, else the default. The config is read fresh from
/// `config.json` (the Rust setSetting writes global keys there); an unreadable
/// file means every key takes its default.
pub fn get_transcode_settings() -> TranscodeSettings {
    let cfg: Option<Value> = std::fs::read_to_string(config_file::get_app_config_path())
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .filter(Value::is_object);
    let read = |key: &str, def: &str| -> String {
        cfg.as_ref()
            .and_then(|c| c.get(key))
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| def.to_string())
    };
    TranscodeSettings {
        transcode_unsupported_formats: read("transcodeUnsupportedFormats", DEFAULT_UNSUPPORTED),
        transcode_max_height: read("transcodeMaxHeight", DEFAULT_MAX_HEIGHT),
        transcode_cache_max_gb: read("transcodeCacheMaxGb", DEFAULT_CACHE_MAX_GB),
    }
}

/// `isTranscodeEnabled(settings)`.
pub fn is_transcode_enabled(s: &TranscodeSettings) -> bool {
    s.transcode_unsupported_formats == "1"
}

/// `getMaxHeight(settings)`: finite and > 0, else `null`.
pub fn get_max_height(s: &TranscodeSettings) -> Option<f64> {
    let v = js_to_number(&Value::String(s.transcode_max_height.clone()));
    if !v.is_finite() || v <= 0.0 {
        None
    } else {
        Some(v)
    }
}

/// `parseMaxHeightOverride(value)`: `None` = undefined, `Some(None)` = null,
/// `Some(Some(n))` = number.
pub fn parse_max_height_override(value: Option<&str>) -> Option<Option<f64>> {
    let v = value?;
    if v.is_empty() {
        return None;
    }
    let n = js_to_number(&Value::String(v.to_string()));
    if !n.is_finite() {
        return None;
    }
    if n <= 0.0 {
        return Some(None);
    }
    Some(Some(n))
}

// ---------------------------------------------------------------------------
// codecCompatibility.ts
// ---------------------------------------------------------------------------

const DIRECT_VIDEO_CONTAINERS: &[&str] = &[".mp4", ".m4v", ".webm"];
const DIRECT_AUDIO_CONTAINERS: &[&str] =
    &[".mp3", ".m4a", ".aac", ".ogg", ".opus", ".webm", ".wav", ".flac"];
const BROWSER_VIDEO_CODECS: &[&str] = &["h264", "av1", "vp8", "vp9"];
const BROWSER_AUDIO_CODECS: &[&str] =
    &["aac", "mp3", "opus", "vorbis", "flac", "pcm_s16le", "pcm_s24le"];
const AUDIO_EXTENSIONS: &[&str] = &[".mp3", ".wav", ".flac", ".ogg", ".m4a", ".aac", ".opus", ".wma"];

/// `isAudioFilePath(filePath)`.
pub fn is_audio_file_path(p: &str) -> bool {
    AUDIO_EXTENSIONS.contains(&ext_lower(p).as_str())
}

/// `getPrimaryStream(streams, type)`.
fn primary_stream<'a>(probe: &'a Value, kind: &str) -> Option<&'a Value> {
    probe
        .get("streams")
        .and_then(Value::as_array)?
        .iter()
        .find(|s| s.get("codec_type").and_then(Value::as_str) == Some(kind))
}

fn codec_name(stream: Option<&Value>) -> Option<String> {
    stream
        .and_then(|s| s.get("codec_name"))
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// `x || null` on a codec name.
fn truthy(s: Option<String>) -> Option<String> {
    s.filter(|v| !v.is_empty())
}

struct Analyzed {
    playable: bool,
    reason: Option<String>,
    video_codec: Option<String>,
    audio_codec: Option<String>,
}

/// `analyzeProbeResult(probe, filePath, {audioOnly})`.
fn analyze_probe_result(probe: &Value, file_path: &str, audio_only: bool) -> Analyzed {
    let ext = ext_lower(file_path);
    let video = primary_stream(probe, "video");
    let audio = primary_stream(probe, "audio");
    let audio_name = codec_name(audio);
    let mk = |playable, reason: Option<&str>, v: Option<String>, a: Option<String>| Analyzed {
        playable,
        reason: reason.map(str::to_string),
        video_codec: v,
        audio_codec: a,
    };

    if audio_only || (video.is_none() && audio.is_some()) {
        if !DIRECT_AUDIO_CONTAINERS.contains(&ext.as_str()) {
            return mk(false, Some("container"), None, truthy(audio_name));
        }
        if let Some(a) = audio_name.clone().filter(|a| !a.is_empty()) {
            if !BROWSER_AUDIO_CODECS.contains(&a.as_str()) {
                return mk(false, Some("audio_codec"), None, Some(a));
            }
        }
        return mk(true, None, None, truthy(audio_name));
    }

    let Some(video) = video else {
        return mk(false, Some("no_video_stream"), None, truthy(audio_name));
    };
    let video_name = codec_name(Some(video));

    if !DIRECT_VIDEO_CONTAINERS.contains(&ext.as_str()) {
        return mk(false, Some("container"), video_name, truthy(audio_name));
    }
    if let Some(v) = video_name.clone().filter(|v| !v.is_empty()) {
        if !BROWSER_VIDEO_CODECS.contains(&v.as_str()) {
            return mk(false, Some("video_codec"), Some(v), truthy(audio_name));
        }
    }
    if let Some(a) = audio_name.clone().filter(|a| !a.is_empty()) {
        if !BROWSER_AUDIO_CODECS.contains(&a.as_str()) {
            return mk(false, Some("audio_codec"), video_name, Some(a));
        }
    }
    mk(true, None, video_name, truthy(audio_name))
}

// ---------------------------------------------------------------------------
// mp4BoxProbe.ts + mp4ContainerLayout.ts
// ---------------------------------------------------------------------------

const PATHOLOGICAL_SAMPLE_COUNT: u64 = 10_000;
const MAX_SCAN_BYTES: u64 = 8 * 1024 * 1024;
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

#[derive(Clone, Copy)]
struct Mp4Box {
    offset: usize,
    size: u64,
    header: usize,
    kind: [u8; 4],
}

fn u32be(b: &[u8], o: usize) -> u32 {
    u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

/// `buffer.toString('ascii', o, o+4)` compared to a box type (Node's ascii
/// decoder clears the high bit).
fn kind_is(kind: &[u8; 4], name: &str) -> bool {
    kind.iter().map(|c| c & 0x7f).eq(name.bytes())
}

/// `readBoxes(buffer, start, end)`.
fn read_boxes(buf: &[u8], start: usize, end: usize) -> Vec<Mp4Box> {
    let mut boxes = Vec::new();
    let mut off = start;
    while off + 8 <= end {
        let mut size = u32be(buf, off) as u64;
        let kind = [buf[off + 4], buf[off + 5], buf[off + 6], buf[off + 7]];
        let mut header = 8usize;
        if size == 1 {
            if off + 16 > end {
                break;
            }
            let large = ((u32be(buf, off + 8) as u64) << 32) | u32be(buf, off + 12) as u64;
            if large > MAX_SAFE_INTEGER {
                break;
            }
            size = large;
            header = 16;
        } else if size == 0 {
            size = (end - off) as u64;
        }
        if size < header as u64 {
            break;
        }
        boxes.push(Mp4Box { offset: off, size, header, kind });
        if off as u64 + size > end as u64 {
            break;
        }
        off += size as usize;
    }
    boxes
}

fn find_box(boxes: &[Mp4Box], name: &str) -> Option<Mp4Box> {
    boxes.iter().copied().find(|b| kind_is(&b.kind, name))
}

fn children(buf: &[u8], b: &Mp4Box) -> Vec<Mp4Box> {
    let end = (b.offset as u64 + b.size).min(buf.len() as u64) as usize;
    read_boxes(buf, b.offset + b.header, end)
}

/// `readStscPathological(buffer, box)`.
fn read_stsc_pathological(buf: &[u8], b: &Mp4Box) -> bool {
    let body = b.offset + b.header;
    if body + 8 > buf.len() {
        return false;
    }
    let count = u32be(buf, body + 4) as usize;
    if count == 0 {
        return false;
    }
    let entries = body + 8;
    for i in 0..count {
        let eo = entries + i * 12;
        if eo + 12 > buf.len() {
            break;
        }
        if u32be(buf, eo + 4) == 1 {
            return true;
        }
    }
    false
}

/// `readStszSampleCount(buffer, box)`.
fn read_stsz_sample_count(buf: &[u8], b: &Mp4Box) -> u64 {
    let body = b.offset + b.header;
    if body + 12 > buf.len() {
        return 0;
    }
    u32be(buf, body + 8) as u64
}

/// `readSttsEntryCount(buffer, box)`.
fn read_stts_entry_count(buf: &[u8], b: &Mp4Box) -> u64 {
    let body = b.offset + b.header;
    if body + 8 > buf.len() {
        return 0;
    }
    u32be(buf, body + 4) as u64
}

/// `isVideoTrack(buffer, trak)`.
fn is_video_track(buf: &[u8], trak: &Mp4Box) -> bool {
    let Some(mdia) = find_box(&children(buf, trak), "mdia") else {
        return false;
    };
    let Some(hdlr) = find_box(&children(buf, &mdia), "hdlr") else {
        return false;
    };
    let o = hdlr.offset + hdlr.header;
    if o + 12 > buf.len() {
        return false;
    }
    let k = [buf[o + 8], buf[o + 9], buf[o + 10], buf[o + 11]];
    kind_is(&k, "vide")
}

/// `getVideoSampleTable(buffer, moov)` → `(stsc, stsz, stts)`.
#[allow(clippy::type_complexity)]
fn get_video_sample_table(
    buf: &[u8],
    moov: &Mp4Box,
) -> Option<(Option<Mp4Box>, Option<Mp4Box>, Option<Mp4Box>)> {
    for trak in children(buf, moov).iter().filter(|b| kind_is(&b.kind, "trak")) {
        if !is_video_track(buf, trak) {
            continue;
        }
        let Some(mdia) = find_box(&children(buf, trak), "mdia") else { continue };
        let Some(minf) = find_box(&children(buf, &mdia), "minf") else { continue };
        let Some(stbl) = find_box(&children(buf, &minf), "stbl") else { continue };
        let stbl_boxes = children(buf, &stbl);
        return Some((
            find_box(&stbl_boxes, "stsc"),
            find_box(&stbl_boxes, "stsz"),
            find_box(&stbl_boxes, "stts"),
        ));
    }
    None
}

/// `probeBufferForPathologicalLayout(buffer)`.
fn probe_buffer_for_pathological_layout(buf: &[u8]) -> bool {
    let Some(moov) = find_box(&read_boxes(buf, 0, buf.len()), "moov") else {
        return false;
    };
    if moov.offset as u64 + moov.size > buf.len() as u64 {
        return moov.size >= PATHOLOGICAL_SAMPLE_COUNT * 8;
    }
    let Some((stsc, stsz, stts)) = get_video_sample_table(buf, &moov) else {
        return false;
    };
    let samples = stsz.map(|b| read_stsz_sample_count(buf, &b)).unwrap_or(0);
    let stts_entries = stts.map(|b| read_stts_entry_count(buf, &b)).unwrap_or(0);
    let one_sample = stsc.map(|b| read_stsc_pathological(buf, &b)).unwrap_or(false);
    (samples >= PATHOLOGICAL_SAMPLE_COUNT && one_sample)
        || (stts_entries >= PATHOLOGICAL_SAMPLE_COUNT && one_sample)
}

/// `needsBrowserRemuxForMp4(filePath)`: scan the first 8 MiB.
fn needs_browser_remux_for_mp4(file_path: &str) -> bool {
    let ext = ext_lower(file_path);
    if ext != ".mp4" && ext != ".m4v" {
        return false;
    }
    let Ok(f) = std::fs::File::open(file_path) else {
        return false;
    };
    let mut buf = Vec::new();
    if f.take(MAX_SCAN_BYTES).read_to_end(&mut buf).is_err() {
        return false;
    }
    probe_buffer_for_pathological_layout(&buf)
}

// ---------------------------------------------------------------------------
// Playability (transcodeService.ts analyzePlayability)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Playability {
    pub playable: bool,
    pub reason: Option<String>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub duration: f64,
    pub needs_remux: Option<bool>,
    /// ffprobe `format_name` of the real container (may differ from the extension).
    pub container: Option<Option<String>>,
    /// Codecs are browser-native; only the container blocks playback.
    pub remuxable: Option<bool>,
}

impl Playability {
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("playable".into(), Value::Bool(self.playable));
        m.insert("reason".into(), json!(self.reason));
        m.insert("videoCodec".into(), json!(self.video_codec));
        m.insert("audioCodec".into(), json!(self.audio_codec));
        m.insert("duration".into(), js_num_value(self.duration));
        if let Some(n) = self.needs_remux {
            m.insert("needsRemux".into(), Value::Bool(n));
        }
        if let Some(c) = &self.container {
            m.insert("container".into(), json!(c));
        }
        if let Some(r) = self.remuxable {
            m.insert("remuxable".into(), Value::Bool(r));
        }
        Value::Object(m)
    }
    fn needs_remux(&self) -> bool {
        self.needs_remux == Some(true)
    }
    fn remuxable(&self) -> bool {
        self.remuxable == Some(true)
    }
}

/// `areCodecsBrowserCompatible(videoCodec, audioCodec)`: a missing stream counts as fine.
fn are_codecs_browser_compatible(video: Option<&str>, audio: Option<&str>) -> bool {
    video.map(|v| v.is_empty() || BROWSER_VIDEO_CODECS.contains(&v)).unwrap_or(true)
        && audio.map(|a| a.is_empty() || BROWSER_AUDIO_CODECS.contains(&a)).unwrap_or(true)
}

/// `fs.statSync(p)` → `(mtimeMs, size)` with Node's `sec*1e3 + nsec/1e6`.
fn stat_mtime_size(p: &str) -> Option<(f64, u64)> {
    let md = std::fs::metadata(p).ok()?;
    let mtime = md.modified().ok()?;
    let ms = match mtime.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs() as f64 * 1000.0 + d.subsec_nanos() as f64 / 1e6,
        Err(e) => {
            let d = e.duration();
            -(d.as_secs() as f64 * 1000.0 + d.subsec_nanos() as f64 / 1e6)
        }
    };
    Some((ms, md.len()))
}

const PLAYABILITY_CACHE_MAX: usize = 500;

#[derive(Default)]
struct PlayabilityCache {
    map: HashMap<String, Playability>,
    order: VecDeque<String>,
}

fn playability_cache() -> &'static Mutex<PlayabilityCache> {
    static C: OnceLock<Mutex<PlayabilityCache>> = OnceLock::new();
    C.get_or_init(Default::default)
}

fn set_playability_cache_entry(key: String, result: Playability) {
    let mut c = playability_cache().lock().unwrap_or_else(|p| p.into_inner());
    if c.map.remove(&key).is_some() {
        c.order.retain(|k| k != &key);
    }
    c.map.insert(key.clone(), result);
    c.order.push_back(key);
    while c.map.len() > PLAYABILITY_CACHE_MAX {
        match c.order.pop_front() {
            Some(old) => {
                c.map.remove(&old);
            }
            None => break,
        }
    }
}

/// `ffprobePlayability(filePath)`: the light codec probe.
fn ffprobe_playability(path: &str) -> Result<Value, String> {
    let (stdout, _) = ffprobe::run_process(
        &ffprobe::ffprobe_binary(),
        &[
            "-v",
            "quiet",
            "-probesize",
            "5000000",
            "-analyzeduration",
            "5000000",
            "-show_entries",
            "stream=codec_type,codec_name:format=duration",
            "-of",
            "json",
            path,
        ],
    )?;
    serde_json::from_str(&stdout).map_err(|e| e.to_string())
}

/// `isPlayabilityProbeIncomplete(probe, {audioOnly})`.
fn is_playability_probe_incomplete(probe: &Value, audio_only: bool) -> bool {
    let streams = probe.get("streams").and_then(Value::as_array);
    if streams.map(|s| s.is_empty()).unwrap_or(true) {
        return true;
    }
    let kind = if audio_only { "audio" } else { "video" };
    match primary_stream(probe, kind) {
        None => true,
        Some(s) => s
            .get("codec_name")
            .map(|v| match v {
                Value::Null | Value::Bool(false) => true,
                Value::String(x) => x.is_empty(),
                _ => false,
            })
            .unwrap_or(true),
    }
}

/// `analyzePlayability(filePath)` (blocking: runs ffprobe).
pub fn analyze_playability(file_path: &str) -> Result<Playability, String> {
    let missing = Playability {
        playable: false,
        reason: Some("missing".into()),
        video_codec: None,
        audio_codec: None,
        duration: 0.0,
        needs_remux: None,
        container: None,
        remuxable: None,
    };
    if file_path.is_empty() || !Path::new(file_path).exists() {
        return Ok(missing);
    }
    let Some((mtime, size)) = stat_mtime_size(file_path) else {
        return Err(format!("ENOENT: no such file or directory, stat '{file_path}'"));
    };
    let cache_key = format!("{file_path}|{}|{size}", js_num_str(mtime));
    if let Some(hit) = playability_cache()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .map
        .get(&cache_key)
        .cloned()
    {
        return Ok(hit);
    }

    let audio_only = is_audio_file_path(file_path);
    let ext = ext_lower(file_path);

    // Probe every container: skipping MKV hid unsupported audio tracks and
    // made it impossible for the client to avoid silent native playback.
    let mut probe = ffprobe_playability(file_path)?;
    if is_playability_probe_incomplete(&probe, audio_only) {
        probe = ffprobe::probe_json(file_path)?;
    }
    let format_duration = ffprobe::normalize_duration(probe.get("format").and_then(|f| f.get("duration")));
    let mut duration = format_duration;
    if !ffprobe::is_usable_duration(duration) {
        let d = ffprobe::resolve_ffprobe_duration(file_path, format_duration);
        duration = if d.is_nan() || d == 0.0 { 0.0 } else { d };
    }
    let analyzed = analyze_probe_result(&probe, file_path, audio_only);
    let mut needs_remux = false;
    let remuxable = !analyzed.playable
        && analyzed.reason.as_deref() == Some("container")
        && are_codecs_browser_compatible(analyzed.video_codec.as_deref(), analyzed.audio_codec.as_deref());
    let mut reason = analyzed.reason;
    if analyzed.playable
        && !audio_only
        && (ext == ".mp4" || ext == ".m4v")
        && needs_browser_remux_for_mp4(file_path)
    {
        needs_remux = true;
        reason = Some("container_layout".into());
    }
    let format_name = probe
        .get("format")
        .and_then(|f| f.get("format_name"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let r = Playability {
        playable: analyzed.playable,
        reason,
        video_codec: analyzed.video_codec,
        audio_codec: analyzed.audio_codec,
        duration,
        needs_remux: Some(needs_remux),
        container: Some(format_name),
        remuxable: Some(remuxable),
    };
    set_playability_cache_entry(cache_key, r.clone());
    Ok(r)
}

// ---------------------------------------------------------------------------
// playbackPlanResolve.ts
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct PlaybackPlan {
    pub mode: &'static str,
    pub transcode_required: bool,
    pub transcode_enabled: Option<bool>,
    pub transcode_status: &'static str,
    pub progress: i64,
    pub error: Option<String>,
    pub reason: Option<String>,
    pub playability: Option<Playability>,
    pub stream_playback: Option<bool>,
    pub remux_copy: bool,
}

/// `buildMissingPlaybackPlan()`.
fn build_missing_playback_plan() -> PlaybackPlan {
    PlaybackPlan {
        mode: "missing",
        transcode_required: false,
        transcode_enabled: None,
        transcode_status: "none",
        progress: 100,
        error: Some("File not found".into()),
        reason: Some("missing".into()),
        playability: None,
        stream_playback: None,
        remux_copy: false,
    }
}

/// `resolvePlaybackPlanFromPlayability({playability, transcodeEnabled})`.
/// Server codec/container lists are advisory: only the playback client knows
/// which native decoders it has, so the original is always exposed.
fn resolve_playback_plan(p: Playability, transcode_enabled: bool) -> PlaybackPlan {
    let reason = if p.needs_remux() { Some("container_layout".into()) } else { p.reason.clone() };
    let remux_copy = p.remuxable();
    PlaybackPlan {
        mode: "direct",
        transcode_required: false,
        transcode_enabled: Some(transcode_enabled),
        transcode_status: "none",
        progress: 100,
        error: None,
        reason,
        playability: Some(p),
        stream_playback: None,
        remux_copy,
    }
}

/// `getPlaybackPlan(filePath, {settings})`.
pub fn get_playback_plan(
    lib: Option<&str>,
    file_path: &str,
    settings: &TranscodeSettings,
) -> Result<PlaybackPlan, String> {
    let enabled = is_transcode_enabled(settings);
    if file_path.is_empty() || !Path::new(file_path).exists() {
        return Ok(build_missing_playback_plan());
    }
    let p = analyze_playability(file_path)?;
    if let Some(lib) = lib {
        trim_cache_to_limit(lib, settings_cache_max_gb(settings));
    }
    Ok(resolve_playback_plan(p, enabled))
}

/// `Number(settings.transcodeCacheMaxGb)`.
fn settings_cache_max_gb(settings: &TranscodeSettings) -> f64 {
    js_to_number(&Value::String(settings.transcode_cache_max_gb.clone()))
}

/// `getTranscodeStatus(filePath)` (without the route's `streamUrl`).
pub fn get_transcode_status(lib: Option<&str>, file_path: &str) -> Result<Map<String, Value>, String> {
    let plan = get_playback_plan(lib, file_path, &get_transcode_settings())?;
    let mut m = Map::new();
    m.insert("mode".into(), json!(plan.mode));
    m.insert("transcodeRequired".into(), json!(plan.transcode_required));
    m.insert("transcodeEnabled".into(), json!(plan.transcode_enabled.unwrap_or(true)));
    m.insert(
        "streamPlayback".into(),
        json!(plan.stream_playback.unwrap_or(plan.mode == "stream")),
    );
    m.insert("status".into(), json!(plan.transcode_status));
    m.insert("progress".into(), json!(plan.progress));
    m.insert("error".into(), json!(plan.error));
    m.insert("reason".into(), json!(plan.reason));
    Ok(m)
}

// ---------------------------------------------------------------------------
// transcodeCache.ts
// ---------------------------------------------------------------------------

/// `getCacheDir(databasesPath, dbId)` = `<library>/transcode_cache`.
fn cache_dir(lib: &str) -> String {
    win32_join(&[lib, "transcode_cache"])
}

struct CachePaths {
    cache_dir: String,
    output_path: String,
    meta_path: String,
    temp_path: String,
}

fn cache_paths(lib: &str, key: &str) -> CachePaths {
    let dir = cache_dir(lib);
    CachePaths {
        output_path: win32_join(&[&dir, &format!("{key}.mp4")]),
        meta_path: win32_join(&[&dir, &format!("{key}.json")]),
        temp_path: win32_join(&[&dir, &format!("{key}.part.mp4")]),
        cache_dir: dir,
    }
}

/// `buildCacheKey(filePath, stat)`.
fn build_cache_key(file_path: &str, mtime_ms: f64, size: u64) -> String {
    let payload = format!("{file_path}|{}|{size}", js_num_str(mtime_ms));
    Sha256::digest(payload.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn read_cache_meta(meta_path: &str) -> Option<Value> {
    let s = std::fs::read_to_string(meta_path).ok()?;
    serde_json::from_str(&s).ok()
}

/// Meta paths of cache entries a job in this process is still writing.
fn active_cache_writes() -> &'static Mutex<HashSet<String>> {
    static W: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    W.get_or_init(Default::default)
}

fn write_cache_meta(meta_path: &str, meta: &Value) {
    if let Ok(s) = serde_json::to_string_pretty(meta) {
        let _ = std::fs::write(meta_path, s);
    }
    let mut active = active_cache_writes().lock().unwrap_or_else(|p| p.into_inner());
    if meta_status(meta) == Some("running") {
        active.insert(meta_path.to_string());
    } else {
        active.remove(meta_path);
    }
}

struct ExistingCache {
    cache_key: String,
    output_path: String,
    meta_path: String,
    meta: Option<Value>,
    mtime_ms: f64,
    size: u64,
    pending: bool,
}

/// `resolveExistingCache(databasesPath, dbId, filePath)`.
fn resolve_existing_cache(lib: &str, file_path: &str) -> Option<ExistingCache> {
    if file_path.is_empty() || !Path::new(file_path).exists() {
        return None;
    }
    let (mtime_ms, size) = stat_mtime_size(file_path)?;
    let cache_key = build_cache_key(file_path, mtime_ms, size);
    let p = cache_paths(lib, &cache_key);
    let meta = read_cache_meta(&p.meta_path);
    let done = meta.as_ref().and_then(|m| m.get("status")).and_then(Value::as_str) == Some("done")
        && Path::new(&p.output_path).exists();
    Some(ExistingCache {
        cache_key,
        output_path: p.output_path,
        meta_path: p.meta_path,
        meta,
        mtime_ms,
        size,
        pending: !done,
    })
}

fn sorted_dir_names(dir: &str) -> Vec<String> {
    match std::fs::read_dir(dir) {
        Ok(rd) => rd
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect(),
        Err(_) => Vec::new(),
    }
}

/// `listCacheEntries(databasesPath, dbId)` — only the metadata is used here.
fn list_cache_entries(lib: &str) -> Vec<Value> {
    let dir = cache_dir(lib);
    if !Path::new(&dir).exists() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for name in sorted_dir_names(&dir) {
        if !name.ends_with(".json") {
            continue;
        }
        let meta_path = win32_join(&[&dir, &name]);
        let Some(meta) = read_cache_meta(&meta_path) else { continue };
        if matches!(meta, Value::Null | Value::Bool(false)) {
            continue;
        }
        out.push(meta);
    }
    out
}

fn meta_status(meta: &Value) -> Option<&str> {
    meta.get("status").and_then(Value::as_str)
}

/// `getCacheStats(databasesPath, dbId)` → `(bytes, files, entries)`.
fn cache_stats_tuple(lib: &str) -> (u64, u64, u64) {
    let dir = cache_dir(lib);
    if !Path::new(&dir).exists() {
        return (0, 0, 0);
    }
    let mut bytes = 0;
    let mut files = 0;
    for name in sorted_dir_names(&dir) {
        if let Ok(md) = std::fs::metadata(win32_join(&[&dir, &name])) {
            if md.is_file() {
                files += 1;
                bytes += md.len();
            }
        }
    }
    let entries = list_cache_entries(lib)
        .iter()
        .filter(|e| matches!(meta_status(e), Some("done") | Some("running")))
        .count() as u64;
    (bytes, files, entries)
}

/// `getCacheStatsForActiveDb()`.
pub fn get_cache_stats(lib: Option<&str>) -> Value {
    if let Some(lib) = lib {
        trim_cache_to_limit(lib, settings_cache_max_gb(&get_transcode_settings()));
    }
    let (bytes, files, entries) = lib.map(cache_stats_tuple).unwrap_or((0, 0, 0));
    json!({ "bytes": bytes, "files": files, "entries": entries })
}

/// `clearCacheForActiveDb()`.
pub fn clear_cache(lib: Option<&str>) -> Value {
    let Some(lib) = lib else {
        return json!({ "removed": 0, "bytes": 0 });
    };
    let dir = cache_dir(lib);
    if !Path::new(&dir).exists() {
        return json!({ "removed": 0, "bytes": 0 });
    }
    let (bytes, _, _) = cache_stats_tuple(lib);
    let mut removed = 0;
    for name in sorted_dir_names(&dir) {
        match std::fs::remove_file(win32_join(&[&dir, &name])) {
            Ok(()) => removed += 1,
            Err(e) => tracing::error!("Failed to remove transcode cache file: {e}"),
        }
    }
    json!({ "removed": removed, "bytes": bytes })
}

/// Strip `.part.mp4` / `.mp4` / `.json` from a cache file name
/// (`name.replace(/(?:\.part)?\.mp4$|\.json$/, '')`).
fn cache_group_key(name: &str) -> &str {
    if let Some(k) = name.strip_suffix(".part.mp4") {
        k
    } else if let Some(k) = name.strip_suffix(".mp4") {
        k
    } else if let Some(k) = name.strip_suffix(".json") {
        k
    } else {
        name
    }
}

/// `trimCacheToLimit(databasesPath, dbId, maxGb)`: oldest groups first,
/// including orphaned outputs and failed jobs, but never an active writer.
fn trim_cache_to_limit(lib: &str, max_gb: f64) -> (u64, u64) {
    let configured = max_gb * 1024.0 * 1024.0 * 1024.0;
    let max_bytes = if configured.is_finite() && configured > 0.0 {
        configured
    } else {
        2.0 * 1024f64.powi(3)
    };
    let dir = cache_dir(lib);
    if !Path::new(&dir).exists() {
        return (0, 0);
    }
    struct Group {
        paths: Vec<String>,
        at: f64,
        running: bool,
        order: usize,
    }
    let mut groups: HashMap<String, Group> = HashMap::new();
    let mut bytes: u64 = 0;
    for name in sorted_dir_names(&dir) {
        let file_path = win32_join(&[&dir, &name]);
        let Ok(md) = std::fs::metadata(&file_path) else { continue };
        if !md.is_file() {
            continue;
        }
        bytes += md.len();
        let mtime = stat_mtime_size(&file_path).map(|(m, _)| m).unwrap_or(0.0);
        let order = groups.len();
        let group = groups.entry(cache_group_key(&name).to_string()).or_insert(Group {
            paths: Vec::new(),
            at: mtime,
            running: false,
            order,
        });
        group.paths.push(file_path.clone());
        group.at = group.at.max(mtime);
        if name.ends_with(".json") {
            group.running = active_cache_writes()
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .contains(&file_path);
        }
    }
    let mut ordered: Vec<Group> = groups.into_values().collect();
    // Stable by insertion order, like sorting `[...map.values()]` in JS.
    ordered.sort_by(|a, b| {
        a.at.partial_cmp(&b.at)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.order.cmp(&b.order))
    });
    let mut removed = 0;
    for group in ordered {
        if bytes as f64 <= max_bytes {
            break;
        }
        if group.running {
            continue;
        }
        for path in group.paths {
            let size = match std::fs::metadata(&path) {
                Ok(m) => m.len(),
                Err(e) => {
                    tracing::error!("Failed to trim transcode cache file: {e}");
                    continue;
                }
            };
            match std::fs::remove_file(&path) {
                Ok(()) => {
                    bytes = bytes.saturating_sub(size);
                    removed += 1;
                }
                Err(e) => tracing::error!("Failed to trim transcode cache file: {e}"),
            }
        }
    }
    (removed, bytes)
}

// ---------------------------------------------------------------------------
// remuxCache.ts
// ---------------------------------------------------------------------------

fn running_remux_jobs() -> &'static Mutex<HashSet<String>> {
    static J: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    J.get_or_init(Default::default)
}

/// `lookupRemuxCache(...)` → `(outputPath, ready)`.
fn lookup_remux_cache(lib: &str, file_path: &str) -> Option<(String, bool)> {
    let info = resolve_existing_cache(lib, file_path)?;
    let ready = !info.pending && Path::new(&info.output_path).exists();
    Some((info.output_path, ready))
}

/// `runProgressiveRemuxJob(...)` (blocking).
fn run_progressive_remux_job(lib: &str, file_path: &str, info: &ExistingCache, max_gb: f64) {
    let p = cache_paths(lib, &info.cache_key);
    let _ = std::fs::create_dir_all(&p.cache_dir);
    let created_at = now_ms();
    let meta = |status: &str, progress: i64, error: Value| -> Value {
        json!({
            "cacheKey": info.cache_key,
            "sourcePath": file_path,
            "sourceMtime": js_num_value(info.mtime_ms),
            "sourceSize": info.size,
            "outputPath": info.output_path,
            "kind": "progressive_remux",
            "createdAt": js_num_value(created_at),
            "status": status,
            "progress": progress,
            "error": error,
            "updatedAt": js_num_value(now_ms()),
        })
    };
    write_cache_meta(&info.meta_path, &meta("running", 0, Value::Null));

    let result = (|| -> Result<(), String> {
        if Path::new(&p.temp_path).exists() {
            std::fs::remove_file(&p.temp_path).map_err(|e| e.to_string())?;
        }
        ffmpeg::run_ffmpeg(&[
            "-y",
            "-i",
            file_path,
            "-map",
            "0",
            "-c",
            "copy",
            "-movflags",
            "+faststart",
            &p.temp_path,
        ])?;
        if Path::new(&info.output_path).exists() {
            std::fs::remove_file(&info.output_path).map_err(|e| e.to_string())?;
        }
        std::fs::rename(&p.temp_path, &info.output_path).map_err(|e| e.to_string())
    })();

    match result {
        Ok(()) => {
            write_cache_meta(&info.meta_path, &meta("done", 100, Value::Null));
            trim_cache_to_limit(lib, max_gb);
        }
        Err(e) => {
            if Path::new(&p.temp_path).exists() {
                let _ = std::fs::remove_file(&p.temp_path);
            }
            write_cache_meta(&info.meta_path, &meta("error", 0, Value::String(e)));
        }
    }
}

/// `ensureProgressiveRemux({..., maxCacheGb})`: schedule a background remux
/// unless it is done, previously failed for this source key, or already running.
fn ensure_progressive_remux(lib: &str, file_path: &str, max_cache_gb: f64) {
    let limit = if max_cache_gb.is_finite() && max_cache_gb > 0.0 { max_cache_gb } else { 2.0 };
    trim_cache_to_limit(lib, limit);
    let Some(info) = resolve_existing_cache(lib, file_path) else { return };
    // Copy remuxing keeps roughly the source size; large files use the live
    // stream path instead of an over-budget disk copy.
    if info.size as f64 > limit * 1024f64.powi(3) {
        return;
    }
    if !info.pending && Path::new(&info.output_path).exists() {
        return;
    }
    if let Some(m) = &info.meta {
        if meta_status(m) == Some("error")
            && m.get("kind").and_then(Value::as_str) == Some("progressive_remux")
        {
            return;
        }
    }
    {
        let mut jobs = running_remux_jobs().lock().unwrap_or_else(|p| p.into_inner());
        if !jobs.insert(info.cache_key.clone()) {
            return;
        }
    }
    let lib = lib.to_string();
    let file_path = file_path.to_string();
    std::thread::spawn(move || {
        run_progressive_remux_job(&lib, &file_path, &info, limit);
        running_remux_jobs()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&info.cache_key);
    });
}

/// `scheduleLayoutRemux(filePath, settings)`.
fn schedule_layout_remux(lib: &str, file_path: &str, settings: &TranscodeSettings) {
    ensure_progressive_remux(lib, file_path, settings_cache_max_gb(settings));
}

/// `resolveStreamPath(filePath, source)` → `(filePath|null, contentType|null, plan)`.
pub fn resolve_stream_path(
    lib: &str,
    file_path: &str,
    source: &str,
) -> Result<(Option<String>, Option<&'static str>, PlaybackPlan), String> {
    if source == "direct" {
        let plan = PlaybackPlan {
            mode: "direct",
            transcode_required: false,
            transcode_enabled: None,
            transcode_status: "none",
            progress: 100,
            error: None,
            reason: None,
            playability: None,
            stream_playback: None,
            remux_copy: false,
        };
        return Ok((Some(file_path.to_string()), None, plan));
    }
    let settings = get_transcode_settings();
    let plan = get_playback_plan(Some(lib), file_path, &settings)?;
    if plan.mode == "direct" {
        let needs = plan.reason.as_deref() == Some("container_layout")
            || plan.playability.as_ref().map(Playability::needs_remux).unwrap_or(false);
        if needs {
            if let Some((out, ready)) = lookup_remux_cache(lib, file_path) {
                if ready {
                    return Ok((Some(out), Some("video/mp4"), plan));
                }
            }
            // A layout warning alone is not a playback failure: the disk copy is
            // built only once the client actually asks for a fallback stream.
        }
        return Ok((Some(file_path.to_string()), None, plan));
    }
    Ok((None, None, plan))
}

// ---------------------------------------------------------------------------
// liveStreamFfmpegArgs.ts
// ---------------------------------------------------------------------------

const LIVE_INPUT_SEEK_MARGIN_SECONDS: f64 = 20.0;
const LIVE_STREAM_CHUNK_SECONDS: f64 = 30.0;

/// `getChunkDuration({chunkStart, fileDuration})`.
fn get_chunk_duration(chunk_start: f64, file_duration: f64) -> f64 {
    if file_duration == 0.0 || file_duration.is_nan() || file_duration <= chunk_start {
        return LIVE_STREAM_CHUNK_SECONDS;
    }
    LIVE_STREAM_CHUNK_SECONDS.min((file_duration - chunk_start).max(0.0))
}

pub struct LiveArgs<'a> {
    pub input_path: &'a str,
    pub start_time: f64,
    pub duration: Option<f64>,
    pub audio_only: bool,
    pub max_height: Option<f64>,
    pub copy_codecs: bool,
    /// Source audio codec: ADTS AAC (MPEG-TS) needs a bitstream fix to copy into MP4.
    pub audio_codec: Option<&'a str>,
    /// Explicit input demuxer seek (seconds).
    pub input_seek_time: Option<f64>,
    /// Explicit output decode skip after the input seek (seconds).
    pub output_seek_time: Option<f64>,
}

/// `buildFfmpegLiveArgs(...)`.
pub fn build_ffmpeg_live_args(o: &LiveArgs) -> Vec<String> {
    let mut a: Vec<String> = ["-hide_banner", "-loglevel", "error", "-nostdin"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let start = if o.start_time.is_nan() { 0.0 } else { o.start_time.max(0.0) };
    let mut absolute = false;
    let push = |a: &mut Vec<String>, xs: &[&str]| a.extend(xs.iter().map(|s| s.to_string()));
    // `Math.max(0, Number(x) || 0)`.
    let non_neg = |v: Option<f64>| v.filter(|n| !n.is_nan()).unwrap_or(0.0).max(0.0);
    let has_explicit_seek = o.input_seek_time.is_some() || o.output_seek_time.is_some();

    if o.copy_codecs {
        if start > 0.0 {
            push(&mut a, &["-ss", &js_num_str(start)]);
        }
        push(&mut a, &["-i", o.input_path]);
    } else if has_explicit_seek {
        let input_seek = non_neg(o.input_seek_time);
        let output_seek = non_neg(o.output_seek_time);
        let capped_output = output_seek.min(LIVE_INPUT_SEEK_MARGIN_SECONDS);
        let overflow = (output_seek - capped_output).max(0.0);
        let adjusted_input = (input_seek + overflow).max(0.0);
        if adjusted_input > 0.05 {
            push(&mut a, &["-ss", &js_num_str(adjusted_input)]);
        }
        push(&mut a, &["-i", o.input_path]);
        if start > 0.05 {
            push(&mut a, &["-copyts", "-ss", &js_num_str(start)]);
            absolute = true;
        } else if capped_output > 0.05 {
            push(&mut a, &["-ss", &js_num_str(capped_output)]);
        }
    } else if start > 0.05 {
        push(&mut a, &["-ss", &js_num_str(start), "-i", o.input_path]);
    } else {
        push(&mut a, &["-i", o.input_path]);
    }

    if let Some(d) = o.duration.filter(|d| *d > 0.0) {
        push(&mut a, &["-t", &js_num_str(d)]);
    }
    // `V` skips attached pictures (cover art) that some MP4/MKV files store first.
    if o.audio_only {
        push(&mut a, &["-map", "0:a:0"]);
    } else {
        push(&mut a, &["-map", "0:V:0", "-map", "0:a:0?"]);
    }

    if o.audio_only {
        if o.copy_codecs {
            push(&mut a, &["-vn", "-c:a", "copy"]);
            if o.audio_codec == Some("aac") {
                push(&mut a, &["-bsf:a", "aac_adtstoasc"]);
            }
        } else {
            push(&mut a, &["-vn", "-c:a", "aac", "-b:a", "192k"]);
            if absolute {
                push(&mut a, &["-af", "asetpts=PTS-STARTPTS"]);
            }
        }
    } else if o.copy_codecs {
        // Container remux only — used when Chromium rejects a "compatible" MP4.
        push(&mut a, &["-c", "copy"]);
        if o.audio_codec == Some("aac") {
            push(&mut a, &["-bsf:a", "aac_adtstoasc"]);
        }
    } else {
        push(
            &mut a,
            &[
                "-c:v", "libx264", "-preset", "ultrafast", "-tune", "zerolatency", "-crf", "23",
                "-pix_fmt", "yuv420p", "-g", "30", "-keyint_min", "30", "-sc_threshold", "0",
            ],
        );
        let mut filters = Vec::new();
        if let Some(h) = o.max_height.filter(|h| *h != 0.0 && !h.is_nan()) {
            filters.push(format!("scale=-2:'min(ih,{})'", js_num_str(h)));
        }
        if absolute {
            filters.push("setpts=PTS-STARTPTS".to_string());
        }
        if !filters.is_empty() {
            push(&mut a, &["-vf", &filters.join(",")]);
        }
        push(&mut a, &["-c:a", "aac", "-b:a", "192k"]);
        if absolute {
            push(&mut a, &["-af", "asetpts=PTS-STARTPTS"]);
        }
    }

    push(
        &mut a,
        &[
            "-movflags",
            "frag_keyframe+empty_moov+default_base_moof",
            "-frag_duration",
            "1000000",
            "-f",
            "mp4",
            "pipe:1",
        ],
    );
    a
}

/// `buildSessionKey(streamKey, startTime, maxHeight, copyCodecs)`.
fn build_session_key(stream_key: &str, start: f64, max_height: Option<f64>, copy: bool) -> String {
    let h = max_height.map(js_num_str).unwrap_or_else(|| "auto".into());
    let base = format!("{stream_key}@{start:.2}@{h}");
    if copy {
        format!("{base}@copy")
    } else {
        base
    }
}

// ---------------------------------------------------------------------------
// liveStreamTranscode.ts (session registry)
// ---------------------------------------------------------------------------

struct ActiveStream {
    started_at: f64,
    generation: u64,
    _child: tokio::process::Child,
}

fn registry() -> &'static Mutex<HashMap<String, ActiveStream>> {
    static R: OnceLock<Mutex<HashMap<String, ActiveStream>>> = OnceLock::new();
    R.get_or_init(Default::default)
}

fn next_generation() -> u64 {
    static G: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    G.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// `stopStreamsForFile(streamKey, exceptSessionKey)`: drop (→ kill) every
/// session of the file except `except`.
fn stop_streams_for_file(stream_key: &str, except: Option<&str>) {
    let prefix = format!("{stream_key}@");
    let removed: Vec<ActiveStream> = {
        let mut r = registry().lock().unwrap_or_else(|p| p.into_inner());
        let keys: Vec<String> = r
            .keys()
            .filter(|k| k.starts_with(&prefix) && Some(k.as_str()) != except)
            .cloned()
            .collect();
        keys.into_iter().filter_map(|k| r.remove(&k)).collect()
    };
    drop(removed);
}

/// `stopAllLiveStreams()`.
pub fn stop_all_live_streams() {
    let all: Vec<ActiveStream> = {
        let mut r = registry().lock().unwrap_or_else(|p| p.into_inner());
        r.drain().map(|(_, v)| v).collect()
    };
    drop(all);
}

/// `stopLiveStream(filePath)`.
pub fn stop_live_stream(lib: &str, file_path: &str) -> bool {
    if file_path.is_empty() {
        return false;
    }
    match resolve_existing_cache(lib, file_path) {
        Some(info) => {
            stop_streams_for_file(&info.cache_key, None);
            true
        }
        None => false,
    }
}

/// Removes the session when the response body is dropped (client disconnect or
/// ffmpeg EOF), killing ffmpeg if it is still running — Node's
/// `destroyActiveStream` on `close` / `aborted`.
struct SessionGuard {
    session_key: String,
    generation: u64,
}

impl Drop for SessionGuard {
    fn drop(&mut self) {
        let removed = {
            let mut r = registry().lock().unwrap_or_else(|p| p.into_inner());
            if r.get(&self.session_key).map(|a| a.generation) == Some(self.generation) {
                r.remove(&self.session_key)
            } else {
                None
            }
        };
        drop(removed);
    }
}

/// ffmpeg's stdout carrying the session guard.
pub struct LiveStdout {
    inner: tokio::process::ChildStdout,
    _guard: SessionGuard,
}

impl tokio::io::AsyncRead for LiveStdout {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

pub enum LiveOutcome {
    /// 404 / 409 / 500 with a JSON (or empty for 409) body.
    Status(u16, Option<Value>),
    /// 200: stream ffmpeg's fMP4 stdout.
    Stream(LiveStdout),
}

pub struct StreamLiveOptions {
    pub start_time: f64,
    pub max_height: Option<f64>,
    pub copy_codecs: bool,
}

/// `streamLive(req, res, filePath, options)` + `pipeLiveTranscode`. The route's
/// `accurate` flag is accepted but unused: probing keyframes or decoding from
/// zero for "accurate" starts adds seconds of latency before the first frame.
pub async fn stream_live(lib: &str, file_path: &str, opts: StreamLiveOptions) -> Result<LiveOutcome, String> {
    let settings = get_transcode_settings();
    let stream_start = if opts.start_time.is_nan() { 0.0 } else { opts.start_time.max(0.0) };
    let audio_only = is_audio_file_path(file_path);
    let max_height = opts.max_height.or_else(|| get_max_height(&settings));

    let Some(info) = resolve_existing_cache(lib, file_path) else {
        return Ok(LiveOutcome::Status(404, Some(json!({ "message": "Source file not found" }))));
    };

    let fp = file_path.to_string();
    let playability = tokio::task::spawn_blocking(move || analyze_playability(&fp))
        .await
        .map_err(|e| e.to_string())??;
    let chunk = get_chunk_duration(stream_start, playability.duration);
    // `resolveLiveStreamCopyCodecs`: never stream-copy pathological MP4 layouts
    // or mid-file starts (copy cuts on keyframes and lands early).
    let copy = opts.copy_codecs
        && (playability.playable || playability.remuxable())
        && !playability.needs_remux()
        && stream_start < 0.05;
    if playability.needs_remux() {
        schedule_layout_remux(lib, file_path, &settings);
    }
    let max_height = if copy { None } else { max_height };

    let session_key = build_session_key(&info.cache_key, stream_start, max_height, copy);
    {
        let existing = {
            let mut r = registry().lock().unwrap_or_else(|p| p.into_inner());
            match r.get(&session_key) {
                Some(a) if now_ms() - a.started_at < 5000.0 => {
                    return Ok(LiveOutcome::Status(409, None));
                }
                Some(_) => r.remove(&session_key),
                None => None,
            }
        };
        drop(existing);
    }
    stop_streams_for_file(&info.cache_key, Some(&session_key));

    let args = build_ffmpeg_live_args(&LiveArgs {
        input_path: file_path,
        start_time: stream_start,
        duration: Some(chunk),
        audio_only,
        max_height,
        copy_codecs: copy,
        audio_codec: playability.audio_codec.as_deref(),
        input_seek_time: None,
        output_seek_time: None,
    });

    let mut child = match tokio::process::Command::new(ffmpeg::ffmpeg_binary())
        .args(&args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("Live transcode process error: {e}");
            return Ok(LiveOutcome::Status(500, Some(json!({ "message": e.to_string() }))));
        }
    };
    let stdout = child.stdout.take().ok_or("ffmpeg stdout unavailable")?;
    if let Some(mut stderr) = child.stderr.take() {
        tokio::spawn(async move {
            use tokio::io::AsyncReadExt;
            let mut s = String::new();
            let _ = stderr.read_to_string(&mut s).await;
            if !s.trim().is_empty() {
                tracing::warn!("Live transcode stderr: {}", s.trim());
            }
        });
    }
    let generation = next_generation();
    registry().lock().unwrap_or_else(|p| p.into_inner()).insert(
        session_key.clone(),
        ActiveStream { started_at: now_ms(), generation, _child: child },
    );
    Ok(LiveOutcome::Stream(LiveStdout {
        inner: stdout,
        _guard: SessionGuard { session_key, generation },
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_args_reencode_with_height() {
        let a = build_ffmpeg_live_args(&LiveArgs {
            input_path: "in.mkv",
            start_time: 0.0,
            duration: Some(30.0),
            audio_only: false,
            max_height: Some(1080.0),
            copy_codecs: false,
            audio_codec: None,
            input_seek_time: None,
            output_seek_time: None,
        });
        assert!(a.join(" ").contains("-i in.mkv -t 30 -map 0:V:0 -map 0:a:0? -c:v libx264"));
        assert!(a.contains(&"scale=-2:'min(ih,1080)'".to_string()));
    }

    fn live(start: f64, audio_only: bool, copy: bool, codec: Option<&str>) -> LiveArgs<'_> {
        LiveArgs {
            input_path: "x",
            start_time: start,
            duration: Some(4.5),
            audio_only,
            max_height: None,
            copy_codecs: copy,
            audio_codec: codec,
            input_seek_time: None,
            output_seek_time: None,
        }
    }

    #[test]
    fn live_args_explicit_seek() {
        let mut o = live(25.5, true, false, None);
        o.input_seek_time = Some(5.5);
        o.output_seek_time = Some(20.0);
        assert_eq!(
            build_ffmpeg_live_args(&o)[4..].join(" "),
            "-ss 5.5 -i x -copyts -ss 25.5 -t 4.5 -map 0:a:0 -vn -c:a aac -b:a 192k -af asetpts=PTS-STARTPTS -movflags frag_keyframe+empty_moov+default_base_moof -frag_duration 1000000 -f mp4 pipe:1"
        );
        // Output skip beyond the margin moves into the input seek.
        let mut o = live(0.0, false, false, None);
        o.input_seek_time = Some(10.0);
        o.output_seek_time = Some(30.0);
        let a = build_ffmpeg_live_args(&o).join(" ");
        assert!(a.contains("-ss 20 -i x -ss 20 -t 4.5"), "{a}");
    }

    #[test]
    fn live_args_plain_seek_is_input_only() {
        let a = build_ffmpeg_live_args(&live(25.5, false, false, None)).join(" ");
        assert!(a.contains("-ss 25.5 -i x -t 4.5"), "{a}");
        assert!(!a.contains("-copyts"));
    }

    #[test]
    fn live_args_aac_bitstream_fix_only_when_copying_aac() {
        let copy = build_ffmpeg_live_args(&live(0.0, false, true, Some("aac")));
        assert!(copy.join(" ").contains("-c copy -bsf:a aac_adtstoasc"));
        let audio = build_ffmpeg_live_args(&live(0.0, true, true, Some("aac")));
        assert!(audio.join(" ").contains("-c:a copy -bsf:a aac_adtstoasc"));
        assert!(!build_ffmpeg_live_args(&live(0.0, false, true, Some("mp3"))).contains(&"aac_adtstoasc".to_string()));
        assert!(!build_ffmpeg_live_args(&live(0.0, false, false, Some("aac"))).contains(&"aac_adtstoasc".to_string()));
    }

    #[test]
    fn codecs_browser_compatible() {
        assert!(are_codecs_browser_compatible(Some("h264"), Some("aac")));
        assert!(are_codecs_browser_compatible(Some("vp9"), None));
        assert!(!are_codecs_browser_compatible(Some("hevc"), Some("aac")));
        assert!(!are_codecs_browser_compatible(Some("h264"), Some("ac3")));
    }

    #[test]
    fn plan_is_always_direct() {
        let p = Playability {
            playable: false,
            reason: Some("container".into()),
            video_codec: Some("h264".into()),
            audio_codec: Some("aac".into()),
            duration: 3.0,
            needs_remux: Some(false),
            container: Some(Some("matroska,webm".into())),
            remuxable: Some(true),
        };
        let plan = resolve_playback_plan(p, false);
        assert_eq!(plan.mode, "direct");
        assert_eq!(plan.transcode_enabled, Some(false));
        assert!(plan.remux_copy);
        assert_eq!(plan.reason.as_deref(), Some("container"));
        let j = plan.playability.unwrap().to_json();
        assert_eq!(j["container"], "matroska,webm");
        assert_eq!(j["remuxable"], true);
    }

    #[test]
    fn trim_removes_oldest_groups_but_keeps_active_writers() {
        let dir = std::env::temp_dir().join(format!("mc-trim-{}", std::process::id()));
        let lib = dir.to_string_lossy().into_owned();
        let cache = cache_dir(&lib);
        std::fs::create_dir_all(&cache).unwrap();
        let mb = vec![0u8; 1024 * 1024];
        let write = |name: &str| std::fs::write(win32_join(&[&cache, name]), &mb).unwrap();
        let running = win32_join(&[&cache, "busy.json"]);
        write_cache_meta(&running, &json!({ "status": "running" }));
        std::thread::sleep(std::time::Duration::from_millis(20));
        write("old.mp4");
        write("old.json");
        std::thread::sleep(std::time::Duration::from_millis(20));
        write("orphan.part.mp4");
        std::thread::sleep(std::time::Duration::from_millis(20));
        write("new.mp4");
        // Limit ~1.5 MiB: drop groups oldest-first until under it, skip the writer.
        let (removed, _) = trim_cache_to_limit(&lib, 1.5 / 1024.0);
        assert_eq!(removed, 3);
        assert!(!Path::new(&win32_join(&[&cache, "old.mp4"])).exists());
        assert!(!Path::new(&win32_join(&[&cache, "orphan.part.mp4"])).exists());
        assert!(Path::new(&win32_join(&[&cache, "new.mp4"])).exists());
        assert!(Path::new(&running).exists());
        write_cache_meta(&running, &json!({ "status": "done" }));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn chunk_duration() {
        assert_eq!(get_chunk_duration(0.0, 0.0), 30.0);
        assert_eq!(get_chunk_duration(2.0, 10.0), 8.0);
        assert_eq!(get_chunk_duration(12.0, 10.0), 30.0);
    }
}

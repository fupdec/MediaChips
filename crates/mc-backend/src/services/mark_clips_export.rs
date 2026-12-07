//! Port of `api/services/markClipsExport.ts` — the engine behind the NDJSON
//! `POST /api/Task/exportMarkClips`.
//!
//! It resolves the ranged marks' clips (`findClipsByMarkIds`) and exports them
//! as individual `.mp4` segments into a folder (`mode: 'folder'`) or stitches
//! them into a single concatenated `.mp4` (`mode: 'concat'`, the default) via a
//! temp directory. Each cut/concat reuses the already-ported `ffmpeg::cut_video_segment`
//! / `ffmpeg::concat_video_segments` engines.
//!
//! The generator yields a buffered NDJSON event stream (`JSON.stringify(event) +
//! "\n"` per event, via `http::send_ndjson`) in the exact Node key order. The
//! `shouldStop` abort wiring is irrelevant to a complete, non-aborted run: Node
//! ends with `stopped: false` (folder: `false || processed < total` with
//! `processed == total`; concat: literal `false`), reproduced here.
//!
//! MP4 outputs embed wall-clock `creation_time` in their mvhd/tkhd boxes, so the
//! produced files are NOT byte-identical between two runs (unlike the JPEG
//! families). Parity is verified functionally/structurally (ffprobe), which is in
//! keeping with the standing directive.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;
use serde_json::{Map, Value};

use crate::repositories::marks;
use crate::services::ffmpeg;
use crate::validation::js_number_to_string;

const ERROR_MESSAGE: &str = "Some error occurred while exporting mark clips.";

/// `os.homedir()` on Windows = `%USERPROFILE%`.
fn homedir() -> PathBuf {
    std::env::var("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_default()
}

/// `Date.now()` — milliseconds since the Unix epoch.
fn date_now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// `defaultClipsOutputPath()` = `<home>/Downloads/mediachips-clips-<Date.now()>.mp4`.
fn default_clips_output_path() -> String {
    homedir()
        .join("Downloads")
        .join(format!("mediachips-clips-{}.mp4", date_now_ms()))
        .to_string_lossy()
        .into_owned()
}

/// `defaultClipsOutputDir()` = `<home>/Downloads/mediachips-clips-<Date.now()>`.
fn default_clips_output_dir() -> String {
    homedir()
        .join("Downloads")
        .join(format!("mediachips-clips-{}", date_now_ms()))
        .to_string_lossy()
        .into_owned()
}

/// `String(x).toString()` for a template literal: numbers via JS `Number.toString`,
/// strings verbatim, everything else JS-ish. Used for `mark-${clip.markId}`.
fn js_stringify_scalar(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n
            .as_f64()
            .map(js_number_to_string)
            .unwrap_or_else(|| n.to_string()),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".to_string(),
        other => other.to_string(),
    }
}

/// `String(clip.name || clip.basename || `mark-${clip.markId}`)` then
/// `.replace(/[^\w.\-]+/g,'_').replace(/_+/g,'_').slice(0,64)`; the returned
/// segment name is `seg-<index padStart 4>-<base || markId>.mp4`.
fn safe_segment_name(clip: &Value, index: usize) -> String {
    // clip.name is already `name || basename` (truthy-only) from map_clip_row;
    // clip.basename is `basename ?? undefined` (may be a falsy "" / 0).
    let name_truthy = clip.get("name").map(|v| js_truthy(v)).unwrap_or(false);
    let base_src = clip.get("basename");
    let raw = if name_truthy {
        js_stringify_scalar(clip.get("name").unwrap())
    } else if base_src.map(js_truthy).unwrap_or(false) {
        js_stringify_scalar(base_src.unwrap())
    } else {
        format!(
            "mark-{}",
            clip.get("markId").map(js_stringify_scalar).unwrap_or_default()
        )
    };

    let base = sanitize_segment_base(&raw);
    let tail = if base.is_empty() {
        clip.get("markId").map(js_stringify_scalar).unwrap_or_default()
    } else {
        base
    };
    format!("seg-{:04}-{}.mp4", index, tail)
}

/// `raw.replace(/[^\w.\-]+/g,'_').replace(/_+/g,'_').slice(0,64)`.
/// `\w` (no `u` flag) = ASCII `[A-Za-z0-9_]`; `.` and `-` are also kept.
fn sanitize_segment_base(raw: &str) -> String {
    // Pass 1: collapse each maximal run of disallowed chars into a single '_'.
    let mut pass1 = String::new();
    let mut in_bad = false;
    for ch in raw.chars() {
        let keep = ch.is_ascii_alphanumeric() || ch == '_' || ch == '.' || ch == '-';
        if keep {
            pass1.push(ch);
            in_bad = false;
        } else if !in_bad {
            pass1.push('_');
            in_bad = true;
        }
    }
    // Pass 2: collapse runs of '_' into a single '_'.
    let mut pass2 = String::new();
    let mut prev_us = false;
    for ch in pass1.chars() {
        if ch == '_' {
            if !prev_us {
                pass2.push('_');
            }
            prev_us = true;
        } else {
            pass2.push(ch);
            prev_us = false;
        }
    }
    // slice(0, 64): result is ASCII here, so chars == UTF-16 code units.
    pass2.chars().take(64).collect()
}

/// JS truthiness for a clip field Value.
fn js_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(true),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// `Number(clip.segmentStart) || 0` — mapped segmentStart is already finite.
fn clip_start(clip: &Value) -> f64 {
    let n = clip.get("segmentStart").and_then(Value::as_f64).unwrap_or(0.0);
    if n == 0.0 || n.is_nan() {
        0.0
    } else {
        n
    }
}

/// `const end = Number(clip.segmentEnd); Number.isFinite(end) ? max(0.05, end-start) : 0.05`.
/// A non-finite mapped segmentEnd serializes to JSON `null`, so `as_f64` is `None`.
fn clip_duration(clip: &Value, start: f64) -> f64 {
    match clip.get("segmentEnd").and_then(Value::as_f64) {
        Some(end) if end.is_finite() => (end - start).max(0.05),
        _ => 0.05,
    }
}

/// `mkdtemp(join(os.tmpdir(), 'mc-clips-'))`.
fn make_temp_dir() -> std::io::Result<PathBuf> {
    let base = std::env::temp_dir();
    loop {
        let cand = base.join(format!("mc-clips-{:x}", nanos_now()));
        match std::fs::create_dir(&cand) {
            Ok(()) => return Ok(cand),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
}

fn nanos_now() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// `iterateMarkClipsExport(db, { markIds, outputPath, sort, mode, shouldStop })`.
/// `mark_ids` are the controller-filtered finite positives. Returns the buffered
/// NDJSON event list.
pub fn iterate_mark_clips_export(
    conn: &Connection,
    mark_ids: &[f64],
    output_path: Option<&str>,
    sort: &str,
    mode: &str,
) -> Vec<Value> {
    let mut events: Vec<Value> = Vec::new();

    let clips = match marks::find_clips_by_mark_ids(conn, mark_ids, sort, None, None) {
        Ok(c) => c,
        Err(_) => {
            events.push(error_event());
            return events;
        }
    };
    let total = clips.len();
    let export_mode = if mode == "folder" { "folder" } else { "concat" };
    let resolved_output = {
        let trimmed = crate::paths::js_trim(output_path.unwrap_or(""));
        if trimmed.is_empty() {
            if export_mode == "folder" {
                default_clips_output_dir()
            } else {
                default_clips_output_path()
            }
        } else {
            trimmed.to_string()
        }
    };

    // prepare
    events.push(progress_prepare(total, &resolved_output, export_mode));

    if total == 0 {
        events.push(complete_empty(&resolved_output, export_mode));
        return events;
    }

    if export_mode == "folder" {
        if std::fs::create_dir_all(&resolved_output).is_err() {
            events.push(error_event());
            return events;
        }
        let mut processed = 0usize;
        for (index, clip) in clips.iter().enumerate() {
            let start = clip_start(clip);
            let duration = clip_duration(clip, start);
            let segment_path = Path::new(&resolved_output)
                .join(safe_segment_name(clip, index))
                .to_string_lossy()
                .into_owned();
            let input = clip.get("path").and_then(Value::as_str).unwrap_or("");
            if ffmpeg::cut_video_segment(input, &segment_path, start, duration).is_err() {
                events.push(error_event());
                return events;
            }
            processed += 1;
            events.push(progress_cut(
                processed,
                total,
                clip,
                &resolved_output,
                export_mode,
            ));
        }
        // stopped = shouldStop() || processed < total  → false
        events.push(complete_run(
            processed,
            total,
            &resolved_output,
            processed < total,
            export_mode,
        ));
        return events;
    }

    // concat mode
    if let Some(parent) = Path::new(&resolved_output).parent() {
        if !parent.as_os_str().is_empty() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    let temp_dir = match make_temp_dir() {
        Ok(d) => d,
        Err(_) => {
            events.push(error_event());
            return events;
        }
    };
    let mut segment_paths: Vec<String> = Vec::new();
    let mut failed = false;
    for (index, clip) in clips.iter().enumerate() {
        let start = clip_start(clip);
        let duration = clip_duration(clip, start);
        let segment_path = temp_dir
            .join(format!("seg-{:04}.mp4", index))
            .to_string_lossy()
            .into_owned();
        let input = clip.get("path").and_then(Value::as_str).unwrap_or("");
        if ffmpeg::cut_video_segment(input, &segment_path, start, duration).is_err() {
            events.push(error_event());
            failed = true;
            break;
        }
        segment_paths.push(segment_path);
        events.push(progress_cut_concat(
            index + 1,
            total,
            clip,
            &resolved_output,
            export_mode,
        ));
    }

    if !failed {
        // shouldStop() || !segmentPaths.length  → false (segments present)
        if segment_paths.is_empty() {
            events.push(complete_run(0, total, &resolved_output, true, export_mode));
        } else {
            events.push(progress_concat_stage(total, &resolved_output, export_mode));
            let list_file = temp_dir
                .join("concat.txt")
                .to_string_lossy()
                .into_owned();
            if ffmpeg::concat_video_segments(&segment_paths, &resolved_output, &list_file).is_err()
            {
                events.push(error_event());
            } else {
                events.push(complete_run(total, total, &resolved_output, false, export_mode));
            }
        }
    }

    // finally: rm(tempDir, { recursive: true, force: true }).catch(() => undefined)
    let _ = std::fs::remove_dir_all(&temp_dir);

    events
}

// --- event builders (exact Node key order) --------------------------------

fn error_event() -> Value {
    let mut m = Map::new();
    m.insert("type".into(), Value::String("error".into()));
    m.insert("message".into(), Value::String(ERROR_MESSAGE.into()));
    Value::Object(m)
}

fn progress_prepare(total: usize, output: &str, mode: &str) -> Value {
    let mut m = Map::new();
    m.insert("type".into(), Value::String("progress".into()));
    m.insert("stage".into(), Value::String("prepare".into()));
    m.insert("processed".into(), Value::from(0u64));
    m.insert("total".into(), Value::from(total as u64));
    m.insert("remaining".into(), Value::from(total as u64));
    m.insert("outputPath".into(), Value::String(output.into()));
    m.insert("mode".into(), Value::String(mode.into()));
    Value::Object(m)
}

fn complete_empty(output: &str, mode: &str) -> Value {
    let mut m = Map::new();
    m.insert("type".into(), Value::String("complete".into()));
    m.insert("processed".into(), Value::from(0u64));
    m.insert("total".into(), Value::from(0u64));
    m.insert("outputPath".into(), Value::String(output.into()));
    m.insert("stopped".into(), Value::Bool(false));
    m.insert("mode".into(), Value::String(mode.into()));
    m.insert(
        "message".into(),
        Value::String("No ranged marks to export".into()),
    );
    Value::Object(m)
}

fn progress_cut(processed: usize, total: usize, clip: &Value, output: &str, mode: &str) -> Value {
    let remaining = total.saturating_sub(processed);
    let mut m = Map::new();
    m.insert("type".into(), Value::String("progress".into()));
    m.insert("stage".into(), Value::String("cut".into()));
    m.insert("processed".into(), Value::from(processed as u64));
    m.insert("total".into(), Value::from(total as u64));
    m.insert("remaining".into(), Value::from(remaining as u64));
    m.insert(
        "current".into(),
        clip.get("path").cloned().unwrap_or(Value::Null),
    );
    m.insert(
        "markId".into(),
        clip.get("markId").cloned().unwrap_or(Value::Null),
    );
    m.insert("outputPath".into(), Value::String(output.into()));
    m.insert("mode".into(), Value::String(mode.into()));
    Value::Object(m)
}

/// concat-mode cut uses `processed: index + 1` (same key order as folder cut).
fn progress_cut_concat(
    processed: usize,
    total: usize,
    clip: &Value,
    output: &str,
    mode: &str,
) -> Value {
    progress_cut(processed, total, clip, output, mode)
}

fn progress_concat_stage(total: usize, output: &str, mode: &str) -> Value {
    let mut m = Map::new();
    m.insert("type".into(), Value::String("progress".into()));
    m.insert("stage".into(), Value::String("concat".into()));
    m.insert("processed".into(), Value::from(total as u64));
    m.insert("total".into(), Value::from(total as u64));
    m.insert("remaining".into(), Value::from(0u64));
    m.insert("outputPath".into(), Value::String(output.into()));
    m.insert("mode".into(), Value::String(mode.into()));
    Value::Object(m)
}

fn complete_run(processed: usize, total: usize, output: &str, stopped: bool, mode: &str) -> Value {
    let mut m = Map::new();
    m.insert("type".into(), Value::String("complete".into()));
    m.insert("processed".into(), Value::from(processed as u64));
    m.insert("total".into(), Value::from(total as u64));
    m.insert("outputPath".into(), Value::String(output.into()));
    m.insert("stopped".into(), Value::Bool(stopped));
    m.insert("mode".into(), Value::String(mode.into()));
    Value::Object(m)
}

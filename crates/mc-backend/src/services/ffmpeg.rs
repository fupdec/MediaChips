//! ffmpeg-backed frame/thumbnail extraction — the functional port of the Node
//! backend's `api/utils/ffmpeg.ts` (`extractVideoFrame`, `extractVideoThumbnail`,
//! `pushSingleImageOutput`, `runFfmpeg`), its binary resolution
//! (`api/utils/ffmpegPaths.ts` `getFfmpegPath`) and the atomic output write
//! (`api/services/safeFileReplace.ts` `writeFileAtomically`).
//!
//! It shells out to the `ffmpeg` binary (resolved from `FFMPEG_PATH`, the bundled
//! `ffmpeg-static`, or the system `PATH`) with byte-identical argument vectors so
//! that, given the same binary and input, it produces the same single-frame JPEG
//! the Node backend does. The seek-seconds computation (ffprobe duration →
//! `resolveThumbnailSeekSeconds`) lives in `services::ffprobe`.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::services::ffprobe::{probe_grid_video_info, thumbnail_seek_seconds};
use crate::validation::{js_extname, js_number_to_string};

// ---------------------------------------------------------------------------
// Binary resolution (api/utils/ffmpegPaths.ts getFfmpegPath)
// ---------------------------------------------------------------------------

fn exe_ext() -> &'static str {
    if cfg!(target_os = "windows") {
        ".exe"
    } else {
        ""
    }
}

/// `resolveBundledBinary(require('ffmpeg-static'))`: the `ffmpeg-static` package
/// exports the binary at `node_modules/ffmpeg-static/ffmpeg{ext}` (NOT under a
/// `bin/{plat}/{arch}` subtree like `ffprobe-static`). Look for it under a few
/// candidate roots, preferring an `app.asar.unpacked` copy.
fn bundled_ffmpeg() -> Option<PathBuf> {
    let rel = format!("node_modules/ffmpeg-static/ffmpeg{}", exe_ext());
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

/// `getFfmpegPath()`: `FFMPEG_PATH` if it exists on disk, else the bundled static
/// binary, else the bare name `ffmpeg` (resolved via `PATH`).
pub(crate) fn ffmpeg_binary() -> PathBuf {
    if let Ok(p) = std::env::var("FFMPEG_PATH") {
        if !p.is_empty() && Path::new(&p).exists() {
            return PathBuf::from(p);
        }
    }
    if let Some(b) = bundled_ffmpeg() {
        return b;
    }
    PathBuf::from("ffmpeg")
}

// ---------------------------------------------------------------------------
// runFfmpeg (api/utils/ffmpeg.ts runProcess, ffmpeg-specific)
// ---------------------------------------------------------------------------

/// `runProcess(getFfmpegPath(), args)`: succeed on exit code 0, else reject with
/// the last (up to 8) meaningful stderr lines (progress lines filtered out),
/// falling back to `"{binary} exited with code {code}"`.
pub(crate) fn run_ffmpeg(args: &[&str]) -> Result<(), String> {
    let bin = ffmpeg_binary();
    let output = Command::new(&bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| e.to_string())?;

    if output.status.success() {
        return Ok(());
    }

    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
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
            Some(c) => Err(format!("{} exited with code {}", bin.display(), c)),
            None => Err(format!("{} exited with code null", bin.display())),
        }
    }
}

// ---------------------------------------------------------------------------
// writeFileAtomically (api/services/safeFileReplace.ts)
// ---------------------------------------------------------------------------

/// `SINGLE_IMAGE_EXT = /\.(jpe?g|png|webp|bmp|gif)$/i`.
fn is_single_image_ext(output: &str) -> bool {
    let lower = output.to_ascii_lowercase();
    lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".png")
        || lower.ends_with(".webp")
        || lower.ends_with(".bmp")
        || lower.ends_with(".gif")
}

/// `/\.jpe?g$/i.test(name)`.
fn is_jpeg_ext(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".jpg") || lower.ends_with(".jpeg")
}

/// `pushSingleImageOutput(args, output)` (no options → `overwrite !== false` is
/// true): `-update 1` for a single-image extension, then `-y`, then the output.
fn push_single_image_output(args: &mut Vec<String>, output: &str) {
    if is_single_image_ext(output) {
        args.push("-update".to_string());
        args.push("1".to_string());
    }
    // options?.overwrite !== false  ⇒  undefined !== false  ⇒  true.
    args.push("-y".to_string());
    args.push(output.to_string());
}

/// `replaceFileWithRetry(tempPath, resolved)`: unlink the destination (ignoring a
/// missing-file error), rename, falling back to copy; retried a few times on the
/// transient Windows sharing errors.
fn replace_file_with_retry(temp_path: &str, resolved: &str) -> Result<(), String> {
    let mut last_err: Option<String> = None;
    for _ in 0..10 {
        let _ = std::fs::remove_file(resolved);
        match std::fs::rename(temp_path, resolved) {
            Ok(()) => return Ok(()),
            Err(_) => match std::fs::copy(temp_path, resolved) {
                Ok(_) => {
                    let _ = std::fs::remove_file(temp_path);
                    return Ok(());
                }
                Err(e) => {
                    last_err = Some(e.to_string());
                }
            },
        }
    }
    Err(last_err.unwrap_or_else(|| "failed to replace output file".to_string()))
}

/// `writeFileAtomically(outputPath, writeTemp)`: normalize the path, create its
/// directory, write to a unique `${stem}.${pid}.${Date.now()}.tmp${ext||'.bin'}`
/// temp file via `write_temp`, then atomically replace the destination. The temp
/// file is removed on failure. Returns the resolved (normalized) output path.
fn write_file_atomically<F>(output_path: &str, write_temp: F) -> Result<String, String>
where
    F: FnOnce(&str) -> Result<(), String>,
{
    let resolved = crate::paths::win32_normalize(output_path);

    if let Some(parent) = Path::new(&resolved).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }

    let ext = js_extname(&resolved); // includes the leading dot, or ""
    let stem: &str = if ext.is_empty() {
        &resolved
    } else {
        &resolved[..resolved.len() - ext.len()]
    };
    let pid = std::process::id();
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let temp_ext = if ext.is_empty() { ".bin" } else { ext };
    let temp_path = format!("{stem}.{pid}.{now_ms}.tmp{temp_ext}");

    match write_temp(&temp_path) {
        Ok(()) => {}
        Err(e) => {
            let _ = std::fs::remove_file(&temp_path);
            return Err(e);
        }
    }

    if let Err(e) = replace_file_with_retry(&temp_path, &resolved) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(e);
    }

    Ok(resolved)
}

// ---------------------------------------------------------------------------
// extractVideoFrame / extractVideoThumbnail (api/utils/ffmpeg.ts)
// ---------------------------------------------------------------------------

/// `extractVideoFrame({ input, output, timestamp, vf, jpegQuality })`:
///   args = []
///   if (timestamp) args.push('-ss', timestamp)
///   args.push('-i', input, '-frames:v', '1')
///   if (vf) args.push('-vf', vf)
///   if (jpegQuality != null && /\.jpe?g$/i.test(tempPath)) args.push('-q:v', String(jpegQuality))
///   pushSingleImageOutput(args, tempPath); await runFfmpeg(args)
pub fn extract_video_frame(
    input: &str,
    output: &str,
    timestamp: Option<&str>,
    vf: Option<&str>,
    jpeg_quality: Option<f64>,
) -> Result<String, String> {
    write_file_atomically(output, |temp_path| {
        let mut args: Vec<String> = Vec::new();
        // `if (timestamp)`: a non-empty string only (undefined/"" are skipped).
        if let Some(ts) = timestamp {
            if !ts.is_empty() {
                args.push("-ss".to_string());
                args.push(ts.to_string());
            }
        }
        args.push("-i".to_string());
        args.push(input.to_string());
        args.push("-frames:v".to_string());
        args.push("1".to_string());
        if let Some(v) = vf {
            if !v.is_empty() {
                args.push("-vf".to_string());
                args.push(v.to_string());
            }
        }
        if let Some(q) = jpeg_quality {
            if is_jpeg_ext(temp_path) {
                args.push("-q:v".to_string());
                args.push(js_number_to_string(q));
            }
        }
        push_single_image_output(&mut args, temp_path);
        let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        run_ffmpeg(&arg_refs)
    })
}

/// `extractVideoThumbnail({ input, outputPath, height, seekRatio, jpegQuality })`:
///   let seekSeconds = 1; try { … = resolveThumbnailSeekSeconds(…) } catch {}
///   args = ['-ss', String(seekSeconds), '-i', input, '-vf', `scale=-1:${height}`, '-frames:v', '1']
///   if (jpegQuality != null && /\.jpe?g$/i.test(tempPath)) args.push('-q:v', String(jpegQuality))
///   pushSingleImageOutput(args, tempPath); await runFfmpeg(args)
///
/// Note the `-vf` precedes `-frames:v` here (the opposite order from
/// `extractVideoFrame`), which is preserved verbatim.
pub fn extract_video_thumbnail(
    input: &str,
    output_path: &str,
    height: f64,
    seek_ratio: f64,
    jpeg_quality: Option<f64>,
) -> Result<String, String> {
    let seek_seconds = thumbnail_seek_seconds(input, seek_ratio);
    let scale = format!("scale=-1:{}", js_number_to_string(height));
    write_file_atomically(output_path, |temp_path| {
        let mut args: Vec<String> = vec![
            "-ss".to_string(),
            js_number_to_string(seek_seconds),
            "-i".to_string(),
            input.to_string(),
            "-vf".to_string(),
            scale.clone(),
            "-frames:v".to_string(),
            "1".to_string(),
        ];
        if let Some(q) = jpeg_quality {
            if is_jpeg_ext(temp_path) {
                args.push("-q:v".to_string());
                args.push(js_number_to_string(q));
            }
        }
        push_single_image_output(&mut args, temp_path);
        let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        run_ffmpeg(&arg_refs)
    })
}

/// `extractAudioCoverArt({ input, outputPath, height, jpegQuality })` (utils/
/// ffmpeg.ts): extract the embedded cover image of an audio file.
///   args = ['-i', input, '-an', '-map', '0:v:0', '-vf', `scale=-1:${height}`,
///           '-frames:v', '1', '-q:v', String(jpegQuality)]
///   pushSingleImageOutput(args, tempPath); await runFfmpeg(args)
/// Unlike the video helpers, `-q:v` is pushed unconditionally (the output is
/// always a `.jpg`), matching Node.
pub fn extract_audio_cover_art(
    input: &str,
    output_path: &str,
    height: f64,
    jpeg_quality: f64,
) -> Result<String, String> {
    let scale = format!("scale=-1:{}", js_number_to_string(height));
    write_file_atomically(output_path, |temp_path| {
        let mut args: Vec<String> = vec![
            "-i".to_string(),
            input.to_string(),
            "-an".to_string(),
            "-map".to_string(),
            "0:v:0".to_string(),
            "-vf".to_string(),
            scale.clone(),
            "-frames:v".to_string(),
            "1".to_string(),
            "-q:v".to_string(),
            js_number_to_string(jpeg_quality),
        ];
        push_single_image_output(&mut args, temp_path);
        let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        run_ffmpeg(&arg_refs)
    })
}

// ---------------------------------------------------------------------------
// VideoGrid contact-sheet generator
//   (api/services/videoGrid.ts + shared/videoPreview.ts grid geometry)
// ---------------------------------------------------------------------------

/// `VIDEO_GRID_JPEG_QUALITY`.
const VIDEO_GRID_JPEG_QUALITY: f64 = 4.0;
/// `VIDEO_GRID_REFERENCE_ASPECT_RATIO = 16 / 9`.
const VIDEO_GRID_REFERENCE_ASPECT_RATIO: f64 = 16.0 / 9.0;
/// `VIDEO_GRID_SPRITE.tileWidth`.
const VIDEO_GRID_SPRITE_TILE_WIDTH: f64 = 480.0;

/// `Math.round` of a non-negative value: round half up. All grid dimensions are
/// positive, so Rust's round-half-away-from-zero matches JS here.
fn js_round_nonneg(x: f64) -> i64 {
    x.round() as i64
}

/// `getGridTileDimensions(aspectRatio)` → `{ tileWidth, tileHeight }` (defaults:
/// `referenceTileWidth = 480`, `referenceAspectRatio = 16/9`).
fn get_grid_tile_dimensions(aspect_ratio: f64) -> (i64, i64) {
    let reference_tile_width = VIDEO_GRID_SPRITE_TILE_WIDTH;
    let reference_aspect_ratio = VIDEO_GRID_REFERENCE_ASPECT_RATIO;
    let normalized = if aspect_ratio.is_finite() && aspect_ratio > 0.0 {
        aspect_ratio
    } else {
        reference_aspect_ratio
    };
    let reference_tile_height = reference_tile_width / reference_aspect_ratio;
    if normalized >= reference_aspect_ratio {
        (
            reference_tile_width as i64,
            js_round_nonneg(reference_tile_width / normalized),
        )
    } else {
        (
            js_round_nonneg(reference_tile_height * normalized),
            js_round_nonneg(reference_tile_height),
        )
    }
}

/// `makeXstackLayout(i, cols)` — the xstack layout cell for tile `i`.
fn make_xstack_layout(i: i64, cols: i64) -> String {
    let current_column = i % cols;
    let current_row = i / cols; // Math.floor for non-negative i / positive cols.
    let col_side: Vec<&str> = if current_column == 0 {
        vec!["0"]
    } else {
        vec!["w0"; current_column as usize]
    };
    let row_side: Vec<&str> = if current_row == 0 {
        vec!["0"]
    } else {
        vec!["h0"; current_row as usize]
    };
    format!("{}_{}", col_side.join("+"), row_side.join("+"))
}

/// `gridTileSeekSeconds(durationSec, tileIndex, tileCount)` → whole seconds, or
/// `None` when the slice cannot be sampled.
fn grid_tile_seek_seconds(duration: f64, index: i64, count: i64) -> Option<i64> {
    if !duration.is_finite() || duration <= 0.0 {
        return None;
    }
    if index < 0 || count <= 0 || index >= count {
        return None;
    }
    // `durSlice = Number.parseInt(String(duration / count), 10)`. For the
    // positive, finite, plain-decimal range of a real duration this equals the
    // truncated integer part.
    let dur_slice = (duration / count as f64).trunc();
    if !dur_slice.is_finite() || dur_slice < 0.0 {
        return None;
    }
    let raw = (index as f64 + 0.5) * dur_slice;
    if !raw.is_finite() || raw < 0.0 {
        return None;
    }
    let seek = (raw + 1e-9).floor();
    let max_seek = (duration - 0.05).floor().max(0.0);
    Some(seek.min(max_seek) as i64)
}

/// `formatGridSeekTimestamp(seconds)` → `"HH:MM:SS"` (whole seconds).
fn format_grid_seek_timestamp(seconds: i64) -> String {
    let total = seconds.max(0);
    let hrs = total / 3600;
    let mins = (total % 3600) / 60;
    let secs = total % 60;
    format!("{:02}:{:02}:{:02}", hrs, mins, secs)
}

/// `planGridTileTimestamps(durationSec, tileCount)` → the per-tile `-ss`
/// timestamps (`seek ?? 0` for every tile).
fn plan_grid_tile_timestamps(duration: f64, tile_count: i64) -> Vec<String> {
    let mut timestamps = Vec::new();
    let mut i = 0;
    while i < tile_count {
        let seek = grid_tile_seek_seconds(duration, i, tile_count).unwrap_or(0);
        timestamps.push(format_grid_seek_timestamp(seek));
        i += 1;
    }
    timestamps
}

/// `generateVideoGrid(opts, dbPath)` → `VideoGrid(opts, dbPath).generate()`.
///
/// Composes a `cols × rows` contact sheet with a single ffmpeg process (N
/// `-ss` seeks of the same input + one `xstack`), written atomically to
/// `<dbPath>/media/videos/grids/<output>`. Returns `Ok(Some(output))` on
/// success (Node's `{ output }`); `Ok(None)` for the unreachable "duration is
/// not a number" branch (the ffprobe payload is always normalized to a number,
/// so this never fires); `Err` when ffprobe or ffmpeg fails (Node: the thrown
/// error → `sendAsClientError`).
pub fn generate_video_grid(
    input: &str,
    output: &str,
    cols: i64,
    rows: i64,
    db_path: &str,
) -> Result<Option<String>, String> {
    // constructor: gridsPath = path.join(dbPath, 'media/videos/grids'); ensureDir.
    let grids_path = crate::paths::win32_join(&[db_path, "media/videos/grids"]);
    if !Path::new(&grids_path).exists() {
        std::fs::create_dir_all(&grids_path).map_err(|e| e.to_string())?;
    }
    let tile_count = rows * cols;

    // getVideoInfo(input): ffprobe failure propagates as Err.
    let (duration, aspect_ratio) = probe_grid_video_info(input)?;
    // `if (typeof duration !== 'number') return false;` — unreachable (duration
    // is always a finite number after normalization).

    let (tile_width, tile_height) = get_grid_tile_dimensions(aspect_ratio);
    let timestamps = plan_grid_tile_timestamps(duration, tile_count);
    let out_path = crate::paths::win32_join(&[&grids_path, output]);

    let mut scales: Vec<String> = Vec::new();
    let mut stack_pads: Vec<String> = Vec::new();
    let mut layouts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < tile_count {
        scales.push(format!(
            "[{i}:v]scale={tw}:{th}:force_original_aspect_ratio=decrease,\
             pad={tw}:{th}:(ow-iw)/2:(oh-ih)/2,setsar=1[v{i}]",
            i = i,
            tw = tile_width,
            th = tile_height
        ));
        stack_pads.push(format!("[v{}]", i));
        layouts.push(make_xstack_layout(i, cols));
        i += 1;
    }
    let filter_complex = format!(
        "{};{}xstack=inputs={}:layout={}[v]",
        scales.join(";"),
        stack_pads.join(""),
        tile_count,
        layouts.join("|")
    );

    write_file_atomically(&out_path, |temp_path| {
        let mut args: Vec<String> = vec![
            "-hide_banner".to_string(),
            "-loglevel".to_string(),
            "error".to_string(),
            "-y".to_string(),
        ];
        for timestamp in &timestamps {
            // -ss before -i for fast keyframe seek (same as extractVideoFrame).
            args.push("-ss".to_string());
            args.push(timestamp.clone());
            args.push("-i".to_string());
            args.push(input.to_string());
        }
        args.push("-filter_complex".to_string());
        args.push(filter_complex.clone());
        args.push("-map".to_string());
        args.push("[v]".to_string());
        args.push("-frames:v".to_string());
        args.push("1".to_string());
        args.push("-q:v".to_string());
        args.push(js_number_to_string(VIDEO_GRID_JPEG_QUALITY));
        args.push(temp_path.to_string());
        let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        run_ffmpeg(&arg_refs)
    })?;

    Ok(Some(output.to_string()))
}

// ---------------------------------------------------------------------------
// cutVideoSegment / concatVideoSegments (api/utils/ffmpeg.ts)
// ---------------------------------------------------------------------------

/// `Math.max(0, Number(x) || 0)` — NaN/0/±0 → 0, negatives clamped to 0.
fn clamp_nonneg(x: f64) -> f64 {
    let n = if x.is_finite() && x != 0.0 { x } else { 0.0 };
    if n < 0.0 {
        0.0
    } else {
        n
    }
}

/// `Math.max(0.05, Number(x) || 0)`.
fn clamp_min_duration(x: f64) -> f64 {
    let n = if x.is_finite() && x != 0.0 { x } else { 0.0 };
    if n < 0.05 {
        0.05
    } else {
        n
    }
}

/// `cutVideoSegment({ input, outputPath, startSeconds, durationSeconds })`: try a
/// stream-copy cut first (`-ss <start> -i <input> -t <dur> -c copy
/// -avoid_negative_ts make_zero`), falling back to an x264/aac re-encode on
/// failure. Writes directly to `output_path` (no atomic temp — matches Node) and
/// returns it.
pub fn cut_video_segment(
    input: &str,
    output_path: &str,
    start_seconds: f64,
    duration_seconds: f64,
) -> Result<String, String> {
    let start = js_number_to_string(clamp_nonneg(start_seconds));
    let duration = js_number_to_string(clamp_min_duration(duration_seconds));

    let copy_args: Vec<&str> = vec![
        "-y",
        "-ss",
        &start,
        "-i",
        input,
        "-t",
        &duration,
        "-c",
        "copy",
        "-avoid_negative_ts",
        "make_zero",
        output_path,
    ];
    if run_ffmpeg(&copy_args).is_ok() {
        return Ok(output_path.to_string());
    }

    let encode_args: Vec<&str> = vec![
        "-y",
        "-ss",
        &start,
        "-i",
        input,
        "-t",
        &duration,
        "-c:v",
        "libx264",
        "-preset",
        "veryfast",
        "-crf",
        "23",
        "-c:a",
        "aac",
        "-b:a",
        "192k",
        "-movflags",
        "+faststart",
        output_path,
    ];
    run_ffmpeg(&encode_args)?;
    Ok(output_path.to_string())
}

/// `concatVideoSegments({ segmentPaths, outputPath, listFilePath })`: write the
/// ffmpeg concat list file (`file '<escaped path>'` per line, single quotes
/// escaped as `'\''`), then try a stream-copy concat, falling back to an
/// x264/aac re-encode on failure. Returns `output_path`.
pub fn concat_video_segments(
    segment_paths: &[String],
    output_path: &str,
    list_file_path: &str,
) -> Result<String, String> {
    let list_body = segment_paths
        .iter()
        .map(|p| format!("file '{}'", p.replace('\'', "'\\''")))
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(list_file_path, list_body).map_err(|e| e.to_string())?;

    let copy_args: Vec<&str> = vec![
        "-y",
        "-f",
        "concat",
        "-safe",
        "0",
        "-i",
        list_file_path,
        "-c",
        "copy",
        "-movflags",
        "+faststart",
        output_path,
    ];
    if run_ffmpeg(&copy_args).is_ok() {
        return Ok(output_path.to_string());
    }

    let encode_args: Vec<&str> = vec![
        "-y",
        "-f",
        "concat",
        "-safe",
        "0",
        "-i",
        list_file_path,
        "-c:v",
        "libx264",
        "-preset",
        "veryfast",
        "-crf",
        "23",
        "-c:a",
        "aac",
        "-b:a",
        "192k",
        "-movflags",
        "+faststart",
        output_path,
    ];
    run_ffmpeg(&encode_args)?;
    Ok(output_path.to_string())
}

// ---------------------------------------------------------------------------
// trimVideoFile (api/utils/ffmpeg.ts) — cancellable copy→encode trim
// ---------------------------------------------------------------------------

/// `isFaststartContainer(filePath)` = `/\.(mp4|m4v|mov)$/i.test(filePath)`.
fn is_faststart_container(file_path: &str) -> bool {
    let lower = file_path.to_ascii_lowercase();
    lower.ends_with(".mp4") || lower.ends_with(".m4v") || lower.ends_with(".mov")
}

/// `encodeOutput` for the re-encode fallback: `isFaststartContainer(output) ?
/// output : `${output.replace(/\.[^.]+$/, '')}.mp4``. The regex strips a trailing
/// `.<run-of-non-dot-chars>` (if any) and appends `.mp4`.
fn encode_fallback_output(output: &str) -> String {
    if is_faststart_container(output) {
        return output.to_string();
    }
    if let Some(pos) = output.rfind('.') {
        let tail = &output[pos + 1..];
        if !tail.is_empty() && !tail.contains('.') {
            return format!("{}.mp4", &output[..pos]);
        }
    }
    format!("{output}.mp4")
}

/// `runProcess(getFfmpegPath(), args, { signal })`: like `run_ffmpeg` but spawns
/// the child so it can be killed when `cancel` is set. On a kill it rejects with
/// `"Conversion cancelled"` (the message Node's `runProcess` uses for an aborted
/// signal). stderr is drained on a helper thread so a `-progress pipe:2` stream
/// cannot deadlock the pipe.
fn run_ffmpeg_cancellable(args: &[&str], cancel: &Arc<AtomicBool>) -> Result<(), String> {
    let bin = ffmpeg_binary();
    let mut child = Command::new(&bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;

    let stderr = child.stderr.take();
    let stderr_handle = std::thread::spawn(move || {
        let mut buf: Vec<u8> = Vec::new();
        if let Some(mut s) = stderr {
            let _ = s.read_to_end(&mut buf);
        }
        buf
    });
    let stdout = child.stdout.take();
    let stdout_handle = std::thread::spawn(move || {
        if let Some(mut s) = stdout {
            let mut sink: Vec<u8> = Vec::new();
            let _ = s.read_to_end(&mut sink);
        }
    });

    let status = loop {
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = stderr_handle.join();
            let _ = stdout_handle.join();
            return Err("Conversion cancelled".to_string());
        }
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => {
                let _ = stderr_handle.join();
                let _ = stdout_handle.join();
                return Err(e.to_string());
            }
        }
    };

    let stderr_buf = stderr_handle.join().unwrap_or_default();
    let _ = stdout_handle.join();

    // A kill observed only after `try_wait` already reaped the process.
    if cancel.load(Ordering::SeqCst) && !status.success() {
        return Err("Conversion cancelled".to_string());
    }
    if status.success() {
        return Ok(());
    }

    let stderr = String::from_utf8_lossy(&stderr_buf).into_owned();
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
        match status.code() {
            Some(c) => Err(format!("{} exited with code {}", bin.display(), c)),
            None => Err(format!("{} exited with code null", bin.display())),
        }
    }
}

/// `trimVideoFile(input, output, { startSeconds, durationSeconds, signal })`
/// (api/utils/ffmpeg.ts): try a stream-copy trim (`buildTrimCopyArgs`), and on
/// failure — unless the signal was aborted — delete any partial output and
/// re-encode (`buildTrimEncodeArgs`) to `encodeOutput`. Returns
/// `(outputPath, fallback)`. `start = Math.max(0, Number||0)` and
/// `duration = Math.max(0.05, Number||0)`.
pub fn trim_video_file(
    input: &str,
    output: &str,
    start_seconds: f64,
    duration_seconds: f64,
    cancel: &Arc<AtomicBool>,
) -> Result<(String, bool), String> {
    let start = js_number_to_string(clamp_nonneg(start_seconds));
    let duration = js_number_to_string(clamp_min_duration(duration_seconds));

    // buildTrimCopyArgs(input, output, start, duration)
    let mut copy_args: Vec<&str> = vec![
        "-y",
        "-ss",
        &start,
        "-i",
        input,
        "-t",
        &duration,
        "-c",
        "copy",
        "-avoid_negative_ts",
        "make_zero",
        "-progress",
        "pipe:2",
        "-nostats",
    ];
    if is_faststart_container(output) {
        copy_args.push("-movflags");
        copy_args.push("+faststart");
    }
    copy_args.push(output);

    match run_ffmpeg_cancellable(&copy_args, cancel) {
        Ok(()) => Ok((output.to_string(), false)),
        Err(e) => {
            // `if (options.signal?.aborted) throw error`.
            if cancel.load(Ordering::SeqCst) {
                return Err(e);
            }
            // `if (fs.existsSync(output)) { try { fs.unlinkSync(output) } catch {} }`.
            if Path::new(output).exists() {
                let _ = std::fs::remove_file(output);
            }
            let encode_output = encode_fallback_output(output);
            // buildTrimEncodeArgs(input, encodeOutput, start, duration)
            let encode_args: Vec<&str> = vec![
                "-y",
                "-ss",
                &start,
                "-i",
                input,
                "-t",
                &duration,
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                "23",
                "-c:a",
                "aac",
                "-b:a",
                "192k",
                "-movflags",
                "+faststart",
                "-progress",
                "pipe:2",
                "-nostats",
                &encode_output,
            ];
            run_ffmpeg_cancellable(&encode_args, cancel)?;
            Ok((encode_output, true))
        }
    }
}

// ---------------------------------------------------------------------------
// convertVideoFile (api/utils/ffmpeg.ts) — cancellable transcode
// ---------------------------------------------------------------------------

/// `QUALITY_OPTIONS[quality]` → `(crf, preset)` for the software x264/x265 path.
/// `None` for an unknown quality (`buildConversionArgs` throws `'Unsupported
/// conversion quality'`).
fn conversion_quality_profile(quality: &str) -> Option<(i64, &'static str)> {
    match quality {
        "economy" => Some((28, "veryfast")),
        "balanced" => Some((24, "fast")),
        "quality" => Some((20, "medium")),
        _ => None,
    }
}

/// `shouldUseHardwareVideoEncoder()` = `MEDIA_CHIPS_USE_HARDWARE_VIDEO_ENCODING === '1'`.
fn should_use_hardware_video_encoder() -> bool {
    std::env::var("MEDIA_CHIPS_USE_HARDWARE_VIDEO_ENCODING").as_deref() == Ok("1")
}

/// `resolveConversionVideoEncoder(codec)`: the hardware (videotoolbox) encoders
/// only on darwin with the opt-in env flag; otherwise the software x265/x264.
fn resolve_conversion_video_encoder(codec: &str) -> &'static str {
    if should_use_hardware_video_encoder() && cfg!(target_os = "macos") {
        return if codec == "hevc" {
            "hevc_videotoolbox"
        } else {
            "h264_videotoolbox"
        };
    }
    if codec == "hevc" {
        "libx265"
    } else {
        "libx264"
    }
}

/// `buildConversionScale(resolution)`: `None` for `original` (resolution `None`);
/// else a capped `scale=…` expression. Errors with `'Unsupported conversion
/// resolution'` for an off-list height.
fn build_conversion_scale(resolution: Option<i64>) -> Result<Option<String>, String> {
    let height = match resolution {
        None => return Ok(None),
        Some(h) => h,
    };
    if ![2160, 1080, 720, 480].contains(&height) {
        return Err("Unsupported conversion resolution".to_string());
    }
    Ok(Some(format!(
        "scale=-2:min({height}\\,ih):force_original_aspect_ratio=decrease"
    )))
}

/// `buildConversionArgs(input, output, { codec, resolution, quality, duration })`.
/// `resolution` is `None` for `original`, else the target height; `duration` is
/// the source duration used for the `-t` cap (`Some` in all real calls).
fn build_conversion_args(
    input: &str,
    output: &str,
    codec: &str,
    resolution: Option<i64>,
    quality: &str,
    duration: Option<f64>,
) -> Result<Vec<String>, String> {
    let (crf, preset) = conversion_quality_profile(quality)
        .ok_or_else(|| "Unsupported conversion quality".to_string())?;
    let mut args: Vec<String> = vec!["-hide_banner".into(), "-y".into()];
    if let Some(d) = duration {
        args.push("-t".into());
        args.push(js_number_to_string(d.max(0.1)));
    }
    for a in ["-progress", "pipe:2", "-nostats", "-i"] {
        args.push(a.into());
    }
    args.push(input.into());
    // `V` skips attached pictures (cover art) that some MP4/MKV files store first.
    for a in ["-map", "0:V:0", "-map", "0:a?", "-sn", "-dn"] {
        args.push(a.into());
    }
    if let Some(scale) = build_conversion_scale(resolution)? {
        args.push("-vf".into());
        args.push(scale);
    }
    let encoder = resolve_conversion_video_encoder(codec);
    args.push("-c:v".into());
    args.push(encoder.into());
    if encoder.ends_with("videotoolbox") {
        let hw = match quality {
            "economy" => 70,
            "balanced" => 55,
            "quality" => 40,
            _ => 55,
        };
        args.push("-q:v".into());
        args.push(hw.to_string());
        if codec == "h264" {
            args.push("-profile:v".into());
            args.push("high".into());
        }
        if codec == "hevc" {
            args.push("-tag:v".into());
            args.push("hvc1".into());
        }
    } else {
        args.push("-preset".into());
        args.push(preset.into());
        args.push("-crf".into());
        args.push(crf.to_string());
    }
    args.push("-pix_fmt".into());
    args.push("yuv420p".into());
    for a in [
        "-c:a", "aac", "-profile:a", "aac_low", "-b:a", "128k", "-movflags", "+faststart", "-f",
        "mp4",
    ] {
        args.push(a.into());
    }
    args.push(output.into());
    Ok(args)
}

/// `convertVideoFile(input, output, { codec, resolution, quality, duration,
/// signal })`: a cancellable transcode. `resolution` is `None` for `original`,
/// else the target height. The Node progress callback is omitted — the Rust job
/// model only exposes the terminal snapshot — so no `onProgress` wiring is needed.
/// Returns `Ok(())` on success, `Err("Conversion cancelled")` when aborted.
#[allow(clippy::too_many_arguments)]
pub fn convert_video_file(
    input: &str,
    output: &str,
    codec: &str,
    resolution: Option<i64>,
    quality: &str,
    duration: Option<f64>,
    cancel: &Arc<AtomicBool>,
) -> Result<(), String> {
    // `if (options.signal?.aborted) throw new Error('Conversion cancelled')`.
    if cancel.load(Ordering::SeqCst) {
        return Err("Conversion cancelled".to_string());
    }
    let args = build_conversion_args(input, output, codec, resolution, quality, duration)?;
    let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    run_ffmpeg_cancellable(&arg_refs, cancel)?;
    // `if (options.signal?.aborted) throw new Error('Conversion cancelled')`.
    if cancel.load(Ordering::SeqCst) {
        return Err("Conversion cancelled".to_string());
    }
    Ok(())
}

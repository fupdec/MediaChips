//! `autoChapterDetect.ts` + `autoChapterTitles.ts`: chapter marks from ffmpeg
//! scene detection (subsampled `select=gt(scene)` + `showinfo`), optionally
//! snapped to `silencedetect` ends, spread across the timeline with a
//! duration-aware gap / budget, titled (heuristic "Opening · 0:00"; CLIP labels
//! and Local-AI polish when available) and written as bookmark marks with the
//! chapter icon plus a JPG per mark.
//!
//! CLIP frame labels come from `video_clip_tagger::label_frames_at_timestamps`
//! (zero-shot on a frame inside each chapter); without a downloaded CLIP model
//! titles fall back to the heuristic exactly as Node does (the Local-AI polish
//! is gated on CLIP-grounded labels and therefore follows).

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

use rusqlite::Connection;
use serde_json::{json, Map, Value};

use crate::controllers::tasks_video_preview::format_mark_timestamp;
use crate::paths::{js_trim, win32_join};
use crate::repositories::{marks, media, media_types};
use crate::services::local_ai;
use crate::services::video_clip_tagger;
use crate::services::local_asset_cleanup::delete_mark_generated_asset;
use crate::services::oshash_backfill::resolve_existing_path;
use crate::services::scraper::v8_stringify;
use crate::services::{ffmpeg, ffprobe, js_re};
use crate::validation::{js_number_to_string, js_string_to_number};

pub const AUTO_CHAPTER_TYPE: &str = "bookmark";
pub const AUTO_CHAPTER_ICON: &str = "movie-open-outline";
pub const DEFAULT_SCENE_THRESHOLD: f64 = 0.42;
pub const DEFAULT_MIN_GAP_SEC: f64 = 30.0;
pub const DEFAULT_MAX_CHAPTERS: f64 = 16.0;
pub const DEFAULT_SILENCE_NOISE_DB: f64 = -35.0;
pub const DEFAULT_SILENCE_MIN_DURATION: f64 = 0.8;
pub const SILENCE_SNAP_WINDOW_SEC: f64 = 2.5;
pub const SCENE_DETECT_FPS: i64 = 2;
pub const SCENE_DETECT_WIDTH: i64 = 320;
pub const SILENCE_DETECT_SAMPLE_RATE: i64 = 8000;

const VIDEO_MARK_HEIGHT: i64 = 180;
const VIDEO_MARK_JPEG_QUALITY: f64 = 4.0;

const STOPPED: &str = "Stopped";

/// JS `Math.round` (ties toward +Infinity), exact for every finite input.
fn js_round(x: f64) -> f64 {
    let f = x.floor();
    if x - f >= 0.5 {
        f + 1.0
    } else {
        f
    }
}

fn round2(t: f64) -> f64 {
    js_round(t * 100.0) / 100.0
}

/// Request options (`GenerateAutoChaptersOptions`).
#[derive(Clone, Default)]
pub struct Options {
    pub force: bool,
    pub threshold: Option<f64>,
    pub min_gap_sec: Option<f64>,
    pub max_chapters: Option<f64>,
    pub use_silence: bool,
    pub silence_noise_db: Option<f64>,
    pub silence_min_duration: Option<f64>,
    pub use_llm_titles: bool,
    pub locale: Option<String>,
}

pub struct Spacing {
    pub duration: f64,
    pub min_gap_sec: f64,
    pub max_chapters: f64,
}

/// `resolveAutoChapterSpacing(durationSec, options)`.
pub fn resolve_auto_chapter_spacing(duration_sec: f64, max_chapters: Option<f64>, min_gap_sec: Option<f64>) -> Spacing {
    let duration = if duration_sec.is_finite() && duration_sec > 0.0 { duration_sec } else { 0.0 };
    let explicit_max = max_chapters.unwrap_or(f64::NAN);
    let explicit_gap = min_gap_sec.unwrap_or(f64::NAN);
    let max_chapters = if explicit_max.is_finite() && explicit_max > 0.0 {
        explicit_max.floor().max(1.0)
    } else if duration > 0.0 {
        DEFAULT_MAX_CHAPTERS.min((js_round(duration / 150.0) + 1.0).max(4.0))
    } else {
        DEFAULT_MAX_CHAPTERS
    };
    let min_gap_sec = if explicit_gap.is_finite() && explicit_gap > 0.0 {
        explicit_gap.floor().max(1.0)
    } else if duration > 0.0 {
        75f64.min(DEFAULT_MIN_GAP_SEC.max(js_round(duration / 24.0)))
    } else {
        DEFAULT_MIN_GAP_SEC
    };
    Spacing { duration, min_gap_sec, max_chapters }
}

fn sort_f64(v: &mut [f64]) {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
}

/// `pickEvenlySpacedChapterTimes(candidates, maxChapters, durationSec, minGapSec)`.
pub fn pick_evenly_spaced_chapter_times(candidates: &[f64], max_chapters: f64, duration_sec: f64, min_gap_sec: f64) -> Vec<f64> {
    let max = max_chapters.floor().max(1.0);
    let min_gap = min_gap_sec.max(1.0);
    let duration = if duration_sec.is_finite() && duration_sec > 0.0 { duration_sec } else { 0.0 };
    let mut sorted: Vec<f64> = Vec::new();
    for &t in candidates {
        if !(t.is_finite() && t >= 0.0) {
            continue;
        }
        let r = round2(t);
        // new Set(...) uses SameValueZero (0 === -0).
        if !sorted.iter().any(|&s| s == r) {
            sorted.push(r);
        }
    }
    sort_f64(&mut sorted);
    if sorted.is_empty() || sorted[0] != 0.0 {
        sorted.insert(0, 0.0);
    }
    if (sorted.len() as f64) <= max {
        return sorted;
    }
    let mut out: Vec<f64> = vec![0.0];
    let max_i = max as usize;
    for i in 1..max_i {
        let ideal = if duration > 0.0 {
            (duration * i as f64) / (max - 1.0)
        } else {
            sorted[i.min(sorted.len() - 1)]
        };
        let mut best: Option<f64> = None;
        let mut best_dist = f64::INFINITY;
        let last = *out.last().unwrap_or(&0.0);
        for &time in &sorted {
            if time - last < min_gap {
                continue;
            }
            if duration > 0.0 && duration - time < min_gap && i < max_i - 1 {
                continue;
            }
            if out.contains(&time) {
                continue;
            }
            let dist = (time - ideal).abs();
            if dist < best_dist {
                best = Some(time);
                best_dist = dist;
            }
        }
        match best {
            Some(b) => out.push(b),
            None => break,
        }
    }
    out
}

/// `snapSceneCutsToSilence(sceneCuts, silenceEnds, windowSec = 2.5)`.
pub fn snap_scene_cuts_to_silence(scene_cuts: &[f64], silence_ends: &[f64]) -> Vec<f64> {
    let window = SILENCE_SNAP_WINDOW_SEC.max(0.1);
    let silences: Vec<f64> = silence_ends.iter().copied().filter(|t| t.is_finite() && *t >= 0.0).collect();
    let cuts = scene_cuts.iter().copied().filter(|t| t.is_finite() && *t >= 0.0);
    if silences.is_empty() {
        return cuts.collect();
    }
    cuts.map(|cut| {
        let mut best = cut;
        let mut best_dist = window;
        for &s in &silences {
            let dist = (s - cut).abs();
            if dist <= best_dist {
                best = s;
                best_dist = dist;
            }
        }
        round2(best)
    })
    .collect()
}

/// `normalizeMarkIcon(icon, '') === CHAPTER_MARK_ICON`.
fn is_chapter_mark_icon(icon: Option<&Value>) -> bool {
    let raw = match icon {
        None | Some(Value::Null) => String::new(),
        Some(v) if !crate::validation::js_boolean(v) => String::new(),
        Some(v) => local_ai::value_text(v),
    };
    let trimmed = js_trim(&raw);
    let value = js_re::replace_literal("^mdi-", "i", trimmed, false, "");
    value == AUTO_CHAPTER_ICON
}

/// `isChapterMark(mark)` (shared/markIcons): bookmark + chapter icon, or the
/// legacy `type=scene`, never tagged.
pub fn is_auto_chapter_mark(mark: &Value) -> bool {
    if !matches!(mark.get("tagId"), None | Some(Value::Null)) {
        return false;
    }
    let ty = match mark.get("type") {
        Some(v) if crate::validation::js_boolean(v) => local_ai::value_text(v).to_lowercase(),
        _ => String::new(),
    };
    if ty == "scene" {
        return true;
    }
    if ty != "bookmark" {
        return false;
    }
    is_chapter_mark_icon(mark.get("icon"))
}

/// `formatChapterClock(seconds)`.
pub fn format_chapter_clock(seconds: f64) -> String {
    let s = if seconds.is_nan() { 0.0 } else { seconds };
    let total = s.floor().max(0.0);
    let h = (total / 3600.0).floor();
    let m = ((total % 3600.0) / 60.0).floor();
    let sec = total % 60.0;
    let n = |x: f64| js_number_to_string(x);
    let pad = |x: f64| format!("{:0>2}", n(x));
    if h > 0.0 {
        format!("{}:{}:{}", n(h), pad(m), pad(sec))
    } else {
        format!("{}:{}", n(m), pad(sec))
    }
}

fn parse_times(log: &str, src: &str) -> Vec<f64> {
    js_re::match_all(src, "i", log)
        .iter()
        .filter_map(|m| m.get(1).and_then(js_string_to_number))
        .filter(|v| v.is_finite() && *v >= 0.0)
        .collect()
}

/// `parseScenePtsTimes(logText)`.
pub fn parse_scene_pts_times(log: &str) -> Vec<f64> {
    parse_times(log, r"pts_time[:=]\s*(-?\d+(?:\.\d+)?)")
}

/// `parseSilenceEndTimes(logText)`.
pub fn parse_silence_end_times(log: &str) -> Vec<f64> {
    parse_times(log, r"silence_end:\s*(-?\d+(?:\.\d+)?)")
}

/// `refineSceneTimestamps(rawTimes, durationSec, options)`.
pub fn refine_scene_timestamps(raw: &[f64], duration_sec: f64, max_chapters: Option<f64>, min_gap_sec: Option<f64>) -> Vec<f64> {
    let sp = resolve_auto_chapter_spacing(duration_sec, max_chapters, min_gap_sec);
    let duration = sp.duration;
    let mut sorted: Vec<f64> = raw
        .iter()
        .copied()
        .filter(|t| t.is_finite() && *t >= 0.0)
        .map(|t| if duration > 0.0 { t.min((duration - 0.25).max(0.0)) } else { t })
        .map(round2)
        .collect();
    sort_f64(&mut sorted);
    let mut candidates = vec![0.0];
    for time in sorted {
        if time < sp.min_gap_sec {
            continue;
        }
        if duration > 0.0 && duration - time < sp.min_gap_sec {
            continue;
        }
        let last = *candidates.last().unwrap_or(&0.0);
        if time - last < 1.0 {
            continue;
        }
        candidates.push(time);
    }
    pick_evenly_spaced_chapter_times(&candidates, sp.max_chapters, duration, sp.min_gap_sec)
}

/// `buildSceneDetectVideoFilter(threshold)`.
pub fn build_scene_detect_video_filter(threshold: f64) -> String {
    let safe = if threshold.is_finite() && threshold > 0.0 { threshold } else { DEFAULT_SCENE_THRESHOLD };
    format!(
        "fps={SCENE_DETECT_FPS},scale={SCENE_DETECT_WIDTH}:-2,select='gt(scene\\,{})',showinfo",
        js_number_to_string(safe)
    )
}

/// `buildSilenceDetectAudioFilter(noiseDb, minDuration)`.
pub fn build_silence_detect_audio_filter(noise_db: f64, min_duration: f64) -> String {
    let noise = if noise_db.is_finite() { noise_db } else { DEFAULT_SILENCE_NOISE_DB };
    let d = if min_duration.is_finite() && min_duration > 0.0 { min_duration } else { DEFAULT_SILENCE_MIN_DURATION };
    format!(
        "aresample={SILENCE_DETECT_SAMPLE_RATE},silencedetect=noise={}dB:d={}",
        js_number_to_string(noise),
        js_number_to_string(d)
    )
}

/// `parseFfmpegClockToSeconds(value)`.
pub fn parse_ffmpeg_clock_to_seconds(value: &str) -> Option<f64> {
    let parts: Vec<&str> = js_trim(value).split(':').collect();
    let mut nums = Vec::with_capacity(parts.len());
    for p in &parts {
        if p.is_empty() {
            return None;
        }
        nums.push(js_string_to_number(p)?);
    }
    if nums.iter().any(|n| !n.is_finite()) {
        return None;
    }
    match nums.len() {
        3 => Some(nums[0] * 3600.0 + nums[1] * 60.0 + nums[2]),
        2 => Some(nums[0] * 60.0 + nums[1]),
        1 => Some(nums[0]),
        _ => None,
    }
}

/// `parseFfmpegProgressTimeSeconds(chunk)`.
pub fn parse_ffmpeg_progress_time_seconds(chunk: &str) -> Option<f64> {
    let m = js_re::exec(r"time=\s*(-?[\d:.]+)", "i", chunk)?;
    parse_ffmpeg_clock_to_seconds(m.get(1).unwrap_or(""))
}

/// Progress callback `(fraction)` and the abort check, shared by every stage.
pub struct Ctl<'a> {
    pub should_stop: &'a dyn Fn() -> bool,
    pub on_item_progress: Option<&'a mut dyn FnMut(f64)>,
}

impl Ctl<'_> {
    fn stop(&self) -> bool {
        (self.should_stop)()
    }
    fn progress(&mut self, f: f64) {
        if let Some(cb) = self.on_item_progress.as_mut() {
            cb(f);
        }
    }
    fn has_progress(&self) -> bool {
        self.on_item_progress.is_some()
    }
}

/// `runFfmpegCapture(options)`: the combined `stdout\nstderr` log; time-based
/// progress mapped into `[start, end]` (throttled to one emit per 400 ms).
fn run_ffmpeg_capture(args: &[&str], ctl: &mut Ctl, duration: f64, start: f64, end: f64, label: &str) -> Result<String, String> {
    if ctl.stop() {
        return Err(STOPPED.into());
    }
    let mut child = Command::new(ffmpeg::ffmpeg_binary())
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut out_pipe = child.stdout.take();
    let stdout_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(p) = out_pipe.as_mut() {
            let _ = p.read_to_end(&mut buf);
        }
        buf
    });
    let mut stderr = String::new();
    let mut last_emit: Option<Instant> = None;
    let mut stopped = false;
    if let Some(mut err_pipe) = child.stderr.take() {
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = match err_pipe.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            let text = String::from_utf8_lossy(&buf[..n]).into_owned();
            stderr.push_str(&text);
            if ctl.has_progress() && duration > 0.0 {
                if let Some(time) = parse_ffmpeg_progress_time_seconds(&text) {
                    if time >= 0.0 {
                        let local = (time / duration).max(0.0).min(1.0);
                        let throttled = last_emit.map(|t| t.elapsed().as_millis() < 400).unwrap_or(false);
                        if !(throttled && local < 0.995) {
                            last_emit = Some(Instant::now());
                            ctl.progress(start + local * (end - start).max(0.0));
                        }
                    }
                }
            }
            if ctl.stop() {
                let _ = child.kill();
                stopped = true;
                break;
            }
        }
    }
    let status = child.wait();
    let stdout = String::from_utf8_lossy(&stdout_reader.join().unwrap_or_default()).into_owned();
    if stopped || ctl.stop() {
        return Err(STOPPED.into());
    }
    let code = status.ok().and_then(|s| s.code());
    if code == Some(0) || !stdout.is_empty() || !stderr.is_empty() {
        return Ok(format!("{stdout}\n{stderr}"));
    }
    Err(format!(
        "ffmpeg {label} exited with code {}",
        code.map(|c| c.to_string()).unwrap_or_else(|| "null".into())
    ))
}

/// `detectSceneChapterTimes(filePath, options)`.
pub fn detect_scene_chapter_times(file_path: &str, opts: &Options, ctl: &mut Ctl) -> Result<Vec<f64>, String> {
    // Number(options.threshold ?? DEFAULT) || DEFAULT
    let threshold = match opts.threshold {
        Some(t) if t != 0.0 && !t.is_nan() => t,
        _ => DEFAULT_SCENE_THRESHOLD,
    };
    let duration = ffprobe::probe_json(file_path)
        .map(|p| ffprobe::normalize_duration(p.get("format").and_then(|f| f.get("duration"))))
        .unwrap_or(0.0);
    let duration = if duration.is_nan() { 0.0 } else { duration };
    if ctl.stop() {
        return Err(STOPPED.into());
    }
    ctl.progress(0.02);
    let vf = build_scene_detect_video_filter(threshold);
    let scene_end = if ctl.has_progress() { 0.78 } else { 1.0 };
    let log = run_ffmpeg_capture(
        &["-hide_banner", "-i", file_path, "-an", "-vf", &vf, "-f", "null", "-"],
        ctl,
        duration,
        0.0,
        scene_end,
        "scene detect",
    )?;
    if ctl.stop() {
        return Err(STOPPED.into());
    }
    ctl.progress(if opts.use_silence { 0.78 } else { 0.92 });
    let scene_cuts = parse_scene_pts_times(&log);
    let mut raw = scene_cuts.clone();
    if opts.use_silence {
        let noise = match opts.silence_noise_db {
            Some(n) if n != 0.0 && !n.is_nan() => n,
            _ => DEFAULT_SILENCE_NOISE_DB,
        };
        let min_d = match opts.silence_min_duration {
            Some(n) if n != 0.0 && !n.is_nan() => n,
            _ => DEFAULT_SILENCE_MIN_DURATION,
        };
        let af = build_silence_detect_audio_filter(noise, min_d);
        match run_ffmpeg_capture(
            &["-hide_banner", "-i", file_path, "-vn", "-af", &af, "-f", "null", "-"],
            ctl,
            duration,
            0.78,
            0.94,
            "silence detect",
        ) {
            Ok(silence_log) => raw = snap_scene_cuts_to_silence(&scene_cuts, &parse_silence_end_times(&silence_log)),
            Err(e) if e == STOPPED => return Err(e),
            Err(_) => {}
        }
    }
    if ctl.stop() {
        return Err(STOPPED.into());
    }
    ctl.progress(0.94);
    Ok(refine_scene_timestamps(&raw, duration, opts.max_chapters, opts.min_gap_sec))
}

// ---------------------------------------------------------------------------
// Titles (autoChapterTitles.ts)
// ---------------------------------------------------------------------------

fn positional_label(index: usize, total: usize) -> String {
    if total <= 1 {
        return "Chapter 1".into();
    }
    if index == 0 {
        return "Opening".into();
    }
    if index == total - 1 {
        return "Ending".into();
    }
    format!("Chapter {}", index + 1)
}

/// `buildHeuristicChapterTitles({ times })`.
pub fn build_heuristic_chapter_titles(times: &[f64]) -> Vec<String> {
    let times: Vec<f64> = times.iter().copied().filter(|t| t.is_finite() && *t >= 0.0).collect();
    times
        .iter()
        .enumerate()
        .map(|(i, &t)| format!("{} · {}", positional_label(i, times.len()), format_chapter_clock(t)))
        .collect()
}

fn utf16_prefix(s: &str, n: usize) -> String {
    let units: Vec<u16> = s.encode_utf16().take(n).collect();
    String::from_utf16_lossy(&units)
}

/// `parseChapterTitlesResponse(parsed, expectedCount)`.
pub fn parse_chapter_titles_response(parsed: &Value, expected: usize) -> Option<Vec<String>> {
    let raw = parsed.as_object()?.get("titles")?.as_array()?;
    if raw.len() < expected {
        return None;
    }
    let titles: Vec<String> = raw[..expected]
        .iter()
        .map(|item| {
            let s = match item {
                Value::Null => String::new(),
                v => local_ai::value_text(v),
            };
            let collapsed = js_re::replace_literal(r"\s+", "", js_trim(&s), true, " ");
            utf16_prefix(&collapsed, 80)
        })
        .collect();
    if titles.iter().any(|t| t.is_empty()) {
        return None;
    }
    Some(titles)
}

/// `buildTitlesFromVisionLabels({times, labels})`: `label · clock`, falling
/// back to the positional label for frames without one.
fn build_titles_from_vision_labels(times: &[f64], labels: &[Option<(String, f32)>]) -> Option<Vec<String>> {
    let times: Vec<f64> = times.iter().copied().filter(|t| t.is_finite() && *t >= 0.0).collect();
    if times.is_empty() || labels.len() != times.len() {
        return None;
    }
    if !labels.iter().any(|l| l.as_ref().map(|(s, _)| !s.is_empty()).unwrap_or(false)) {
        return None;
    }
    Some(
        times
            .iter()
            .enumerate()
            .map(|(i, &time)| {
                let label = labels[i].as_ref().map(|(s, _)| js_trim(s).to_string()).unwrap_or_default();
                if label.is_empty() {
                    format!("{} · {}", positional_label(i, times.len()), format_chapter_clock(time))
                } else {
                    format!("{label} · {}", format_chapter_clock(time))
                }
            })
            .collect(),
    )
}

/// `buildClipChapterTitles(db, {videoPath, times, locale, shouldStop, onProgress})`.
fn build_clip_chapter_titles(
    databases_root: &Path,
    video_path: &str,
    times: &[f64],
    locale: Option<&str>,
    should_stop: &dyn Fn() -> bool,
    on_progress: &mut dyn FnMut(f64),
) -> Option<Vec<String>> {
    let video_path = js_trim(video_path);
    if video_path.is_empty() || times.len() < 2 {
        return None;
    }
    if !video_clip_tagger::has_downloaded_model(databases_root) {
        return None;
    }
    let labels = video_clip_tagger::label_frames_at_timestamps(
        databases_root,
        video_path,
        times,
        locale,
        None,
        should_stop,
        on_progress,
    )?;
    build_titles_from_vision_labels(times, &labels)
}

/// `buildLocalAiChapterTitles(db, input)`.
fn build_local_ai_chapter_titles(
    conn: &Connection,
    databases_root: &Path,
    times: &[f64],
    locale: Option<&str>,
    vision_labels: &[String],
    should_stop: &dyn Fn() -> bool,
) -> Option<Vec<String>> {
    if times.len() < 2 || !local_ai::is_enabled(conn) {
        return None;
    }
    let status = local_ai::get_status(conn, databases_root);
    let st = status.get("status").map(local_ai::value_text).unwrap_or_default();
    if st != "downloaded" && st != "loaded" {
        return None;
    }
    let clocks: Vec<Value> = times
        .iter()
        .enumerate()
        .map(|(i, &t)| {
            let visual = vision_labels.get(i).map(|s| js_trim(s).to_string()).unwrap_or_default();
            json!({
                "index": i + 1,
                "time": format_chapter_clock(t),
                "visual": if visual.is_empty() { Value::Null } else { Value::String(visual) },
            })
        })
        .collect();
    let content = [
        "Rewrite chapter titles using the visual cues for each scene.".to_string(),
        format!("Return ONLY JSON: {{\"titles\":[\"...\"]}} with exactly {} titles.", times.len()),
        "Each title ≤ 5 words, no numbering, no timestamps, no “Chapter/Глава/Introduction/Conclusion”.".to_string(),
        "Do NOT invent generic book-style labels. Do NOT use the video file name.".to_string(),
        "If a visual cue is present, keep it (you may shorten or localize). If missing, use a short distinct action label.".to_string(),
        format!("Chapters: {}", v8_stringify(&Value::Array(clocks))),
    ]
    .join("\n");
    let locale = match locale {
        Some(l) if !l.is_empty() => l.to_string(),
        _ => "en".to_string(),
    };
    let req = local_ai::ChatRequest {
        mode: Some(json!("meta")),
        locale: Some(Value::String(locale)),
        messages: vec![json!({"role": "user", "content": content})],
        context: json!({"goal": "chapter titles"}),
        system: Some(json!(
            "Return only JSON with key titles (string array). Ground titles in visual cues; never invent Introduction/Conclusion templates."
        )),
    };
    let mut final_text = String::new();
    let mut failed = false;
    local_ai::iterate_chat(conn, databases_root, &req, &mut |event| {
        match event.get("type").and_then(Value::as_str) {
            Some("done") => final_text = event.get("text").map(local_ai::value_text).unwrap_or_default(),
            Some("error") | Some("aborted") => failed = true,
            _ => {}
        }
        !failed && !should_stop()
    });
    if failed {
        return None;
    }
    let parsed = local_ai::extract_json_object(&final_text);
    let titles = parse_chapter_titles_response(&parsed, times.len())?;
    Some(
        titles
            .iter()
            .enumerate()
            .map(|(i, t)| format!("{t} · {}", format_chapter_clock(times.get(i).copied().unwrap_or(0.0))))
            .collect(),
    )
}

fn grounded_label(label: &str) -> bool {
    !label.is_empty() && !js_re::test(r"^(Opening|Ending|Chapter\s+\d+)$", "i", label)
}

/// `resolveAutoChapterTitles(db, input)`.
#[allow(clippy::too_many_arguments)]
fn resolve_auto_chapter_titles(
    conn: &Connection,
    databases_root: &Path,
    video_path: &str,
    times: &[f64],
    locale: Option<&str>,
    use_llm_titles: bool,
    should_stop: &dyn Fn() -> bool,
    report: &mut dyn FnMut(f64),
) -> Vec<String> {
    let heuristic = build_heuristic_chapter_titles(times);
    report(0.05);
    let clip_titles = build_clip_chapter_titles(databases_root, video_path, times, locale, should_stop, &mut |fraction| {
        report(0.05 + fraction * 0.75)
    });
    let vision_labels: Vec<String> = clip_titles
        .as_ref()
        .map(|titles| {
            titles
                .iter()
                .map(|title| match title.rfind(" · ") {
                    Some(sep) if sep > 0 => js_trim(&title[..sep]).to_string(),
                    _ => title.clone(),
                })
                .collect()
        })
        .unwrap_or_default();
    let grounded = vision_labels.iter().filter(|l| grounded_label(l)).count();
    let need = 2usize.max(((times.len() as f64) * 0.5).ceil() as usize);
    if use_llm_titles && grounded >= need {
        report(0.85);
        if let Some(llm) = build_local_ai_chapter_titles(conn, databases_root, times, locale, &vision_labels, should_stop) {
            if llm.len() == times.len() {
                report(1.0);
                return llm;
            }
        }
    }
    if let Some(clip) = clip_titles {
        if clip.len() == times.len() {
            report(1.0);
            return clip;
        }
    }
    report(1.0);
    heuristic
}

// ---------------------------------------------------------------------------
// Generation
// ---------------------------------------------------------------------------

fn chapter_marks(conn: &Connection, media_id: i64) -> Result<Vec<Value>, String> {
    let all = marks::find_all_for_video(conn, media_id).map_err(|e| e.to_string())?;
    Ok(all.as_array().cloned().unwrap_or_default().into_iter().filter(is_auto_chapter_mark).collect())
}

/// `deletePreviousAutoChapters(db, mediaId)`.
fn delete_previous_auto_chapters(conn: &Connection, db_path: &str, media_id: i64) -> Result<usize, String> {
    let mut removed = 0;
    for mark in chapter_marks(conn, media_id)? {
        let Some(id) = mark.get("id").and_then(Value::as_i64) else { continue };
        if !db_path.is_empty() {
            delete_mark_generated_asset(Path::new(db_path), id);
        }
        marks::delete_by_id(conn, id).map_err(|e| e.to_string())?;
        removed += 1;
    }
    Ok(removed)
}

/// `createMarkThumbsForMarks(dbPath, videoPath, marks, { force: true, ... })`.
fn create_mark_thumbs_for_marks(db_path: &str, video_path: &str, marks: &[Value], should_stop: &dyn Fn() -> bool, on_progress: &mut dyn FnMut(f64)) {
    let Some(resolved) = resolve_existing_path(video_path) else { return };
    if db_path.is_empty() {
        return;
    }
    let marks_dir = win32_join(&[db_path, "media/videos/marks"]);
    if !Path::new(&marks_dir).exists() {
        let _ = std::fs::create_dir_all(&marks_dir);
    }
    let total = marks.len().max(1) as f64;
    for (index, mark) in marks.iter().enumerate() {
        if should_stop() {
            break;
        }
        on_progress(index as f64 / total);
        let id = mark.get("id").map(crate::validation::js_to_number).unwrap_or(f64::NAN);
        if !id.is_finite() || id <= 0.0 {
            continue;
        }
        let out = win32_join(&[db_path, "media/videos/marks", &format!("{}.jpg", js_number_to_string(id))]);
        if Path::new(&out).exists() {
            let _ = std::fs::remove_file(&out);
        }
        let t = mark.get("time").map(crate::validation::js_to_number).unwrap_or(0.0);
        let t = if t.is_nan() { 0.0 } else { t };
        if let Ok(ts) = format_mark_timestamp(t) {
            let vf = format!("scale=-1:{VIDEO_MARK_HEIGHT}");
            let _ = ffmpeg::extract_video_frame(&resolved, &out, Some(&ts), Some(&vf), Some(VIDEO_MARK_JPEG_QUALITY));
        }
    }
    on_progress(1.0);
}

fn media_path_value(row: &Value) -> Value {
    row.get("path").cloned().unwrap_or(Value::Null)
}

/// `generateAutoChaptersForMedia(db, mediaId, options)` →
/// `{ mediaId, chapters, skipped, path }`; `Err` = the thrown message.
pub fn generate_auto_chapters_for_media(
    conn: &Connection,
    db_path: &str,
    databases_root: &Path,
    media_id: f64,
    opts: &Options,
    ctl: &mut Ctl,
) -> Result<Value, String> {
    let id_label = js_number_to_string(media_id);
    let row = if media_id.fract() == 0.0 && media_id.is_finite() {
        media::find_by_id(conn, media_id as i64).map_err(|e| e.to_string())?
    } else {
        None
    };
    let row = match row {
        Some(r) if r.get("path").map(crate::validation::js_boolean).unwrap_or(false) => r,
        _ => return Err(format!("Media {id_label} not found")),
    };
    let mid = media_id as i64;
    let media_id_v = crate::services::media_items_loader::js_number_from_f64(media_id);
    let path_v = media_path_value(&row);
    let media_path = local_ai::value_text(&path_v);
    let result = |chapters: usize, skipped: bool| {
        json!({"mediaId": media_id_v.clone(), "chapters": chapters, "skipped": skipped, "path": path_v.clone()})
    };

    let existing = chapter_marks(conn, mid)?;
    if !existing.is_empty() && !opts.force {
        ctl.progress(1.0);
        return Ok(result(existing.len(), true));
    }
    let Some(resolved) = resolve_existing_path(&media_path) else {
        return Err(format!("File missing: {media_path}"));
    };
    let times = detect_scene_chapter_times(&resolved, opts, ctl)?;
    if times.len() < 2 {
        if opts.force {
            delete_previous_auto_chapters(conn, db_path, mid)?;
        }
        ctl.progress(1.0);
        return Ok(result(0, true));
    }
    if ctl.stop() {
        return Err(STOPPED.into());
    }
    ctl.progress(0.95);
    delete_previous_auto_chapters(conn, db_path, mid)?;

    let should_stop = ctl.should_stop;
    let titles = {
        let mut report = |fraction: f64| ctl.progress(0.95 + fraction.max(0.0).min(1.0) * 0.05);
        resolve_auto_chapter_titles(conn, databases_root, &resolved, &times, opts.locale.as_deref(), opts.use_llm_titles, should_stop, &mut report)
    };

    let items: Vec<Map<String, Value>> = times
        .iter()
        .enumerate()
        .map(|(i, &time)| {
            let text = titles
                .get(i)
                .filter(|t| !t.is_empty())
                .cloned()
                .unwrap_or_else(|| format_chapter_clock(time));
            let mut m = Map::new();
            m.insert("type".into(), json!(AUTO_CHAPTER_TYPE));
            m.insert("icon".into(), json!(AUTO_CHAPTER_ICON));
            m.insert("text".into(), json!(text));
            m.insert("time".into(), json!(js_round(time) as i64));
            m.insert("end".into(), Value::Null);
            m.insert("tagId".into(), Value::Null);
            m.insert("mediaId".into(), json!(mid));
            m
        })
        .collect();
    marks::bulk_create(conn, &items).map_err(|e| e.to_string())?;

    if !db_path.is_empty() && !ctl.stop() {
        let created = chapter_marks(conn, mid)?;
        let mut report = |fraction: f64| ctl.progress(0.96 + fraction.max(0.0).min(1.0) * 0.04);
        create_mark_thumbs_for_marks(db_path, &resolved, &created, should_stop, &mut report);
    }
    ctl.progress(1.0);
    Ok(result(times.len(), false))
}

fn video_type_id(conn: &Connection) -> Option<i64> {
    let row = media_types::find_by_type(conn, "video").ok()?;
    row.get("id").and_then(Value::as_i64).filter(|&id| id != 0)
}

/// `getAutoChapterGenerationStatus(db)`.
pub fn get_auto_chapter_generation_status(conn: &Connection) -> Result<Value, String> {
    let Some(vt) = video_type_id(conn) else {
        return Ok(json!({"total": 0, "withChapters": 0, "pending": 0}));
    };
    let total: i64 = conn
        .query_row("SELECT count(*) FROM media WHERE mediaTypeId = ?1", [vt], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let mut stmt = conn
        .prepare(
            "SELECT marks.mediaId FROM marks INNER JOIN media ON media.id = marks.mediaId \
             WHERE (media.mediaTypeId = ?1 AND marks.tagId IS NULL AND \
             ((marks.type = ?2 AND marks.icon = ?3) OR marks.type = 'scene')) \
             GROUP BY marks.mediaId HAVING count(*) >= 2",
        )
        .map_err(|e| e.to_string())?;
    let with: usize = stmt
        .query_map(rusqlite::params![vt, AUTO_CHAPTER_TYPE, AUTO_CHAPTER_ICON], |_| Ok(()))
        .map_err(|e| e.to_string())?
        .count();
    let with = with as i64;
    Ok(json!({"total": total, "withChapters": with, "pending": (total - with).max(0)}))
}

/// `iterateAutoChapterGeneration(db, opts)` — events go to `emit`; its return
/// value is the client-alive flag (`shouldStop` = a write failed).
pub fn iterate_auto_chapter_generation(
    conn: &Connection,
    db_path: &str,
    databases_root: &Path,
    media_ids: Option<Vec<Value>>,
    opts: &Options,
    emit: &mut dyn FnMut(Value) -> bool,
) {
    let alive = std::cell::Cell::new(true);
    let mut send = |e: Value| {
        if alive.get() && !emit(e) {
            alive.set(false);
        }
    };
    let should_stop = || !alive.get();

    let vt = video_type_id(conn);
    let mut items: Vec<(i64, Value)> = Vec::new();
    match media_ids {
        Some(ids) if !ids.is_empty() => {
            for raw in ids {
                let id = crate::validation::js_to_number(&raw);
                if !id.is_finite() || id.fract() != 0.0 {
                    continue;
                }
                if let Ok(Some(row)) = media::find_by_id(conn, id as i64) {
                    let rid = row.get("id").and_then(Value::as_i64).unwrap_or(id as i64);
                    items.push((rid, media_path_value(&row)));
                }
            }
        }
        _ => {
            if let Some(vt) = vt {
                if let Ok(mut stmt) = conn.prepare("SELECT id, path FROM media WHERE mediaTypeId = ?1") {
                    if let Ok(rows) = stmt.query_map([vt], |r| {
                        let id: i64 = r.get(0)?;
                        let path: Option<String> = r.get(1)?;
                        Ok((id, path.map(Value::String).unwrap_or(Value::Null)))
                    }) {
                        items.extend(rows.flatten());
                    }
                }
            }
        }
    }

    let total = items.len();
    let (mut processed, mut created, mut skipped, mut failed) = (0usize, 0usize, 0usize, 0usize);
    send(json!({"type": "progress", "total": total, "processed": 0, "created": 0, "skipped": 0, "failed": 0, "itemProgress": 0}));
    for (id, path) in items {
        if should_stop() {
            send(json!({"type": "complete", "total": total, "processed": processed, "created": created, "skipped": skipped, "failed": failed, "stopped": true}));
            return;
        }
        let res = {
            let counts = (processed, created, skipped, failed);
            let path_c = path.clone();
            let mut on_progress = |p: f64| {
                let p = if p.is_nan() { 0.0 } else { p };
                send(json!({
                    "type": "progress", "total": total, "processed": counts.0, "created": counts.1,
                    "skipped": counts.2, "failed": counts.3, "mediaId": id, "path": path_c.clone(),
                    "itemProgress": crate::services::media_items_loader::js_number_from_f64(p.max(0.0).min(1.0)),
                }));
            };
            let mut ctl = Ctl { should_stop: &should_stop, on_item_progress: Some(&mut on_progress) };
            generate_auto_chapters_for_media(conn, db_path, databases_root, id as f64, opts, &mut ctl)
        };
        let stopped_by_user = matches!(&res, Err(e) if e == STOPPED);
        if stopped_by_user || should_stop() {
            send(json!({"type": "complete", "total": total, "processed": processed, "created": created, "skipped": skipped, "failed": failed, "stopped": true}));
            return;
        }
        processed += 1;
        match res {
            Err(message) => {
                failed += 1;
                send(json!({
                    "type": "item", "total": total, "processed": processed, "created": created, "skipped": skipped,
                    "failed": failed, "mediaId": id, "path": path, "chapters": 0, "itemProgress": 1, "error": message,
                }));
            }
            Ok(result) => {
                let chapters = result.get("chapters").and_then(Value::as_u64).unwrap_or(0);
                if result.get("skipped").and_then(Value::as_bool).unwrap_or(false) || chapters < 2 {
                    skipped += 1;
                } else {
                    created += 1;
                }
                send(json!({
                    "type": "item", "total": total, "processed": processed, "created": created, "skipped": skipped,
                    "failed": failed, "mediaId": id, "path": result.get("path").cloned().unwrap_or(Value::Null),
                    "chapters": chapters, "itemProgress": 1,
                }));
            }
        }
        send(json!({"type": "progress", "total": total, "processed": processed, "created": created, "skipped": skipped, "failed": failed, "itemProgress": 0}));
    }
    send(json!({"type": "complete", "total": total, "processed": processed, "created": created, "skipped": skipped, "failed": failed, "stopped": false}));
}

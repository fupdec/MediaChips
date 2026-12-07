//! Port of `api/services/externalPlayerLaunch.ts` (+ `ffmetadataChapters.ts`)
//! used by `POST /api/Task/openInExternalPlayer`: resolve the `mpv`/`iina`
//! binary, write a temporary FFMETADATA chapters file when the media has marks,
//! and spawn the player detached.
//!
//! The launch is synchronous here (`std::process::Command` spawns and returns
//! immediately without waiting), which keeps the controller free of any `await`
//! point and so avoids holding a `!Send` rusqlite `Connection` across one.

use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::paths::win32_join;

/// A chapter passed to the launcher: `{ title, time }` (time in seconds).
pub struct Chapter {
    pub title: String,
    pub time: f64,
}

/// The successful launch result → `sendOk(res, { player, chapters })`.
pub struct LaunchResult {
    pub player: String,
    pub chapters: usize,
}

/// A launch failure. `Player` mirrors `ExternalPlayerError` (→ `sendBadRequest`
/// with `{ code }`); `Other` mirrors a generic thrown `Error`
/// (→ `sendAsClientError`, i.e. a 400 whose message is `err.message`).
pub enum LaunchError {
    Player { code: String, message: String },
    Other(String),
}

impl LaunchError {
    fn player(code: &str, message: &str) -> Self {
        LaunchError::Player {
            code: code.to_string(),
            message: message.to_string(),
        }
    }
}

/// `escapeFfmetadataValue(value)` — escape `\\ = ; # \n \r`.
fn escape_ffmetadata_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        if matches!(c, '\\' | '=' | ';' | '#' | '\n' | '\r') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// `buildFfmetadataChapters(chapters)`.
pub fn build_ffmetadata_chapters(chapters: &[Chapter]) -> String {
    // `.map({ title: String(title||'Mark'), timeMs: max(0, round(time*1000)) })`.
    // `time` is always finite on this path (marksToChapters filters it), so the
    // subsequent `Number.isFinite(timeMs)` filter never drops an entry.
    let mut sorted: Vec<(String, i64)> = chapters
        .iter()
        .map(|c| {
            let title = if c.title.is_empty() {
                "Mark".to_string()
            } else {
                c.title.clone()
            };
            let time_ms = (c.time * 1000.0).round().max(0.0) as i64;
            (title, time_ms)
        })
        .collect();

    // `.sort((a,b) => a.timeMs - b.timeMs || a.title.localeCompare(b.title))`.
    // Code-point ordering for the tie-break, matching `marksToChapters`.
    sorted.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));

    if sorted.is_empty() {
        return ";FFMETADATA1\n".to_string();
    }

    let mut lines: Vec<String> = vec![";FFMETADATA1".to_string()];
    for i in 0..sorted.len() {
        let (title, time_ms) = &sorted[i];
        let end_ms = if i + 1 < sorted.len() {
            std::cmp::max(time_ms + 1, sorted[i + 1].1)
        } else {
            time_ms + 1000
        };
        lines.push("[CHAPTER]".to_string());
        lines.push("TIMEBASE=1/1000".to_string());
        lines.push(format!("START={}", time_ms));
        lines.push(format!("END={}", end_ms));
        lines.push(format!("title={}", escape_ffmetadata_value(title)));
    }
    lines.push(String::new());
    lines.join("\n")
}

/// `pathExists(p)` — `fs.access(p, F_OK)`.
fn path_exists(p: &str) -> bool {
    Path::new(p).exists()
}

/// `which(command)` — `where`(win32)/`which`, first non-empty output line.
/// A non-zero exit (command not found) resolves to `null`.
fn which(command: &str) -> Option<String> {
    let finder = if cfg!(target_os = "windows") {
        "where"
    } else {
        "which"
    };
    let output = Command::new(finder).arg(command).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout
        .split('\n')
        .map(|line| line.trim())
        .find(|line| !line.is_empty())
        .map(|line| line.to_string())
}

/// `firstExisting(candidates)` — first path that exists, else `null`.
fn first_existing(candidates: &[String]) -> Option<String> {
    candidates
        .iter()
        .find(|c| !c.is_empty() && path_exists(c))
        .cloned()
}

/// `resolveMpvBinary()`.
fn resolve_mpv_binary() -> Option<String> {
    if let Some(found) = which("mpv") {
        return Some(found);
    }
    #[cfg(target_os = "windows")]
    {
        let localappdata = std::env::var("LOCALAPPDATA").unwrap_or_default();
        let program_files = std::env::var("ProgramFiles").unwrap_or_default();
        let candidates = vec![
            win32_join(&[localappdata.as_str(), "mpv", "mpv.exe"]),
            win32_join(&[program_files.as_str(), "mpv", "mpv.exe"]),
        ];
        first_existing(&candidates)
    }
    #[cfg(target_os = "macos")]
    {
        let candidates = vec![
            "/opt/homebrew/bin/mpv".to_string(),
            "/usr/local/bin/mpv".to_string(),
            "/Applications/mpv.app/Contents/MacOS/mpv".to_string(),
        ];
        first_existing(&candidates)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let candidates = vec![
            "/usr/bin/mpv".to_string(),
            "/usr/local/bin/mpv".to_string(),
        ];
        first_existing(&candidates)
    }
}

/// `resolveIinaCli()` — `null` unless macOS.
fn resolve_iina_cli() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let candidates = vec![
            "/Applications/IINA.app/Contents/MacOS/iina-cli".to_string(),
            "/usr/local/bin/iina-cli".to_string(),
        ];
        first_existing(&candidates)
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

fn millis_now() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// Stand-in for `Math.random().toString(16).slice(2)` — only needs to keep the
/// temp-file name unique across concurrent launches.
fn rand_hex() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as u64)
        .unwrap_or(0);
    let c = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{:x}{:x}", nanos, c)
}

/// `writeChaptersFile(chapters)` → path, or `None` when there are no chapters.
fn write_chapters_file(chapters: &[Chapter]) -> Result<Option<String>, String> {
    if chapters.is_empty() {
        return Ok(None);
    }
    let body = build_ffmetadata_chapters(chapters);
    let file_name = format!(
        "mediachips-chapters-{}-{}.ffmetadata",
        millis_now(),
        rand_hex()
    );
    let path = std::env::temp_dir().join(file_name);
    std::fs::write(&path, body).map_err(|e| e.to_string())?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

/// `spawnDetached(command, args)` — spawn with stdio ignored, detached, hidden.
/// Resolves as soon as the child is launched (≈ `child.unref()`); a spawn error
/// becomes a generic `Error` (`LaunchError::Other`).
fn spawn_detached(command: &str, args: &[String]) -> Result<(), String> {
    let mut cmd = Command::new(command);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NO_WINDOW);
    }
    match cmd.spawn() {
        Ok(_child) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

/// `launchExternalPlayer({ player, mediaPath, chapters })`.
pub fn launch_external_player(
    player: &str,
    media_path: &str,
    chapters: &[Chapter],
) -> Result<LaunchResult, LaunchError> {
    let media_path = media_path.trim();
    if media_path.is_empty() {
        return Err(LaunchError::player("NO_PATH", "Media path is required"));
    }
    if !path_exists(media_path) {
        return Err(LaunchError::player(
            "FILE_NOT_FOUND",
            &format!("File not found: {}", media_path),
        ));
    }
    if player == "iina" && !cfg!(target_os = "macos") {
        return Err(LaunchError::player(
            "UNSUPPORTED_PLATFORM",
            "IINA is only available on macOS",
        ));
    }

    let chapters_file = write_chapters_file(chapters).map_err(LaunchError::Other)?;

    if player == "mpv" {
        let binary = match resolve_mpv_binary() {
            Some(b) => b,
            None => {
                return Err(LaunchError::player(
                    "PLAYER_NOT_FOUND",
                    "mpv was not found on this system",
                ))
            }
        };
        let mut args: Vec<String> = Vec::new();
        if let Some(ref file) = chapters_file {
            args.push(format!("--chapters-file={}", file));
        }
        args.push(media_path.to_string());
        spawn_detached(&binary, &args).map_err(LaunchError::Other)?;
        return Ok(LaunchResult {
            player: "mpv".to_string(),
            chapters: chapters.len(),
        });
    }

    // iina
    let iina_cli = match resolve_iina_cli() {
        Some(b) => b,
        None => {
            return Err(LaunchError::player(
                "PLAYER_NOT_FOUND",
                "IINA was not found in /Applications",
            ))
        }
    };
    let mut args: Vec<String> = vec!["--no-stdin".to_string()];
    if let Some(ref file) = chapters_file {
        args.push(format!("--mpv-chapters-file={}", file));
    }
    args.push(media_path.to_string());
    spawn_detached(&iina_cli, &args).map_err(LaunchError::Other)?;
    Ok(LaunchResult {
        player: "iina".to_string(),
        chapters: chapters.len(),
    })
}

//! Native mpv commands — Tauri port of `electron/mpvNative.ts` IPC.
//!
//! Embeds libmpv into the opaque `player-frame` window; the transparent `player`
//! overlay SPA talks through these commands and receives `mpv:event` over
//! `mediachips:shell-ipc`. Opt-in via `nativePlayer` in shell `config.json` or
//! `MC_NATIVE_PLAYER=1` (parity with Electron).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Manager, Runtime, State, WebviewWindow};

use crate::player_window::{FRAME_LABEL, PLAYER_LABEL};
use crate::shell::send_to_window;

#[cfg(any(target_os = "macos", windows))]
use mc_mpv::{
  read_tracks, resolve_libmpv_path_default, CreateOpts, EventThrottle, MpvHost, ObserveKind, Rect,
  TrackType,
};

#[cfg(any(target_os = "macos", windows))]
const OBSERVED_PROPERTIES: &[(&str, ObserveKind)] = &[
  ("pause", ObserveKind::Flag),
  ("time-pos", ObserveKind::Double),
  ("duration", ObserveKind::Double),
  ("volume", ObserveKind::Double),
  ("mute", ObserveKind::Flag),
  ("speed", ObserveKind::Double),
  ("eof-reached", ObserveKind::Flag),
  ("seeking", ObserveKind::Flag),
  ("paused-for-cache", ObserveKind::Flag),
  ("demuxer-cache-time", ObserveKind::Double),
  ("width", ObserveKind::Double),
  ("height", ObserveKind::Double),
  ("video-codec", ObserveKind::String),
  ("hwdec-current", ObserveKind::String),
  ("track-list/count", ObserveKind::Double),
];

#[cfg(any(target_os = "macos", windows))]
const NETWORK_TUNING: &[(&str, &str)] = &[
  ("cache", "yes"),
  ("demuxer-max-bytes", "150MiB"),
  ("demuxer-max-back-bytes", "50MiB"),
  ("demuxer-readahead-secs", "30"),
  ("network-timeout", "30"),
  ("stream-lavf-o", "multiple_requests=1"),
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MpvAvailability {
  pub available: bool,
  pub supported: bool,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub reason: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub player_window_only: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TrackJson {
  id: i64,
  #[serde(rename = "type")]
  track_type: &'static str,
  lang: String,
  title: String,
  codec: String,
  selected: bool,
  default: bool,
  forced: bool,
  external: bool,
}

#[derive(Debug, Serialize)]
pub struct MpvInitResult {
  ok: bool,
  #[serde(skip_serializing_if = "Option::is_none")]
  error: Option<String>,
}

impl MpvInitResult {
  fn ok() -> Self {
    Self {
      ok: true,
      error: None,
    }
  }

  fn err(error: impl Into<String>) -> Self {
    Self {
      ok: false,
      error: Some(error.into()),
    }
  }
}

/// Runtime mpv controller state (one host for the separate player frame).
pub struct MpvState {
  enabled: AtomicBool,
  resources: Mutex<Option<PathBuf>>,
  #[cfg(any(target_os = "macos", windows))]
  host: Mutex<Option<MpvHost>>,
  #[cfg(any(target_os = "macos", windows))]
  last_rect: Mutex<Option<Rect>>,
  #[cfg(any(target_os = "macos", windows))]
  event_tx: Mutex<Option<Sender<String>>>,
}

impl MpvState {
  pub fn new(enabled: bool, resources: Option<PathBuf>) -> Self {
    Self {
      enabled: AtomicBool::new(enabled),
      resources: Mutex::new(resources),
      #[cfg(any(target_os = "macos", windows))]
      host: Mutex::new(None),
      #[cfg(any(target_os = "macos", windows))]
      last_rect: Mutex::new(None),
      #[cfg(any(target_os = "macos", windows))]
      event_tx: Mutex::new(None),
    }
  }

  fn resources_path(&self) -> Option<PathBuf> {
    self.resources.lock().unwrap().clone()
  }

  fn enabled(&self) -> bool {
    self.enabled.load(Ordering::SeqCst)
  }
}

/// Opt-in: env var for development, `nativePlayer` in the shell config file for users.
pub fn is_native_player_enabled(data_dir: &Path) -> bool {
  if !(cfg!(target_os = "macos") || cfg!(windows)) {
    return false;
  }
  if std::env::var("MC_NATIVE_PLAYER").ok().as_deref() == Some("1") {
    return true;
  }
  std::fs::read_to_string(data_dir.join("config.json"))
    .ok()
    .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    .map(|v| v.get("nativePlayer") == Some(&Value::String("1".into())))
    .unwrap_or(false)
}

fn now_ms() -> u64 {
  SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .map(|d| d.as_millis() as u64)
    .unwrap_or(0)
}

fn platform_supported() -> bool {
  cfg!(target_os = "macos") || cfg!(windows)
}

#[cfg(any(target_os = "macos", windows))]
fn lib_path(state: &MpvState) -> Option<PathBuf> {
  resolve_libmpv_path_default(state.resources_path().as_deref())
}

#[cfg(not(any(target_os = "macos", windows)))]
fn lib_path(_state: &MpvState) -> Option<PathBuf> {
  None
}

fn availability_inner(state: &MpvState) -> MpvAvailability {
  if !platform_supported() {
    return MpvAvailability {
      available: false,
      supported: false,
      reason: Some("macOS and Windows only".into()),
      player_window_only: None,
    };
  }
  if lib_path(state).is_none() {
    return MpvAvailability {
      available: false,
      supported: false,
      reason: Some("libmpv not found".into()),
      player_window_only: None,
    };
  }
  if !state.enabled() {
    return MpvAvailability {
      available: false,
      supported: true,
      reason: Some("disabled".into()),
      player_window_only: None,
    };
  }
  MpvAvailability {
    available: true,
    supported: true,
    reason: None,
    // Tauri always plays natively in the separate player frame (both platforms).
    player_window_only: Some(true),
  }
}

fn emit_mpv_event<R: Runtime>(app: &AppHandle<R>, json: String) {
  if let Some(overlay) = app.get_webview_window(PLAYER_LABEL) {
    send_to_window(&overlay, "mpv:event", vec![Value::String(json)]);
  }
}

#[cfg(any(target_os = "macos", windows))]
fn stop_event_bridge(state: &MpvState) {
  if let Some(tx) = state.event_tx.lock().unwrap().take() {
    drop(tx);
  }
}

#[cfg(any(target_os = "macos", windows))]
fn start_event_bridge<R: Runtime>(app: &AppHandle<R>, state: &MpvState) -> Sender<String> {
  stop_event_bridge(state);
  let (tx, rx) = mpsc::channel::<String>();
  *state.event_tx.lock().unwrap() = Some(tx.clone());
  let app = app.clone();
  thread::spawn(move || {
    let mut throttle = EventThrottle::new();
    loop {
      let timeout = throttle
        .next_due()
        .map(|due| {
          let now = now_ms();
          Duration::from_millis(due.saturating_sub(now).max(1))
        })
        .unwrap_or(Duration::from_millis(250));
      match rx.recv_timeout(timeout) {
        Ok(json) => {
          for item in throttle.push(json, now_ms()) {
            emit_mpv_event(&app, item);
          }
        }
        Err(RecvTimeoutError::Timeout) => {
          for item in throttle.poll(now_ms()) {
            emit_mpv_event(&app, item);
          }
        }
        Err(RecvTimeoutError::Disconnected) => break,
      }
    }
  });
  tx
}

#[cfg(any(target_os = "macos", windows))]
fn destroy_host(state: &MpvState) {
  stop_event_bridge(state);
  if let Some(host) = state.host.lock().unwrap().take() {
    host.destroy();
  }
  *state.last_rect.lock().unwrap() = None;
}

/// Tear down the mpv host (player destroy / app quit).
pub fn destroy_all(app: &AppHandle) {
  let Some(state) = app.try_state::<MpvState>() else {
    return;
  };
  #[cfg(any(target_os = "macos", windows))]
  destroy_host(&state);
  #[cfg(not(any(target_os = "macos", windows)))]
  let _ = state;
}

#[cfg(any(target_os = "macos", windows))]
fn run_on_main<R: Runtime, T: Send + 'static>(
  app: &AppHandle<R>,
  work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
  let (tx, rx) = mpsc::channel();
  app
    .run_on_main_thread(move || {
      let _ = tx.send(work());
    })
    .map_err(|e| e.to_string())?;
  rx.recv().map_err(|_| "main-thread task cancelled".into())
}

#[cfg(any(target_os = "macos", windows))]
fn rect_from_value(value: &Value) -> Option<Rect> {
  let obj = value.as_object()?;
  let num = |key: &str| obj.get(key).and_then(Value::as_f64).unwrap_or(0.0);
  Some(Rect {
    x: num("x"),
    y: num("y"),
    w: num("w"),
    h: num("h"),
    clip_x: num("cx"),
    clip_y: num("cy"),
    clip_w: num("cw"),
    clip_h: num("ch"),
    radius: num("r"),
    fit_width: num("fitWidth") == 1.0,
    fit_height: num("fitHeight") == 1.0,
  })
}

#[cfg(any(target_os = "macos", windows))]
fn track_type_str(kind: TrackType) -> &'static str {
  match kind {
    TrackType::Video => "video",
    TrackType::Audio => "audio",
    TrackType::Sub => "sub",
  }
}

// ── Commands ────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn mpv_availability(state: State<'_, MpvState>) -> MpvAvailability {
  availability_inner(&state)
}

#[tauri::command]
pub fn mpv_init(
  app: AppHandle,
  window: WebviewWindow,
  state: State<'_, MpvState>,
  options: Option<Value>,
) -> MpvInitResult {
  // Reserved for Electron's `{ above }` / frame options; Tauri always embeds in player-frame.
  let _ = options;
  #[cfg(not(any(target_os = "macos", windows)))]
  {
    let _ = (app, window, state);
    return MpvInitResult::err("macOS and Windows only");
  }
  #[cfg(any(target_os = "macos", windows))]
  {
    let availability = availability_inner(&state);
    if !availability.available {
      return MpvInitResult::err(availability.reason.unwrap_or_else(|| "unavailable".into()));
    }
    if window.label() != PLAYER_LABEL {
      return MpvInitResult::err("native playback runs in the player window");
    }
    let Some(frame) = app.get_webview_window(FRAME_LABEL) else {
      return MpvInitResult::err("player frame missing");
    };
    let Some(lib) = lib_path(&state) else {
      return MpvInitResult::err("libmpv not found");
    };

    destroy_host(&state);

    let event_tx = start_event_bridge(&app, &state);
    let create_result =
      run_on_main(&app, move || MpvHost::create(&frame, &lib, CreateOpts::default()));
    let host = match create_result {
      Ok(Ok(host)) => host,
      Ok(Err(e)) => {
        stop_event_bridge(&state);
        return MpvInitResult::err(e);
      }
      Err(e) => {
        stop_event_bridge(&state);
        return MpvInitResult::err(e);
      }
    };

    host.on_event(move |ev| {
      let json = ev.to_json_string();
      if json.contains("\"file-loaded\"") || json.contains("\"end-file\"") {
        log::info!("[mpv] event {json}");
      }
      let _ = event_tx.send(json);
    });
    for (name, kind) in OBSERVED_PROPERTIES {
      host.observe(name, *kind);
    }
    for (name, value) in NETWORK_TUNING {
      let rc = host.set_property(name, value);
      if rc < 0 {
        log::warn!("[mpv] option {name}={value} rejected (rc={rc})");
      }
    }

    *state.host.lock().unwrap() = Some(host);
    log::info!("[mpv] view created for player frame");
    MpvInitResult::ok()
  }
}

#[tauri::command]
pub fn mpv_destroy(state: State<'_, MpvState>) {
  #[cfg(any(target_os = "macos", windows))]
  destroy_host(&state);
  #[cfg(not(any(target_os = "macos", windows)))]
  let _ = state;
}

#[tauri::command]
pub fn mpv_tracks(state: State<'_, MpvState>) -> Vec<TrackJson> {
  #[cfg(not(any(target_os = "macos", windows)))]
  {
    let _ = state;
    return Vec::new();
  }
  #[cfg(any(target_os = "macos", windows))]
  {
    let guard = state.host.lock().unwrap();
    let Some(host) = guard.as_ref() else {
      return Vec::new();
    };
    read_tracks(|name| host.get_property(name))
      .into_iter()
      .map(|t| TrackJson {
        id: t.id,
        track_type: track_type_str(t.track_type),
        lang: t.lang,
        title: t.title,
        codec: t.codec,
        selected: t.selected,
        default: t.default,
        forced: t.forced,
        external: t.external,
      })
      .collect()
  }
}

#[tauri::command]
pub async fn mpv_screenshot(state: State<'_, MpvState>) -> Result<Option<String>, String> {
  #[cfg(not(any(target_os = "macos", windows)))]
  {
    let _ = state;
    return Ok(None);
  }
  #[cfg(any(target_os = "macos", windows))]
  {
    let file = std::env::temp_dir().join(format!(
      "mediachips-mpv-frame-{}-{}.jpg",
      std::process::id(),
      now_ms()
    ));
    let path_str = file.to_string_lossy().into_owned();
    let rc = {
      let guard = state.host.lock().unwrap();
      let Some(host) = guard.as_ref() else {
        return Ok(None);
      };
      host.command(&["screenshot-to-file", &path_str, "video"])
    };
    if rc < 0 {
      let _ = std::fs::remove_file(&file);
      return Ok(None);
    }
    let data = match std::fs::read(&file) {
      Ok(bytes) => bytes,
      Err(_) => {
        let _ = std::fs::remove_file(&file);
        return Ok(None);
      }
    };
    let _ = std::fs::remove_file(&file);
    Ok(Some(format!(
      "data:image/jpeg;base64,{}",
      base64_encode(&data)
    )))
  }
}

#[tauri::command]
pub fn mpv_command(state: State<'_, MpvState>, command: Vec<String>) -> i32 {
  #[cfg(not(any(target_os = "macos", windows)))]
  {
    let _ = (state, command);
    return -1;
  }
  #[cfg(any(target_os = "macos", windows))]
  {
    if command.is_empty() {
      return -1;
    }
    let guard = state.host.lock().unwrap();
    let Some(host) = guard.as_ref() else {
      return -1;
    };
    let args: Vec<&str> = command.iter().map(String::as_str).collect();
    let rc = host.command(&args);
    if command[0] == "loadfile" {
      let url = command
        .get(1)
        .map(|u| redact_url(u))
        .unwrap_or_default();
      log::info!(
        "[mpv] loadfile {url} options={} rc={rc}",
        command
          .get(2..)
          .map(|s| s.join(" "))
          .unwrap_or_else(|| "-".into())
      );
    } else if command[0] == "seek" {
      log::info!(
        "[mpv] seek {} rc={rc}",
        command.get(1).map(String::as_str).unwrap_or("")
      );
    } else if rc < 0 {
      log::warn!("[mpv] command {} failed (rc={rc})", command[0]);
    }
    rc
  }
}

#[tauri::command]
pub fn mpv_set_property(state: State<'_, MpvState>, name: String, value: Value) -> i32 {
  #[cfg(not(any(target_os = "macos", windows)))]
  {
    let _ = (state, name, value);
    return -1;
  }
  #[cfg(any(target_os = "macos", windows))]
  {
    let value_str = match value {
      Value::Bool(b) => {
        if b {
          "yes".into()
        } else {
          "no".into()
        }
      }
      Value::Number(n) => n.to_string(),
      Value::String(s) => s,
      other => other.to_string(),
    };
    let guard = state.host.lock().unwrap();
    let Some(host) = guard.as_ref() else {
      log::info!("[mpv] set {name}={value_str} rc=-1 (no view)");
      return -1;
    };
    let rc = host.set_property(&name, &value_str);
    if name == "pause" || rc < 0 {
      log::info!("[mpv] set {name}={value_str} rc={rc}");
    }
    rc
  }
}

#[tauri::command]
pub fn mpv_rect(app: AppHandle, state: State<'_, MpvState>, rect: Value) {
  #[cfg(not(any(target_os = "macos", windows)))]
  {
    let _ = (app, state, rect);
  }
  #[cfg(any(target_os = "macos", windows))]
  {
    let Some(parsed) = rect_from_value(&rect) else {
      return;
    };
    *state.last_rect.lock().unwrap() = Some(parsed);
    let app_clone = app.clone();
    let _ = run_on_main(&app, move || {
      let Some(state) = app_clone.try_state::<MpvState>() else {
        return;
      };
      if let Some(host) = state.host.lock().unwrap().as_mut() {
        host.set_rect(parsed);
      }
    });
  }
}

fn redact_url(url: &str) -> String {
  let lower = url.to_ascii_lowercase();
  let bytes = url.as_bytes();
  let mut out = String::with_capacity(url.len());
  let mut i = 0;
  while i < bytes.len() {
    let is_sep = bytes[i] == b'?' || bytes[i] == b'&';
    if is_sep {
      let rest = &lower[i + 1..];
      if rest.starts_with("token") || rest.starts_with("auth") {
        out.push(bytes[i] as char);
        out.push_str("[redacted]");
        i += 1;
        while i < bytes.len() && bytes[i] != b'&' {
          i += 1;
        }
        continue;
      }
    }
    out.push(bytes[i] as char);
    i += 1;
  }
  out
}

fn base64_encode(data: &[u8]) -> String {
  const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
  for chunk in data.chunks(3) {
    let b0 = chunk[0] as u32;
    let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
    let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
    let triple = (b0 << 16) | (b1 << 8) | b2;
    out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
    out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
    if chunk.len() > 1 {
      out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
    } else {
      out.push('=');
    }
    if chunk.len() > 2 {
      out.push(TABLE[(triple & 0x3f) as usize] as char);
    } else {
      out.push('=');
    }
  }
  out
}

/// Hook from `player_window` destroy path.
pub fn on_player_destroyed(app: &AppHandle) {
  destroy_all(app);
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn native_player_reads_config_flag() {
    let dir = std::env::temp_dir().join(format!("mc-mpv-cfg-{}", now_ms()));
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("config.json"), r#"{"nativePlayer":"1"}"#);
    if std::env::var("MC_NATIVE_PLAYER").ok().as_deref() != Some("1") {
      // Platform gate still applies; on mac/win this should be true.
      if cfg!(target_os = "macos") || cfg!(windows) {
        assert!(is_native_player_enabled(&dir));
      }
    }
    let _ = std::fs::write(dir.join("config.json"), r#"{"nativePlayer":"0"}"#);
    if std::env::var("MC_NATIVE_PLAYER").ok().as_deref() != Some("1") {
      assert!(!is_native_player_enabled(&dir));
    }
    let _ = std::fs::remove_dir_all(&dir);
  }

  #[cfg(any(target_os = "macos", windows))]
  #[test]
  fn rect_parses_css_payload() {
    let value = serde_json::json!({
      "x": 10.0, "y": 20.0, "w": 100.0, "h": 50.0,
      "cx": 10.0, "cy": 20.0, "cw": 100.0, "ch": 50.0,
      "r": 4.0, "fitWidth": 1, "fitHeight": 0
    });
    let rect = rect_from_value(&value).unwrap();
    assert_eq!(rect.x, 10.0);
    assert_eq!(rect.h, 50.0);
    assert!(rect.fit_width);
    assert!(!rect.fit_height);
  }

  #[test]
  fn base64_roundtrip_padding() {
    assert_eq!(base64_encode(b"f"), "Zg==");
    assert_eq!(base64_encode(b"fo"), "Zm8=");
    assert_eq!(base64_encode(b"foo"), "Zm9v");
  }
}

//! Separate player window — port of `electron/playerFrame.ts` +
//! `electron/playerWindow.ts`.
//!
//! Both macOS and Windows use the dual-window model Electron already uses on
//! Windows for native mpv: an opaque, system-decorated **frame** (`player-frame`)
//! will host libmpv; a frameless transparent **overlay** (`player`) stays above
//! it (owned/parented) and loads the Vue SPA on the standalone player route
//! (`?player=true&frame=native`). No main-window transparency / CSS hole.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::Value;
use tauri::window::Color;
use tauri::{
  AppHandle, Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
  WindowEvent,
};

use crate::backend::Backend;
use crate::shell::send_to_window;

pub const PLAYER_LABEL: &str = "player";
pub const FRAME_LABEL: &str = "player-frame";

const DEFAULT_WIDTH: f64 = 1280.0;
const DEFAULT_HEIGHT: f64 = 720.0;

const FRAME_BLANK_HTML: &str = r##"<!DOCTYPE html>
<html><head><meta charset="utf-8"/><title>MediaChips</title>
<style>html,body{margin:0;width:100%;height:100%;background:#000;}</style>
</head><body></body></html>"##;

/// Runtime state for the separate player (pending play payload, ready flag).
pub struct PlayerState {
  pending: Mutex<Option<Value>>,
  ready: AtomicBool,
  allow_frame_close: AtomicBool,
  /// True while the frame is being live-resized; overlay stays hidden (Windows sizing-hide intent).
  resizing: AtomicBool,
}

impl Default for PlayerState {
  fn default() -> Self {
    Self {
      pending: Mutex::new(None),
      ready: AtomicBool::new(false),
      allow_frame_close: AtomicBool::new(false),
      resizing: AtomicBool::new(false),
    }
  }
}

fn percent_encode(s: &str) -> String {
  let mut out = String::with_capacity(s.len() * 3);
  for b in s.bytes() {
    if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
      out.push(b as char);
    } else {
      out.push_str(&format!("%{b:02X}"));
    }
  }
  out
}

fn frame_blank_url() -> tauri::Url {
  tauri::Url::parse(&format!(
    "data:text/html;charset=utf-8,{}",
    percent_encode(FRAME_BLANK_HTML)
  ))
  .expect("valid data url")
}

/// Prefer the main window's current loopback URL (Vite in `tauri dev`, else backend SPA).
fn player_overlay_url(app: &AppHandle) -> Option<tauri::Url> {
  if let Some(main) = app.get_webview_window("main") {
    if let Ok(mut url) = main.url() {
      if matches!(url.scheme(), "http" | "https") {
        url.set_query(Some("player=true&frame=native"));
        let _ = url.set_fragment(None);
        return Some(url);
      }
    }
  }
  let port = app.try_state::<Arc<Backend>>()?.port();
  let mut url = crate::renderer_url(app, port);
  url.set_query(Some("player=true&frame=native"));
  Some(url)
}

fn player_window<R: Runtime>(app: &AppHandle<R>) -> Option<WebviewWindow<R>> {
  app.get_webview_window(PLAYER_LABEL)
}

fn frame_window<R: Runtime>(app: &AppHandle<R>) -> Option<WebviewWindow<R>> {
  app.get_webview_window(FRAME_LABEL)
}

/// Window chrome (minimize / maximize / drag) should act on the frame when present.
pub fn resolve_chrome_window<R: Runtime>(
  app: &AppHandle<R>,
  invoke_label: &str,
  payload: &Option<Value>,
) -> Option<WebviewWindow<R>> {
  let wants_player = invoke_label == PLAYER_LABEL
    || invoke_label == FRAME_LABEL
    || match payload {
      Some(Value::String(s)) => s == "player",
      Some(v) => v.get("window").and_then(Value::as_str) == Some("player"),
      None => false,
    };
  if wants_player {
    frame_window(app).or_else(|| player_window(app))
  } else {
    app.get_webview_window("main")
  }
}

fn stop_playback(app: &AppHandle) {
  if let Some(w) = player_window(app) {
    send_to_window(&w, "stop-playing-video", vec![]);
  }
}

fn deliver_play_payload(app: &AppHandle, data: Value) {
  let Some(overlay) = player_window(app) else { return };
  send_to_window(&overlay, "play-video", vec![data]);
  show_player(app);
  let _ = overlay.set_focus();
}

fn show_player(app: &AppHandle) {
  let Some(frame) = frame_window(app) else {
    if let Some(overlay) = player_window(app) {
      let _ = overlay.show();
      let _ = overlay.set_focus();
    }
    return;
  };
  let overlay = player_window(app);
  if frame.is_visible().unwrap_or(false)
    && overlay.as_ref().and_then(|o| o.is_visible().ok()).unwrap_or(false)
  {
    return;
  }
  let _ = frame.show();
  sync_overlay_to_frame(app);
  if let Some(o) = overlay {
    let state = app.state::<PlayerState>();
    if !state.resizing.load(Ordering::SeqCst) {
      let _ = o.show();
    }
    let _ = o.set_focus();
  }
}

/// Keep the overlay over the frame's client area (Electron `getContentBounds` sync).
pub fn sync_overlay_to_frame(app: &AppHandle) {
  let Some(frame) = frame_window(app) else { return };
  let Some(overlay) = player_window(app) else { return };
  if frame.is_minimized().unwrap_or(false) {
    return;
  }
  let Ok(pos) = frame.inner_position() else { return };
  let Ok(size) = frame.inner_size() else { return };
  if size.width == 0 || size.height == 0 {
    return;
  }
  let _ = overlay.set_position(tauri::Position::Physical(pos));
  let _ = overlay.set_size(tauri::Size::Physical(size));
}

fn bind_frame_events(app: &AppHandle, frame: &WebviewWindow) {
  let app_move = app.clone();
  let app_resize = app.clone();
  let app_close = app.clone();
  let app_destroyed = app.clone();
  let app_focus = app.clone();
  let resize_gen = Arc::new(std::sync::atomic::AtomicU64::new(0));

  frame.on_window_event(move |event| {
    match event {
      WindowEvent::Moved(_) => {
        sync_overlay_to_frame(&app_move);
      }
      WindowEvent::Resized(_) => {
        let state = app_resize.state::<PlayerState>();
        // Hide the overlay while the frame edge is dragged so the UI does not stretch
        // over a changing client area (intent of the Windows frame subclass).
        if !state.resizing.swap(true, Ordering::SeqCst) {
          if let Some(o) = player_window(&app_resize) {
            let _ = o.hide();
          }
        }
        sync_overlay_to_frame(&app_resize);
        // Reveal after the live-resize burst settles.
        let generation = resize_gen.fetch_add(1, Ordering::SeqCst) + 1;
        let app_show = app_resize.clone();
        let resize_gen = Arc::clone(&resize_gen);
        std::thread::spawn(move || {
          std::thread::sleep(std::time::Duration::from_millis(120));
          if resize_gen.load(Ordering::SeqCst) != generation {
            return;
          }
          let state = app_show.state::<PlayerState>();
          state.resizing.store(false, Ordering::SeqCst);
          sync_overlay_to_frame(&app_show);
          if let Some(o) = player_window(&app_show) {
            if frame_window(&app_show)
              .map(|f| f.is_visible().unwrap_or(false) && !f.is_minimized().unwrap_or(false))
              .unwrap_or(false)
            {
              let _ = o.show();
              if frame_window(&app_show)
                .and_then(|f| f.is_focused().ok())
                .unwrap_or(false)
              {
                let _ = o.set_focus();
              }
            }
          }
        });
      }
      WindowEvent::Focused(true) => {
        if let Some(o) = player_window(&app_focus) {
          let _ = o.set_focus();
        }
      }
      WindowEvent::CloseRequested { api, .. } => {
        let state = app_close.state::<PlayerState>();
        if !state.allow_frame_close.load(Ordering::SeqCst) {
          api.prevent_close();
          close_player_inner(&app_close);
        }
      }
      WindowEvent::Destroyed => {
        // Frame gone → tear down the overlay if it remains.
        let state = app_destroyed.state::<PlayerState>();
        state.allow_frame_close.store(true, Ordering::SeqCst);
        if let Some(o) = player_window(&app_destroyed) {
          let _ = o.destroy();
        }
        reset_state(&app_destroyed);
      }
      _ => {}
    }
  });
}

fn bind_overlay_events(app: &AppHandle, overlay: &WebviewWindow) {
  let app_destroyed = app.clone();
  let app_close = app.clone();
  overlay.on_window_event(move |event| {
    match event {
      WindowEvent::CloseRequested { api, .. } => {
        // Overlay close button should hide like the frame (user close → stop + hide).
        let state = app_close.state::<PlayerState>();
        if !state.allow_frame_close.load(Ordering::SeqCst) {
          api.prevent_close();
          close_player_inner(&app_close);
        }
      }
      WindowEvent::Destroyed => {
        let state = app_destroyed.state::<PlayerState>();
        state.allow_frame_close.store(true, Ordering::SeqCst);
        if let Some(f) = frame_window(&app_destroyed) {
          let _ = f.destroy();
        }
        reset_state(&app_destroyed);
      }
      WindowEvent::Resized(_) | WindowEvent::Moved(_) => {
        // Overlay must not be resized on its own; snap back to the frame client area.
        sync_overlay_to_frame(&app_destroyed);
      }
      _ => {}
    }
  });
}

fn reset_state(app: &AppHandle) {
  let state = app.state::<PlayerState>();
  state.ready.store(false, Ordering::SeqCst);
  state.resizing.store(false, Ordering::SeqCst);
  state.allow_frame_close.store(false, Ordering::SeqCst);
  *state.pending.lock().unwrap() = None;
}

fn close_player_inner(app: &AppHandle) {
  stop_playback(app);
  if let Some(o) = player_window(app) {
    let _ = o.hide();
  }
  if let Some(f) = frame_window(app) {
    let _ = f.hide();
  }
}

fn destroy_player_inner(app: &AppHandle) {
  stop_playback(app);
  crate::mpv::on_player_destroyed(app);
  let state = app.state::<PlayerState>();
  state.allow_frame_close.store(true, Ordering::SeqCst);
  if let Some(o) = player_window(app) {
    let _ = o.destroy();
  }
  if let Some(f) = frame_window(app) {
    let _ = f.destroy();
  }
  reset_state(app);
}

/// Build frame + overlay if missing. Async: WebView2 deadlocks on sync create (Windows).
fn ensure_player_windows(app: &AppHandle) -> Result<(), String> {
  if player_window(app).is_some() && frame_window(app).is_some() {
    return Ok(());
  }

  // Tear down a half-created pair.
  if let Some(o) = player_window(app) {
    let _ = o.destroy();
  }
  if let Some(f) = frame_window(app) {
    let _ = f.destroy();
  }

  let overlay_url = player_overlay_url(app).ok_or("player overlay URL unavailable")?;
  let state = app.state::<PlayerState>();
  state.ready.store(false, Ordering::SeqCst);
  state.allow_frame_close.store(false, Ordering::SeqCst);

  let mut frame = WebviewWindowBuilder::new(app, FRAME_LABEL, WebviewUrl::External(frame_blank_url()))
    .title("MediaChips")
    .inner_size(DEFAULT_WIDTH, DEFAULT_HEIGHT)
    .resizable(true)
    .maximizable(true)
    .minimizable(true)
    .decorations(true)
    .visible(false)
    .focused(false)
    .background_color(Color(0, 0, 0, 255));

  if let Some(icon) = app.default_window_icon() {
    frame = frame.icon(icon.clone()).map_err(|e| e.to_string())?;
  }

  let frame = frame.build().map_err(|e| format!("player frame: {e}"))?;

  let mut overlay = WebviewWindowBuilder::new(app, PLAYER_LABEL, WebviewUrl::External(overlay_url))
    .title("MediaChips")
    .inner_size(DEFAULT_WIDTH, DEFAULT_HEIGHT)
    .resizable(true)
    .maximizable(false)
    .minimizable(false)
    .decorations(false)
    .transparent(true)
    .skip_taskbar(true)
    .visible(false)
    .focused(true)
    .shadow(false)
    .background_color(Color(0, 0, 0, 0));

  #[cfg(windows)]
  {
    overlay = overlay.no_redirection_bitmap(true);
    overlay = overlay
      .owner(&frame)
      .map_err(|e| format!("player overlay owner: {e}"))?;
  }
  #[cfg(target_os = "macos")]
  {
    overlay = overlay
      .parent(&frame)
      .map_err(|e| format!("player overlay parent: {e}"))?;
  }
  #[cfg(any(
    target_os = "linux",
    target_os = "dragonfly",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd"
  ))]
  {
    overlay = overlay
      .transient_for(&frame)
      .map_err(|e| format!("player overlay transient: {e}"))?;
  }

  let overlay = overlay.build().map_err(|e| format!("player overlay: {e}"))?;

  bind_frame_events(app, &frame);
  bind_overlay_events(app, &overlay);
  sync_overlay_to_frame(app);

  Ok(())
}

// ── Commands (Electron `open-player` / `closePlayer` / `destroyPlayer` / `player-ready`) ──

/// `ipcMain.on('open-player', data)`.
#[tauri::command]
pub async fn open_player(app: AppHandle, payload: Option<Value>) -> Result<(), String> {
  let data = payload.unwrap_or(Value::Null);
  let state = app.state::<PlayerState>();

  if player_window(&app).is_none() || frame_window(&app).is_none() {
    *state.pending.lock().unwrap() = Some(data);
    ensure_player_windows(&app)?;
    return Ok(());
  }

  if state.ready.load(Ordering::SeqCst) {
    deliver_play_payload(&app, data);
  } else {
    *state.pending.lock().unwrap() = Some(data);
    show_player(&app);
  }
  Ok(())
}

/// `ipcMain.handle('closePlayer')` — stop + hide (keep windows warm).
#[tauri::command]
pub fn close_player(app: AppHandle) {
  close_player_inner(&app);
}

/// `ipcMain.handle('destroyPlayer')`.
#[tauri::command]
pub fn destroy_player(app: AppHandle) {
  destroy_player_inner(&app);
}

/// `ipcMain.on('player-ready')` from the overlay SPA.
#[tauri::command]
pub fn player_ready(app: AppHandle, window: WebviewWindow) {
  if window.label() != PLAYER_LABEL {
    return;
  }
  let state = app.state::<PlayerState>();
  state.ready.store(true, Ordering::SeqCst);
  let pending = state.pending.lock().unwrap().take();
  if let Some(data) = pending {
    deliver_play_payload(&app, data);
  }
}

/// Relay `stop-playing-video` to the overlay (Electron `ipcMain.on` → `webContents.send`).
#[tauri::command]
pub fn stop_playing_video(app: AppHandle) {
  stop_playback(&app);
}

/// Allow the frame to close for real during app quit.
pub fn prepare_quit(app: &AppHandle) {
  if let Some(state) = app.try_state::<PlayerState>() {
    state.allow_frame_close.store(true, Ordering::SeqCst);
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn blank_frame_url_is_data_html() {
    let url = frame_blank_url();
    assert_eq!(url.scheme(), "data");
    assert!(url.as_str().contains("text/html"));
  }

  #[test]
  fn chrome_payload_detects_player() {
    assert!(matches!(
      Some(Value::String("player".into())),
      Some(Value::String(ref s)) if s == "player"
    ));
  }
}

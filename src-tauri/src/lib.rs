mod backend;
#[cfg(target_os = "macos")]
mod mac_traffic_lights;
mod port_prompt;
mod shell;

use std::sync::Arc;
use std::time::Duration;

use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, RunEvent, Url, WindowEvent};

/// Earlier Tauri builds let the SPA register its PWA service worker, which then
/// kept serving the old app shell after an update (so a new shell ran an old
/// UI). Once per session, unregister it, drop its cache and reload when the
/// page came from that worker.
const DROP_STALE_SERVICE_WORKER: &str = r#"(async () => {
  try {
    if (!('serviceWorker' in navigator)) return
    const regs = await navigator.serviceWorker.getRegistrations()
    if (!regs.length) return
    await Promise.all(regs.map((r) => r.unregister()))
    if ('caches' in window) {
      const keys = await caches.keys()
      await Promise.all(keys.map((k) => caches.delete(k)))
    }
    if (navigator.serviceWorker.controller && !sessionStorage.getItem('mc-sw-dropped')) {
      sessionStorage.setItem('mc-sw-dropped', '1')
      location.reload()
    }
  } catch (e) {
    console.warn('[shell] could not drop the service worker', e)
  }
})()"#;

fn is_loopback_page(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && matches!(url.host_str(), Some("localhost") | Some("127.0.0.1"))
}

/// Renderer URL once the backend answers `/api/ping`: the Vite dev server in
/// `tauri dev` (it proxies `/api` to the backend), else the SPA served by the
/// backend itself (`buildRendererUrl`: `http://localhost:<port>/`), so the page
/// origin is the loopback one the backend's origin gate allows.
fn renderer_url(app: &AppHandle, port: u16) -> Url {
    if tauri::is_dev() {
        if let Some(dev) = app.config().build.dev_url.clone() {
            return dev;
        }
    }
    Url::parse(&format!("http://localhost:{port}/")).expect("valid renderer url")
}

/// Spawn the supervised backend and load the SPA once it is ready.
fn start_backend(handle: AppHandle, backend: Arc<backend::Backend>) {
    backend.start();
    std::thread::spawn(move || {
        let port = match backend.wait_ready(Duration::from_secs(600)) {
            Ok(p) => p,
            Err(p) => {
                log::warn!("Backend not ready on port {p} after 600000ms; loading renderer anyway");
                p
            }
        };
        let url = renderer_url(&handle, port);
        log::info!("[window] backend ready on port {port}, loading {url}");
        if let Some(win) = handle.get_webview_window("main") {
            if let Err(e) = win.navigate(url.clone()) {
                log::error!("[window] could not load {url}: {e}");
            }
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
  let app = tauri::Builder::default()
    .plugin(tauri_plugin_notification::init())
    .invoke_handler(tauri::generate_handler![
      shell::show_os_notification,
      shell::is_main_window_focused,
      shell::set_progress_bar,
      shell::set_dock_badge,
      shell::set_minimize_to_tray_cmd,
      shell::set_shell_locale,
      shell::window_minimize,
      shell::window_maximize,
      shell::window_unmaximize,
      shell::window_close,
      shell::window_is_fullscreen,
      shell::window_toggle_fullscreen,
      shell::window_start_dragging,
      shell::set_main_window_vibrancy,
      shell::sync_mac_traffic_lights_cmd,
    ])
    .on_page_load(|webview, payload| {
      if payload.event() != PageLoadEvent::Finished || !is_loopback_page(payload.url()) {
        return;
      }
      let _ = webview.eval(DROP_STALE_SERVICE_WORKER);
      // Title-bar setup and vibrancy can reset traffic-light placement on macOS.
      if webview.label() == "main" {
        if let Some(win) = webview.app_handle().get_webview_window("main") {
          shell::sync_mac_traffic_lights(&win);
        }
      }
    })
    .on_window_event(|window, event| {
      if window.label() != "main" {
        return;
      }
      if let WindowEvent::DragDrop(drag) = event {
        // The webview never sees OS file drops (Tauri takes them), so hand the
        // paths and cursor position to the SPA, which replays them as DOM drag events.
        shell::forward_drag_drop(window, drag);
        return;
      }
      if let WindowEvent::Resized(_) = event {
        // Maximize/restore/fullscreen all resize the window: tell the caption.
        shell::sync_window_state(window);
        if let Some(win) = window.app_handle().get_webview_window("main") {
          shell::sync_mac_traffic_lights(&win);
        }
        return;
      }
      if let WindowEvent::Focused(true) = event {
        if let Some(win) = window.app_handle().get_webview_window("main") {
          shell::sync_mac_traffic_lights(&win);
        }
      }
      if let WindowEvent::CloseRequested { api, .. } = event {
        // Minimize-to-tray: closing the window hides it while the tray lives.
        if shell::should_hide_on_close(window.app_handle()) {
          api.prevent_close();
          let _ = window.hide();
        }
      }
    })
    .setup(|app| {
      // Release builds log too (stdout + the OS log dir), so a stuck start can be
      // diagnosed from ~/Library/Logs/<identifier>/ on macOS.
      app.handle().plugin(
        tauri_plugin_log::Builder::default()
          .level(log::LevelFilter::Info)
          .build(),
      )?;

      shell::use_custom_caption(app.handle());

      let data_dir = backend::resolve_data_dir(app.path().config_dir().ok());
      // Packaged builds ship the backend resources (dist, migrations,
      // settings, models, ffmpeg/onnxruntime/llama binaries) under
      // `<resources>/backend` (scripts/tauri-bundle-prep.mjs) and hand that dir
      // over as MEDIA_CHIPS_RESOURCES_PATH, like Electron's resourcesPath; in
      // dev (or an unbundled build) the backend resolves them from the repo.
      let resources = if tauri::is_dev() {
        None
      } else {
        app.path().resource_dir().ok().map(|d| d.join("backend")).filter(|d| d.is_dir())
      };
      let backend = backend::Backend::new(backend::resolve_backend_exe(), data_dir, resources);
      log::info!("[backend] data dir {}", backend.data_dir().display());
      app.manage(backend.clone());

      // Tray only while minimize-to-tray is on (`ensureTray`).
      let minimize = shell::read_minimize_to_tray(backend.data_dir());
      app.manage(shell::ShellState::new(minimize));
      if minimize {
        shell::create_tray(app.handle());
      }

      // Busy port before the first spawn → ask for another (`askForAlternatePort`).
      let port = backend.port();
      if backend::is_port_in_use(port) {
        log::warn!("[port] port {port} is already in use");
        let handle = app.handle().clone();
        let be = backend.clone();
        port_prompt::open(app.handle(), port, move |_| start_backend(handle.clone(), be.clone()))?;
      } else {
        start_backend(app.handle().clone(), backend);
      }
      Ok(())
    })
    .build(tauri::generate_context!())
    .expect("error while building tauri application");

  app.run(|handle, event| {
    if let RunEvent::Exit = event {
      if let Some(backend) = handle.try_state::<Arc<backend::Backend>>() {
        backend.stop();
      }
    }
  });
}

//! Desktop chrome of the Tauri shell — port of `electron/appTray.ts`
//! (tray icon + context menu, minimize-to-tray, localized labels from
//! `shared/electron/trayMenuI18n`) and the `windowChromeIpc` handlers the SPA
//! reaches through `desktopChrome.ts` (`showOsNotification`,
//! `isMainWindowFocused`, `setProgressBar`, `setDockBadge`) plus
//! `set-minimize-to-tray` / `set-shell-locale`.
//!
//! Renderer-bound messages (`webContents.send(channel, ...args)`) are delivered
//! as a `mediachips:shell-ipc` DOM event the SPA's Tauri bridge listens to.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Mutex;

use serde::Deserialize;
use serde_json::Value;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};
use tauri_plugin_notification::NotificationExt;

const MAIN: &str = "main";
const TRAY_ID: &str = "main-tray";

/// `TRAY_MENU_LOCALES` + labels: show, hide, addMedia, settings, lock,
/// checkUpdates, exit, quit.
fn tray_labels(locale: &str) -> [&'static str; 8] {
    match locale {
        "ru" => ["Показать MediaChips", "Скрыть MediaChips", "Добавить медиа", "Настройки", "Заблокировать", "Проверить обновления", "Выход", "Завершить"],
        "de" => ["MediaChips anzeigen", "MediaChips ausblenden", "Medien hinzufügen", "Einstellungen", "Sperren", "Nach Updates suchen", "Beenden", "Beenden"],
        "es" => ["Mostrar MediaChips", "Ocultar MediaChips", "Añadir medios", "Ajustes", "Bloquear", "Buscar actualizaciones", "Salir", "Salir"],
        "fr" => ["Afficher MediaChips", "Masquer MediaChips", "Ajouter des médias", "Réglages", "Verrouiller", "Rechercher des mises à jour", "Quitter", "Quitter"],
        "ja" => ["MediaChipsを表示", "MediaChipsを隠す", "メディアを追加", "設定", "ロック", "アップデートを確認", "終了", "終了"],
        "pt" => ["Mostrar MediaChips", "Ocultar MediaChips", "Adicionar mídia", "Configurações", "Bloquear", "Verificar atualizações", "Sair", "Sair"],
        "cn" => ["显示 MediaChips", "隐藏 MediaChips", "添加媒体", "设置", "锁定", "检查更新", "退出", "退出"],
        _ => ["Show MediaChips", "Hide MediaChips", "Add Media", "Settings", "Lock", "Check for Updates", "Exit", "Quit"],
    }
}

/// `normalizeTrayMenuLocale`.
pub fn normalize_locale(value: &str) -> String {
    let code = value.trim().to_lowercase();
    if ["en", "ru", "de", "es", "fr", "ja", "pt", "cn"].contains(&code.as_str()) {
        code
    } else {
        "en".into()
    }
}

#[derive(Default)]
pub struct ShellState {
    minimize_to_tray: AtomicBool,
    quitting: AtomicBool,
    locale: Mutex<String>,
}

impl ShellState {
    pub fn new(minimize_to_tray: bool) -> Self {
        Self {
            minimize_to_tray: AtomicBool::new(minimize_to_tray),
            quitting: AtomicBool::new(false),
            locale: Mutex::new("en".into()),
        }
    }
}

/// `readMinimizeToTrayConfig(config) === '1'` on the data dir's `config.json`.
pub fn read_minimize_to_tray(data_dir: &std::path::Path) -> bool {
    std::fs::read_to_string(data_dir.join("config.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .map(|v| v.get("minimizeToTray") == Some(&Value::String("1".into())))
        .unwrap_or(false)
}

fn main_window<R: Runtime>(app: &AppHandle<R>) -> Option<WebviewWindow<R>> {
    app.get_webview_window(MAIN)
}

/// `showMainWindow`: show, restore and focus.
pub fn show_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = main_window(app) {
        let _ = w.show();
        if w.is_minimized().unwrap_or(false) {
            let _ = w.unminimize();
        }
        let _ = w.set_focus();
    }
}

fn hide_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = main_window(app) {
        if w.is_visible().unwrap_or(false) {
            let _ = w.hide();
        }
    }
}

/// `webContents.send(channel, ...args)` as a `mediachips:shell-ipc` DOM event.
pub fn send_to_window<R: Runtime>(window: &WebviewWindow<R>, channel: &str, args: Vec<Value>) {
    let detail = serde_json::json!({ "channel": channel, "args": args });
    let script = format!(
        "window.dispatchEvent(new CustomEvent('mediachips:shell-ipc', {{ detail: {detail} }}))"
    );
    if let Err(e) = window.eval(&script) {
        log::warn!("[shell] could not send {channel} to {}: {e}", window.label());
    }
}

/// `webContents.send(channel, ...args)` to the main window's SPA.
pub fn send_to_renderer<R: Runtime>(app: &AppHandle<R>, channel: &str, args: Vec<Value>) {
    if let Some(w) = main_window(app) {
        send_to_window(&w, channel, args);
    }
}

/// Sends a native file drag to the SPA as `nativeFileDrag` `{type, paths?, x?, y?}`
/// (`x`/`y` in CSS pixels, relative to the webview).
pub fn forward_drag_drop<R: Runtime>(window: &tauri::Window<R>, event: &tauri::DragDropEvent) {
    let scale = window.scale_factor().unwrap_or(1.0);
    let point = |p: &tauri::PhysicalPosition<f64>| (p.x / scale, p.y / scale);
    let paths = |list: &[std::path::PathBuf]| -> Vec<Value> {
        list.iter().map(|p| Value::String(p.to_string_lossy().into_owned())).collect()
    };
    let payload = match event {
        tauri::DragDropEvent::Enter { paths: list, position } => {
            let (x, y) = point(position);
            serde_json::json!({ "type": "enter", "paths": paths(list), "x": x, "y": y })
        }
        tauri::DragDropEvent::Over { position } => {
            let (x, y) = point(position);
            serde_json::json!({ "type": "over", "x": x, "y": y })
        }
        tauri::DragDropEvent::Drop { paths: list, position } => {
            let (x, y) = point(position);
            serde_json::json!({ "type": "drop", "paths": paths(list), "x": x, "y": y })
        }
        tauri::DragDropEvent::Leave => serde_json::json!({ "type": "leave" }),
        _ => return,
    };
    send_to_renderer(window.app_handle(), "nativeFileDrag", vec![payload]);
}

fn send_menu_action<R: Runtime>(app: &AppHandle<R>, action: &str) {
    send_to_renderer(app, "menuAction", vec![Value::String(action.into())]);
}

fn build_menu<R: Runtime>(app: &AppHandle<R>, locale: &str) -> tauri::Result<Menu<R>> {
    let [show, hide, add_media, settings, lock, check_updates, exit, quit] = tray_labels(locale);
    let quit_label = if cfg!(target_os = "macos") { quit } else { exit };
    let item = |id: &str, label: &str| MenuItem::with_id(app, id, label, true, None::<&str>);
    Menu::with_items(
        app,
        &[
            &item("show", show)?,
            &item("hide", hide)?,
            &PredefinedMenuItem::separator(app)?,
            &item("addMedia", add_media)?,
            &item("settings", settings)?,
            &item("lock", lock)?,
            &PredefinedMenuItem::separator(app)?,
            &item("checkUpdates", check_updates)?,
            &PredefinedMenuItem::separator(app)?,
            &item("tray-quit", quit_label)?,
        ],
    )
}

fn on_menu<R: Runtime>(app: &AppHandle<R>, id: &str) {
    match id {
        "show" => show_main_window(app),
        "hide" => hide_main_window(app),
        "addMedia" => send_menu_action(app, "addMedia"),
        "settings" => {
            show_main_window(app);
            send_menu_action(app, "settings");
        }
        // `appLifecycle.lockApp`: `webContents.send('lockApp')`.
        "lock" => send_to_renderer(app, "lockApp", vec![]),
        "checkUpdates" => {
            show_main_window(app);
            send_menu_action(app, "checkUpdates");
        }
        "tray-quit" => {
            app.state::<ShellState>().quitting.store(true, Ordering::SeqCst);
            app.exit(0);
        }
        _ => {}
    }
}

/// `createTray()` (idempotent).
pub fn create_tray<R: Runtime>(app: &AppHandle<R>) -> bool {
    if app.tray_by_id(TRAY_ID).is_some() {
        return true;
    }
    let locale = app.state::<ShellState>().locale.lock().unwrap().clone();
    let build = || -> tauri::Result<()> {
        let menu = build_menu(app, &locale)?;
        let mut b = TrayIconBuilder::with_id(TRAY_ID)
            .tooltip("MediaChips")
            .menu(&menu)
            .show_menu_on_left_click(cfg!(target_os = "macos"))
            .on_menu_event(|app, event| on_menu(app, event.id.as_ref()))
            .on_tray_icon_event(|tray, event| {
                let app = tray.app_handle();
                match event {
                    // Windows / Linux: left-click toggles visibility.
                    TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } => {
                        if cfg!(target_os = "macos") {
                            if !main_window(app).and_then(|w| w.is_visible().ok()).unwrap_or(false) {
                                show_main_window(app);
                            }
                        } else if main_window(app).and_then(|w| w.is_visible().ok()).unwrap_or(false) {
                            hide_main_window(app);
                        } else {
                            show_main_window(app);
                        }
                    }
                    TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } => show_main_window(app),
                    _ => {}
                }
            });
        if let Some(icon) = app.default_window_icon() {
            b = b.icon(icon.clone());
        }
        b.build(app)?;
        Ok(())
    };
    match build() {
        Ok(()) => true,
        Err(e) => {
            log::warn!("Failed to create tray icon: {e}");
            false
        }
    }
}

fn destroy_tray<R: Runtime>(app: &AppHandle<R>) {
    let _ = app.remove_tray_by_id(TRAY_ID);
}

/// `setMinimizeToTray(enabled)`.
pub fn set_minimize_to_tray<R: Runtime>(app: &AppHandle<R>, enabled: bool) -> bool {
    app.state::<ShellState>().minimize_to_tray.store(enabled, Ordering::SeqCst);
    if enabled {
        create_tray(app);
    } else {
        destroy_tray(app);
        // Without a tray icon a hidden window would be unreachable, so restore it.
        if let Some(w) = main_window(app) {
            if !w.is_visible().unwrap_or(true) {
                let _ = w.show();
            }
        }
    }
    enabled
}

/// `shouldHideOnClose`: minimize-to-tray on, tray present, not quitting.
pub fn should_hide_on_close<R: Runtime>(app: &AppHandle<R>) -> bool {
    let st = app.state::<ShellState>();
    st.minimize_to_tray.load(Ordering::SeqCst)
        && app.tray_by_id(TRAY_ID).is_some()
        && !st.quitting.load(Ordering::SeqCst)
}

// ── Commands the SPA's Tauri bridge invokes ────────────────────────────────

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct NotificationPayload {
    title: Option<Value>,
    body: Option<Value>,
}

fn value_text(v: &Option<Value>) -> String {
    match v {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

/// `ipcMain.handle('showOsNotification')`.
#[tauri::command]
pub fn show_os_notification(app: AppHandle, payload: Option<NotificationPayload>) -> Value {
    let payload = payload.unwrap_or_default();
    let title = Some(value_text(&payload.title)).filter(|t| !t.is_empty()).unwrap_or_else(|| "MediaChips".into());
    let body = value_text(&payload.body);
    let mut builder = app.notification().builder().title(title);
    if !body.is_empty() {
        builder = builder.body(body);
    }
    match builder.show() {
        Ok(()) => serde_json::json!({ "success": true, "supported": true }),
        Err(e) => serde_json::json!({ "success": false, "supported": true, "error": e.to_string() }),
    }
}

/// `ipcMain.handle('isMainWindowFocused')`.
#[tauri::command]
pub fn is_main_window_focused(app: AppHandle) -> bool {
    main_window(&app)
        .map(|w| {
            w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false) && w.is_focused().unwrap_or(false)
        })
        .unwrap_or(false)
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ProgressPayload {
    value: Option<f64>,
}

/// `ipcMain.handle('setProgressBar')`: 0–1, `null` clears.
#[tauri::command]
pub fn set_progress_bar(app: AppHandle, payload: Option<ProgressPayload>) {
    use tauri::window::{ProgressBarState, ProgressBarStatus};
    let Some(w) = main_window(&app) else { return };
    let state = match payload.and_then(|p| p.value).filter(|v| v.is_finite() && *v >= 0.0) {
        Some(v) => ProgressBarState {
            status: Some(ProgressBarStatus::Normal),
            progress: Some((v.min(1.0) * 100.0).round() as u64),
        },
        None => ProgressBarState { status: Some(ProgressBarStatus::None), progress: None },
    };
    let _ = w.set_progress_bar(state);
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct BadgePayload {
    count: Option<f64>,
}

/// `ipcMain.handle('setDockBadge')` (macOS / Linux; no-op on Windows).
#[tauri::command]
pub fn set_dock_badge(app: AppHandle, payload: Option<BadgePayload>) {
    if cfg!(windows) {
        return;
    }
    let Some(w) = main_window(&app) else { return };
    let n = payload.and_then(|p| p.count).filter(|c| c.is_finite() && *c > 0.0).map(|c| c.floor() as i64);
    let _ = w.set_badge_count(n);
}

/// `ipcMain.handle('set-minimize-to-tray')`.
#[tauri::command]
pub fn set_minimize_to_tray_cmd(app: AppHandle, payload: Option<Value>) -> bool {
    let enabled = match payload {
        Some(Value::Bool(b)) => b,
        Some(Value::Null) | None => false,
        Some(Value::Number(n)) => n.as_f64().map(|f| f != 0.0).unwrap_or(false),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    };
    set_minimize_to_tray(&app, enabled)
}

/// `ipcMain.handle('set-shell-locale')`.
#[tauri::command]
pub fn set_shell_locale(app: AppHandle, payload: Option<Value>) -> String {
    let raw = match &payload {
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        _ => "en".into(),
    };
    let locale = normalize_locale(&raw);
    *app.state::<ShellState>().locale.lock().unwrap() = locale.clone();
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if let Ok(menu) = build_menu(&app, &locale) {
            let _ = tray.set_menu(Some(menu));
        }
    }
    locale
}

// ---------------------------------------------------------------------------
// Frameless window chrome (Windows): the SPA draws the caption buttons like the
// Electron build (`frame: false`) and drives the window through these commands.
// ---------------------------------------------------------------------------

/// Last maximized / fullscreen state sent to the SPA (0 unknown, 1 off, 2 on).
static LAST_MAXIMIZED: AtomicU8 = AtomicU8::new(0);
static LAST_FULLSCREEN: AtomicU8 = AtomicU8::new(0);
static LAST_PLAYER_MAXIMIZED: AtomicU8 = AtomicU8::new(0);
static LAST_PLAYER_FULLSCREEN: AtomicU8 = AtomicU8::new(0);

fn state_changed(last: &AtomicU8, on: bool) -> bool {
    let next = if on { 2 } else { 1 };
    last.swap(next, Ordering::SeqCst) != next
}

/// Mirrors BrowserWindow's `maximize`/`unmaximize`/`enter-full-screen`/
/// `leave-full-screen` events, which the caption buttons and menu listen to.
pub fn sync_window_state<R: Runtime>(window: &tauri::Window<R>) {
    let app = window.app_handle();
    let label = window.label();
    let is_main = label == MAIN;
    let is_player_chrome = label == crate::player_window::FRAME_LABEL
        || label == crate::player_window::PLAYER_LABEL;

    let maximized = window.is_maximized().unwrap_or(false);
    let fullscreen = window.is_fullscreen().unwrap_or(false);

    if is_main {
        let max_changed = state_changed(&LAST_MAXIMIZED, maximized);
        if max_changed {
            send_to_renderer(app, if maximized { "maximize" } else { "unmaximize" }, vec![]);
        }
        let fs_changed = state_changed(&LAST_FULLSCREEN, fullscreen);
        if fs_changed {
            send_to_renderer(app, if fullscreen { "enter-full-screen" } else { "leave-full-screen" }, vec![]);
        }
        #[cfg(target_os = "macos")]
        if max_changed || fs_changed {
            if let Some(w) = app.get_webview_window(MAIN) {
                sync_mac_traffic_lights(&w);
            }
        }
        return;
    }

    if is_player_chrome {
        // Player overlay listens for caption / fullscreen IPC (SystemBarPlayer, WindowControls).
        let Some(overlay) = app.get_webview_window(crate::player_window::PLAYER_LABEL) else {
            return;
        };
        if state_changed(&LAST_PLAYER_MAXIMIZED, maximized) {
            send_to_window(
                &overlay,
                if maximized { "maximize" } else { "unmaximize" },
                vec![],
            );
        }
        if state_changed(&LAST_PLAYER_FULLSCREEN, fullscreen) {
            send_to_window(
                &overlay,
                if fullscreen { "enter-full-screen" } else { "leave-full-screen" },
                vec![],
            );
        }
    }
}

fn wants_toggle(payload: &Option<Value>) -> bool {
    payload
        .as_ref()
        .and_then(|v| v.get("toggle"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn wants_force(payload: &Option<Value>) -> bool {
    payload
        .as_ref()
        .and_then(|v| v.get("force"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// `ipcMain.handle('minimize')` — `payload === 'player'` (or invoke from the
/// player overlay) acts on the player frame.
#[tauri::command]
pub fn window_minimize(app: AppHandle, window: WebviewWindow, payload: Option<Value>) {
    if let Some(w) = crate::player_window::resolve_chrome_window(&app, window.label(), &payload) {
        let _ = w.minimize();
    }
}

/// `ipcMain.handle('maximize')`; `{toggle: true}` (caption double-click) restores
/// an already maximized window. `payload === 'player'` acts on the player frame.
#[tauri::command]
pub fn window_maximize(app: AppHandle, window: WebviewWindow, payload: Option<Value>) {
    if let Some(w) = crate::player_window::resolve_chrome_window(&app, window.label(), &payload) {
        if wants_toggle(&payload) && w.is_maximized().unwrap_or(false) {
            let _ = w.unmaximize();
        } else {
            let _ = w.maximize();
        }
    }
}

/// `ipcMain.handle('unmaximize')`.
#[tauri::command]
pub fn window_unmaximize(app: AppHandle, window: WebviewWindow, payload: Option<Value>) {
    if let Some(w) = crate::player_window::resolve_chrome_window(&app, window.label(), &payload) {
        let _ = w.unmaximize();
    }
}

/// `ipcMain.on('closeApp')`: a plain close goes through `CloseRequested` (so
/// minimize-to-tray still hides the window); `{force: true}` quits.
#[tauri::command]
pub fn window_close(app: AppHandle, payload: Option<Value>) {
    if wants_force(&payload) {
        app.exit(0);
        return;
    }
    match main_window(&app) {
        Some(w) => {
            let _ = w.close();
        }
        None => app.exit(0),
    }
}

/// `ipcMain.handle('relaunch')` — restart the shell so opt-in flags (e.g. nativePlayer) apply.
#[tauri::command]
pub fn relaunch(app: AppHandle) {
    crate::player_window::prepare_quit(&app);
    crate::mpv::destroy_all(&app);
    app.restart();
}

/// `ipcMain.handle('isMainFullscreen')`.
#[tauri::command]
pub fn window_is_fullscreen(app: AppHandle) -> bool {
    main_window(&app)
        .and_then(|w| w.is_fullscreen().ok())
        .unwrap_or(false)
}

/// `ipcMain.handle('toggleMainFullscreen')`.
#[tauri::command]
pub fn window_toggle_fullscreen(app: AppHandle) -> bool {
    let Some(w) = main_window(&app) else { return false };
    let next = !w.is_fullscreen().unwrap_or(false);
    let _ = w.set_fullscreen(next);
    next
}

/// Moves the frameless window from a `-webkit-app-region: drag` area.
/// The player overlay drags its native frame (Electron `resolveChromeWindow`).
#[tauri::command]
pub fn window_start_dragging(app: AppHandle, window: WebviewWindow) {
    let target = crate::player_window::resolve_chrome_window(&app, window.label(), &None)
        .unwrap_or(window);
    let _ = target.start_dragging();
}

/// Windows uses the SPA's own caption, like Electron's `frame: false`.
/// macOS uses an overlay title bar with traffic lights over the page (Electron `titleBarStyle: hidden`).
pub fn use_custom_caption<R: Runtime>(app: &AppHandle<R>) {
    if cfg!(windows) {
        if let Some(w) = main_window(app) {
            if let Err(e) = w.set_decorations(false) {
                log::warn!("[shell] could not hide the native title bar: {e}");
            }
        }
        return;
    }
    #[cfg(target_os = "macos")]
    if let Some(w) = main_window(app) {
        // Overlay title bar comes from `titleBarStyle` in tauri.conf.json — do not call
        // `set_title_bar_style` here: it resets `trafficLightPosition` to the system default.
        if let Err(e) = w.set_title("MediaChips") {
            log::warn!("[shell] could not set the window title: {e}");
        }
        sync_mac_traffic_lights(&w);
    }
}

/// Re-applies `trafficLightPosition` (lost when the native title bar is reconfigured).
#[cfg(target_os = "macos")]
pub fn sync_mac_traffic_lights<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>) {
    use crate::mac_traffic_lights::{self, INSET_X};
    if let Err(e) = window.with_webview(|webview| unsafe {
        let ptr = webview.ns_window();
        if ptr.is_null() {
            log::warn!("[shell] traffic lights: NSWindow not ready yet");
            return;
        }
        let ns_window = &*ptr.cast::<objc2_app_kit::NSWindow>();
        mac_traffic_lights::inset(ns_window, INSET_X);
        log::debug!("[shell] synced macOS traffic lights");
    }) {
        log::warn!("[shell] could not sync traffic lights: {e}");
    }
}

/// SPA hook: run after the webview is up (setup-time sync often races the NSWindow).
#[tauri::command]
pub fn sync_mac_traffic_lights_cmd(app: AppHandle) {
    if let Some(w) = main_window(&app) {
        sync_mac_traffic_lights(&w);
    }
}

#[cfg(not(target_os = "macos"))]
pub fn sync_mac_traffic_lights<R: tauri::Runtime>(_window: &tauri::WebviewWindow<R>) {}

fn vibrancy_payload_enabled(payload: &Option<Value>) -> bool {
    match payload {
        Some(Value::Bool(b)) => *b,
        Some(v) => v
            .get("payload")
            .and_then(Value::as_bool)
            .or_else(|| v.get("enabled").and_then(Value::as_bool))
            .unwrap_or(false),
        None => false,
    }
}

// The app theme can differ from the macOS appearance; native materials must match the UI.
fn vibrancy_payload_theme(payload: &Option<Value>) -> Option<tauri::Theme> {
    payload.as_ref()?.get("dark")?.as_bool().map(|dark| {
        if dark { tauri::Theme::Dark } else { tauri::Theme::Light }
    })
}

/// `ipcMain.handle('setMainWindowVibrancy')` — sidebar material behind the page on macOS.
#[tauri::command]
pub fn set_main_window_vibrancy(app: AppHandle, payload: Option<Value>) {
    let Some(w) = main_window(&app) else { return };
    let enabled = vibrancy_payload_enabled(&payload);
    #[cfg(target_os = "macos")]
    {
        use tauri::window::{Color, Effect, EffectState, EffectsBuilder};
        if let Err(e) = w.set_theme(vibrancy_payload_theme(&payload)) {
            log::warn!("[shell] could not sync window appearance: {e}");
        }
        let effects = if enabled {
            Some(
                EffectsBuilder::new()
                    .effect(Effect::Sidebar)
                    .state(EffectState::Active)
                    .build(),
            )
        } else {
            None
        };
        if let Err(e) = w.set_effects(effects) {
            log::warn!("[shell] could not set window vibrancy: {e}");
            return;
        }
        sync_mac_traffic_lights(&w);
        let bg = if enabled { Some(Color(0, 0, 0, 0)) } else { Some(Color(51, 51, 51, 255)) };
        if let Err(e) = w.set_background_color(bg) {
            log::warn!("[shell] could not set window background: {e}");
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = enabled;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_state_is_sent_only_on_change() {
        let last = AtomicU8::new(0);
        assert!(state_changed(&last, false));
        assert!(!state_changed(&last, false));
        assert!(state_changed(&last, true));
        assert!(!state_changed(&last, true));
        assert!(state_changed(&last, false));
    }

    #[test]
    fn caption_payload_flags() {
        assert!(wants_toggle(&Some(serde_json::json!({"toggle": true}))));
        assert!(!wants_toggle(&Some(serde_json::json!("main"))));
        assert!(!wants_toggle(&None));
        assert!(wants_force(&Some(serde_json::json!({"force": true}))));
        assert!(!wants_force(&Some(serde_json::json!({"force": false}))));
        assert!(!wants_force(&None));
    }

    #[test]
    fn vibrancy_follows_explicit_app_theme() {
        assert_eq!(vibrancy_payload_theme(&Some(serde_json::json!({"enabled": true, "dark": true}))), Some(tauri::Theme::Dark));
        assert_eq!(vibrancy_payload_theme(&Some(serde_json::json!({"enabled": true, "dark": false}))), Some(tauri::Theme::Light));
        assert_eq!(vibrancy_payload_theme(&Some(Value::Bool(true))), None);
        assert_eq!(vibrancy_payload_theme(&None), None);
        assert!(vibrancy_payload_enabled(&Some(serde_json::json!({"enabled": true, "dark": true}))));
    }

    #[test]
    fn locales() {
        assert_eq!(normalize_locale(" ES "), "es");
        assert_eq!(normalize_locale("zh"), "en");
        assert_eq!(tray_labels("es")[6], "Salir");
        assert_eq!(tray_labels("xx")[0], "Show MediaChips");
    }
}

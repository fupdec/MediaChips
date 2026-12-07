//! First-run window helpers. The dedicated 320×320 splash was dropped: the main
//! window shows `loading.html` immediately and navigates to the SPA once the
//! backend answers `/api/ping`. `main-app-ready` stays as a no-op command so the
//! SPA's Electron-parity reveal call does not fail under Tauri.

use serde_json::Value;
use tauri::AppHandle;

/// SPA `main-app-ready` (Electron reveals the hidden main window; Tauri already
/// shows main from startup).
#[tauri::command]
pub fn main_app_ready(_app: AppHandle, _payload: Option<Value>) {}

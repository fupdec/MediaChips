fn main() {
  // App commands get ACL permissions (`allow-<command>`) so the SPA — served
  // from the backend's http://localhost origin, a *remote* origin for Tauri —
  // can reach them through the `remote` capability (capabilities/shell-bridge.json).
  tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
    tauri_build::AppManifest::new().commands(&[
      "show_os_notification",
      "is_main_window_focused",
      "set_progress_bar",
      "set_dock_badge",
      "set_minimize_to_tray_cmd",
      "set_shell_locale",
      "window_minimize",
      "window_maximize",
      "window_unmaximize",
      "window_close",
      "window_is_fullscreen",
      "window_toggle_fullscreen",
      "window_start_dragging",
      "set_main_window_vibrancy",
      "sync_mac_traffic_lights_cmd",
      "open_player",
      "close_player",
      "destroy_player",
      "player_ready",
      "stop_playing_video",
      "mpv_availability",
      "mpv_init",
      "mpv_destroy",
      "mpv_tracks",
      "mpv_screenshot",
      "mpv_command",
      "mpv_set_property",
      "mpv_rect",
      "relaunch",
      "main_app_ready",
    ]),
  ))
  .expect("failed to run tauri-build");
}

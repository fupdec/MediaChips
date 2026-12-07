//! macOS traffic-light placement for the overlay title bar (wry `inset_traffic_lights`, MIT/APACHE-2.0).

#![cfg(target_os = "macos")]

use objc2_app_kit::{NSView, NSWindow, NSWindowButton};

/// Horizontal inset (Electron `mainWindow.ts` `trafficLightPosition.x`).
pub const INSET_X: f64 = 18.0;
/// Header row height the SPA uses (`--mac-titlebar-height`).
pub const TITLEBAR_HEIGHT: f64 = 48.0;

/// Repositions the standard close / minimise / zoom buttons after title-bar style changes.
pub unsafe fn inset(window: &NSWindow, x: f64) {
    let Some(close) = window.standardWindowButton(NSWindowButton::CloseButton) else {
        log::warn!("[shell] traffic lights: close button not found");
        return;
    };
    let Some(miniaturize) = window.standardWindowButton(NSWindowButton::MiniaturizeButton) else {
        log::warn!("[shell] traffic lights: minimise button not found");
        return;
    };
    let zoom = window.standardWindowButton(NSWindowButton::ZoomButton);

    let Some(title_bar_container_view) = unsafe { close.superview() }
        .and_then(|v| unsafe { v.superview() })
    else {
        log::warn!("[shell] traffic lights: title bar container not found");
        return;
    };

    let close_rect = NSView::frame(close.as_ref());
    let (title_bar_frame_height, button_y) = button_geometry(close_rect.size.height);
    let mut title_bar_rect = NSView::frame(title_bar_container_view.as_ref());
    title_bar_rect.size.height = title_bar_frame_height;
    title_bar_rect.origin.y = window.frame().size.height - title_bar_frame_height;
    title_bar_container_view.setFrame(title_bar_rect);

    let mini_rect = NSView::frame(miniaturize.as_ref());
    let space_between = mini_rect.origin.x - close_rect.origin.x;

    let mut buttons = vec![close, miniaturize];
    if let Some(zoom) = zoom {
        buttons.push(zoom);
    }

    for (i, button) in buttons.into_iter().enumerate() {
        let mut rect = NSView::frame(button.as_ref());
        rect.origin.x = x + (i as f64 * space_between);
        rect.origin.y = button_y;
        button.setFrameOrigin(rect.origin);
    }
}

// Tao/Wry define the configured y inset as container height minus button height.
// Keep that inset at the header centre (24pt), including after their resize hooks.
fn button_geometry(button_height: f64) -> (f64, f64) {
    (TITLEBAR_HEIGHT / 2.0 + button_height, button_height / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_configs_use_the_same_header_centre() {
        for source in [
            include_str!("../tauri.conf.json"),
            include_str!("../tauri.macos.conf.json"),
        ] {
            let config: serde_json::Value = serde_json::from_str(source).unwrap();
            let position = &config["app"]["windows"][0]["trafficLightPosition"];
            assert_eq!(position["x"].as_f64(), Some(INSET_X));
            assert_eq!(position["y"].as_f64(), Some(TITLEBAR_HEIGHT / 2.0));
        }
    }

    #[test]
    fn buttons_stay_centred_in_header_after_native_resize() {
        for height in [12.0, 14.0, 16.0] {
            let (container, bottom) = button_geometry(height);
            assert_eq!(container - bottom - height / 2.0, 24.0);
            // The native resize hook rebuilds the container from the configured inset.
            assert_eq!(height + 24.0 - bottom - height / 2.0, 24.0);
        }
    }
}

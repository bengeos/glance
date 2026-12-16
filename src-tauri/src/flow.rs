use tauri::AppHandle;

use crate::windows;

/// Starts a capture. Called by the global hotkey and the tray's Capture item.
pub fn on_hotkey(app: &AppHandle) {
    let Some(monitor) = windows::monitor_under_cursor(app) else {
        log::error!("no monitor found");
        return;
    };
    if let Err(e) = windows::show_overlay(app, &monitor) {
        log::error!("could not show overlay: {e}");
    }
}

#[tauri::command]
pub fn cancel_capture(app: AppHandle) {
    windows::hide_overlay(&app);
}

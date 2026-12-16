use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

/// Registers `accelerator` as the capture hotkey, replacing any previous one.
pub fn register(app: &AppHandle, accelerator: &str) -> Result<(), String> {
    let shortcuts = app.global_shortcut();
    shortcuts.unregister_all().map_err(|e| e.to_string())?;
    shortcuts
        .on_shortcut(accelerator, |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                crate::flow::on_hotkey(app);
            }
        })
        .map_err(|e| e.to_string())
}

/// Removes the capture hotkey without registering another.
pub fn unregister(app: &AppHandle) {
    if let Err(e) = app.global_shortcut().unregister_all() {
        log::warn!("could not unregister hotkey: {e}");
    }
}

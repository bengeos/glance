//! macOS Screen Recording permission. Other platforms need no permission.

use tauri::AppHandle;

#[cfg(target_os = "macos")]
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

pub fn screen_recording_granted() -> bool {
    #[cfg(target_os = "macos")]
    // SAFETY: takes no arguments and only reads the process's permission state.
    unsafe {
        CGPreflightScreenCaptureAccess()
    }
    #[cfg(not(target_os = "macos"))]
    true
}

/// Asks macOS to list Glance under Screen Recording (and show its own prompt
/// the first time).
pub fn request_screen_recording() {
    #[cfg(target_os = "macos")]
    // SAFETY: takes no arguments; the system shows its prompt at most once.
    unsafe {
        CGRequestScreenCaptureAccess();
    }
}

/// Explains why the permission is needed and offers to open System Settings.
pub fn prompt(app: &AppHandle) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
    use tauri_plugin_opener::OpenerExt;

    const PANE: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";

    let handle = app.clone();
    app.dialog()
        .message(
            "Glance can only read what you select if macOS allows it to see the screen. \
             Turn on Glance under Privacy & Security \u{2192} Screen Recording, then quit \
             and reopen Glance (macOS only applies the change after a restart).",
        )
        .title("Glance needs Screen Recording permission")
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Open System Settings".into(),
            "Not now".into(),
        ))
        .show(move |open| {
            if open {
                request_screen_recording();
                if let Err(e) = handle.opener().open_url(PANE, None::<&str>) {
                    log::error!("could not open System Settings: {e}");
                }
            }
        });
}

use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

pub const OVERLAY: &str = "overlay";
pub const SETTINGS: &str = "settings";

/// A monitor's position and size in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MonitorRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
}

/// Turns a window into a non-activating panel that can sit on top of another
/// app's fullscreen Space.
#[cfg(target_os = "macos")]
#[allow(deprecated)] // tauri-nspanel v2 still exposes the cocoa types
fn make_fullscreen_panel(window: &tauri::WebviewWindow) {
    use tauri_nspanel::{cocoa::appkit::NSWindowCollectionBehavior, WebviewWindowExt};

    const SCREEN_SAVER_LEVEL: i32 = 1000;
    const NON_ACTIVATING_PANEL: i32 = 1 << 7;

    let panel = window.to_panel().expect("window can be converted to a panel");
    panel.set_level(SCREEN_SAVER_LEVEL);
    panel.set_style_mask(NON_ACTIVATING_PANEL);
    panel.set_collection_behaviour(
        NSWindowCollectionBehavior::NSWindowCollectionBehaviorFullScreenAuxiliary
            | NSWindowCollectionBehavior::NSWindowCollectionBehaviorCanJoinAllSpaces,
    );
}

/// Creates the overlay hidden at startup so it can appear instantly later.
pub fn create_overlay(app: &AppHandle) -> tauri::Result<()> {
    let window = WebviewWindowBuilder::new(app, OVERLAY, WebviewUrl::App("overlay.html".into()))
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .visible(false)
        .build()?;
    #[cfg(target_os = "macos")]
    make_fullscreen_panel(&window);
    #[cfg(not(target_os = "macos"))]
    let _ = window;
    Ok(())
}

pub fn show_overlay(app: &AppHandle, monitor: &MonitorRect) -> tauri::Result<()> {
    let app = app.clone();
    let monitor = *monitor;
    app.clone().run_on_main_thread(move || {
        let Some(window) = app.get_webview_window(OVERLAY) else {
            return;
        };
        let _ = window.set_position(PhysicalPosition::new(monitor.x, monitor.y));
        let _ = window.set_size(PhysicalSize::new(monitor.width, monitor.height));
        #[cfg(target_os = "macos")]
        {
            use tauri_nspanel::ManagerExt;
            if let Ok(panel) = app.get_webview_panel(OVERLAY) {
                panel.show();
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = window.show();
            let _ = window.set_focus();
        }
    })
}

pub fn hide_overlay(app: &AppHandle) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        #[cfg(target_os = "macos")]
        {
            use tauri_nspanel::ManagerExt;
            if let Ok(panel) = app.get_webview_panel(OVERLAY) {
                panel.order_out(None);
            }
        }
        #[cfg(not(target_os = "macos"))]
        if let Some(window) = app.get_webview_window(OVERLAY) {
            let _ = window.hide();
        }
    });
}

/// The monitor the mouse cursor is on, falling back to the primary monitor.
pub fn monitor_under_cursor(app: &AppHandle) -> Option<MonitorRect> {
    let monitor = app
        .cursor_position()
        .ok()
        .and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten())?;
    Some(MonitorRect {
        x: monitor.position().x,
        y: monitor.position().y,
        width: monitor.size().width,
        height: monitor.size().height,
        scale: monitor.scale_factor(),
    })
}

/// Opens the settings window, or brings it to the front if it is already open.
pub fn open_settings(app: &AppHandle) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        let window = match app.get_webview_window(SETTINGS) {
            Some(window) => Ok(window),
            None => WebviewWindowBuilder::new(&app, SETTINGS, WebviewUrl::App("settings.html".into()))
                .title("Glance Settings")
                .inner_size(480.0, 420.0)
                .resizable(false)
                .build(),
        };
        match window {
            Ok(window) => {
                let _ = window.show();
                let _ = window.set_focus();
            }
            Err(e) => log::error!("could not open settings: {e}"),
        }
    });
}

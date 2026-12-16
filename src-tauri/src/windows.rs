use std::sync::Mutex;

use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder,
};

use crate::providers::{ExtractError, Provider};

pub const OVERLAY: &str = "overlay";
pub const SETTINGS: &str = "settings";
pub const PILL: &str = "pill";

const PILL_SIZE: (f64, f64) = (260.0, 44.0);
const PILL_GAP: f64 = 12.0;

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
    // Start at full-screen size: a window resized for the first time while
    // hidden can appear at its old size.
    if let Ok(Some(monitor)) = app.primary_monitor() {
        let _ = window.set_position(*monitor.position());
        let _ = window.set_size(*monitor.size());
    }
    #[cfg(target_os = "macos")]
    make_fullscreen_panel(&window);
    Ok(())
}

pub fn show_overlay(app: &AppHandle, monitor: &MonitorRect) -> tauri::Result<()> {
    let app = app.clone();
    let monitor = *monitor;
    app.clone().run_on_main_thread(move || {
        let Some(window) = app.get_webview_window(OVERLAY) else {
            return;
        };
        let cover_monitor = || {
            let _ = window.set_position(PhysicalPosition::new(monitor.x, monitor.y));
            let _ = window.set_size(PhysicalSize::new(monitor.width, monitor.height));
        };
        cover_monitor();
        let _ = window.set_cursor_icon(tauri::CursorIcon::Crosshair);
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
        // Again once visible: the first resize of a hidden window may not stick.
        cover_monitor();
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
                .inner_size(540.0, 640.0)
                .resizable(false)
                .theme(Some(tauri::Theme::Dark))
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

/// What the status pill shows.
#[derive(Clone, Serialize, Default)]
pub struct PillState {
    /// "working", "done" or "error".
    pub kind: &'static str,
    pub text: String,
    /// What clicking the pill does, if anything.
    pub action: Option<&'static str>,
}

impl PillState {
    pub fn working() -> Self {
        PillState { kind: "working", text: "Reading…".into(), action: None }
    }

    pub fn done() -> Self {
        PillState { kind: "done", text: "Copied to clipboard".into(), action: None }
    }

    pub fn error(error: &ExtractError, provider: Provider) -> Self {
        PillState {
            kind: "error",
            text: error.pill_message(provider),
            action: matches!(error, ExtractError::NoKey).then_some("open_settings"),
        }
    }
}

/// The pill's current state, and a counter that changes every time it is shown.
#[derive(Default)]
pub struct PillShared(Mutex<(PillState, u64)>);

pub fn current_pill(app: &AppHandle) -> PillState {
    app.state::<PillShared>().0.lock().unwrap().0.clone()
}

/// Shows the pill just below-right of `at` (physical pixels), kept on `monitor`.
/// Returns a token for `hide_pill_if_current`.
pub fn show_pill(app: &AppHandle, at: (i32, i32), monitor: &MonitorRect, state: PillState) -> u64 {
    let token = {
        let shared = app.state::<PillShared>();
        let mut shared = shared.0.lock().unwrap();
        shared.0 = state.clone();
        shared.1 += 1;
        shared.1
    };

    let width = (PILL_SIZE.0 * monitor.scale) as i32;
    let height = (PILL_SIZE.1 * monitor.scale) as i32;
    let gap = (PILL_GAP * monitor.scale) as i32;
    let max_x = monitor.x + monitor.width as i32 - width - gap;
    let max_y = monitor.y + monitor.height as i32 - height - gap;
    let x = (at.0 + gap).clamp(monitor.x, max_x.max(monitor.x));
    let y = (at.1 + gap).clamp(monitor.y, max_y.max(monitor.y));

    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        let window = match app.get_webview_window(PILL) {
            Some(window) => window,
            None => {
                let built = WebviewWindowBuilder::new(&app, PILL, WebviewUrl::App("pill.html".into()))
                    .inner_size(PILL_SIZE.0, PILL_SIZE.1)
                    .decorations(false)
                    .transparent(true)
                    .shadow(false)
                    .always_on_top(true)
                    .skip_taskbar(true)
                    .resizable(false)
                    .focused(false)
                    .focusable(false)
                    .visible(false)
                    .build();
                match built {
                    Ok(window) => {
                        #[cfg(target_os = "macos")]
                        make_fullscreen_panel(&window);
                        window
                    }
                    Err(e) => {
                        log::error!("could not create pill: {e}");
                        return;
                    }
                }
            }
        };
        let _ = window.set_position(PhysicalPosition::new(x, y));
        let _ = app.emit_to(PILL, "pill://state", state);
        #[cfg(target_os = "macos")]
        {
            use tauri_nspanel::ManagerExt;
            if let Ok(panel) = app.get_webview_panel(PILL) {
                panel.order_front_regardless(); // visible without taking keyboard focus
            }
        }
        #[cfg(not(target_os = "macos"))]
        let _ = window.show();
    });
    token
}

pub fn hide_pill(app: &AppHandle) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        #[cfg(target_os = "macos")]
        {
            use tauri_nspanel::ManagerExt;
            if let Ok(panel) = app.get_webview_panel(PILL) {
                panel.order_out(None);
            }
        }
        #[cfg(not(target_os = "macos"))]
        if let Some(window) = app.get_webview_window(PILL) {
            let _ = window.hide();
        }
    });
}

/// Hides the pill unless it has been shown again since `token` was issued.
pub fn hide_pill_if_current(app: &AppHandle, token: u64) {
    if app.state::<PillShared>().0.lock().unwrap().1 == token {
        hide_pill(app);
    }
}

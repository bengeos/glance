use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::capture::{self, Frame};
use crate::geometry::{selection_to_crop, Selection};
use crate::windows;

/// The frozen screenshot the user is selecting on, plus its on-screen preview.
struct Captured {
    frame: Frame,
    preview_jpeg: Vec<u8>,
}

#[derive(Default)]
pub struct FlowState {
    captured: Mutex<Option<Captured>>,
    nonce: AtomicU64,
}

impl FlowState {
    /// The current frame's preview, served to the overlay as `glance://…/frame`.
    pub fn preview_jpeg(&self) -> Option<Vec<u8>> {
        self.captured.lock().unwrap().as_ref().map(|c| c.preview_jpeg.clone())
    }
}

#[derive(Clone, Serialize)]
struct ShowPayload {
    nonce: u64,
}

/// Starts a capture. Called by the global hotkey and the tray's Capture item.
pub fn on_hotkey(app: &AppHandle) {
    let app = app.clone();
    // Capturing blocks for a moment; keep it off the main thread.
    std::thread::spawn(move || {
        let Some(monitor) = windows::monitor_under_cursor(&app) else {
            log::error!("no monitor found");
            return;
        };
        let frame = match capture::capture_monitor(&monitor) {
            Ok(frame) => frame,
            Err(e) => {
                log::error!("screen capture failed: {e}");
                return;
            }
        };
        let preview_jpeg = capture::frame_preview_jpeg(&frame);
        let state = app.state::<FlowState>();
        *state.captured.lock().unwrap() = Some(Captured { frame, preview_jpeg });
        let nonce = state.nonce.fetch_add(1, Ordering::Relaxed);
        // The overlay loads the frame, then calls `overlay_ready` to be shown.
        if let Err(e) = app.emit_to(windows::OVERLAY, "overlay://show", ShowPayload { nonce }) {
            log::error!("could not notify overlay: {e}");
        }
    });
}

/// The overlay has the frozen frame on screen-ready; show it.
#[tauri::command]
pub fn overlay_ready(app: AppHandle, state: State<FlowState>) {
    let monitor = state.captured.lock().unwrap().as_ref().map(|c| c.frame.monitor);
    if let Some(monitor) = monitor {
        if let Err(e) = windows::show_overlay(&app, &monitor) {
            log::error!("could not show overlay: {e}");
        }
    }
}

#[tauri::command]
pub fn finish_selection(
    app: AppHandle,
    state: State<FlowState>,
    selection: Selection,
    logical_width: f64,
    logical_height: f64,
) {
    windows::hide_overlay(&app);
    let Some(captured) = state.captured.lock().unwrap().take() else {
        return;
    };
    let image = captured.frame.image;
    let Some(rect) = selection_to_crop(&selection, (logical_width, logical_height), image.dimensions())
    else {
        return; // too small: treated as a cancel
    };
    let png = capture::crop_to_png(&image, &rect);
    log::info!("cropped {}x{} px ({} bytes of PNG)", rect.width, rect.height, png.len());
}

#[tauri::command]
pub fn cancel_capture(app: AppHandle, state: State<FlowState>) {
    windows::hide_overlay(&app);
    state.captured.lock().unwrap().take();
}

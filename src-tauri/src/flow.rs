use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_clipboard_manager::ClipboardExt;

use crate::capture::{self, Frame};
use crate::geometry::{selection_to_crop, Selection};
use crate::permissions;
use crate::providers::{self, ExtractError};
use crate::settings::{AppSettings, KeyStore, Keys, Settings};
use crate::windows::{self, PillState};

#[derive(Default)]
pub struct FlowState {
    /// The frozen screenshot the user is selecting on.
    captured: Mutex<Option<Frame>>,
    nonce: AtomicU64,
    busy: Arc<AtomicBool>,
    /// The running capture's guard, parked here between hotkey and selection.
    guard: Mutex<Option<CaptureGuard>>,
}

/// Held for the whole of one capture; while it exists no other capture can start.
pub struct CaptureGuard(Arc<AtomicBool>);

impl Drop for CaptureGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

impl FlowState {
    /// Claims the single capture slot, or returns `None` if a capture is running.
    pub fn try_begin(&self) -> Option<CaptureGuard> {
        self.busy
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .ok()
            .map(|_| CaptureGuard(self.busy.clone()))
    }

    /// Drops the frame and frees the capture slot.
    fn abandon(&self) {
        self.captured.lock().unwrap().take();
        self.guard.lock().unwrap().take();
    }
}

#[derive(Clone, Serialize)]
struct ShowPayload {
    nonce: u64,
    width: u32,
    height: u32,
}

/// Starts a capture. Called by the global hotkey and the tray's Capture item.
pub fn on_hotkey(app: &AppHandle) {
    let state = app.state::<FlowState>();
    let Some(guard) = state.try_begin() else {
        return; // a capture is already in progress
    };

    let provider = app.state::<AppSettings>().0.lock().unwrap().provider;
    if !matches!(app.state::<Keys>().0.get(provider), Ok(Some(_))) {
        windows::open_settings(app);
        return;
    }
    if !permissions::screen_recording_granted() {
        permissions::prompt(app);
        return;
    }

    *state.guard.lock().unwrap() = Some(guard);
    let app = app.clone();
    // Capturing blocks for a moment; keep it off the main thread.
    std::thread::spawn(move || {
        let started = std::time::Instant::now();
        let state = app.state::<FlowState>();
        let frame = windows::monitor_under_cursor(&app)
            .ok_or_else(|| "no monitor found".to_string())
            .and_then(|monitor| capture::capture_monitor(&monitor));
        let frame = match frame {
            Ok(frame) => frame,
            Err(e) => {
                log::error!("screen capture failed: {e}");
                state.abandon();
                return;
            }
        };
        let (monitor, width, height) = (frame.monitor, frame.image.width(), frame.image.height());
        log::info!("captured {width}x{height} px in {} ms", started.elapsed().as_millis());
        *state.captured.lock().unwrap() = Some(frame);
        let nonce = state.nonce.fetch_add(1, Ordering::Relaxed);

        // Dim the screen at once; the overlay then fetches the frozen frame
        // (`frame_pixels`) and paints it under the dim a moment later.
        if let Err(e) = windows::show_overlay(&app, &monitor) {
            log::error!("could not show overlay: {e}");
            state.abandon();
            return;
        }
        let payload = ShowPayload { nonce, width, height };
        if let Err(e) = app.emit_to(windows::OVERLAY, "overlay://show", payload) {
            log::error!("could not notify overlay: {e}");
        }
    });
}

/// The frozen frame as raw RGBA bytes, for the overlay to paint. Raw bytes
/// skip image encoding, which took about a second for a Retina screen.
#[tauri::command]
pub fn frame_pixels(state: State<FlowState>) -> tauri::ipc::Response {
    let pixels = state
        .captured
        .lock()
        .unwrap()
        .as_ref()
        .map(|frame| frame.image.as_raw().clone())
        .unwrap_or_default();
    tauri::ipc::Response::new(pixels)
}

/// Lets a window write to the log file.
#[tauri::command]
pub fn js_log(window: tauri::Window, error: bool, message: String) {
    if error {
        log::error!("[{}] {message}", window.label());
    } else {
        log::info!("[{}] {message}", window.label());
    }
}

#[tauri::command]
pub fn cancel_capture(app: AppHandle, state: State<FlowState>) {
    windows::hide_overlay(&app);
    state.abandon();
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
    let captured = state.captured.lock().unwrap().take();
    let guard = state.guard.lock().unwrap().take();
    let (Some(captured), Some(guard)) = (captured, guard) else {
        return;
    };
    let Frame { image, monitor } = captured;
    let Some(rect) = selection_to_crop(&selection, (logical_width, logical_height), image.dimensions())
    else {
        return; // too small: treated as a cancel
    };

    // The pill goes just below-right of where the drag ended.
    let css_to_px = image.width() as f64 / logical_width;
    let pill_at = (
        monitor.x + (selection.x1 * css_to_px) as i32,
        monitor.y + (selection.y1 * css_to_px) as i32,
    );

    tauri::async_runtime::spawn(async move {
        let _guard = guard; // released when the result has been shown
        windows::show_pill(&app, pill_at, &monitor, PillState::working());

        let png = capture::crop_to_png(&image, &rect);
        drop(image); // the screenshot is no longer needed

        let settings = app.state::<AppSettings>().0.lock().unwrap().clone();
        let clipboard =
            |text: &str| app.clipboard().write_text(text.to_string()).map_err(|e| e.to_string());
        let result =
            run_extraction(png, &settings, app.state::<Keys>().0.as_ref(), None, &clipboard).await;

        let (pill, visible_for) = match result {
            Ok(()) => (PillState::done(), Duration::from_secs(2)),
            Err(e) => {
                if let ExtractError::Other(detail) = &e {
                    log::error!("capture failed: {detail}");
                }
                (PillState::error(&e, settings.provider), Duration::from_secs(4))
            }
        };
        let shown = windows::show_pill(&app, pill_at, &monitor, pill);
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(visible_for).await;
            windows::hide_pill_if_current(&app, shown);
        });
    });
}

/// Sends `png` to the selected provider and puts the text on the clipboard.
/// The clipboard is written only on success. `base_url: None` means the
/// provider's real endpoint.
pub async fn run_extraction(
    png: Vec<u8>,
    settings: &Settings,
    keys: &dyn KeyStore,
    base_url: Option<&str>,
    clipboard: &(dyn Fn(&str) -> Result<(), String> + Sync),
) -> Result<(), ExtractError> {
    let provider = settings.provider;
    let key = keys.get(provider).map_err(ExtractError::Other)?.ok_or(ExtractError::NoKey)?;
    let model = settings.model_for(provider);
    let request = providers::Request {
        png: &png,
        model: &model,
        key: &key,
        base_url: base_url.unwrap_or(provider.base_url()),
    };
    let text = providers::extract_text(provider, request).await?;
    clipboard(&text).map_err(ExtractError::Other)
}

/// The pill page asks for its state when it first loads.
#[tauri::command]
pub fn pill_state(app: AppHandle) -> PillState {
    windows::current_pill(&app)
}

#[tauri::command]
pub fn pill_clicked(app: AppHandle) {
    if windows::current_pill(&app).action == Some("open_settings") {
        windows::hide_pill(&app);
        windows::open_settings(&app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::{ExtractError, Provider};
    use crate::settings::{KeyStore, MemoryKeyStore, Settings};
    use serde_json::{json, Value};
    use std::sync::Mutex;
    use wiremock::matchers::method;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    async fn anthropic(status: u16, text: &str) -> MockServer {
        let server = MockServer::start().await;
        let body = json!({ "stop_reason": "end_turn", "content": [{ "type": "text", "text": text }] });
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(status).set_body_json(body))
            .mount(&server)
            .await;
        server
    }

    fn keys_with_key() -> MemoryKeyStore {
        let keys = MemoryKeyStore::default();
        keys.set(Provider::Anthropic, "k").unwrap();
        keys
    }

    /// Runs the pipeline against `server`, returning its result and every clipboard write.
    async fn run(
        server: &MockServer,
        settings: &Settings,
        keys: &MemoryKeyStore,
    ) -> (Result<(), ExtractError>, Vec<String>) {
        let written = Mutex::new(Vec::new());
        let clipboard = |text: &str| {
            written.lock().unwrap().push(text.to_string());
            Ok(())
        };
        let uri = server.uri();
        let result = run_extraction(b"png".to_vec(), settings, keys, Some(&uri), &clipboard).await;
        (result, written.into_inner().unwrap())
    }

    #[tokio::test]
    async fn success_writes_text_to_clipboard() {
        let server = anthropic(200, " Hello \n").await;
        let (result, written) = run(&server, &Settings::default(), &keys_with_key()).await;
        assert_eq!(result, Ok(()));
        assert_eq!(written, ["Hello"]);
    }

    #[tokio::test]
    async fn no_key_is_nokey_and_makes_no_request() {
        let server = anthropic(200, "Hello").await;
        let (result, written) = run(&server, &Settings::default(), &MemoryKeyStore::default()).await;
        assert_eq!(result, Err(ExtractError::NoKey));
        assert!(server.received_requests().await.unwrap().is_empty());
        assert!(written.is_empty());
    }

    #[tokio::test]
    async fn provider_error_leaves_clipboard_untouched() {
        let server = anthropic(401, "").await;
        let (result, written) = run(&server, &Settings::default(), &keys_with_key()).await;
        assert_eq!(result, Err(ExtractError::KeyRejected));
        assert!(written.is_empty());
    }

    #[tokio::test]
    async fn empty_answer_leaves_clipboard_untouched() {
        let server = anthropic(200, "   ").await;
        let (result, written) = run(&server, &Settings::default(), &keys_with_key()).await;
        assert_eq!(result, Err(ExtractError::Unreadable));
        assert!(written.is_empty());
    }

    #[tokio::test]
    async fn uses_selected_provider_and_model() {
        let server = anthropic(200, "Hello").await;
        let mut settings = Settings::default();
        settings.models.insert("anthropic".into(), "claude-haiku-5-5".into());
        run(&server, &settings, &keys_with_key()).await.0.unwrap();
        let body: Value = server.received_requests().await.unwrap()[0].body_json().unwrap();
        assert_eq!(body["model"], "claude-haiku-5-5");
    }

    #[test]
    fn second_begin_is_refused_until_guard_drops() {
        let state = FlowState::default();
        let guard = state.try_begin();
        assert!(guard.is_some());
        assert!(state.try_begin().is_none());
        drop(guard);
        assert!(state.try_begin().is_some());
    }
}

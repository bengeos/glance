mod capture;
mod flow;
mod geometry;
mod hotkey;
mod providers;
mod tray;
mod windows;

use tauri::Manager;

pub const DEFAULT_HOTKEY: &str = "CommandOrControl+Shift+2";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder =
        tauri::Builder::default()
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .build(),
        )
        .plugin(tauri_plugin_global_shortcut::Builder::new().build());
    #[cfg(target_os = "macos")]
    {
        builder = builder.plugin(tauri_nspanel::init());
    }
    builder
        .manage(flow::FlowState::default())
        .register_uri_scheme_protocol("glance", |ctx, _request| {
            let preview = ctx.app_handle().state::<flow::FlowState>().preview_jpeg();
            let response = tauri::http::Response::builder().header("Cache-Control", "no-store");
            match preview {
                Some(jpeg) => response.header("Content-Type", "image/jpeg").body(jpeg),
                None => response.status(404).body(Vec::new()),
            }
            .expect("static response parts are valid")
        })
        .invoke_handler(tauri::generate_handler![
            flow::overlay_ready,
            flow::finish_selection,
            flow::cancel_capture
        ])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            let handle = app.handle();
            tray::build(handle)?;
            windows::create_overlay(handle)?;
            if let Err(e) = hotkey::register(handle, DEFAULT_HOTKEY) {
                log::error!("could not register hotkey: {e}");
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Glance")
        .run(|_app, event| {
            // Glance lives in the tray: closing the last window must not quit it.
            if let tauri::RunEvent::ExitRequested { api, code, .. } = event {
                if code.is_none() {
                    api.prevent_exit();
                }
            }
        });
}

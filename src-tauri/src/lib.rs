mod capture;
mod flow;
mod geometry;
mod hotkey;
mod permissions;
mod providers;
mod settings;
mod tray;
mod windows;

use tauri::Manager;

pub const DEFAULT_HOTKEY: &str = "CommandOrControl+Shift+2";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default();
    // Must be the first plugin. A second launch hands its arguments to the
    // running Glance and exits; `--capture` is how the desktop's own shortcut
    // starts a capture where apps cannot grab keys (GNOME on Wayland).
    #[cfg(target_os = "linux")]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if args.iter().any(|a| a == hotkey::CAPTURE_FLAG) {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || flow::on_hotkey(&handle));
            }
        }));
    }
    builder = builder
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .build(),
        )
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build());
    #[cfg(target_os = "macos")]
    {
        builder = builder.plugin(tauri_nspanel::init());
    }
    builder
        .manage(flow::FlowState::default())
        .manage(windows::PillShared::default())
        .invoke_handler(tauri::generate_handler![
            flow::frame_pixels,
            flow::js_log,
            flow::finish_selection,
            flow::cancel_capture,
            flow::pill_state,
            flow::pill_clicked,
            settings::get_settings,
            settings::save_settings,
            settings::save_key,
            settings::pause_hotkey,
            settings::resume_hotkey,
            settings::test_key
        ])
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            let handle = app.handle();
            tray::build(handle)?;
            windows::create_overlay(handle)?;

            let saved = settings::load(handle);
            // A taken shortcut must not stop the app: the tray still works and
            // Settings explains why.
            let hotkey_error = hotkey::register(handle, &saved.hotkey).err();
            if let Some(e) = &hotkey_error {
                log::error!("could not register hotkey {}: {e}", saved.hotkey);
            }
            app.manage(settings::HotkeyStatus(std::sync::Mutex::new(hotkey_error)));
            app.manage(settings::AppSettings(std::sync::Mutex::new(saved)));
            app.manage(settings::Keys(Box::new(settings::OsKeyStore)));

            // First run: nothing works without a key, so start on Settings.
            let provider = app.state::<settings::AppSettings>().0.lock().unwrap().provider;
            if !matches!(app.state::<settings::Keys>().0.get(provider), Ok(Some(_))) {
                windows::open_settings(handle);
            }
            // Started by the capture shortcut while not running.
            if std::env::args().any(|a| a == hotkey::CAPTURE_FLAG) {
                flow::on_hotkey(handle);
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

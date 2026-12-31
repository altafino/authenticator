//! Tauri shell for altafino/authenticator. All logic lives in `authenticator-core`.

mod clipboard;
mod commands;
mod layout;
mod qr;
mod settings;
mod state;
mod update;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Must be the first plugin. One instance per user: two copies would each hold their
        // own settings snapshot and overwrite each other's pins/order (eng decision E9).
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.webview_windows().values().next() {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let config_dir = app.path().app_config_dir()?;
            app.manage(state::AppState::new(&config_dir));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            clipboard::copy_text,
            commands::app_info,
            commands::choose_db,
            commands::save_settings,
            commands::unlock,
            commands::lock,
            commands::set_password,
            commands::remove_password,
            commands::accounts,
            commands::set_pinned,
            commands::set_order,
            commands::reset_order,
            commands::set_provider_image,
            commands::set_account_icon,
            commands::account_icon,
            commands::codes,
            commands::hotp_advance,
            commands::add_account,
            commands::update_account,
            commands::delete_account,
            commands::account_secret,
            commands::providers,
            commands::save_provider,
            commands::delete_provider,
            commands::parse_uri,
            commands::scan_image_file,
            commands::scan_image_bytes,
            commands::scan_rgba,
            commands::scan_frame,
            commands::scan_screenshot,
            commands::restore_formats,
            commands::import_file,
            commands::import_text,
            commands::adopt_flatpak,
            commands::export_file,
            commands::provider_icon,
            update::about_info,
            update::check_update,
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|_app, event| {
            if let tauri::RunEvent::Exit = event {
                clipboard::hand_over();
            }
        });
}

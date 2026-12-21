mod commands;
mod compress;
mod db;
mod error;
mod state;

use state::AppState;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager,
};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))?;
            let state = AppState::new(&data_dir)?;
            app.manage(state);

            let show_i = MenuItem::with_id(app, "show", "显示窗口", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &quit_i])?;

            let _tray = TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .menu(&menu)
                .tooltip("Snow 售后客服工作台")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(win) = app.get_webview_window("main") {
                            let _ = win.show();
                            let _ = win.set_focus();
                        }
                    }
                })
                .build(app)?;

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::login,
            commands::logout,
            commands::check_session,
            commands::change_password,
            commands::get_settings,
            commands::set_agent,
            commands::set_always_on_top_pref,
            commands::app_version,
            commands::list_records,
            commands::get_record,
            commands::save_record,
            commands::delete_record,
            commands::delete_records,
            commands::export_records_csv,
            commands::list_kb,
            commands::get_kb,
            commands::save_kb,
            commands::delete_kb,
            commands::delete_kb_many,
            commands::seed_kb,
            commands::list_phrases,
            commands::save_phrase,
            commands::delete_phrase,
            commands::delete_phrases,
            commands::seed_phrases,
            commands::list_blobs,
            commands::upload_blobs,
            commands::import_local_paths,
            commands::import_local_folder,
            commands::delete_blobs,
            commands::rename_blob,
            commands::cleanup_blobs,
            commands::blob_path,
            commands::read_blob_base64,
            commands::export_blob,
            commands::materialize_blob,
            commands::open_blob,
            commands::reveal_blob,
            commands::export_pack,
            commands::preview_pack,
            commands::import_pack,
            commands::enable_work_mode,
            commands::disable_work_mode,
            commands::dock_to_side,
            commands::collapse_dock,
            commands::expand_dock,
            commands::snap_if_near_edge,
            commands::set_window_always_on_top,
            commands::hide_to_tray,
            commands::show_from_tray,
            commands::check_for_update,
            commands::install_update,
            commands::relaunch_app,
        ])
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

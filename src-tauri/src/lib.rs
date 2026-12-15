mod commands;
mod state;

use state::AppState;
use tracing_subscriber::EnvFilter;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .try_init();

    let app_state = AppState::init().expect("Failed to initialize DriveShift SQLite state");

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(app_state)
        .invoke_handler(tauri::generate_handler![
            commands::get_app_info,
            commands::get_drives,
            commands::inspect_drop_fast,
            commands::re_evaluate_item,
            commands::check_locks,
            commands::close_locking_apps,
            commands::enqueue_jobs,
            commands::list_jobs,
            commands::remove_job,
            commands::start_queue,
            commands::pause_job,
            commands::resume_job,
            commands::cancel_job,
            commands::get_interrupted_jobs,
            commands::recover_interrupted_job,
            commands::purge_safety_backup,
            commands::list_relocated,
            commands::relink_relocated_item,
            commands::restore_item,
            commands::scan_drive,
            commands::cancel_scan,
            commands::get_settings,
            commands::update_settings,
            commands::open_path_in_explorer,
        ])
        .run(tauri::generate_context!())
        .expect("error while running DriveShift application");
}

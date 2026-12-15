mod commands;
mod state;

use state::AppState;
use tracing_subscriber::EnvFilter;

fn parse_cli_shift_paths() -> Vec<String> {
    let mut args = std::env::args().skip(1);
    let mut paths = Vec::new();
    while let Some(arg) = args.next() {
        if arg == "--shift" {
            if let Some(target) = args.next() {
                if !target.trim().is_empty() {
                    paths.push(target);
                }
            }
        }
    }
    paths
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .try_init();

    let initial_shift_paths = parse_cli_shift_paths();
    let app_state = AppState::init(initial_shift_paths)
        .expect("Failed to initialize DriveShift SQLite state");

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
            commands::discover_presets,
            commands::scan_duplicates,
            commands::resolve_duplicates,
            commands::inspect_portable_vault,
            commands::reattach_portable_vault,
            commands::export_portable_vault_manifest,
            commands::capture_storage_snapshot,
            commands::get_growth_diff,
            commands::get_context_menu_status,
            commands::set_context_menu_enabled,
            commands::take_pending_shift_paths,
        ])
        .run(tauri::generate_context!())
        .expect("error while running DriveShift application");
}

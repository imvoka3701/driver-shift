mod commands;
mod state;

use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use drive_core::autopilot::{
    evaluate_autopilot_rules, is_rule_cooldown_elapsed, mark_rule_notified,
    NOTIFICATION_COOLDOWN_SECS,
};
use drive_core::security::harden_process_startup;
use drive_core::win_api::drives::resolve_default_vault_root;
use drive_core::win_api::notify::{show_fatal_error_dialog, show_windows_notification};
use drive_core::win_api::single_instance::{
    acquire_single_instance, sanitize_ipc_shift_paths, InstanceAcquisition,
};
use state::AppState;
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};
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

fn has_minimized_cli_flag() -> bool {
    std::env::args().skip(1).any(|a| a.eq_ignore_ascii_case("--minimized"))
}

fn reveal_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    harden_process_startup();
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .try_init();

    let initial_shift_paths = sanitize_ipc_shift_paths(parse_cli_shift_paths());

    // Enforce Single-Instance per Windows user session: if DriveShift is already open,
    // forward any `--shift` paths to the live window over Win32 Named Pipe and exit cleanly.
    let single_instance_guard = match acquire_single_instance(&initial_shift_paths) {
        Ok(InstanceAcquisition::ForwardedToExisting) => return,
        Ok(InstanceAcquisition::Primary(guard)) => Some(guard),
        Err(err) => {
            tracing::warn!("Single-instance guard unavailable (continuing normally): {err}");
            None
        }
    };

    let app_state = match AppState::init(initial_shift_paths) {
        Ok(state) => state,
        Err(err) => {
            tracing::error!("Failed to initialize DriveShift SQLite state: {err}");
            show_fatal_error_dialog(
                "DriveShift — Lỗi khởi động cơ sở dữ liệu",
                &format!(
                    "Không thể mở cơ sở dữ liệu trạng thái của DriveShift:\n\n{err}\n\nVui lòng kiểm tra xem tiến trình khác có đang giữ tệp state.db không rồi thử mở lại."
                ),
            );
            return;
        }
    };
    let ipc_shutdown = Arc::new(AtomicBool::new(false));
    let bg_db = app_state.db.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(app_state)
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<AppState>();
                let minimize_to_tray = state
                    .db
                    .get_setting("minimize_to_tray")
                    .ok()
                    .flatten()
                    .map(|v| v == "true")
                    .unwrap_or(false);
                if minimize_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .setup(move |app| {
            // 0. Start silently in Windows System Tray when launched with `--minimized` (HKCU Run)
            if has_minimized_cli_flag() {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.hide();
                }
            }

            // 1. Single-Instance Named Pipe listener
            if let Some(guard) = single_instance_guard {
                let handle = app.handle().clone();
                let shutdown_flag = ipc_shutdown.clone();
                guard.start_listener(shutdown_flag, move |paths| {
                    reveal_main_window(&handle);
                    if !paths.is_empty() {
                        let _ = handle.emit("app:shift_paths", paths);
                    }
                });
            }

            // 2. System Tray Guardian (always available; close-to-tray controlled by setting)
            let show_item =
                MenuItemBuilder::with_id("tray_show", "Open DriveShift v5.0").build(app)?;
            let quick_plan = MenuItemBuilder::with_id(
                "tray_quick_plan",
                "Autopilot: Solve +25 GB Plan",
            )
            .build(app)?;
            let eval_rules = MenuItemBuilder::with_id(
                "tray_eval_rules",
                "Guardian: Evaluate Rules Now",
            )
            .build(app)?;
            let quit_item = MenuItemBuilder::with_id("tray_quit", "Quit DriveShift").build(app)?;

            let tray_menu = MenuBuilder::new(app)
                .items(&[&show_item, &quick_plan, &eval_rules, &quit_item])
                .build()?;

            let mut tray_builder = TrayIconBuilder::with_id("driveshift-guardian")
                .tooltip("DriveShift v5.0 — Storage & System Optimization")
                .menu(&tray_menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app_handle, event| match event.id().as_ref() {
                    "tray_show" => reveal_main_window(app_handle),
                    "tray_quick_plan" => {
                        reveal_main_window(app_handle);
                        let _ = app_handle.emit("tray:quick_plan", 25u64);
                    }
                    "tray_eval_rules" => {
                        reveal_main_window(app_handle);
                        let _ = app_handle.emit("tray:open_guardian", ());
                    }
                    "tray_quit" => {
                        app_handle.exit(0);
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
                        reveal_main_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _ = tray_builder.build(app);

            // 3. Lightweight Offline Background Guardian Thread (100% read-only, zero CPU idle)
            let bg_handle = app.handle().clone();
            std::thread::spawn(move || {
                // Initial delayed pass so startup UI renders instantaneously
                std::thread::sleep(Duration::from_secs(12));
                let cancel = Arc::new(AtomicBool::new(false));
                loop {
                    let target = bg_db
                        .get_setting("default_target_root")
                        .ok()
                        .flatten()
                        .filter(|s| !s.trim().is_empty())
                        .or_else(resolve_default_vault_root)
                        .unwrap_or_default();
                    if let Ok(report) = evaluate_autopilot_rules(&bg_db, &target, &cancel) {
                        // Deliver native Windows notifications at most once per 6 hours per rule
                        for alert in &report.alerts {
                            if alert.notify_recommended {
                                let is_warn = alert.severity == "CRITICAL" || alert.severity == "WARNING";
                                show_windows_notification(&alert.title_vi, &alert.detail_vi, is_warn);
                                let _ = mark_rule_notified(&bg_db, &alert.rule_id);
                            }
                        }
                        if !report.volume_relink_candidates.is_empty()
                            && is_rule_cooldown_elapsed(
                                &bg_db,
                                "usb-volume-relink",
                                NOTIFICATION_COOLDOWN_SECS,
                            )
                        {
                            let body = format!(
                                "Phát hiện {} liên kết trên ổ di động đổi ký tự — mở DriveShift để tự nối lại 1 chạm.",
                                report.volume_relink_candidates.len()
                            );
                            show_windows_notification(
                                "DriveShift: Phát hiện ổ rời đổi ký tự",
                                &body,
                                true,
                            );
                            let _ = mark_rule_notified(&bg_db, "usb-volume-relink");
                        }
                        let _ = bg_handle.emit("guardian:report", report);
                    }
                    std::thread::sleep(Duration::from_secs(600));
                }
            });

            Ok(())
        })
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
            commands::get_context_menu_details,
            commands::set_context_menu_enabled,
            commands::take_pending_shift_paths,
            commands::discover_safe_caches,
            commands::clean_safe_caches,
            // DriveShift v3.0 / v4.0 Phase 0 Autopilot & Guardian Commands
            commands::parse_intent,
            commands::solve_storage_goal,
            commands::execute_autopilot_plan,
            commands::pause_autopilot_plan,
            commands::resume_autopilot_plan,
            commands::cancel_autopilot_plan,
            commands::rollback_plan_session,
            commands::list_plan_sessions,
            commands::list_autopilot_rules,
            commands::update_autopilot_rule,
            commands::evaluate_autopilot_rules,
            commands::scan_volume_relink,
            commands::apply_volume_relink,
            commands::discover_relocated_exe,
            commands::run_crash_watchdog,
            // DriveShift v4.0 Phase 1: Deep Disk X-Ray, Hidden Files & NTFS ADS
            commands::scan_disk_xray,
            commands::cancel_xray_scan,
            commands::recycle_xray_items,
            // DriveShift v4.0 Phase 2: Perceptual Photo & Visual Media Deduplicator
            commands::scan_similar_photos,
            commands::cancel_photo_scan,
            commands::resolve_photo_duplicates,
            // DriveShift v4.0 Phase 3: Orphaned App Leftovers & NTFS WOF LZX Compactor
            commands::discover_orphaned_leftovers,
            commands::cancel_leftover_scan,
            commands::recycle_leftover_folders,
            commands::inspect_compression_candidate,
            commands::compress_folder_in_place,
            commands::decompress_folder_in_place,
            commands::cancel_compactor,
            // DriveShift v4.0 Phase 4: Game-Aware Native Relocator, Startup & DPAPI Audit
            commands::discover_installed_games,
            commands::cancel_game_operation,
            commands::relocate_game_native,
            commands::get_windows_startup_details,
            commands::set_windows_startup_enabled,
            commands::verify_vault_db_integrity,
            // DriveShift v5.0 Phase 5.1: Multi-Drive Diagnosis, Dev Artifacts, Recycle Bin,
            // File Unlocker, Startup Optimizer & Multi-Browser Cleaner
            commands::diagnose_all_drives_fast,
            commands::cancel_space_audit,
            commands::scan_dev_build_artifacts,
            commands::cancel_dev_artifact_scan,
            commands::purge_dev_artifacts_fast,
            commands::query_recycle_bins_all_drives,
            commands::empty_recycle_bin_drive,
            commands::inspect_file_locks_deep,
            commands::execute_file_unlock,
            commands::list_startup_entries,
            commands::set_startup_entry_enabled,
            commands::restore_startup_defaults,
            commands::scan_browser_profiles,
            commands::cancel_browser_scan,
            commands::execute_browser_clean,
            commands::audit_browser_extensions_and_homepage,
            // DriveShift v5.0 Phase 5.2: Focus/Game Boost, Auto Shutdown,
            // Context Menu Manager, Surgical Repair & Win 11 Safe Tweaks
            commands::preview_boost_profile,
            commands::apply_boost_profile,
            commands::restore_boost_session,
            commands::schedule_auto_shutdown,
            commands::cancel_auto_shutdown,
            commands::get_auto_shutdown_status,
            commands::list_shell_context_menu_entries,
            commands::set_shell_context_menu_enabled,
            commands::scan_surgical_repairs,
            commands::apply_surgical_repairs,
            commands::list_registry_undo_snapshots,
            commands::restore_registry_snapshot,
            commands::read_safe_system_tweaks,
            commands::apply_safe_system_tweak,
            commands::open_windows_default_apps,
            // DriveShift v5.0 Phase 5.3: Clean App Uninstaller, Install Monitor & winget Updater
            commands::list_installed_apps,
            commands::run_monitored_uninstall,
            commands::recycle_uninstall_leftovers,
            commands::launch_monitored_installer,
            commands::list_install_manifests,
            commands::delete_install_manifest,
            commands::check_winget_updates,
            commands::cancel_winget_operation,
            commands::run_winget_upgrades,
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|err| {
            tracing::error!("Fatal Tauri runtime error: {err}");
            show_fatal_error_dialog(
                "DriveShift — Lỗi chạy ứng dụng",
                &format!("DriveShift gặp lỗi khởi tạo giao diện:\n\n{err}"),
            );
        });
}

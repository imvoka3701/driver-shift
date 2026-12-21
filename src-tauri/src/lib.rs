pub mod antiads;
mod commands;
mod state;

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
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
use tauri::menu::{MenuBuilder, MenuItem, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};
use tracing_subscriber::EnvFilter;

/// Live System Tray menu handles synchronized with `AntiAdsStatus` (P3.3).
pub struct AntiAdsTrayState {
    handles: Mutex<Option<AntiAdsTrayHandles>>,
}

struct AntiAdsTrayHandles {
    status_item: MenuItem<tauri::Wry>,
    toggle_item: MenuItem<tauri::Wry>,
}

/// Formats short truthful tray status label + toggle action text from live `AntiAdsStatus`.
pub fn format_antiads_tray_labels(status: &antiads::AntiAdsStatus) -> (String, String, String) {
    use antiads::AntiAdsLayerState as L;
    let ext_on = status.layer_c == L::On && status.layer_d == L::On;
    let proxy_on = status.proxy_state == L::On && status.proxy_system_applied;
    let short_state = match status.master {
        L::On => {
            if ext_on {
                "ON (4 lớp)"
            } else if proxy_on && status.youtube_mitm_active {
                "ON (Web + YouTube)"
            } else if proxy_on {
                "ON (Web Proxy)"
            } else {
                "ON (Lớp A+B)"
            }
        }
        L::Starting => "STARTING...",
        L::Degraded => {
            if ext_on {
                "DEGRADED (Extension ON)"
            } else {
                "DEGRADED"
            }
        }
        L::BlockedUac => "BLOCKED (UAC)",
        L::Overridden => "OVERRIDDEN",
        L::Error => "ERROR",
        L::NotInstalled => "NOT_INSTALLED",
        L::Off => {
            if ext_on {
                "OFF (Extension ON)"
            } else {
                "OFF"
            }
        }
    };
    let status_label = format!("Anti-Ads: {short_state}");
    let toggle_label = match status.master {
        L::On | L::Starting | L::Degraded | L::Overridden => "Tắt Anti-Ads".to_string(),
        L::Off | L::BlockedUac | L::NotInstalled | L::Error => "Bật Anti-Ads".to_string(),
    };
    let tooltip = format!(
        "DriveShift v{} — Anti-Ads: {short_state}",
        env!("CARGO_PKG_VERSION")
    );
    (status_label, toggle_label, tooltip)
}

/// Pushes the latest live `AntiAdsStatus` into the Windows System Tray menu & tooltip (P3.3).
pub fn sync_antiads_tray(app: &AppHandle, status: &antiads::AntiAdsStatus) {
    let (status_label, toggle_label, tooltip) = format_antiads_tray_labels(status);
    if let Some(tray_state) = app.try_state::<AntiAdsTrayState>() {
        if let Ok(guard) = tray_state.handles.lock() {
            if let Some(h) = guard.as_ref() {
                let _ = h.status_item.set_text(&status_label);
                let _ = h.toggle_item.set_text(&toggle_label);
            }
        }
    }
    if let Some(tray) = app.tray_by_id("driveshift-guardian") {
        let _ = tray.set_tooltip(Some(&tooltip));
    }
}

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

/// P0.6 Lỗ 1 (2.1): Explicit `--bench-list-path <dir>` opt-in flag.
/// Without this flag, Anti-Ads NEVER reads lists from `%TEMP%`.
fn parse_cli_bench_list_path() -> Option<std::path::PathBuf> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--bench-list-path" {
            if let Some(dir) = args.next() {
                let trimmed = dir.trim();
                if !trimmed.is_empty() {
                    return Some(std::path::PathBuf::from(trimmed));
                }
            }
        } else if let Some(rest) = arg.strip_prefix("--bench-list-path=") {
            let trimmed = rest.trim();
            if !trimmed.is_empty() {
                return Some(std::path::PathBuf::from(trimmed));
            }
        }
    }
    None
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
    // Phase G (G3): Early elevated helper dispatch (`--antiads-dns-apply`) BEFORE single-instance
    // mutex, SQLite state open, or Tauri WebView creation.
    if let Some(exit_code) = antiads::maybe_handle_cli_mode() {
        std::process::exit(exit_code);
    }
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

    let bench_list_dir = parse_cli_bench_list_path();
    let app_state = match AppState::init(initial_shift_paths, bench_list_dir) {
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
                if window.label() == "main" {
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
                    } else if let Some(pill) = window.app_handle().get_webview_window("floating-pill") {
                        let _ = pill.destroy();
                    }
                } else if window.label() == "floating-pill" {
                    let _ = window.app_handle().emit("pill:visibility", false);
                }
            }
        })
        .setup(move |app| {
            // Phase G (G4 / D2c): Emit startup WAL recovery result (already executed in AppState::init).
            if let Some(recovery_info) = app.state::<AppState>().antiads.startup_recovery_snapshot() {
                let _ = app.handle().emit("antiads://recovered", &recovery_info);
            }
            // Phase G & P1: Start authenticated loopback IPC bridge inside live driveshift-app.exe.
            antiads::ipc_bridge::start_ipc_bridge(app.handle().clone());

            // Phase 2 (1a): Auto-register HKCU Native Messaging Host on GUI launch (zero admin,
            // idempotent, preserves extra Store IDs) so MSI users never need any CLI step.
            tauri::async_runtime::spawn_blocking(|| {
                match antiads::nm_host::ensure_native_messaging_registered_for_current_exe() {
                    Ok(true) => tracing::info!("antiads: auto-registered HKCU native messaging host"),
                    Ok(false) => {}
                    Err(e) => tracing::warn!("antiads: auto-register native messaging skipped: {e}"),
                }
            });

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

            // 2. System Tray Guardian + Live Anti-Ads Status/Toggle (P3.3)
            let show_item = MenuItemBuilder::with_id(
                "tray_show",
                format!("Open DriveShift v{}", env!("CARGO_PKG_VERSION")),
            )
            .build(app)?;
            let antiads_status_item =
                MenuItemBuilder::with_id("tray_antiads_status", "Anti-Ads: OFF")
                    .enabled(false)
                    .build(app)?;
            let antiads_toggle_item =
                MenuItemBuilder::with_id("tray_antiads_toggle", "Bật Anti-Ads").build(app)?;
            let antiads_open_item =
                MenuItemBuilder::with_id("tray_open_antiads", "Mở Anti-Ads").build(app)?;
            let quick_plan = MenuItemBuilder::with_id(
                "tray_quick_plan",
                "Autopilot: Solve +25 GB Plan",
            )
            .build(app)?;
            let floating_pill_item = MenuItemBuilder::with_id(
                "tray_floating_pill",
                "Floating Monitor Pill (CPU / RAM)",
            )
            .build(app)?;
            let eval_rules = MenuItemBuilder::with_id(
                "tray_eval_rules",
                "Guardian: Evaluate Rules Now",
            )
            .build(app)?;
            let quit_item = MenuItemBuilder::with_id("tray_quit", "Quit DriveShift").build(app)?;

            let tray_menu = MenuBuilder::new(app)
                .item(&show_item)
                .separator()
                .item(&antiads_status_item)
                .item(&antiads_toggle_item)
                .item(&antiads_open_item)
                .separator()
                .item(&quick_plan)
                .item(&floating_pill_item)
                .item(&eval_rules)
                .separator()
                .item(&quit_item)
                .build()?;

            app.manage(AntiAdsTrayState {
                handles: Mutex::new(Some(AntiAdsTrayHandles {
                    status_item: antiads_status_item,
                    toggle_item: antiads_toggle_item,
                })),
            });

            let mut tray_builder = TrayIconBuilder::with_id("driveshift-guardian")
                .tooltip(format!(
                    "DriveShift v{} — Anti-Ads: OFF",
                    env!("CARGO_PKG_VERSION")
                ))
                .menu(&tray_menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app_handle, event| match event.id().as_ref() {
                    "tray_show" => reveal_main_window(app_handle),
                    "tray_open_antiads" => {
                        reveal_main_window(app_handle);
                        let _ = app_handle.emit("tray:open_antiads", ());
                    }
                    "tray_antiads_toggle" => {
                        let handle = app_handle.clone();
                        tauri::async_runtime::spawn(async move {
                            let state = handle.state::<AppState>();
                            let cur = state.antiads.status().await;
                            let is_active = matches!(
                                cur.master,
                                antiads::AntiAdsLayerState::On
                                    | antiads::AntiAdsLayerState::Starting
                                    | antiads::AntiAdsLayerState::Degraded
                                    | antiads::AntiAdsLayerState::Overridden
                            );
                            if is_active {
                                let _ = state
                                    .antiads
                                    .disable(
                                        antiads::AntiAdsDisableOptions {
                                            allow_uac: Some(false),
                                        },
                                        Some(&handle),
                                    )
                                    .await;
                            } else {
                                let _ = state
                                    .antiads
                                    .enable(
                                        antiads::AntiAdsEnableOptions {
                                            enable_layer_a: Some(true),
                                            enable_layer_b: Some(false),
                                            apply_system_dns: Some(false),
                                            allow_uac: Some(false),
                                            enable_local_proxy: Some(true),
                                            apply_system_proxy: Some(true),
                                            enable_youtube_mitm: Some(true),
                                            install_youtube_ca: Some(true),
                                            ..Default::default()
                                        },
                                        Some(&handle),
                                    )
                                    .await;
                            }
                        });
                    }
                    "tray_quick_plan" => {
                        reveal_main_window(app_handle);
                        let _ = app_handle.emit("tray:quick_plan", 25u64);
                    }
                    "tray_floating_pill" => {
                        let currently_open =
                            app_handle.get_webview_window("floating-pill").is_some();
                        let _ = commands::set_floating_pill_visibility_internal(
                            app_handle,
                            !currently_open,
                        );
                    }
                    "tray_eval_rules" => {
                        reveal_main_window(app_handle);
                        let _ = app_handle.emit("tray:open_guardian", ());
                    }
                    "tray_quit" => {
                        if let Some(pill) = app_handle.get_webview_window("floating-pill") {
                            let _ = pill.destroy();
                        }
                        let _ = drive_core::deep_freeze::thaw_all_frozen_apps();
                        let _ = drive_core::net_boost::disable_game_net_boost();
                        app_handle.state::<AppState>().antiads.emergency_restore_proxy_sync();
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

            // Sync initial truthful Anti-Ads status (e.g., DEGRADED if unrecovered WAL needed UAC) into Tray.
            let tray_init_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let st = tray_init_handle.state::<AppState>().antiads.status().await;
                sync_antiads_tray(&tray_init_handle, &st);
            });

            // Quiet 24-hour background filter list freshness check (runs 25s after boot, fail-open if offline).
            let list_bg_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_secs(25)).await;
                let st = list_bg_handle.state::<AppState>();
                let needs_refresh = match st.antiads.get_lists_meta().await {
                    None => true,
                    Some(meta) => drive_core::antiads::list_updater::is_lists_meta_stale(&meta, 24),
                };
                if needs_refresh {
                    let _ = st.antiads.update_lists_now(Some(&list_bg_handle)).await;
                }
            });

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
        .invoke_handler(move |invoke: tauri::ipc::Invoke<tauri::Wry>| {
            let Some(invoke) = antiads::maybe_reject_network_dns_ipc(invoke) else {
                return true;
            };
            let handler: fn(tauri::ipc::Invoke<tauri::Wry>) -> bool = tauri::generate_handler![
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
            // DriveShift v5.0 Phase 5.4: Safe Vault, File Shredder, DNS Guard,
            // Smart Drive Optimize, Hardware/Driver Health & Live System Monitor
            commands::get_safe_vault_status,
            commands::assess_vault_password_strength,
            commands::init_safe_vault_password,
            commands::reset_vault_password_with_recovery,
            commands::quick_lock_folder,
            commands::quick_unlock_folder,
            commands::encrypt_file_to_vault,
            commands::cancel_vault_operation,
            commands::decrypt_file_from_vault,
            commands::delete_vault_entry_record,
            commands::inspect_shred_targets,
            commands::shred_files_secure,
            commands::cancel_shredder,
            commands::inspect_dns_status,
            commands::flush_dns_cache,
            commands::apply_clean_dns_preset,
            // DriveShift Anti-Ads Phase G (P0.5) + Local Proxy / YouTube CA / Store Commands
            antiads::antiads_status,
            antiads::antiads_enable,
            antiads::antiads_disable,
            antiads::antiads_inventory,
            antiads::antiads_diag,
            antiads::antiads_recover_dns,
            antiads::antiads_install_youtube_ca,
            antiads::antiads_remove_youtube_ca,
            antiads::antiads_proxy_self_test,
            antiads::antiads_sync_store_extension,
            antiads::antiads_emergency_rescue,
            antiads::antiads_get_lists_meta,
            antiads::antiads_update_lists_now,
            antiads::antiads_launch_clean_media,
            commands::inspect_drive_dirty_and_health,
            commands::optimize_drive_smart,
            commands::inspect_hardware_health,
            commands::export_driver_backup,
            commands::sample_live_system_metrics,
            commands::throttle_process_ecoqos,
            commands::list_recycle_bin_recent,
            commands::restore_recycled_item,
            commands::trim_ram_smart,
            commands::set_floating_pill_visible,
            commands::get_floating_pill_visible,
            commands::focus_main_window,
            commands::audit_privacy_shield,
            commands::apply_privacy_rules,
            commands::revert_privacy_rule,
            commands::restore_privacy_defaults,
            commands::remove_curated_bloatware,
            commands::scan_whql_driver_updates,
            commands::open_windows_driver_updates,
            commands::check_app_update,
            commands::scan_ai_coding_footprint,
            commands::cancel_ai_coding_scan,
            commands::clean_ai_coding_items,
            commands::probe_game_servers,
            commands::sample_app_network_xray,
            commands::inspect_net_boost_status,
            commands::enable_game_net_boost,
            commands::disable_game_net_boost,
            commands::apply_game_qos_dscp_policies,
            commands::inspect_deep_freeze_snapshot,
            commands::freeze_app_group,
            commands::thaw_app_group,
            commands::thaw_all_frozen_apps,
            ];
            handler(invoke)
        })
        .run(tauri::generate_context!())
        .unwrap_or_else(|err| {
            tracing::error!("Fatal Tauri runtime error: {err}");
            show_fatal_error_dialog(
                "DriveShift — Lỗi chạy ứng dụng",
                &format!("DriveShift gặp lỗi khởi tạo giao diện:\n\n{err}"),
            );
        });
    let _ = antiads::win_proxy::restore_proxy_from_wal(
        &drive_core::antiads::config::resolve_antiads_dir(),
    );
    let _ = drive_core::net_boost::disable_game_net_boost();
    let _ = drive_core::deep_freeze::thaw_all_frozen_apps();
}

#[cfg(test)]
mod tray_tests {
    use super::*;
    use crate::antiads::dns_control::DnsOwner;
    use crate::antiads::{AntiAdsLayerState, AntiAdsStatus};

    fn dummy_status(
        master: AntiAdsLayerState,
        layer_c: AntiAdsLayerState,
        layer_d: AntiAdsLayerState,
    ) -> AntiAdsStatus {
        AntiAdsStatus {
            master,
            layer_a: master,
            layer_b: master,
            layer_c,
            layer_d,
            dns_owner: DnsOwner::System,
            reason_code: None,
            detail: String::new(),
            pid: 1,
            exe_path: String::new(),
            timestamp: String::new(),
            is_elevated: false,
            blocking_modal: false,
            warnings: Vec::new(),
            port_53_shared_with: Vec::new(),
            port_53_probe: None,
            layer_b_bind_v4: None,
            layer_b_bind_v6: None,
            warp_detected: false,
            doh_bypass_detected: false,
            doh_warning_vi: None,
            extension_status: None,
            active_adapters: Vec::new(),
            skipped_adapters: Vec::new(),
            recovered_on_startup: None,
            proxy_state: AntiAdsLayerState::Off,
            proxy_addr: None,
            proxy_system_applied: false,
            proxy_stats: Default::default(),
            proxy_self_test: None,
            youtube_mitm_active: false,
            ca_trusted: false,
            ca_thumbprint: None,
            ca_declined: false,
            browsers_detected: Vec::new(),
            store_registry_sync: Default::default(),
            pipeline_steps: Vec::new(),
            watchdog_active: false,
            watchdog_pid: None,
            tier1_enforceable_rules: 0,
        }
    }

    #[test]
    fn tray_labels_reflect_truthful_antiads_and_extension_states() {
        let (s_off, t_off, tip_off) = format_antiads_tray_labels(&dummy_status(
            AntiAdsLayerState::Off,
            AntiAdsLayerState::NotInstalled,
            AntiAdsLayerState::NotInstalled,
        ));
        assert_eq!(s_off, "Anti-Ads: OFF");
        assert_eq!(t_off, "Bật Anti-Ads");
        assert!(tip_off.contains("4.1.0"));

        let (s_on4, t_on4, _) = format_antiads_tray_labels(&dummy_status(
            AntiAdsLayerState::On,
            AntiAdsLayerState::On,
            AntiAdsLayerState::On,
        ));
        assert_eq!(s_on4, "Anti-Ads: ON (4 lớp)");
        assert_eq!(t_on4, "Tắt Anti-Ads");

        let (s_deg, t_deg, _) = format_antiads_tray_labels(&dummy_status(
            AntiAdsLayerState::Degraded,
            AntiAdsLayerState::On,
            AntiAdsLayerState::On,
        ));
        assert_eq!(s_deg, "Anti-Ads: DEGRADED (Extension ON)");
        assert_eq!(t_deg, "Tắt Anti-Ads");

        let (s_uac, t_uac, _) = format_antiads_tray_labels(&dummy_status(
            AntiAdsLayerState::BlockedUac,
            AntiAdsLayerState::NotInstalled,
            AntiAdsLayerState::NotInstalled,
        ));
        assert_eq!(s_uac, "Anti-Ads: BLOCKED (UAC)");
        assert_eq!(t_uac, "Bật Anti-Ads");
    }
}

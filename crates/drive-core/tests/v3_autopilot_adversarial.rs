//! Adversarial & determinism test suite for DriveShift v3.0 Pure-Rust Autopilot Core:
//! - Goal-Based Storage Solver (`select_optimal_steps`, `execute_autopilot_plan`, `plan_sessions`)
//! - Zero-LLM Vietnamese/English Intent Parser (`parse_command_intent`, `fold_vietnamese_ascii`)
//! - Offline Autopilot Rule Engine & USB Volume Serial Auto-Relinker
//! - Post-Move App Launch & Crash Watchdog (`discover_launchable_exe`, `launch_and_watch_command`)

use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use chrono::Utc;
use drive_core::autopilot::{
    ensure_default_rules, evaluate_autopilot_rules, scan_cold_large_files,
    scan_volume_relink_opportunities, AutopilotRuleKind,
};
use drive_core::db::Database;
use drive_core::engine::TransferControl;
use drive_core::intent::{fold_vietnamese_ascii, parse_command_intent, ParsedIntent};
use drive_core::models::{
    HealthStatus, JobRequest, LinkType, MoveMode, RelocatedItem, VerifyLevel,
};
use drive_core::presets::PresetCategory;
use drive_core::solver::{
    execute_autopilot_plan, select_optimal_steps, solve_storage_goal, AutopilotPlan,
    AutopilotPlanStep, PlanStepKind, SolveGoalRequest, SolveStrategy,
};
use drive_core::watchdog::{discover_launchable_exe, launch_and_watch_command, WatchdogStatus};
use tempfile::tempdir;

fn make_dummy_step(id: &str, bytes: u64, safety_score: u8) -> AutopilotPlanStep {
    AutopilotPlanStep {
        id: id.into(),
        kind: PlanStepKind::CleanSafeCache {
            cache_id: id.into(),
            use_recycle_bin: true,
        },
        title_vi: id.into(),
        title_en: id.into(),
        reason_vi: String::new(),
        reason_en: String::new(),
        path: format!("C:\\Temp\\{id}"),
        reclaimable_bytes: bytes,
        safety_score,
        reversible: true,
        requires_app_close: safety_score < 70,
        selected: false,
        estimated_seconds: 1,
    }
}

#[test]
fn solver_prioritizes_high_safety_tier_and_stops_once_goal_met() {
    let gb = 1024 * 1024 * 1024u64;
    let candidates = vec![
        make_dummy_step("caution-steam", 80 * gb, 64),
        make_dummy_step("safe-gradle", 12 * gb, 88),
        make_dummy_step("cache-shader", 6 * gb, 98),
        make_dummy_step("hardlink-dups", 4 * gb, 94),
    ];

    // Goal = 15 GB -> should pick tier-3 items (6 GB + 4 GB = 10 GB) + safe-gradle (12 GB) = 22 GB,
    // and NEVER select caution-steam (80 GB) because goal is already met safely!
    let result = select_optimal_steps(candidates, 15 * gb);
    let selected_ids: Vec<&str> = result
        .iter()
        .filter(|s| s.selected)
        .map(|s| s.id.as_str())
        .collect();

    assert_eq!(selected_ids, vec!["cache-shader", "hardlink-dups", "safe-gradle"]);
    assert!(
        !result
            .iter()
            .find(|s| s.id == "caution-steam")
            .unwrap()
            .selected,
        "Caution step must stay unselected when safer steps already meet the target"
    );
}

#[test]
fn solver_zero_target_selects_all_steps_in_safety_order() {
    let mb = 1024 * 1024u64;
    let candidates = vec![
        make_dummy_step("caution", 500 * mb, 60),
        make_dummy_step("cache", 50 * mb, 98),
        make_dummy_step("recommended", 200 * mb, 88),
    ];

    let result = select_optimal_steps(candidates, 0);
    assert!(result.iter().all(|s| s.selected));
    assert_eq!(result[0].id, "cache");
    assert_eq!(result[1].id, "recommended");
    assert_eq!(result[2].id, "caution");
}

#[test]
fn solver_executes_mixed_hardlink_and_relocation_plan_and_persists_session() {
    let tmp = tempdir().unwrap();
    let db = Database::open(tmp.path().join("state.db")).unwrap();

    // Create 2 identical 128 KB files to hardlink
    let dedup_dir = tmp.path().join("dups");
    fs::create_dir_all(&dedup_dir).unwrap();
    let payload = vec![0x5Au8; 128 * 1024];
    let keep_file = dedup_dir.join("master.bin");
    let dup_file = dedup_dir.join("copy.bin");
    fs::write(&keep_file, &payload).unwrap();
    fs::write(&dup_file, &payload).unwrap();

    // Create a folder to relocate via NTFS Junction inside temp workspace
    let src_app = tmp.path().join("AppSrc");
    let dst_app = tmp.path().join("VaultDst").join("AppSrc");
    fs::create_dir_all(&src_app).unwrap();
    fs::write(src_app.join("config.json"), b"{\"ok\":true}").unwrap();

    let plan = AutopilotPlan {
        id: "plan-test-1".into(),
        source_drive: "C:".into(),
        target_vault_root: tmp.path().join("VaultDst").to_string_lossy().into_owned(),
        single_drive_mode: false,
        target_free_bytes: 256 * 1024,
        current_free_bytes: 1024 * 1024 * 1024,
        projected_free_bytes: 1024 * 1024 * 1024 + 256 * 1024,
        total_selected_bytes: 128 * 1024 + 11,
        total_available_bytes: 128 * 1024 + 11,
        goal_met: false,
        strategy: SolveStrategy::Balanced,
        steps: vec![
            AutopilotPlanStep {
                id: "step-hardlink".into(),
                kind: PlanStepKind::HardlinkDuplicates {
                    keep_path: keep_file.to_string_lossy().into_owned(),
                    duplicate_paths: vec![dup_file.to_string_lossy().into_owned()],
                },
                title_vi: "Hardlink test".into(),
                title_en: "Hardlink test".into(),
                reason_vi: String::new(),
                reason_en: String::new(),
                path: keep_file.to_string_lossy().into_owned(),
                reclaimable_bytes: 128 * 1024,
                safety_score: 94,
                reversible: true,
                requires_app_close: false,
                selected: true,
                estimated_seconds: 1,
            },
            AutopilotPlanStep {
                id: "step-relocate".into(),
                kind: PlanStepKind::RelocateFolder {
                    source_path: src_app.to_string_lossy().into_owned(),
                    target_path: dst_app.to_string_lossy().into_owned(),
                    mode: MoveMode::Standard,
                    known_folder_guid: None,
                },
                title_vi: "Relocate test".into(),
                title_en: "Relocate test".into(),
                reason_vi: String::new(),
                reason_en: String::new(),
                path: src_app.to_string_lossy().into_owned(),
                reclaimable_bytes: 11,
                safety_score: 88,
                reversible: true,
                requires_app_close: false,
                selected: true,
                estimated_seconds: 1,
            },
        ],
        duration_ms: 1,
    };

    let ctrl = TransferControl::default();
    let report = execute_autopilot_plan(&db, &plan, &[], &ctrl).unwrap();

    assert_eq!(report.succeeded_count, 2, "Outcomes: {:?}", report.outcomes);
    assert_eq!(report.failed_count, 0);
    assert!(report.total_reclaimed_bytes >= 128 * 1024);

    // Moved app folder must exist at destination with intact contents
    assert_eq!(
        fs::read_to_string(dst_app.join("config.json")).unwrap(),
        "{\"ok\":true}"
    );
    // Hardlinked duplicate must still exist and match master bytes
    assert_eq!(fs::read(&dup_file).unwrap(), payload);

    // Durable SQLite plan_sessions audit must be recorded
    let sessions = db.list_plan_sessions(10).unwrap();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].id, report.session_id);
    assert_eq!(sessions[0].status, "COMPLETED");
    assert!(sessions[0].completed_at.is_some());
}

#[test]
fn intent_parser_handles_vietnamese_diacritics_ascii_and_english_goals() {
    match parse_command_intent("giải phóng trống 30gb ổ C") {
        ParsedIntent::SolveGoal {
            target_bytes,
            source_drive,
            strategy,
            ..
        } => {
            assert_eq!(target_bytes, 30 * 1024 * 1024 * 1024);
            assert_eq!(source_drive, "C:");
            assert_eq!(strategy, SolveStrategy::Balanced);
        }
        other => panic!("Expected SolveGoal, got {other:?}"),
    }

    match parse_command_intent("free 50.5 gb drive D maximum") {
        ParsedIntent::SolveGoal {
            target_bytes,
            source_drive,
            strategy,
            ..
        } => {
            assert_eq!(
                target_bytes,
                (50.5 * 1024.0 * 1024.0 * 1024.0) as u64
            );
            assert_eq!(source_drive, "D:");
            assert_eq!(strategy, SolveStrategy::Maximum);
        }
        other => panic!("Expected SolveGoal(Maximum), got {other:?}"),
    }

    match parse_command_intent("trong 15gb an toan nhat") {
        ParsedIntent::SolveGoal {
            target_bytes,
            strategy,
            ..
        } => {
            assert_eq!(target_bytes, 15 * 1024 * 1024 * 1024);
            assert_eq!(strategy, SolveStrategy::Conservative);
        }
        other => panic!("Expected SolveGoal(Conservative), got {other:?}"),
    }
}

#[test]
fn intent_parser_routes_caches_presets_duplicates_vault_rules_and_unknown() {
    assert!(matches!(
        parse_command_intent("dọn cache shader gpu"),
        ParsedIntent::CleanCaches { .. }
    ));

    match parse_command_intent("chuyển model AI ollama sang ổ D") {
        ParsedIntent::FilterPresets { category, .. } => {
            assert_eq!(category, Some(PresetCategory::AiModels));
        }
        other => panic!("Expected FilterPresets(AiModels), got {other:?}"),
    }

    match parse_command_intent("tìm file trùng lặp trên 25mb") {
        ParsedIntent::ScanDuplicates { min_size_mb, .. } => {
            assert_eq!(min_size_mb, 25);
        }
        other => panic!("Expected ScanDuplicates(25), got {other:?}"),
    }

    match parse_command_intent("khôi phục sau cài lại win") {
        ParsedIntent::InspectVault { reattach_mode, .. } => {
            assert!(reattach_mode);
        }
        other => panic!("Expected InspectVault(reattach=true), got {other:?}"),
    }

    match parse_command_intent("mở kho liên kết vault") {
        ParsedIntent::InspectVault { reattach_mode, .. } => {
            assert!(!reattach_mode);
        }
        other => panic!("Expected InspectVault(reattach=false), got {other:?}"),
    }

    assert!(matches!(
        parse_command_intent("mở luật tự động guardian"),
        ParsedIntent::OpenRules { .. }
    ));

    match parse_command_intent("xyzzy completely unrelated text") {
        ParsedIntent::Unknown {
            suggestions_vi,
            suggestions_en,
            ..
        } => {
            assert!(!suggestions_vi.is_empty());
            assert!(!suggestions_en.is_empty());
        }
        other => panic!("Expected Unknown with hints, got {other:?}"),
    }
}

#[test]
fn fold_vietnamese_ascii_strips_all_diacritics_and_d_stroke() {
    assert_eq!(
        fold_vietnamese_ascii("Giải Phóng Ổ Đĩa Cứng Đầy Đỏ Ước Lượng"),
        "giai phong o dia cung day do uoc luong"
    );
}

#[test]
fn autopilot_rules_seed_idempotently_and_persist_updates() {
    let tmp = tempdir().unwrap();
    let db = Database::open(tmp.path().join("state.db")).unwrap();

    let first = ensure_default_rules(&db, "D:\\DriveShift_Vault").unwrap();
    assert_eq!(first.len(), 4);
    assert!(first.iter().any(|r| r.kind == AutopilotRuleKind::LowDriveSpace));
    assert!(first
        .iter()
        .any(|r| r.kind == AutopilotRuleKind::HeavyCacheThreshold));
    assert!(first.iter().any(|r| r.kind == AutopilotRuleKind::ColdDownloads));
    assert!(first
        .iter()
        .any(|r| r.kind == AutopilotRuleKind::StaleSafetyBackup));

    // Calling again must not duplicate rules
    let second = ensure_default_rules(&db, "E:\\Other").unwrap();
    assert_eq!(second.len(), 4);

    // Updating parameters must persist cleanly
    db.update_autopilot_rule_params(
        "rule-low-c-space",
        false,
        40 * 1024 * 1024 * 1024,
        0,
        "E:\\Vault",
    )
    .unwrap();
    let updated = db
        .list_autopilot_rules()
        .unwrap()
        .into_iter()
        .find(|r| r.id == "rule-low-c-space")
        .unwrap();
    assert!(!updated.enabled);
    assert_eq!(updated.threshold_bytes, 40 * 1024 * 1024 * 1024);
    assert_eq!(updated.target_root, "E:\\Vault");
}

#[test]
fn autopilot_evaluate_is_readonly_and_respects_disabled_rules() {
    let tmp = tempdir().unwrap();
    let db = Database::open(tmp.path().join("state.db")).unwrap();
    let rules = ensure_default_rules(&db, "D:\\DriveShift_Vault").unwrap();

    // Disable all 4 rules -> evaluation must report 0 enabled and 0 alerts
    for r in &rules {
        db.update_autopilot_rule_params(&r.id, false, r.threshold_bytes, r.min_age_days, &r.target_root)
            .unwrap();
    }

    let cancel = Arc::new(AtomicBool::new(false));
    let report = evaluate_autopilot_rules(&db, "D:\\DriveShift_Vault", &cancel).unwrap();
    assert_eq!(report.enabled_rule_count, 0);
    assert!(report.alerts.is_empty());
}

#[test]
fn cold_downloads_scanner_respects_size_and_age_thresholds() {
    let tmp = tempdir().unwrap();
    let small = tmp.path().join("small.txt");
    let big = tmp.path().join("big.iso");
    fs::write(&small, vec![0u8; 512]).unwrap();
    fs::write(&big, vec![0u8; 4096]).unwrap();

    // min_age_days = 0 matches freshly created file >= 2048 bytes, ignores 512-byte file
    let hit = scan_cold_large_files(tmp.path(), 2048, 0).expect("should match big.iso");
    assert_eq!(hit.0, 4096);
    assert_eq!(hit.1.len(), 1);
    assert!(hit.1[0].ends_with("big.iso"));

    // min_age_days = 7 must exclude freshly written files
    assert!(scan_cold_large_files(tmp.path(), 2048, 7).is_none());
}

#[test]
fn volume_serial_persists_in_db_and_relink_scanner_detects_missing_drive_letter() {
    let tmp = tempdir().unwrap();
    let db = Database::open(tmp.path().join("state.db")).unwrap();

    // Create a real existing folder inside tmp (e.g., on C: or D: depending on %TEMP%)
    let actual_folder = tmp.path().join("VaultRealApp");
    fs::create_dir_all(&actual_folder).unwrap();
    let actual_str = actual_folder.to_string_lossy().into_owned();
    let actual_drive_letter = actual_str.chars().next().unwrap().to_ascii_uppercase();
    let rel_suffix = &actual_str[3..];

    // Pick a definitely non-existent fake old drive letter (like Q: or Z:)
    let fake_letter = ['Q', 'W', 'Y', 'Z']
        .into_iter()
        .find(|c| *c != actual_drive_letter && !Path::new(&format!("{c}:\\")).exists())
        .unwrap_or('Z');
    let fake_old_target = format!("{fake_letter}:\\{rel_suffix}");

    // Query real volume serial of tmp's actual drive
    let real_serial = drive_core::win_api::drives::get_drive_info_for_path(&actual_folder)
        .map(|d| d.volume_serial)
        .unwrap_or(0);
    assert_ne!(real_serial, 0, "Mounted NTFS drive must report non-zero Volume Serial");

    let orig_path = format!("C:\\Users\\Demo\\App_{}", uuid::Uuid::new_v4());
    let parent_job = db
        .create_job(&JobRequest {
            source_path: orig_path.clone(),
            target_path: fake_old_target.clone(),
            mode: MoveMode::Junction,
            verify_level: VerifyLevel::Blake3,
            keep_safety_backup: false,
            known_folder_guid: None,
        })
        .unwrap();

    let item = RelocatedItem {
        id: "rel-usb-1".into(),
        job_id: parent_job.id,
        original_path: orig_path,
        current_target_path: fake_old_target.clone(),
        link_type: LinkType::Junction,
        known_folder_guid: None,
        size_bytes: 1024,
        health_status: HealthStatus::DriveOffline,
        moved_at: Utc::now(),
    };
    db.insert_relocated_item(&item).unwrap();
    db.set_relocated_volume_serial(&item.id, real_serial)
        .unwrap();
    assert_eq!(db.get_relocated_volume_serial(&item.id).unwrap(), real_serial);

    let candidates = scan_volume_relink_opportunities(&db).unwrap();
    assert_eq!(candidates.len(), 1);
    let cand = &candidates[0];
    assert_eq!(cand.relocated_id, "rel-usb-1");
    assert_eq!(cand.old_drive_letter, format!("{fake_letter}:"));
    assert_eq!(cand.new_drive_letter, format!("{actual_drive_letter}:"));
    assert_eq!(cand.volume_serial, real_serial);
    assert!(cand.matched_by_serial, "Must match via exact Win32 Volume Serial");
    assert!(cand
        .detected_new_target_path
        .eq_ignore_ascii_case(&actual_str));
}

#[test]
fn watchdog_discover_exe_ignores_helpers_and_picks_primary_app() {
    let tmp = tempdir().unwrap();
    let app_dir = tmp.path().join("MyStudio");
    fs::create_dir_all(app_dir.join("bin")).unwrap();

    // Helper executables that MUST be ignored even if huge
    fs::write(app_dir.join("unins000.exe"), vec![0u8; 50_000]).unwrap();
    fs::write(app_dir.join("crashpad_handler.exe"), vec![0u8; 40_000]).unwrap();
    fs::write(app_dir.join("UpdateHelper.exe"), vec![0u8; 30_000]).unwrap();
    fs::write(app_dir.join("vcredist_x64.exe"), vec![0u8; 60_000]).unwrap();

    // Secondary tool exe and primary matching exe
    fs::write(app_dir.join("bin").join("cli_tool.exe"), vec![0u8; 10_000]).unwrap();
    let main_exe = app_dir.join("MyStudio.exe");
    fs::write(&main_exe, vec![0u8; 4_096]).unwrap();

    let found = discover_launchable_exe(&app_dir).expect("should find MyStudio.exe");
    assert_eq!(found, main_exe);
}

#[test]
fn watchdog_discover_exe_returns_none_for_data_only_folders() {
    let tmp = tempdir().unwrap();
    fs::write(tmp.path().join("model.gguf"), b"weights").unwrap();
    fs::write(tmp.path().join("unins000.exe"), b"ignored").unwrap();

    assert!(discover_launchable_exe(tmp.path()).is_none());
}

#[test]
fn watchdog_detects_healthy_zero_exit_vs_crash_nonzero_exit() {
    let comspec = std::env::var("COMSPEC").unwrap_or_else(|_| "C:\\Windows\\System32\\cmd.exe".into());
    let cmd_path = Path::new(&comspec);

    let ok_report = launch_and_watch_command(cmd_path, &["/C", "exit", "0"], 1).unwrap();
    assert_eq!(ok_report.status, WatchdogStatus::Healthy);
    assert_eq!(ok_report.exit_code, Some(0));

    let crash_report = launch_and_watch_command(cmd_path, &["/C", "exit", "1"], 1).unwrap();
    assert_eq!(crash_report.status, WatchdogStatus::CrashDetected);
    assert_eq!(crash_report.exit_code, Some(1));
}

#[test]
fn watchdog_returns_not_found_for_missing_executable() {
    let missing = Path::new("C:\\__driveshift_nonexistent_dir__\\missing.exe");
    let res = launch_and_watch_command(missing, &[], 1);
    assert!(res.is_err());
}

#[test]
fn solver_unreachable_goal_selects_all_and_reports_shortfall() {
    let gb = 1024 * 1024 * 1024u64;
    let candidates = vec![
        make_dummy_step("a", 5 * gb, 96),
        make_dummy_step("b", 8 * gb, 85),
    ];
    let steps = select_optimal_steps(candidates, 100 * gb);
    let total_selected: u64 = steps
        .iter()
        .filter(|s| s.selected)
        .map(|s| s.reclaimable_bytes)
        .sum();
    assert!(steps.iter().all(|s| s.selected));
    assert_eq!(total_selected, 13 * gb);
    assert!(total_selected < 100 * gb);
}

#[test]
fn intent_parser_generic_free_space_defaults_to_25gb() {
    match parse_command_intent("giải phóng ổ C") {
        ParsedIntent::SolveGoal {
            target_bytes,
            source_drive,
            ..
        } => {
            assert_eq!(target_bytes, 25 * 1024 * 1024 * 1024);
            assert_eq!(source_drive, "C:");
        }
        other => panic!("Expected SolveGoal(25GB), got {other:?}"),
    }
}

#[test]
fn intent_parser_supports_comma_decimal_tb_and_mb_units() {
    match parse_command_intent("trống 1,5 tb ổ D") {
        ParsedIntent::SolveGoal {
            target_bytes,
            source_drive,
            ..
        } => {
            assert_eq!(
                target_bytes,
                (1.5 * 1024.0 * 1024.0 * 1024.0 * 1024.0) as u64
            );
            assert_eq!(source_drive, "D:");
        }
        other => panic!("Expected SolveGoal(1.5TB), got {other:?}"),
    }

    match parse_command_intent("dedup 12mb") {
        ParsedIntent::ScanDuplicates { min_size_mb, .. } => {
            assert_eq!(min_size_mb, 12);
        }
        other => panic!("Expected ScanDuplicates(12MB), got {other:?}"),
    }
}

#[test]
fn solver_execute_honors_explicit_step_id_subset_override() {
    let tmp = tempdir().unwrap();
    let db = Database::open(tmp.path().join("state.db")).unwrap();

    let src_keep = tmp.path().join("KeepApp");
    let src_skip = tmp.path().join("SkipApp");
    let dst_root = tmp.path().join("Vault");
    fs::create_dir_all(&src_keep).unwrap();
    fs::create_dir_all(&src_skip).unwrap();
    fs::write(src_keep.join("a.txt"), b"hello").unwrap();
    fs::write(src_skip.join("b.txt"), b"world").unwrap();

    let plan = AutopilotPlan {
        id: "plan-subset".into(),
        source_drive: "C:".into(),
        target_vault_root: dst_root.to_string_lossy().into_owned(),
        single_drive_mode: false,
        target_free_bytes: 100,
        current_free_bytes: 1000,
        projected_free_bytes: 1100,
        total_selected_bytes: 10,
        total_available_bytes: 10,
        goal_met: false,
        strategy: SolveStrategy::Balanced,
        steps: vec![
            AutopilotPlanStep {
                id: "step-keep".into(),
                kind: PlanStepKind::RelocateFolder {
                    source_path: src_keep.to_string_lossy().into_owned(),
                    target_path: dst_root.join("KeepApp").to_string_lossy().into_owned(),
                    mode: MoveMode::Standard,
                    known_folder_guid: None,
                },
                title_vi: "Keep".into(),
                title_en: "Keep".into(),
                reason_vi: String::new(),
                reason_en: String::new(),
                path: src_keep.to_string_lossy().into_owned(),
                reclaimable_bytes: 5,
                safety_score: 88,
                reversible: true,
                requires_app_close: false,
                selected: true,
                estimated_seconds: 1,
            },
            AutopilotPlanStep {
                id: "step-skip".into(),
                kind: PlanStepKind::RelocateFolder {
                    source_path: src_skip.to_string_lossy().into_owned(),
                    target_path: dst_root.join("SkipApp").to_string_lossy().into_owned(),
                    mode: MoveMode::Standard,
                    known_folder_guid: None,
                },
                title_vi: "Skip".into(),
                title_en: "Skip".into(),
                reason_vi: String::new(),
                reason_en: String::new(),
                path: src_skip.to_string_lossy().into_owned(),
                reclaimable_bytes: 5,
                safety_score: 88,
                reversible: true,
                requires_app_close: false,
                selected: true,
                estimated_seconds: 1,
            },
        ],
        duration_ms: 1,
    };

    let ctrl = TransferControl::default();
    let report = execute_autopilot_plan(&db, &plan, &["step-keep".into()], &ctrl).unwrap();
    assert_eq!(report.succeeded_count, 1);
    assert_eq!(report.failed_count, 0);
    assert!(dst_root.join("KeepApp").join("a.txt").exists());
    assert!(
        !dst_root.join("SkipApp").exists(),
        "Unselected step-skip must NOT be executed"
    );
}

#[test]
fn solver_conservative_is_strictly_zero_relocation_and_monotonic_across_tiers() {
    let cancel = Arc::new(AtomicBool::new(false));
    let make_req = |strategy: SolveStrategy| SolveGoalRequest {
        source_drive: "C:".into(),
        target_vault_root: String::new(),
        target_free_bytes: 0,
        strategy,
        include_dedup_root: None,
        exclude_terms: Vec::new(),
    };

    let conservative = solve_storage_goal(None, &make_req(SolveStrategy::Conservative), &cancel)
        .expect("conservative plan");
    let balanced = solve_storage_goal(None, &make_req(SolveStrategy::Balanced), &cancel)
        .expect("balanced plan");
    let maximum = solve_storage_goal(None, &make_req(SolveStrategy::Maximum), &cancel)
        .expect("maximum plan");

    // Conservative ("Nhẹ nhàng") must NEVER emit folder relocations, destructive dev artifact purges,
    // or permanent Recycle Bin emptying — 100% Recycle-Bin reversible zero-move clean!
    for step in &conservative.steps {
        assert!(
            !matches!(
                step.kind,
                PlanStepKind::RelocateFolder { .. }
                    | PlanStepKind::PurgeDevArtifact { .. }
                    | PlanStepKind::EmptyRecycleBin { .. }
            ),
            "Conservative strategy must not include disruptive step: {:?}",
            step.kind
        );
        assert!(
            step.path.to_ascii_uppercase().starts_with("C:\\"),
            "Every C: plan step must strictly belong to C:, got {}",
            step.path
        );
    }

    // Monotonic tier hierarchy: Conservative <= Balanced <= Maximum
    assert!(
        balanced.total_available_bytes >= conservative.total_available_bytes,
        "Balanced ({}) must be >= Conservative ({})",
        balanced.total_available_bytes,
        conservative.total_available_bytes
    );
    assert!(
        maximum.total_available_bytes >= balanced.total_available_bytes,
        "Maximum ({}) must be >= Balanced ({})",
        maximum.total_available_bytes,
        balanced.total_available_bytes
    );
}

#[test]
fn solver_non_system_drive_strictly_isolates_paths_and_prevents_same_drive_relocation() {
    let cancel = Arc::new(AtomicBool::new(false));
    let plan = solve_storage_goal(
        None,
        &SolveGoalRequest {
            source_drive: "D:".into(),
            target_vault_root: r"D:\DriveShift_Vault".into(),
            target_free_bytes: 0,
            strategy: SolveStrategy::Balanced,
            include_dedup_root: None,
            exclude_terms: Vec::new(),
        },
        &cancel,
    )
    .expect("drive D plan");

    assert_eq!(plan.source_drive, "D:");
    // When target_vault_root is on D: and source_drive is D:, solver must enter single_drive_mode
    // and never emit a Relocation targeting the same drive!
    assert!(plan.single_drive_mode);
    for step in &plan.steps {
        assert!(
            step.path.to_ascii_uppercase().starts_with("D:\\"),
            "Drive D: plan leaked path from another drive: {}",
            step.path
        );
        assert!(
            !matches!(step.kind, PlanStepKind::RelocateFolder { .. }),
            "Same-drive relocation should never be emitted when source==vault drive"
        );
    }
}

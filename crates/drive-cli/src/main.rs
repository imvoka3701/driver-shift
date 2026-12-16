//! DriveShift v3.0 Headless Pure-Rust CLI (`driveshift-cli.exe`).
//!
//! 100% offline, zero external dependencies beyond `drive-core`, zero Admin UAC required.
//! Designed for developers, power users, and local automation scripts that want deterministic
//! millisecond storage analysis & goal planning without paying LLM tokens.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use drive_core::autopilot::{
    apply_volume_auto_relink, evaluate_autopilot_rules, scan_volume_relink_opportunities,
};
use drive_core::db::Database;
use drive_core::intent::parse_command_intent;
use drive_core::solver::{solve_storage_goal, SolveGoalRequest, SolveStrategy};
use drive_core::vault_portable::{inspect_portable_vault, reattach_portable_vault};
use drive_core::win_api::drives::list_drives;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() -> ExitCode {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    if raw_args.is_empty() || raw_args.iter().any(|a| a == "-h" || a == "--help") {
        print_help();
        return ExitCode::SUCCESS;
    }
    if raw_args.iter().any(|a| a == "-V" || a == "--version") {
        println!("driveshift-cli {VERSION}");
        return ExitCode::SUCCESS;
    }

    let json_mode = raw_args.iter().any(|a| a == "--json");
    let args: Vec<&str> = raw_args
        .iter()
        .map(String::as_str)
        .filter(|a| *a != "--json")
        .collect();

    if args.is_empty() {
        print_help();
        return ExitCode::SUCCESS;
    }

    let res = match args[0] {
        "drives" => cmd_drives(json_mode),
        "intent" => cmd_intent(&args[1..], json_mode),
        "plan" => cmd_plan(&args[1..], json_mode),
        "rules" => cmd_rules(&args[1..], json_mode),
        "vault" => cmd_vault(&args[1..], json_mode),
        other => Err(format!(
            "Unknown subcommand `{other}`. Run `driveshift-cli --help` for usage."
        )),
    };

    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            if json_mode {
                let err_json = serde_json::json!({ "ok": false, "error": msg });
                println!("{err_json}");
            } else {
                eprintln!("error: {msg}");
            }
            ExitCode::FAILURE
        }
    }
}

fn resolve_default_db_path() -> PathBuf {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local_app_data)
            .join("DriveShift")
            .join("state.db")
    } else {
        std::env::temp_dir().join("DriveShift").join("state.db")
    }
}

fn open_default_db() -> Result<Database, String> {
    Database::open(resolve_default_db_path()).map_err(|e| format!("Failed to open state.db: {e}"))
}

fn resolve_default_vault_root() -> String {
    if let Ok(drives) = list_drives() {
        if let Some(d) = drives
            .iter()
            .find(|d| !d.is_system_drive && d.supports_junction)
        {
            return format!("{}:\\DriveShift_Vault", d.letter);
        }
    }
    "D:\\DriveShift_Vault".to_string()
}

fn cmd_drives(json_mode: bool) -> Result<(), String> {
    let drives = list_drives().map_err(|e| e.to_string())?;
    if json_mode {
        println!(
            "{}",
            serde_json::to_string_pretty(&drives).map_err(|e| e.to_string())?
        );
        return Ok(());
    }
    println!(
        "{:<6} {:<16} {:<8} {:>10} {:>10} {:>10} {:<10}",
        "DRIVE", "LABEL", "FS", "FREE", "TOTAL", "SERIAL", "ROLE"
    );
    for d in drives {
        let role = if d.is_system_drive {
            "SYSTEM"
        } else if d.supports_junction {
            "VAULT_OK"
        } else {
            "NON_NTFS"
        };
        println!(
            "{:<6} {:<16} {:<8} {:>10} {:>10} {:>10} {:<10}",
            format!("{}:", d.letter),
            truncate(&d.label, 16),
            d.file_system,
            fmt_bytes(d.free_bytes),
            fmt_bytes(d.total_bytes),
            format!("{:08X}", d.volume_serial),
            role
        );
    }
    Ok(())
}

fn cmd_intent(args: &[&str], json_mode: bool) -> Result<(), String> {
    if args.is_empty() {
        return Err(
            "Missing natural-language query. Example: driveshift-cli intent \"trống 30gb ổ C\""
                .into(),
        );
    }
    let query = args.join(" ");
    let parsed = parse_command_intent(&query);
    if json_mode {
        println!(
            "{}",
            serde_json::to_string_pretty(&parsed).map_err(|e| e.to_string())?
        );
    } else {
        println!("Query: {query}");
        println!(
            "{}",
            serde_json::to_string_pretty(&parsed).map_err(|e| e.to_string())?
        );
    }
    Ok(())
}

fn cmd_plan(args: &[&str], json_mode: bool) -> Result<(), String> {
    let mut free_gb: f64 = 25.0;
    let mut source_drive = String::from("C:");
    let mut vault_root: Option<String> = None;
    let mut strategy = SolveStrategy::Balanced;
    let mut include_dedup_root: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i] {
            "--free" => {
                i += 1;
                let val = args.get(i).ok_or("--free requires a numeric GB value")?;
                free_gb = val
                    .parse::<f64>()
                    .map_err(|_| format!("Invalid --free value: `{val}`"))?;
                if free_gb < 0.0 {
                    return Err("--free must be >= 0".into());
                }
            }
            "--drive" => {
                i += 1;
                source_drive = args
                    .get(i)
                    .ok_or("--drive requires a drive letter like C:")?
                    .to_string();
            }
            "--vault" => {
                i += 1;
                vault_root = Some(
                    args.get(i)
                        .ok_or("--vault requires a target folder path")?
                        .to_string(),
                );
            }
            "--strategy" => {
                i += 1;
                let s = args
                    .get(i)
                    .ok_or("--strategy requires conservative | balanced | maximum")?
                    .to_ascii_lowercase();
                strategy = match s.as_str() {
                    "conservative" => SolveStrategy::Conservative,
                    "balanced" => SolveStrategy::Balanced,
                    "maximum" | "max" => SolveStrategy::Maximum,
                    other => {
                        return Err(format!(
                            "Invalid --strategy `{other}` (expected conservative | balanced | maximum)"
                        ))
                    }
                };
            }
            "--dedup" => {
                i += 1;
                include_dedup_root = Some(
                    args.get(i)
                        .ok_or("--dedup requires a directory path")?
                        .to_string(),
                );
            }
            other => {
                return Err(format!("Unknown `plan` option `{other}`"));
            }
        }
        i += 1;
    }

    let db = open_default_db().ok();
    let target_vault_root = vault_root.unwrap_or_else(resolve_default_vault_root);
    let target_free_bytes = (free_gb * 1024.0 * 1024.0 * 1024.0) as u64;
    let cancel = Arc::new(AtomicBool::new(false));

    let req = SolveGoalRequest {
        source_drive,
        target_vault_root,
        target_free_bytes,
        strategy,
        include_dedup_root,
    };
    let plan = solve_storage_goal(db.as_ref(), &req, &cancel).map_err(|e| e.to_string())?;

    if json_mode {
        println!(
            "{}",
            serde_json::to_string_pretty(&plan).map_err(|e| e.to_string())?
        );
        return Ok(());
    }

    println!(
        "DriveShift Autopilot Dry-Run Plan ({} ms)",
        plan.duration_ms
    );
    println!(
        "  Source: {}  |  Target Vault: {}  |  Strategy: {:?}",
        plan.source_drive, plan.target_vault_root, plan.strategy
    );
    println!(
        "  Goal: +{}  |  Selected: +{} ({})  |  Projected Free: {} -> {}",
        fmt_bytes(plan.target_free_bytes),
        fmt_bytes(plan.total_selected_bytes),
        if plan.goal_met { "GOAL MET" } else { "PARTIAL" },
        fmt_bytes(plan.current_free_bytes),
        fmt_bytes(plan.projected_free_bytes),
    );
    println!();
    println!(
        "{:<4} {:<6} {:>10}  {:<36} PATH",
        "SEL", "SAFE", "RECLAIM", "STEP"
    );
    for s in &plan.steps {
        println!(
            "{:<4} {:<6} {:>10}  {:<36} {}",
            if s.selected { "[x]" } else { "[ ]" },
            format!("{}/100", s.safety_score),
            fmt_bytes(s.reclaimable_bytes),
            truncate(&s.title_en, 36),
            s.path
        );
    }
    Ok(())
}

fn cmd_rules(args: &[&str], json_mode: bool) -> Result<(), String> {
    let sub = args.first().copied().unwrap_or("evaluate");
    match sub {
        "evaluate" => {
            let db = open_default_db()?;
            let vault_root = resolve_default_vault_root();
            let cancel = Arc::new(AtomicBool::new(false));
            let report =
                evaluate_autopilot_rules(&db, &vault_root, &cancel).map_err(|e| e.to_string())?;
            if json_mode {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
                );
                return Ok(());
            }
            println!(
                "Autopilot Rules Evaluated ({} enabled): {} alert(s), {} USB relink candidate(s)",
                report.enabled_rule_count,
                report.alerts.len(),
                report.volume_relink_candidates.len()
            );
            for a in &report.alerts {
                println!(
                    "  [{}] {} ({}) — {}",
                    a.severity,
                    a.title_en,
                    fmt_bytes(a.reclaimable_bytes),
                    a.detail_en
                );
            }
            for c in &report.volume_relink_candidates {
                println!(
                    "  [RELINK] {} -> {} (serial {:08X}, matched_by_serial={})",
                    c.old_target_path,
                    c.detected_new_target_path,
                    c.volume_serial,
                    c.matched_by_serial
                );
            }
            Ok(())
        }
        other => Err(format!(
            "Unknown `rules` action `{other}` (expected `evaluate`)."
        )),
    }
}

fn cmd_vault(args: &[&str], json_mode: bool) -> Result<(), String> {
    let sub = args
        .first()
        .copied()
        .ok_or("Missing `vault` action: inspect | reattach | auto-relink")?;
    match sub {
        "inspect" => {
            let vault_root = args
                .get(1)
                .map(|s| s.to_string())
                .unwrap_or_else(resolve_default_vault_root);
            let inspection =
                inspect_portable_vault(Path::new(&vault_root)).map_err(|e| e.to_string())?;
            if json_mode {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&inspection).map_err(|e| e.to_string())?
                );
                return Ok(());
            }
            println!(
                "Portable Vault: {} (manifest_found={})",
                inspection.vault_root, inspection.manifest_found
            );
            for item in &inspection.items {
                println!(
                    "  [{:?}] {} -> {} ({})",
                    item.status,
                    item.entry.original_source_path,
                    item.resolved_vault_path,
                    fmt_bytes(item.entry.size_bytes)
                );
            }
            Ok(())
        }
        "reattach" => {
            let vault_root = args
                .get(1)
                .ok_or("Usage: driveshift-cli vault reattach <vault_root> [--json]")?;
            let db = open_default_db()?;
            let summary = reattach_portable_vault(Path::new(vault_root), &[], &db)
                .map_err(|e| e.to_string())?;
            if json_mode {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&summary).map_err(|e| e.to_string())?
                );
                return Ok(());
            }
            println!(
                "Vault Re-Attach complete: {} reattached, {} skipped, {} failures",
                summary.reattached_count,
                summary.skipped_count,
                summary.failures.len()
            );
            Ok(())
        }
        "auto-relink" => {
            let apply = args.contains(&"--apply");
            let db = open_default_db()?;
            let candidates =
                scan_volume_relink_opportunities(&db).map_err(|e| e.to_string())?;
            let applied = if apply && !candidates.is_empty() {
                apply_volume_auto_relink(&db, &candidates).map_err(|e| e.to_string())?
            } else {
                0
            };
            if json_mode {
                let payload = serde_json::json!({
                    "applied": apply,
                    "relinkedCount": applied,
                    "candidates": candidates,
                });
                println!(
                    "{}",
                    serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?
                );
                return Ok(());
            }
            println!(
                "USB Volume Auto-Relink: {} candidate(s) found{}",
                candidates.len(),
                if apply {
                    format!(", {applied} relinked")
                } else {
                    " (dry-run; pass --apply to relink)".into()
                }
            );
            for c in &candidates {
                println!(
                    "  {} -> {} (serial {:08X})",
                    c.old_target_path, c.detected_new_target_path, c.volume_serial
                );
            }
            Ok(())
        }
        other => Err(format!(
            "Unknown `vault` action `{other}` (expected inspect | reattach | auto-relink)."
        )),
    }
}

fn fmt_bytes(bytes: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    if bytes as f64 >= GB {
        format!("{:.1} GB", bytes as f64 / GB)
    } else {
        format!("{:.1} MB", bytes as f64 / MB)
    }
}

fn truncate(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars && max_chars > 1 {
        out.pop();
        out.push('…');
    }
    out
}

fn print_help() {
    println!(
        "driveshift-cli {VERSION} — Pure-Rust Offline Storage Autopilot & Survival Kit CLI

USAGE:
  driveshift-cli <SUBCOMMAND> [OPTIONS]

SUBCOMMANDS:
  drives                                        List mounted drives, NTFS status & Volume Serial
  plan [--free <GB>] [--drive C:] [--vault <P>] Dry-run Goal-Based Storage Solver plan
       [--strategy conservative|balanced|maximum]
       [--dedup <DIR>] [--json]
  intent \"<natural VI or EN query>\" [--json]    Parse command intent deterministically (<1 ms)
  rules evaluate [--json]                       Evaluate offline Autopilot rules & USB relinks
  vault inspect [vault_root] [--json]           Inspect .driveshift-vault.json Survival Kit
  vault reattach <vault_root> [--json]          Re-attach missing NTFS Junctions after OS reinstall
  vault auto-relink [--apply] [--json]          Scan (or apply) USB Volume Serial letter relinks

GLOBAL OPTIONS:
  --json                                        Output machine-readable JSON
  -V, --version                                 Print version
  -h, --help                                    Print help"
    );
}

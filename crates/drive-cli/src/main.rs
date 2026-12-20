//! DriveShift v4.0 Headless Pure-Rust CLI (`driveshift-cli.exe`).
//!
//! 100% offline, zero external dependencies beyond `drive-core`, zero Admin UAC required.
//! Designed for developers, power users, and local automation scripts that want deterministic
//! millisecond storage analysis & goal planning without paying LLM tokens.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use drive_core::antiads::config::resolve_antiads_dir;
use drive_core::antiads::core_engine::{decision_kind_label, run_fixed_30_suite, CoreEngine};
use drive_core::antiads::dns_sinkhole::list_gen::{
    assert_no_protected_domain_blocked, benchmark_blocklist_queries,
    convert_adblock_to_domain_blocklist, format_coverage_report_md, write_listgen_outputs,
};
use drive_core::antiads::dns_sinkhole::{
    apply_dns_with_wal, build_dry_run_plan, disable_dns_and_restore, dns_apply_result_path,
    execute_elevated_dns_job, inspect_doh_bypass_risks, probe_udp_port_available, read_wal,
    recover_pending_dns_on_startup, run_elevated_dns_apply_via_uac, run_fixed_40_dns_suite,
    sanitize_upstream_ips, select_primary_adapter, DnsApplyJob, DnsApplyOutcome,
    DnsBlocklistPolicy, DnsSinkholeServer, ElevatedDnsAction, WindowsNetshExecutor,
};
use drive_core::antiads::stats_log::DomainStatsTracker;
use drive_core::autopilot::{
    apply_volume_auto_relink, evaluate_autopilot_rules, scan_volume_relink_opportunities,
};
use drive_core::db::Database;
use drive_core::intent::parse_command_intent;
use drive_core::security::harden_process_startup;
use drive_core::solver::{solve_storage_goal, SolveGoalRequest, SolveStrategy};
use drive_core::vault_portable::{inspect_portable_vault, reattach_portable_vault};
use drive_core::win_api::drives::{list_drives, resolve_default_vault_root as core_default_vault};

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() -> ExitCode {
    harden_process_startup();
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
        "antiads" => cmd_antiads(&args[1..], json_mode),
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
    core_default_vault().unwrap_or_default()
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
        exclude_terms: Vec::new(),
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

fn cmd_antiads(args: &[&str], json_mode: bool) -> Result<(), String> {
    let sub = args
        .first()
        .copied()
        .ok_or("Missing `antiads` action. Usage: driveshift-cli antiads test-core <filter_file> [--cache-dir <dir>] [--whitelist <csv>] [--check <url> <source_url> <type>] [--json]")?;

    match sub {
        "test-core" => {
            let filter_file = args
                .get(1)
                .copied()
                .ok_or("Usage: driveshift-cli antiads test-core <filter_file> [--cache-dir <dir>] [--whitelist <csv>] [--check <url> <source_url> <type>] [--json]")?;

            let mut cache_dir: Option<PathBuf> = None;
            let mut explicit_whitelist: Option<Vec<String>> = None;
            let mut single_check: Option<(String, String, String)> = None;
            let mut debug_rules = false;

            let mut i = 2;
            while i < args.len() {
                match args[i] {
                    "--debug-rules" => {
                        debug_rules = true;
                    }
                    "--cache-dir" => {
                        i += 1;
                        let dir = args
                            .get(i)
                            .ok_or("--cache-dir requires a directory path")?;
                        cache_dir = Some(PathBuf::from(dir));
                    }
                    "--whitelist" => {
                        i += 1;
                        let csv = args
                            .get(i)
                            .ok_or("--whitelist requires a comma-separated domain list (or empty string)")?;
                        let list = csv
                            .split(',')
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(String::from)
                            .collect();
                        explicit_whitelist = Some(list);
                    }
                    "--check" => {
                        let url = args
                            .get(i + 1)
                            .ok_or("--check requires <url> <source_url> <request_type>")?;
                        let src = args
                            .get(i + 2)
                            .ok_or("--check requires <url> <source_url> <request_type>")?;
                        let rtype = args
                            .get(i + 3)
                            .ok_or("--check requires <url> <source_url> <request_type>")?;
                        single_check = Some((
                            (*url).to_string(),
                            (*src).to_string(),
                            (*rtype).to_string(),
                        ));
                        i += 3;
                    }
                    other => {
                        return Err(format!("Unknown `antiads test-core` option `{other}`"));
                    }
                }
                i += 1;
            }

            let whitelist = match explicit_whitelist {
                Some(w) => w,
                None if single_check.is_some() => Vec::new(),
                None => vec!["whitelisted-site.example.org".to_string()],
            };

            let engine = if debug_rules {
                CoreEngine::from_file_debug_diagnostics(Path::new(filter_file), &whitelist)
                    .map_err(|e| e.to_string())?
            } else {
                CoreEngine::from_file_with_cache(
                    Path::new(filter_file),
                    &whitelist,
                    cache_dir.as_deref(),
                )
                .map_err(|e| e.to_string())?
            };

            if let Some((url, src, rtype)) = single_check {
                let outcome = engine.check_detailed(&url, &src, &rtype);
                if json_mode {
                    let payload = serde_json::json!({
                        "file": filter_file,
                        "url": url,
                        "source_url": src,
                        "request_type": rtype,
                        "outcome": outcome,
                        "stats": engine.stats(),
                    });
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?
                    );
                } else {
                    println!(
                        "Decision: {} | filter={:?} | exception={:?} | from_cache={} | sha256={}",
                        decision_kind_label(&outcome.decision),
                        outcome.matched_filter,
                        outcome.matched_exception,
                        engine.stats().from_cache,
                        &engine.stats().cache_key_sha256[..16],
                    );
                }
                return Ok(());
            }

            let report = run_fixed_30_suite(&engine);
            if json_mode {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
                );
            } else {
                println!(
                    "DriveShift Anti-Ads Layer A Core Engine Self-Test ({})",
                    filter_file
                );
                println!(
                    "  SHA-256: {} | from_cache={} | valid_rules={} | skipped_malformed={} | cache_bytes={} | elapsed={} ms",
                    report.stats.cache_key_sha256,
                    report.stats.from_cache,
                    report.stats.valid_rule_count,
                    report.stats.skipped_malformed_count,
                    report.stats.cache_bytes,
                    report.stats.compile_ms
                );
                println!();
                println!(
                    "{:<4} {:<6} {:<14} {:<10} {:<10} CASE",
                    "ID", "STATUS", "CATEGORY", "EXPECTED", "ACTUAL"
                );
                for c in &report.cases {
                    println!(
                        "{:<4} {:<6} {:<14} {:<10} {:<10} {}",
                        c.id,
                        if c.passed { "PASS" } else { "FAIL" },
                        c.category,
                        c.expected,
                        c.actual,
                        c.name
                    );
                }
                println!();
                println!(
                    "SUMMARY: {}/{} passed, {} failed",
                    report.passed, report.total, report.failed
                );
            }

            if report.failed > 0 {
                return Err(format!(
                    "antiads test-core failed: {}/{} cases failed",
                    report.failed, report.total
                ));
            }
            Ok(())
        }
        "test-dns" => cmd_antiads_test_dns(&args[1..], json_mode),
        "dns" => cmd_antiads_dns(&args[1..], json_mode),
        "dns-apply" => cmd_antiads_dns_apply(&args[1..], json_mode),
        "convert-list" => cmd_antiads_convert_list(&args[1..], json_mode),
        other => Err(format!(
            "Unknown `antiads` action `{other}` (supported: `test-core`, `test-dns`, `dns`, `dns-apply`, `convert-list`)."
        )),
    }
}

fn cmd_antiads_test_dns(args: &[&str], json_mode: bool) -> Result<(), String> {
    let mut list_file: Option<String> = None;
    let mut whitelist: Vec<String> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i] {
            "--list" => {
                i += 1;
                list_file = Some(
                    args.get(i)
                        .ok_or("--list requires a filter file path")?
                        .to_string(),
                );
            }
            "--whitelist" => {
                i += 1;
                let csv = args
                    .get(i)
                    .ok_or("--whitelist requires a comma-separated domain list")?;
                whitelist = csv
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .collect();
            }
            other => {
                return Err(format!("Unknown `antiads test-dns` option `{other}`"));
            }
        }
        i += 1;
    }

    let policy = if let Some(ref path) = list_file {
        let txt = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read `{path}`: {e}"))?;
        DnsBlocklistPolicy::with_defaults_and_extra(&txt, &whitelist)
    } else {
        DnsBlocklistPolicy::with_defaults(&whitelist)
    };

    let report = run_fixed_40_dns_suite(&policy);
    if json_mode {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
        );
    } else {
        println!(
            "DriveShift Anti-Ads Layer B DNS 40-Domain Verification (blocked_loaded={}, exceptions={}, protected_skipped={}, elapsed={} ms)",
            policy.stats().blocked_domains_loaded,
            policy.stats().exception_domains_loaded,
            policy.stats().skipped_protected_count,
            report.elapsed_ms
        );
        println!();
        println!(
            "{:<34} | {:<8} | {:<18} | PASS/FAIL",
            "domain", "mong đợi", "kết quả thật"
        );
        println!("{}", "-".repeat(78));
        for row in &report.rows {
            println!(
                "{:<34} | {:<8} | {:<18} | {}",
                row.domain,
                row.expected,
                row.actual,
                if row.passed { "PASS" } else { "FAIL" }
            );
        }
        println!();
        println!(
            "SUMMARY: {}/{} passed, {} failed",
            report.passed, report.total, report.failed
        );
    }

    if report.failed > 0 {
        return Err(format!(
            "antiads test-dns failed: {}/{} cases failed",
            report.failed, report.total
        ));
    }
    Ok(())
}

fn cmd_antiads_dns(args: &[&str], json_mode: bool) -> Result<(), String> {
    let sub = args
        .first()
        .copied()
        .ok_or("Missing `antiads dns` action: status | on --dry-run | apply | off | recover | serve")?;

    let mut adapter_override: Option<String> = None;
    let mut state_dir_override: Option<PathBuf> = None;
    let mut dry_run = false;
    let mut elevate = false;
    let mut force = false;
    let mut port: u16 = 53;
    let mut fallback_port: Option<u16> = Some(53535);
    let mut upstream_csv: Option<String> = None;
    let mut list_file: Option<String> = None;
    let mut duration_secs: Option<u64> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i] {
            "--dry-run" => dry_run = true,
            "--elevate" => elevate = true,
            "--force" => force = true,
            "--adapter" => {
                i += 1;
                adapter_override = Some(
                    args.get(i)
                        .ok_or("--adapter requires a network adapter name")?
                        .to_string(),
                );
            }
            "--state-dir" => {
                i += 1;
                state_dir_override = Some(PathBuf::from(
                    args.get(i).ok_or("--state-dir requires a directory path")?,
                ));
            }
            "--port" => {
                i += 1;
                let val = args.get(i).ok_or("--port requires a u16 port")?;
                port = val
                    .parse::<u16>()
                    .map_err(|_| format!("Invalid --port `{val}`"))?;
            }
            "--fallback-port" => {
                i += 1;
                let val = args
                    .get(i)
                    .ok_or("--fallback-port requires a u16 port or `none`")?;
                fallback_port = if val.eq_ignore_ascii_case("none") {
                    None
                } else {
                    Some(
                        val.parse::<u16>()
                            .map_err(|_| format!("Invalid --fallback-port `{val}`"))?,
                    )
                };
            }
            "--upstream" => {
                i += 1;
                upstream_csv = Some(
                    args.get(i)
                        .ok_or("--upstream requires comma-separated IPs")?
                        .to_string(),
                );
            }
            "--list" => {
                i += 1;
                list_file = Some(
                    args.get(i)
                        .ok_or("--list requires a filter file path")?
                        .to_string(),
                );
            }
            "--duration-secs" => {
                i += 1;
                let val = args
                    .get(i)
                    .ok_or("--duration-secs requires seconds")?;
                duration_secs = Some(
                    val.parse::<u64>()
                        .map_err(|_| format!("Invalid --duration-secs `{val}`"))?,
                );
            }
            other => {
                return Err(format!("Unknown `antiads dns {sub}` option `{other}`"));
            }
        }
        i += 1;
    }

    let state_root = state_dir_override.unwrap_or_else(resolve_antiads_dir);
    let executor = WindowsNetshExecutor;

    match sub {
        "status" => {
            let plan = build_dry_run_plan(adapter_override.as_deref(), &executor)
                .map_err(|e| e.to_string())?;
            let wal = read_wal(&state_root).map_err(|e| e.to_string())?;
            let port_53_free = probe_udp_port_available(std::net::Ipv4Addr::LOCALHOST, 53);
            let port_53535_free = probe_udp_port_available(std::net::Ipv4Addr::LOCALHOST, 53535);
            let doh = inspect_doh_bypass_risks();

            let state_label = if plan.already_pointing_to_loopback {
                if doh.bypass_detected {
                    "degraded (DoH/VPN bypass detected)"
                } else if !port_53_free {
                    "running (adapter=127.0.0.1/::1, port 53 bound)"
                } else {
                    "degraded (adapter points to 127.0.0.1 but no server listening on port 53)"
                }
            } else if doh.bypass_detected {
                "disabled (DoH/VPN bypass active)"
            } else {
                "disabled"
            };

            if json_mode {
                let payload = serde_json::json!({
                    "state": state_label,
                    "state_root": state_root.display().to_string(),
                    "adapter": plan.adapter_name,
                    "current_snapshot": plan.current_snapshot,
                    "chosen_upstream": plan.chosen_upstream,
                    "port_53_free": port_53_free,
                    "port_53535_free": port_53535_free,
                    "wal_pending": wal,
                    "doh_report": doh,
                });
                println!(
                    "{}",
                    serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?
                );
            } else {
                println!("DriveShift Anti-Ads Layer B DNS Status");
                println!("  State           : {state_label}");
                println!("  State root      : {}", state_root.display());
                println!("  Primary adapter : {}", plan.adapter_name);
                println!(
                    "  IPv4 DNS        : {} {:?}",
                    if plan.current_snapshot.ipv4_is_dhcp {
                        "DHCP"
                    } else {
                        "Static"
                    },
                    plan.current_snapshot.ipv4_servers
                );
                println!(
                    "  IPv6 DNS        : {} {:?}",
                    if plan.current_snapshot.ipv6_is_dhcp {
                        "DHCP"
                    } else {
                        "Static"
                    },
                    plan.current_snapshot.ipv6_servers
                );
                println!("  Planned upstream: {:?}", plan.chosen_upstream);
                println!(
                    "  Loopback ports  : 127.0.0.1:53 free={port_53_free}, :53535 free={port_53535_free}"
                );
                println!(
                    "  Pending WAL     : {}",
                    if let Some(w) = &wal {
                        format!(
                            "PRESENT (adapter={}, pid={}, created={})",
                            w.adapter_name, w.pid, w.created_at
                        )
                    } else {
                        "none".into()
                    }
                );
                println!("  DoH Bypass      : {}", doh.bypass_detected);
                if let Some(ref w) = doh.warning_vi {
                    println!("  WARNING         : {w}");
                }
                for p in &doh.probes {
                    println!(
                        "    - [{}] {} | path={} | value={}",
                        if p.bypasses_layer_b { "BYPASS" } else { "OK" },
                        p.source,
                        p.path,
                        p.detected_value
                    );
                }
            }
            Ok(())
        }
        "on" => {
            if !dry_run {
                return Err(
                    "Use `driveshift-cli antiads dns on --dry-run` to preview, or `driveshift-cli antiads dns apply` to write adapter DNS."
                        .into(),
                );
            }
            let plan = build_dry_run_plan(adapter_override.as_deref(), &executor)
                .map_err(|e| e.to_string())?;
            if json_mode {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&plan).map_err(|e| e.to_string())?
                );
            } else {
                println!("DriveShift Anti-Ads Layer B DNS Dry-Run (NO CHANGES WRITTEN)");
                println!("  Target adapter  : {}", plan.adapter_name);
                println!(
                    "  Current IPv4 DNS: {} {:?}",
                    if plan.current_snapshot.ipv4_is_dhcp {
                        "DHCP"
                    } else {
                        "Static"
                    },
                    plan.current_snapshot.ipv4_servers
                );
                println!(
                    "  Current IPv6 DNS: {} {:?}",
                    if plan.current_snapshot.ipv6_is_dhcp {
                        "DHCP"
                    } else {
                        "Static"
                    },
                    plan.current_snapshot.ipv6_servers
                );
                println!("  Upstream DNS    : {:?}", plan.chosen_upstream);
                println!(
                    "  Planned port    : {} (port 53 free={})",
                    plan.planned_listen_port, plan.port_53_available
                );
                println!(
                    "  Already applied : {}",
                    plan.already_pointing_to_loopback
                );
                println!("  WAL path        : {}", state_root.join("dns_pending.json").display());
                println!("  Would execute (apply):");
                for cmd in &plan.apply_commands {
                    println!("    {cmd}");
                }
                println!("  Would execute on rollback/off (restore):");
                for cmd in &plan.restore_commands {
                    println!("    {cmd}");
                }
                if let Some(ref w) = plan.doh_report.warning_vi {
                    println!("  DoH/VPN WARNING : {w}");
                }
            }
            Ok(())
        }
        "apply" => {
            let adapter = match adapter_override {
                Some(a) => a,
                None => select_primary_adapter(&executor).map_err(|e| e.to_string())?,
            };
            if elevate {
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                let helper_args = format!(
                    "antiads dns apply --adapter \"{adapter}\" --state-dir \"{}\"",
                    state_root.display()
                );
                drive_core::antiads::dns_sinkhole::launch_elevated_dns_helper(&exe, &helper_args)
                    .map_err(|e| e.to_string())?;
                println!("Launched elevated UAC DNS helper for adapter `{adapter}`.");
                return Ok(());
            }
            let report = apply_dns_with_wal(&state_root, &adapter, &executor)
                .map_err(|e| e.to_string())?;
            if json_mode {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
                );
            } else {
                println!("Outcome          : {:?}", report.outcome);
                println!("Adapter          : {}", report.adapter_name);
                println!("Message          : {}", report.message);
                println!("netsh invocations: {}", report.netsh_invocations);
                println!("WAL path         : {}", report.wal_path);
                println!("Upstream         : {:?}", report.upstream);
                if !report.manual_commands.is_empty() {
                    println!("Manual/Elevated commands:");
                    for c in &report.manual_commands {
                        println!("  {c}");
                    }
                }
            }
            match report.outcome {
                DnsApplyOutcome::Applied | DnsApplyOutcome::AlreadyApplied => Ok(()),
                DnsApplyOutcome::DegradedElevationRequired | DnsApplyOutcome::DegradedError => {
                    Err(format!("degraded: {}", report.message))
                }
            }
        }
        "off" => {
            if elevate {
                let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                let helper_args = format!(
                    "antiads dns off --state-dir \"{}\"",
                    state_root.display()
                );
                drive_core::antiads::dns_sinkhole::launch_elevated_dns_helper(&exe, &helper_args)
                    .map_err(|e| e.to_string())?;
                println!("Launched elevated UAC DNS restore helper.");
                return Ok(());
            }
            let report =
                disable_dns_and_restore(&state_root, &executor).map_err(|e| e.to_string())?;
            if json_mode {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
                );
            } else {
                println!("Restored     : {}", report.restored);
                println!("Already clean: {}", report.already_clean);
                println!("Message      : {}", report.message);
                for c in &report.commands {
                    println!("  {c}");
                }
            }
            Ok(())
        }
        "recover" => {
            let report = recover_pending_dns_on_startup(&state_root, &executor, force)
                .map_err(|e| e.to_string())?;
            if json_mode {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
                );
            } else if let Some(rep) = report {
                println!("WAL Recovery : {}", rep.message);
                for c in &rep.commands {
                    println!("  {c}");
                }
            } else {
                println!("WAL Recovery : no orphaned dns_pending.json to recover");
            }
            Ok(())
        }
        "serve" => {
            let policy = if let Some(ref path) = list_file {
                let txt = std::fs::read_to_string(path)
                    .map_err(|e| format!("Failed to read `{path}`: {e}"))?;
                Arc::new(DnsBlocklistPolicy::with_defaults_and_extra(&txt, &[]))
            } else {
                Arc::new(DnsBlocklistPolicy::with_defaults(&[]))
            };
            let raw_upstreams: Vec<String> = match upstream_csv {
                Some(csv) => csv
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect(),
                None => vec!["1.1.1.1".into(), "8.8.8.8".into()],
            };
            let upstream_ips = sanitize_upstream_ips(&raw_upstreams);
            let stats = Arc::new(DomainStatsTracker::new());

            let rt = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .map_err(|e| format!("Tokio runtime init failed: {e}"))?;

            rt.block_on(async move {
                let server = DnsSinkholeServer::start_with_logging(
                    std::net::Ipv4Addr::LOCALHOST,
                    port,
                    fallback_port,
                    true,
                    policy,
                    upstream_ips.clone(),
                    Arc::clone(&stats),
                    true,
                )
                .await
                .map_err(|e| e.to_string())?;

                println!(
                    "DNS_SINKHOLE_READY ipv4={} ipv6={:?} entries={} fallback={} upstream={:?}",
                    server.bound_ipv4(),
                    server.bound_ipv6(),
                    server.hickory_entries(),
                    server.port_53_fallback_used(),
                    upstream_ips
                );

                if let Some(secs) = duration_secs {
                    tokio::time::sleep(std::time::Duration::from_secs(secs)).await;
                } else {
                    let _ = tokio::signal::ctrl_c().await;
                }

                let snap = stats.snapshot();
                println!(
                    "DNS_SINKHOLE_STOPPING total_blocked={} by_domain={:?}",
                    snap.total_blocked, snap.by_domain
                );
                server.shutdown().await;
                Ok::<(), String>(())
            })
        }
        other => Err(format!(
            "Unknown `antiads dns` action `{other}` (expected status | on --dry-run | apply | off | recover | serve)."
        )),
    }
}

fn cmd_antiads_dns_apply(args: &[&str], json_mode: bool) -> Result<(), String> {
    let mut elevate = false;
    let mut elevated = false;
    let mut dry_run = false;
    let mut force = false;
    let mut adapter_override: Option<String> = None;
    let mut state_dir_override: Option<PathBuf> = None;
    let mut job_path: Option<PathBuf> = None;
    let mut result_path: Option<PathBuf> = None;
    let mut action = ElevatedDnsAction::Apply;
    let mut timeout_secs: u64 = 60;

    let mut i = 0;
    while i < args.len() {
        match args[i] {
            "--elevate" => elevate = true,
            "--elevated" => elevated = true,
            "--dry-run" => dry_run = true,
            "--force" => force = true,
            "--adapter" => {
                i += 1;
                adapter_override = Some(
                    args.get(i)
                        .ok_or("--adapter requires a network adapter name")?
                        .to_string(),
                );
            }
            "--state-dir" => {
                i += 1;
                state_dir_override = Some(PathBuf::from(
                    args.get(i).ok_or("--state-dir requires a directory path")?,
                ));
            }
            "--job" => {
                i += 1;
                job_path = Some(PathBuf::from(
                    args.get(i).ok_or("--job requires a JSON file path")?,
                ));
            }
            "--result" => {
                i += 1;
                result_path = Some(PathBuf::from(
                    args.get(i).ok_or("--result requires a JSON file path")?,
                ));
            }
            "--action" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or("--action requires apply | off | recover")?
                    .to_ascii_lowercase();
                action = match v.as_str() {
                    "apply" | "on" => ElevatedDnsAction::Apply,
                    "off" | "restore" => ElevatedDnsAction::Off,
                    "recover" => ElevatedDnsAction::Recover,
                    other => {
                        return Err(format!(
                            "Invalid --action `{other}` (expected apply | off | recover)"
                        ));
                    }
                };
            }
            "--timeout-secs" => {
                i += 1;
                let v = args
                    .get(i)
                    .ok_or("--timeout-secs requires a positive integer")?;
                timeout_secs = v
                    .parse::<u64>()
                    .map_err(|_| format!("Invalid --timeout-secs `{v}`"))?;
            }
            other => {
                return Err(format!("Unknown `antiads dns-apply` option `{other}`"));
            }
        }
        i += 1;
    }

    let state_root = state_dir_override.unwrap_or_else(resolve_antiads_dir);
    let executor = WindowsNetshExecutor;

    // Mode 1: Elevated worker (`--elevated --job <path> [--result <path>]`)
    if elevated {
        let jp = job_path
            .as_deref()
            .ok_or("`--elevated` requires `--job <job_json_path>`")?;
        let res = execute_elevated_dns_job(jp, result_path.as_deref(), &executor)
            .map_err(|e| e.to_string())?;
        if json_mode {
            println!(
                "{}",
                serde_json::to_string_pretty(&res).map_err(|e| e.to_string())?
            );
        } else {
            println!(
                "dns-apply (--elevated): ok={} already_applied={} adapter={} netsh_calls={} error={:?}",
                res.ok, res.already_applied, res.adapter, res.netsh_invocations, res.error
            );
        }
        return if res.ok {
            Ok(())
        } else {
            Err(res.error.unwrap_or_else(|| "elevated dns-apply failed".into()))
        };
    }

    // Mode 2: `--dry-run` (zero mutation; shows exact adapter, before snapshot, commands, job target)
    if dry_run {
        let plan = build_dry_run_plan(adapter_override.as_deref(), &executor)
            .map_err(|e| e.to_string())?;
        let res_path = result_path.unwrap_or_else(|| dns_apply_result_path(&state_root));
        if json_mode {
            let payload = serde_json::json!({
                "dry_run": true,
                "action": action,
                "elevate": elevate,
                "result_path": res_path.display().to_string(),
                "plan": plan,
            });
            println!(
                "{}",
                serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?
            );
        } else {
            println!(
                "DriveShift Anti-Ads `dns-apply --dry-run` (action={action:?}, elevate={elevate}, NO CHANGES WRITTEN)"
            );
            println!("  Adapter        : {}", plan.adapter_name);
            println!(
                "  Already applied: {}",
                plan.already_pointing_to_loopback
            );
            println!("  Result JSON    : {}", res_path.display());
            println!(
                "  Before IPv4    : {} {:?}",
                if plan.current_snapshot.ipv4_is_dhcp {
                    "DHCP"
                } else {
                    "Static"
                },
                plan.current_snapshot.ipv4_servers
            );
            println!(
                "  Before IPv6    : {} {:?}",
                if plan.current_snapshot.ipv6_is_dhcp {
                    "DHCP"
                } else {
                    "Static"
                },
                plan.current_snapshot.ipv6_servers
            );
            let cmds = match action {
                ElevatedDnsAction::Apply => &plan.apply_commands,
                ElevatedDnsAction::Off | ElevatedDnsAction::Recover => &plan.restore_commands,
            };
            println!("  Planned netsh commands:");
            for c in cmds {
                println!("    {c}");
            }
        }
        return Ok(());
    }

    let res_path = result_path.unwrap_or_else(|| dns_apply_result_path(&state_root));
    let job = DnsApplyJob {
        schema_version: 1,
        action,
        adapter_name: adapter_override,
        state_root: state_root.display().to_string(),
        result_path: res_path.display().to_string(),
        requested_pid: std::process::id(),
        force,
        created_at: format!("{}", std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)),
    };

    // Mode 3: `--elevate` -> ShellExecuteExW("runas") -> waits up to 60s for dns_apply_result.json
    let res = if elevate {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        run_elevated_dns_apply_via_uac(
            &exe,
            &job,
            std::time::Duration::from_secs(timeout_secs),
        )
        .map_err(|e| e.to_string())?
    } else {
        // Direct in-process execution (succeeds if already Administrator; writes result JSON either way).
        std::fs::create_dir_all(&state_root).map_err(|e| e.to_string())?;
        let tmp_job = state_root.join(format!("dns_apply_direct_{}.json", std::process::id()));
        let bytes = serde_json::to_vec_pretty(&job).map_err(|e| e.to_string())?;
        std::fs::write(&tmp_job, bytes).map_err(|e| e.to_string())?;
        execute_elevated_dns_job(&tmp_job, Some(&res_path), &executor)
            .map_err(|e| e.to_string())?
    };

    if json_mode {
        println!(
            "{}",
            serde_json::to_string_pretty(&res).map_err(|e| e.to_string())?
        );
    } else {
        if res.already_applied {
            println!("already applied (adapter={}, netsh_invocations=0)", res.adapter);
        }
        println!("Result file      : {}", res_path.display());
        println!("ok               : {}", res.ok);
        println!("action           : {:?}", res.action);
        println!("adapter          : {}", res.adapter);
        println!("netsh_invocations: {}", res.netsh_invocations);
        if let Some(ref b) = res.before {
            println!(
                "before           : IPv4({} {:?}) | IPv6({} {:?})",
                if b.ipv4_is_dhcp { "DHCP" } else { "Static" },
                b.ipv4_servers,
                if b.ipv6_is_dhcp { "DHCP" } else { "Static" },
                b.ipv6_servers
            );
        }
        if let Some(ref a) = res.after {
            println!(
                "after            : IPv4({} {:?}) | IPv6({} {:?})",
                if a.ipv4_is_dhcp { "DHCP" } else { "Static" },
                a.ipv4_servers,
                if a.ipv6_is_dhcp { "DHCP" } else { "Static" },
                a.ipv6_servers
            );
        }
        if let Some(ref err) = res.error {
            println!("error            : {err}");
        }
    }

    if res.ok {
        Ok(())
    } else {
        Err(res.error.unwrap_or_else(|| "dns-apply failed".into()))
    }
}

fn cmd_antiads_convert_list(args: &[&str], json_mode: bool) -> Result<(), String> {
    let input_file = args
        .first()
        .copied()
        .ok_or("Usage: driveshift-cli antiads convert-list <input_file> --out-dir <dir> [--bench] [--json]")?;

    let mut out_dir: Option<PathBuf> = None;
    let mut run_bench = false;

    let mut i = 1;
    while i < args.len() {
        match args[i] {
            "--out-dir" => {
                i += 1;
                out_dir = Some(PathBuf::from(
                    args.get(i).ok_or("--out-dir requires a directory path")?,
                ));
            }
            "--bench" => run_bench = true,
            other => {
                return Err(format!("Unknown `antiads convert-list` option `{other}`"));
            }
        }
        i += 1;
    }

    let target_dir = out_dir.unwrap_or_else(|| {
        Path::new(input_file)
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf()
    });
    let raw_text = std::fs::read_to_string(input_file)
        .map_err(|e| format!("Failed to read `{input_file}`: {e}"))?;

    let (conv, handler) = convert_adblock_to_domain_blocklist(&raw_text, &[])
        .map_err(|e| e.to_string())?;

    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("Tokio runtime init failed: {e}"))?;

    let bench_opt = rt
        .block_on(async {
            assert_no_protected_domain_blocked(&handler).await?;
            if run_bench {
                Ok::<_, drive_core::error::DriveShiftError>(Some(
                    benchmark_blocklist_queries(&handler, &conv.domains, profile).await,
                ))
            } else {
                Ok(None)
            }
        })
        .map_err(|e| e.to_string())?;

    let report_md =
        format_coverage_report_md(input_file, &conv.breakdown, None, bench_opt.as_ref());
    let (list_path, report_path) =
        write_listgen_outputs(&target_dir, &conv, &report_md).map_err(|e| e.to_string())?;

    if json_mode {
        let payload = serde_json::json!({
            "input": input_file,
            "blocklist_path": list_path.display().to_string(),
            "report_path": report_path.display().to_string(),
            "breakdown": conv.breakdown,
            "bench": bench_opt,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?
        );
    } else {
        println!("{report_md}");
        println!("WROTE_BLOCKLIST={}", list_path.display());
        println!("WROTE_REPORT={}", report_path.display());
    }
    Ok(())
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
  antiads test-core <file> [--cache-dir <DIR>]  Run Layer A (adblock-rust) 30-case suite or single URL check
        [--whitelist <CSV>] [--check <U> <S> <T>] [--debug-rules] [--json]
  antiads test-dns [--list <FILE>] [--json]     Run Layer B DNS 40-domain verification table
  antiads dns status [--adapter <NAME>] [--json] Show real adapter DNS, port 53, WAL & DoH bypass scan
  antiads dns on --dry-run [--adapter <NAME>]   Preview exact netsh IPv4/IPv6 apply & restore commands
  antiads dns apply [--adapter <NAME>] [--elevate] Apply dual-stack 127.0.0.1/::1 with WAL & idempotency
  antiads dns off [--elevate] [--json]          Restore original adapter DNS & remove dns_pending.json
  antiads dns recover [--force] [--json]        Recover orphaned dns_pending.json WAL on startup
  antiads dns serve [--port 53] [--duration-secs N] Run live hickory-server 0.26.4 loopback DNS sinkhole
  antiads dns-apply [--elevate|--dry-run] [--action apply|off|recover] [--adapter <NAME>]
        UAC helper (`ShellExecuteExW` runas) writing `%APPDATA%\\DriveShift\\antiads\\dns_apply_result.json`
  antiads convert-list <file> --out-dir <DIR> [--bench] [--json]
        Convert EasyList/EasyPrivacy/uAssets -> `antiads-domain-blocklist.txt` + `coverage-report.md`

GLOBAL OPTIONS:
  --json                                        Output machine-readable JSON
  -V, --version                                 Print version
  -h, --help                                    Print help"
    );
}

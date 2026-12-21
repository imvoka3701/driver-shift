//! Sprint 1 (v4.2) Hard Real-Machine Battle Tests for AI Vibe-Coding & Project Deep Cleaner.
//! Verifies Gate 2 (Adversarial Red-Block), Gate 3 (Real-Machine Live Scan), and Gate 4 (Live WOF + Purge).

use std::fs;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

use drive_core::ai_cleaner::{
    execute_ai_coding_clean, scan_ai_coding_footprint, AiCleanMode,
};

#[test]
fn gate2_adversarial_red_block_and_non_build_purge_refusal() {
    let tmp = tempfile::tempdir().unwrap();
    let env_file = tmp.path().join(".env");
    let mcp = tmp.path().join("mcp_config.json");
    let skill = tmp.path().join("SKILL.md");
    let git_dir = tmp.path().join(".git");
    let user_docs = tmp.path().join("my_important_notes");
    let dir_with_env = tmp.path().join("cache"); // Innocent name, but contains `.env` inside!
    let active_brain = tmp
        .path()
        .join(".gemini")
        .join("antigravity")
        .join("brain")
        .join("conv-live-0001")
        .join("scratch");

    fs::write(&env_file, b"OPENAI_API_KEY=sk-live-secret").unwrap();
    fs::write(&mcp, b"{\"mcpServers\":{}}").unwrap();
    fs::write(&skill, b"# Critical Skill").unwrap();
    fs::create_dir_all(&git_dir).unwrap();
    fs::write(git_dir.join("HEAD"), b"ref: refs/heads/main\n").unwrap();
    fs::create_dir_all(&user_docs).unwrap();
    fs::write(user_docs.join("thesis.txt"), b"important work").unwrap();
    fs::create_dir_all(&dir_with_env).unwrap();
    fs::write(dir_with_env.join(".env"), b"DB_PASS=12345").unwrap();
    fs::create_dir_all(&active_brain).unwrap();
    fs::write(active_brain.join("tmp.txt"), b"active session data").unwrap();

    let cancel = Arc::new(AtomicBool::new(false));

    // 1. Force Recycle on Red-Block secrets, .git, folder containing .env, and active <24h AI brain session
    let targets = vec![
        env_file.display().to_string(),
        mcp.display().to_string(),
        skill.display().to_string(),
        git_dir.display().to_string(),
        dir_with_env.display().to_string(),
        active_brain.display().to_string(),
    ];
    let rep = execute_ai_coding_clean(&targets, AiCleanMode::Recycle, &cancel).unwrap();
    println!(
        "[GATE2 RED_BLOCK] cleaned={} | blocked={} | codes={:?}",
        rep.cleaned_count,
        rep.blocked_count,
        rep.outcomes.iter().map(|o| o.code.as_str()).collect::<Vec<_>>()
    );
    assert_eq!(rep.cleaned_count, 0);
    assert_eq!(rep.blocked_count, targets.len());
    assert!(env_file.exists());
    assert!(mcp.exists());
    assert!(skill.exists());
    assert!(git_dir.exists());
    assert!(dir_with_env.join(".env").exists());
    assert!(active_brain.join("tmp.txt").exists());

    // 2. Force Fast PurgeBuild on an arbitrary non-build user folder -> MUST refuse!
    let purge_rep = execute_ai_coding_clean(
        &[user_docs.display().to_string()],
        AiCleanMode::PurgeBuild,
        &cancel,
    )
    .unwrap();
    assert_eq!(purge_rep.cleaned_count, 0);
    assert_eq!(purge_rep.blocked_count, 1);
    assert_eq!(purge_rep.outcomes[0].code, "FAST_PURGE_NOT_ALLOWED");
    assert!(user_docs.join("thesis.txt").exists());
}

#[test]
fn gate3_live_real_machine_ai_footprint_scan_read_only() {
    let cancel = Arc::new(AtomicBool::new(false));
    let t0 = Instant::now();
    let rep = scan_ai_coding_footprint(None, Some(14), &cancel)
        .expect("Live AI coding footprint scan must succeed on Windows 11");
    let elapsed_ms = t0.elapsed().as_millis();

    let total_gb = rep.total_reclaimable_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    let green_gb = rep.green_safe_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    let amber_gb = rep.amber_review_bytes as f64 / (1024.0 * 1024.0 * 1024.0);

    println!(
        "[GATE3 LIVE_SCAN] elapsed={elapsed_ms}ms | items={} | total={total_gb:.2}GB (green={green_gb:.2}GB, amber={amber_gb:.2}GB) | shielded={} (active_sessions={})",
        rep.items.len(),
        rep.protected_summary.protected_items_skipped,
        rep.protected_summary.active_sessions_protected
    );
    println!(
        "[GATE3 SHIELDED_EXAMPLES] {:?}",
        rep.protected_summary.red_block_examples
    );
    for (idx, item) in rep.items.iter().take(15).enumerate() {
        let mb = item.size_bytes as f64 / (1024.0 * 1024.0);
        println!(
            "  #{:02} [{:?} | {:?}] {:.1} MB ({} files, {}d idle, locked={}) | {} -> {}",
            idx + 1,
            item.tier,
            item.ecosystem,
            mb,
            item.file_count,
            item.last_active_days,
            item.is_active_locked,
            item.title,
            item.path
        );
    }

    // Critical safety check: active conversation `9965fad4-62d6-4acb-a2dc-009479872410` MUST NEVER appear in cleanable items!
    let leaked_active = rep
        .items
        .iter()
        .any(|i| i.path.to_ascii_lowercase().contains("9965fad4-62d6-4acb-a2dc-009479872410"));
    assert!(
        !leaked_active,
        "CRITICAL: Active running Antigravity conversation MUST be protected (<24h)!"
    );
    assert!(
        rep.protected_summary.active_sessions_protected >= 1,
        "Must detect and shield at least 1 active Antigravity session"
    );
    assert!(
        rep.total_reclaimable_bytes > 0,
        "Expected real AI/project build artifacts on this dev machine"
    );
}

#[test]
fn gate4_live_wof_compression_and_fast_build_purge_isolated() {
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("demo_ai_app");
    let nm = proj.join("node_modules");
    let inc = proj.join("target").join("debug").join("incremental");
    let src = proj.join("src");
    fs::create_dir_all(&nm).unwrap();
    fs::create_dir_all(&inc).unwrap();
    fs::create_dir_all(&src).unwrap();
    fs::write(proj.join("Cargo.toml"), b"[package]\nname=\"demo\"\n").unwrap();
    fs::write(proj.join("package.json"), b"{\"name\":\"demo\"}").unwrap();
    fs::write(src.join("main.rs"), b"fn main() {}").unwrap();
    fs::write(proj.join(".env"), b"SECRET=keep_me").unwrap();

    // Create highly compressible JS/JSON payloads inside node_modules (4 MiB)
    let payload = "export const helloWorldAiModule = 'DriveShift WOF transparent compression test';\n"
        .repeat(50_000);
    fs::write(nm.join("bundle.js"), payload.as_bytes()).unwrap();
    fs::write(inc.join("dep_graph.bin"), vec![0x42u8; 2 * 1024 * 1024]).unwrap();

    let cancel = Arc::new(AtomicBool::new(false));

    // 1. Transparent NTFS WOF compression on node_modules -> saves real disk bytes, keeps 100% readable!
    let wof_rep = execute_ai_coding_clean(
        &[nm.display().to_string()],
        AiCleanMode::CompressWof,
        &cancel,
    )
    .unwrap();
    println!(
        "[GATE4 WOF_COMPRESS] cleaned={} | saved={}B | duration={}ms | msg={}",
        wof_rep.cleaned_count, wof_rep.freed_bytes, wof_rep.duration_ms, wof_rep.message_vi
    );
    assert_eq!(wof_rep.cleaned_count, 1);
    assert!(wof_rep.freed_bytes > 0, "NTFS WOF must reclaim real physical bytes on compressible JS");
    assert_eq!(fs::read(nm.join("bundle.js")).unwrap(), payload.as_bytes());

    // 2. Fast parallel PurgeBuild on target\debug\incremental -> deletes cleanly, leaves src + .env untouched!
    let purge_rep = execute_ai_coding_clean(
        &[inc.display().to_string()],
        AiCleanMode::PurgeBuild,
        &cancel,
    )
    .unwrap();
    println!(
        "[GATE4 FAST_PURGE] cleaned={} | freed={}B | files={} | duration={}ms",
        purge_rep.cleaned_count,
        purge_rep.freed_bytes,
        purge_rep.deleted_files,
        purge_rep.duration_ms
    );
    assert_eq!(purge_rep.cleaned_count, 1);
    assert!(!inc.exists());
    assert!(src.join("main.rs").exists());
    assert!(proj.join(".env").exists());
}

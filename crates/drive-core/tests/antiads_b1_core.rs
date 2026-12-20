//! Batch B1 — Layer A Core Engine (`adblock-rust 0.13.7`) 30-Case Fixed Test Suite.
//!
//! Strictly covers:
//! - 10 ad-blocking vectors (web ads + YouTube ad endpoints)
//! - 6 tracker-blocking vectors
//! - 2 `$redirect` neutralizer vectors (`noopjs`, `1x1.gif`)
//! - 4 allowlist (`@@`) & user domain whitelist vectors
//! - 4 shared / legitimate domain protection vectors (NEVER block `googlevideo.com`, `ytimg.com`, `gstatic.com`, VN banks)
//! - 2 malformed / hostile syntax & URL resilience vectors (zero panic)
//! - 2 binary SHA-256 cache + versioned config idempotency/migration vectors

use std::fs;
use std::path::PathBuf;

use drive_core::antiads::config::{
    load_or_init_config, migrate_config_value, save_config_idempotent, AntiAdsConfig,
    ConfigWriteOutcome, CONFIG_SCHEMA_VERSION,
};
use drive_core::antiads::core_engine::{run_fixed_30_suite, CoreEngine, Decision};
use tempfile::TempDir;

fn baseline_filter_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join("antiads")
        .join("baseline_filters.txt")
}

fn build_baseline_engine() -> CoreEngine {
    let whitelist = vec!["whitelisted-site.example.org".to_string()];
    CoreEngine::from_file_with_cache(&baseline_filter_path(), &whitelist, None)
        .expect("baseline_filters.txt must compile cleanly")
}

// ============================================================================
// 01–10: Web Ads & YouTube Ad Telemetry Endpoints
// ============================================================================

#[test]
fn antiads_b1_core_01_blocks_doubleclick_gpt_script() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check(
            "https://securepubads.g.doubleclick.net/tag/js/gpt.js",
            "https://vnexpress.net/",
            "script",
        ),
        Decision::Block
    );
}

#[test]
fn antiads_b1_core_02_blocks_googlesyndication_adsbygoogle() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check(
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            "https://tuoitre.vn/",
            "script",
        ),
        Decision::Block
    );
}

#[test]
fn antiads_b1_core_03_blocks_adservice_google() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check(
            "https://adservice.google.com/adsid/integrator.js",
            "https://dantri.com.vn/",
            "script",
        ),
        Decision::Block
    );
}

#[test]
fn antiads_b1_core_04_blocks_youtube_pagead_endpoint() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check(
            "https://www.youtube.com/pagead/interaction/?ai=abc",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "xmlhttprequest",
        ),
        Decision::Block
    );
}

#[test]
fn antiads_b1_core_05_blocks_youtube_api_stats_ads() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check(
            "https://www.youtube.com/api/stats/ads?ns=yt&el=adunit",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "ping",
        ),
        Decision::Block
    );
}

#[test]
fn antiads_b1_core_06_blocks_youtube_ptracking() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check(
            "https://www.youtube.com/ptracking?pltype=adhost",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "xmlhttprequest",
        ),
        Decision::Block
    );
}

#[test]
fn antiads_b1_core_07_blocks_taboola_widget() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check(
            "https://cdn.taboola.com/libtrc/impl.2026.js",
            "https://news.example.com/article",
            "script",
        ),
        Decision::Block
    );
}

#[test]
fn antiads_b1_core_08_blocks_outbrain_widget() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check(
            "https://widgets.outbrain.com/outbrain.js",
            "https://news.example.com/article",
            "script",
        ),
        Decision::Block
    );
}

#[test]
fn antiads_b1_core_09_blocks_vn_admicro_script() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check(
            "https://static.admicro.vn/core/admcore.js",
            "https://kenh14.vn/",
            "script",
        ),
        Decision::Block
    );
}

#[test]
fn antiads_b1_core_10_blocks_popads_popup_script() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check(
            "https://c1.popads.net/pop.js",
            "https://free-stream.example.org/",
            "script",
        ),
        Decision::Block
    );
}

// ============================================================================
// 11–16: Trackers & Telemetry Beacons
// ============================================================================

#[test]
fn antiads_b1_core_11_blocks_google_analytics_collect() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check(
            "https://www.google-analytics.com/g/collect?v=2",
            "https://shop.example.com/",
            "xmlhttprequest",
        ),
        Decision::Block
    );
}

#[test]
fn antiads_b1_core_12_blocks_facebook_fbevents_tracker() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check(
            "https://connect.facebook.net/en_US/fbevents.js",
            "https://shop.example.com/",
            "script",
        ),
        Decision::Block
    );
}

#[test]
fn antiads_b1_core_13_blocks_hotjar_recording_script() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check(
            "https://static.hotjar.com/c/hotjar-12345.js",
            "https://blog.example.com/",
            "script",
        ),
        Decision::Block
    );
}

#[test]
fn antiads_b1_core_14_blocks_mixpanel_telemetry() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check(
            "https://api-js.mixpanel.com/track/",
            "https://app.example.com/",
            "xmlhttprequest",
        ),
        Decision::Block
    );
}

#[test]
fn antiads_b1_core_15_blocks_scorecardresearch_beacon() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check(
            "https://sb.scorecardresearch.com/beacon.js",
            "https://news.example.com/",
            "script",
        ),
        Decision::Block
    );
}

#[test]
fn antiads_b1_core_16_blocks_tiktok_pixel_tracker() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check(
            "https://analytics.tiktok.com/i18n/pixel/events.js",
            "https://shop.example.com/",
            "script",
        ),
        Decision::Block
    );
}

// ============================================================================
// 17–18: Neutral `$redirect` Resource Replacements
// ============================================================================

#[test]
fn antiads_b1_core_17_redirects_ima3_to_noopjs() {
    let engine = build_baseline_engine();
    match engine.check(
        "https://imasdk.googleapis.com/js/sdkloader/ima3.js",
        "https://video.example.com/",
        "script",
    ) {
        Decision::Redirect(payload) => {
            assert!(
                payload.starts_with("data:application/javascript;base64,"),
                "unexpected redirect payload: {payload}"
            );
        }
        other => panic!("expected Decision::Redirect for ima3.js, got {other:?}"),
    }
}

#[test]
fn antiads_b1_core_18_redirects_tracking_pixel_to_1x1_gif() {
    let engine = build_baseline_engine();
    match engine.check(
        "https://pixel.adsafeprotected.com/rfw/st/1234/pixel.gif",
        "https://news.example.com/",
        "image",
    ) {
        Decision::Redirect(payload) => {
            assert!(
                payload.starts_with("data:image/gif;base64,"),
                "unexpected redirect payload: {payload}"
            );
        }
        other => panic!("expected Decision::Redirect for pixel.gif, got {other:?}"),
    }
}

// ============================================================================
// 19–22: Explicit `@@` Exception Rules & User Domain Whitelist
// ============================================================================

#[test]
fn antiads_b1_core_19_exception_rule_overrides_doubleclick_block() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check(
            "https://securepubads.g.doubleclick.net/allowed-healthcheck.js",
            "https://partner.example.com/",
            "script",
        ),
        Decision::Allow
    );
}

#[test]
fn antiads_b1_core_20_standalone_exception_rule_allows_trusted_cdn() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check(
            "https://trusted-consent.example.com/cmp.js",
            "https://news.example.com/",
            "script",
        ),
        Decision::Allow
    );
}

#[test]
fn antiads_b1_core_21_user_whitelist_allows_ad_on_whitelisted_domain() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check(
            "https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js",
            "https://whitelisted-site.example.org/page",
            "script",
        ),
        Decision::Allow
    );
}

#[test]
fn antiads_b1_core_22_user_whitelist_covers_subdomain() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check(
            "https://www.google-analytics.com/g/collect?v=2",
            "https://sub.whitelisted-site.example.org/",
            "xmlhttprequest",
        ),
        Decision::Allow
    );
}

// ============================================================================
// 23–26: Shared & Legitimate Domains MUST NEVER BE BLOCKED
// ============================================================================

#[test]
fn antiads_b1_core_23_never_blocks_shared_googlevideo_playback() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check(
            "https://rr3---sn-8pxuuxa-nboz.googlevideo.com/videoplayback?id=123",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "media",
        ),
        Decision::None
    );
}

#[test]
fn antiads_b1_core_24_never_blocks_youtube_watch_and_ytimg() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check(
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com/",
            "document",
        ),
        Decision::None
    );
    assert_eq!(
        engine.check(
            "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg",
            "https://www.youtube.com/",
            "image",
        ),
        Decision::None
    );
}

#[test]
fn antiads_b1_core_25_never_blocks_gstatic_and_fonts_googleapis() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check(
            "https://fonts.gstatic.com/s/inter/v18/inter.woff2",
            "https://docs.example.com/",
            "font",
        ),
        Decision::None
    );
    assert_eq!(
        engine.check(
            "https://fonts.googleapis.com/css2?family=Inter",
            "https://docs.example.com/",
            "stylesheet",
        ),
        Decision::None
    );
}

#[test]
fn antiads_b1_core_26_never_blocks_legitimate_vn_banking_api() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check(
            "https://vcbdigibank.vietcombank.com.vn/api/auth/login",
            "https://vcbdigibank.vietcombank.com.vn/",
            "xmlhttprequest",
        ),
        Decision::None
    );
}

// ============================================================================
// 27–28: Malformed / Hostile Filter Syntax & URL Inputs (Zero Panic)
// ============================================================================

#[test]
fn antiads_b1_core_27_malformed_filter_rules_do_not_panic_and_keep_valid_rules() {
    let hostile_list = "\
[Adblock Plus 2.0]
! Comment line
||good-ad-rule.example.com^
/[unclosed-regex-group(
||bad-option.example.com^$nonexistent_option_xyz=123
##:has(:invalid-selector[[[
@@@$$$$$////
\0\0\0invalid-null-line
||another-tracker.example.net^$script
";
    let engine = CoreEngine::compile_with_cache(hostile_list, &[], None)
        .expect("malformed filter rules must not fail or panic");
    assert!(
        engine.stats().skipped_malformed_count > 0,
        "expected malformed filter lines to be counted, got {:?}",
        engine.stats()
    );
    assert!(engine.stats().valid_rule_count >= 2);
    assert_eq!(
        engine.check(
            "https://good-ad-rule.example.com/ad.js",
            "https://news.example.org/",
            "script",
        ),
        Decision::Block
    );
    assert_eq!(
        engine.check(
            "https://another-tracker.example.net/t.js",
            "https://news.example.org/",
            "script",
        ),
        Decision::Block
    );
}

#[test]
fn antiads_b1_core_28_malformed_and_empty_urls_never_panic() {
    let engine = build_baseline_engine();
    assert_eq!(
        engine.check("", "https://example.com/", "script"),
        Decision::None
    );
    assert_eq!(
        engine.check("   ", "", "script"),
        Decision::None
    );
    assert_eq!(
        engine.check("not-a-valid-url-::://///\0bad", "???", "unknown_type"),
        Decision::None
    );
    assert_eq!(
        engine.check("http://", "https://example.com/", "image"),
        Decision::None
    );
}

// ============================================================================
// 29–30: SHA-256 Binary Cache Lifecycle, Config Idempotency & Full 30-Vector Suite
// ============================================================================

#[test]
fn antiads_b1_core_29_sha256_binary_cache_hit_invalidation_and_corrupt_recovery() {
    let tmp = TempDir::new().expect("tempdir");
    let cache_dir = tmp.path().join("cache");
    let filter_text = fs::read_to_string(baseline_filter_path()).expect("read baseline");
    let wl = vec!["whitelisted-site.example.org".to_string()];

    // 1st compile: cache miss -> writes <sha256>.dat
    let first = CoreEngine::compile_with_cache(&filter_text, &wl, Some(&cache_dir))
        .expect("1st compile");
    assert!(!first.stats().from_cache, "1st compile must be a cache miss");
    let cache_file = first.cache_file_path(&cache_dir);
    assert!(cache_file.is_file(), "binary cache file must exist on disk");
    assert!(first.stats().cache_bytes > 0);

    // 2nd compile with identical inputs: cache hit!
    let second = CoreEngine::compile_with_cache(&filter_text, &wl, Some(&cache_dir))
        .expect("2nd compile");
    assert!(second.stats().from_cache, "2nd compile must hit binary cache");
    assert_eq!(
        first.stats().cache_key_sha256,
        second.stats().cache_key_sha256
    );
    assert_eq!(
        second.check(
            "https://securepubads.g.doubleclick.net/tag/js/gpt.js",
            "https://vnexpress.net/",
            "script",
        ),
        Decision::Block
    );
    // Redirect resources must still work after deserializing from binary cache.
    match second.check(
        "https://imasdk.googleapis.com/js/sdkloader/ima3.js",
        "https://video.example.com/",
        "script",
    ) {
        Decision::Redirect(body) => assert!(body.starts_with("data:application/javascript;base64,")),
        other => panic!("redirect broke after cache reload: {other:?}"),
    }

    // Mutating filter list produces a new SHA-256 key and recompiles.
    let updated_text = format!("{filter_text}\n||newly-added-ad.example.org^\n");
    let third = CoreEngine::compile_with_cache(&updated_text, &wl, Some(&cache_dir))
        .expect("3rd compile");
    assert!(!third.stats().from_cache);
    assert_ne!(
        first.stats().cache_key_sha256,
        third.stats().cache_key_sha256
    );
    assert_eq!(
        third.check(
            "https://newly-added-ad.example.org/banner.js",
            "https://site.example.com/",
            "script",
        ),
        Decision::Block
    );

    // Corrupting the cached .dat file must auto-recover by recompiling without panicking.
    fs::write(&cache_file, b"CORRUPT_BINARY_BLOB_NOT_ADBLOCK").expect("corrupt cache");
    let recovered = CoreEngine::compile_with_cache(&filter_text, &wl, Some(&cache_dir))
        .expect("corrupt cache must recover cleanly");
    assert!(!recovered.stats().from_cache, "corrupt blob must recompile");
    assert_eq!(
        recovered.check(
            "https://securepubads.g.doubleclick.net/tag/js/gpt.js",
            "https://vnexpress.net/",
            "script",
        ),
        Decision::Block
    );
}

#[test]
fn antiads_b1_core_30_config_idempotency_migration_cosmetic_and_fixed_30_suite() {
    let tmp = TempDir::new().expect("tempdir");
    let state_root = tmp.path().join("antiads");

    // 1. Default config enforces D5 (MITM OFF, A/B/D ON) and writes idempotently (L8).
    let cfg = AntiAdsConfig::default();
    assert_eq!(cfg.schema_version, CONFIG_SCHEMA_VERSION);
    assert!(cfg.master_enabled);
    assert!(cfg.layers.core && cfg.layers.dns && cfg.layers.extension);
    assert!(!cfg.layers.mitm, "D5: MITM must NEVER be enabled by default");

    assert_eq!(
        save_config_idempotent(&state_root, &cfg).expect("1st save"),
        ConfigWriteOutcome::Updated
    );
    assert_eq!(
        save_config_idempotent(&state_root, &cfg).expect("2nd save"),
        ConfigWriteOutcome::AlreadyApplied
    );
    let loaded = load_or_init_config(&state_root).expect("load saved config");
    assert_eq!(loaded, cfg);

    // 2. Legacy v0 config migrates safely and keeps MITM false.
    let legacy = serde_json::json!({
        "master_enabled": true,
        "layers": { "core": true, "dns": true, "extension": true },
        "whitelist": ["example.com"]
    });
    let migrated = migrate_config_value(legacy).expect("migrate legacy v0");
    assert_eq!(migrated.schema_version, CONFIG_SCHEMA_VERSION);
    assert!(!migrated.layers.mitm);
    assert_eq!(migrated.whitelist, vec!["example.com".to_string()]);

    // 3. Cosmetic selectors work on YouTube and are suppressed on whitelisted domains.
    let engine = build_baseline_engine();
    let yt_selectors = engine.cosmetic_selectors("https://www.youtube.com/watch?v=dQw4w9WgXcQ");
    assert!(
        yt_selectors.iter().any(|s| s == "ytd-ad-slot-renderer"),
        "expected YouTube cosmetic selector, got {yt_selectors:?}"
    );
    assert!(
        engine
            .cosmetic_selectors("https://whitelisted-site.example.org/article")
            .is_empty(),
        "whitelisted site must not receive cosmetic hiding selectors"
    );

    // 4. Full canonical 30-vector self-test suite passes 30/30.
    let report = run_fixed_30_suite(&engine);
    assert_eq!(report.total, 30);
    assert_eq!(
        report.failed, 0,
        "failed fixed vectors: {:?}",
        report
            .cases
            .iter()
            .filter(|c| !c.passed)
            .collect::<Vec<_>>()
    );
    assert_eq!(report.passed, 30);
}

// ============================================================================
// P2 Real-List Benchmark (`#[ignore]`): reads `ANTIADS_BENCH_LIST` env var
// ============================================================================

#[cfg(windows)]
fn current_process_rss_bytes() -> (usize, usize) {
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::GetCurrentProcess;

    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let ok = unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        )
    };
    if ok.is_ok() {
        (counters.WorkingSetSize, counters.PeakWorkingSetSize)
    } else {
        (0, 0)
    }
}

#[cfg(not(windows))]
fn current_process_rss_bytes() -> (usize, usize) {
    (0, 0)
}

/// Real-world benchmark against EasyList + EasyPrivacy + uAssets (merged `.txt` file).
/// Run via:
///   $env:ANTIADS_BENCH_LIST = '<path-to-merged-list.txt>'
///   cargo test -p drive-core antiads_b1_bench -- --ignored --nocapture
#[test]
#[ignore = "Requires ANTIADS_BENCH_LIST env var pointing to a real filter list .txt file"]
fn antiads_b1_bench() {
    use adblock::lists::{parse_filter, FilterSet, ParseOptions};
    use adblock::request::Request;
    use adblock::Engine;
    use std::time::Instant;

    let list_path = std::env::var("ANTIADS_BENCH_LIST")
        .expect("Set ANTIADS_BENCH_LIST=<path to real filter list .txt> before running antiads_b1_bench");
    let raw_text = fs::read_to_string(&list_path)
        .unwrap_or_else(|e| panic!("Failed to read ANTIADS_BENCH_LIST `{list_path}`: {e}"));
    let total_lines = raw_text.lines().count();
    let raw_bytes = raw_text.len();

    // Measure rule parse counts directly with adblock::lists::parse_filter (no double-counting comments).
    let mut parsed_ok = 0usize;
    let mut skipped_err = 0usize;
    let mut comments_or_empty = 0usize;
    for raw_line in raw_text.lines() {
        let line = raw_line.trim();
        if line.is_empty()
            || line.starts_with('!')
            || (line.starts_with('[') && line.ends_with(']'))
        {
            comments_or_empty += 1;
            continue;
        }
        match parse_filter(line, false, ParseOptions::default()) {
            Ok(_) => parsed_ok += 1,
            Err(_) => skipped_err += 1,
        }
    }

    let (rss_before, peak_before) = current_process_rss_bytes();

    // 1. Measure FilterSet::add_filter_list + Engine::new_with_filter_set (production debug=false).
    let t_compile = Instant::now();
    let mut filter_set = FilterSet::new(false);
    filter_set.add_filter_list(raw_text, ParseOptions::default());
    let engine = Engine::new_with_filter_set(filter_set);
    let compile_ms = t_compile.elapsed().as_millis();

    // Keep engine live & verify a real request match while measuring RAM.
    let probe_req = Request::new(
        "https://securepubads.g.doubleclick.net/tag/js/gpt.js",
        "https://vnexpress.net/",
        "script",
        "get",
    )
    .expect("valid probe request");
    let probe_res = engine.check_network_request(&probe_req);
    assert!(
        probe_res.should_block(),
        "real merged filter list must block doubleclick gpt.js"
    );

    let (rss_holding, peak_holding) = current_process_rss_bytes();

    // 3. Measure serialized binary cache size via Engine::serialize() (adblock 0.13.7 API).
    let t_ser = Instant::now();
    let serialized = engine.serialize();
    let ser_ms = t_ser.elapsed().as_millis();
    let cache_bytes = serialized.len();

    // Also measure warm binary cache deserialize speed.
    let t_deser = Instant::now();
    let mut reloaded = Engine::default();
    reloaded
        .deserialize(&serialized)
        .expect("deserialize real binary cache");
    let deser_ms = t_deser.elapsed().as_millis();
    assert!(reloaded.check_network_request(&probe_req).should_block());

    let (rss_after_all, peak_after_all) = current_process_rss_bytes();

    let rss_delta_mb = rss_holding.saturating_sub(rss_before) as f64 / (1024.0 * 1024.0);
    let peak_delta_mb = peak_holding.saturating_sub(peak_before) as f64 / (1024.0 * 1024.0);
    let cache_mb = cache_bytes as f64 / (1024.0 * 1024.0);

    println!("=== P2 REAL FILTER LIST BENCHMARK (adblock 0.13.7, FilterSet::new(false)) ===");
    println!("Input file                : {list_path} ({raw_bytes} bytes, {total_lines} lines)");
    println!("1. Compile time (add+new) : {compile_ms} ms");
    println!(
        "2. Rules parsed / skipped : {parsed_ok} parsed OK / {skipped_err} skipped (comments/empty: {comments_or_empty})"
    );
    println!("3. Cache binary size      : {cache_bytes} bytes ({cache_mb:.2} MB) [serialize={ser_ms} ms, deserialize={deser_ms} ms]");
    println!(
        "4. RSS while holding eng  : WorkingSet +{rss_delta_mb:.2} MB (before={:.2} MB -> holding={:.2} MB), PeakWorkingSet +{peak_delta_mb:.2} MB (peak_holding={:.2} MB, peak_after_reload={:.2} MB)",
        rss_before as f64 / (1024.0 * 1024.0),
        rss_holding as f64 / (1024.0 * 1024.0),
        peak_holding as f64 / (1024.0 * 1024.0),
        peak_after_all as f64 / (1024.0 * 1024.0),
    );
    println!(
        "THRESHOLD CHECK (>3000ms or >40MB): compile_exceeds_3000ms={}, cache_exceeds_40MB={}",
        compile_ms > 3000,
        cache_bytes > 40 * 1024 * 1024
    );
    let _ = rss_after_all;
    drop(reloaded);
    drop(engine);
}

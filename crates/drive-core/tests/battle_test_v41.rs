//! Hard real-machine battle tests for DriveShift v4.1.0 features (ZERO mocks, real Win32/OS/HTTPS).
//! Run with: `cargo test -p drive-core --test battle_test_v41 -- --nocapture --test-threads=1`

use std::time::Instant;

use drive_core::antiads::app_updater::check_github_app_update;
use drive_core::antiads::media_prune::{
    classify_selective_mitm_host, classify_soundcloud_request, classify_spotify_web_request,
    is_browser_connect_user_agent, prune_soundcloud_json, SelectiveMitmPlatform,
};
use drive_core::antiads::youtube_prune::{
    prune_youtube_api_body, prune_youtube_watch_html,
};
use drive_core::disk_driver::scan_whql_driver_updates;
use drive_core::privacy_shield::{
    audit_privacy_shield, remove_curated_bloatware, revert_privacy_rule,
};
use drive_core::sys_monitor::trim_ram_smart;

#[test]
fn battle_1_smart_ram_trim_live_os() {
    let t0 = Instant::now();
    let rep = trim_ram_smart().expect("trim_ram_smart must succeed on Windows");
    let elapsed_ms = t0.elapsed().as_millis();
    let before_mb = rep.ram_used_before_bytes / (1024 * 1024);
    let after_mb = rep.ram_used_after_bytes / (1024 * 1024);
    let reclaimed_mb = rep.reclaimed_bytes / (1024 * 1024);
    println!(
        "[BATTLE RAM_TRIM] elapsed={elapsed_ms}ms | before={before_mb}MB -> after={after_mb}MB | reclaimed={reclaimed_mb}MB | trimmed={} | protected_skipped={}",
        rep.trimmed_processes, rep.skipped_protected
    );
    assert!(rep.ram_total_bytes > 0);
    assert!(
        rep.skipped_protected >= 3,
        "Must protect critical Windows/audio/GPU/self processes"
    );
    assert!(elapsed_ms < 5_000, "Smart RAM Trim took too long: {elapsed_ms}ms");
}

#[test]
fn battle_2_privacy_shield_live_audit_and_adversarial_guard() {
    let t0 = Instant::now();
    let audit = audit_privacy_shield(true);
    let elapsed_ms = t0.elapsed().as_millis();
    println!(
        "[BATTLE PRIVACY_AUDIT] elapsed={elapsed_ms}ms | score={}/{} ({}%) | has_undo={} | bloatware_found={}",
        audit.protected_count,
        audit.total_count,
        audit.score_percent,
        audit.has_undo_backup,
        audit.bloatware_apps.len()
    );
    for b in &audit.bloatware_apps {
        println!("  -> bloatware: {} ({})", b.display_name, b.package_name);
    }
    assert_eq!(audit.total_count, 10);
    assert!(
        elapsed_ms < 16_000,
        "Privacy audit + Appx scan must finish within timeout (got {elapsed_ms}ms)"
    );

    // Adversarial negative test: critical packages & command injection payloads MUST be rejected
    let evil = vec![
        "Microsoft.WindowsStore".to_string(),
        "Microsoft.XboxApp".to_string(),
        "Microsoft.SecHealthUI".to_string(),
        "Microsoft.WindowsCalculator".to_string(),
        "Microsoft.BingNews'; calc.exe; #".to_string(),
    ];
    let res = remove_curated_bloatware(&evil).expect("remove_curated_bloatware returns Ok report");
    println!(
        "[BATTLE PRIVACY_ADVERSARIAL] removed={} | blocked_failed={}",
        res.removed.len(),
        res.failed.len()
    );
    assert!(
        res.removed.is_empty(),
        "CRITICAL: Must NEVER remove Store/Xbox/Security/Injection!"
    );
    assert_eq!(res.failed.len(), evil.len());

    // Invalid rule id must error cleanly
    assert!(revert_privacy_rule("nonexistent_rule_xyz").is_err());
}

#[test]
fn battle_3_whql_driver_scan_live_with_strict_timeout() {
    let t0 = Instant::now();
    let res = scan_whql_driver_updates();
    let elapsed_ms = t0.elapsed().as_millis();
    match res {
        Ok(rep) => {
            println!(
                "[BATTLE WHQL_DRIVER] OK elapsed={elapsed_ms}ms | available={} | msg={}",
                rep.total_available, rep.message_vi
            );
            for u in &rep.updates {
                println!(
                    "  -> WHQL: {} | {} | {} | {}B",
                    u.title, u.driver_manufacturer, u.driver_ver_date, u.max_download_size_bytes
                );
            }
        }
        Err(e) => {
            println!("[BATTLE WHQL_DRIVER] GRACEFUL_ERR elapsed={elapsed_ms}ms | err={e}");
        }
    }
    // Strict invariant: NEVER hang indefinitely (timeout is 60s, allow small scheduling margin)
    assert!(
        elapsed_ms <= 65_000,
        "WHQL driver scan exceeded hard timeout guard: {elapsed_ms}ms"
    );
}

#[tokio::test]
async fn battle_4_github_app_updater_live_https() {
    let t0 = Instant::now();
    let res = check_github_app_update("4.1.0").await;
    let elapsed_ms = t0.elapsed().as_millis();
    match res {
        Ok(info) => {
            println!(
                "[BATTLE APP_UPDATER] OK elapsed={elapsed_ms}ms | current={} | latest={} | has_update={} | url={}",
                info.current_version, info.latest_version, info.has_update, info.release_url
            );
        }
        Err(e) => {
            println!("[BATTLE APP_UPDATER] HANDLED_ERR elapsed={elapsed_ms}ms | err={e}");
        }
    }
    assert!(elapsed_ms <= 15_000, "Updater check must respect 12s timeout");
}

#[test]
fn battle_5_antiads_youtube_spotify_soundcloud_host_and_payload_matrix() {
    // 1. Selective MITM host classification airtightness (negative pairs: banks, auth, games)
    assert_eq!(
        classify_selective_mitm_host("www.youtube.com"),
        Some(SelectiveMitmPlatform::YouTube)
    );
    assert_eq!(
        classify_selective_mitm_host("spclient.wg.spotify.com"),
        Some(SelectiveMitmPlatform::SpotifyWeb)
    );
    assert_eq!(
        classify_selective_mitm_host("api-v2.soundcloud.com"),
        Some(SelectiveMitmPlatform::SoundCloud)
    );
    for never_mitm in [
        "vietcombank.com.vn",
        "vcbdigibank.vietcombank.com.vn",
        "techcombank.com.vn",
        "accounts.google.com",
        "facebook.com",
        "shopee.vn",
        "store.steampowered.com",
        "auth.riotgames.com",
    ] {
        assert_eq!(
            classify_selective_mitm_host(never_mitm),
            None,
            "Host {never_mitm} MUST bypass MITM 100%"
        );
    }

    // 2. Spotify Desktop native app User-Agent guard (prevents breaking TLS-pinned Spotify Desktop)
    assert!(!is_browser_connect_user_agent(Some("Spotify/1.2.45.454 Win32/0")));
    assert!(is_browser_connect_user_agent(Some(
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0.0.0 Safari/537.36"
    )));

    // 3. Spotify Web & SoundCloud ad endpoint neutralization vs real audio preservation
    assert!(classify_spotify_web_request("spclient.wg.spotify.com", "GET", "/ads/v2/config").is_some());
    assert!(classify_spotify_web_request("spclient.wg.spotify.com", "GET", "/ad-logic/flashpoint").is_some());
    assert!(classify_spotify_web_request("audio-fa.scdn.co", "GET", "/audio/ad123.mp3").is_some());
    assert!(classify_spotify_web_request("spclient.wg.spotify.com", "POST", "/connect-state/v1/devices").is_none());

    assert!(classify_soundcloud_request("api-v2.soundcloud.com", "GET", "/audio-ads/123").is_some());
    assert!(classify_soundcloud_request("p-cdn.us", "GET", "/public/ad.mp3").is_some());
    assert!(classify_soundcloud_request("api-v2.soundcloud.com", "GET", "/tracks/999/streams").is_none());

    // 4. YouTube SPA get_watch + player + SSR HTML + SoundCloud feed pruning
    let yt_player = br#"{"videoDetails":{"videoId":"abc123"},"streamingData":{"formats":[]},"adPlacements":[{"ad":1}],"playerAds":[{"ad":2}],"adSlots":[{"slot":3}]}"#;
    let pruned_yt = prune_youtube_api_body(yt_player, Some("application/json")).expect("must prune yt player");
    assert_eq!(pruned_yt.stripped_keys, 3);
    let yt_text = String::from_utf8(pruned_yt.bytes).unwrap();
    assert!(yt_text.contains("\"videoId\":\"abc123\""));
    assert!(!yt_text.contains("adPlacements"));

    let yt_get_watch = br#"[{"playerResponse":{"videoDetails":{"videoId":"xyz"},"adPlacements":[1],"adSlots":[2]}},{"response":{"playerLegacyDesktopWatchAdsRenderer":{"ad":1},"contents":{"ok":true}}}]"#;
    let pruned_gw = prune_youtube_api_body(yt_get_watch, Some("application/json")).expect("must prune get_watch");
    assert!(pruned_gw.stripped_keys >= 2);
    assert!(String::from_utf8(pruned_gw.bytes).unwrap().contains("\"videoId\":\"xyz\""));

    let yt_html = br#"<html><script>var ytInitialPlayerResponse = {"videoDetails":{"videoId":"ssr1"},"adPlacements":[1]};</script></html>"#;
    let pruned_html = prune_youtube_watch_html(yt_html).expect("must prune SSR html");
    assert_eq!(pruned_html.stripped_keys, 1);
    assert!(!String::from_utf8(pruned_html.bytes).unwrap().contains("adPlacements"));

    let sc_feed = br#"{"collection":[{"type":"track-promoted","id":1},{"type":"track","id":2,"title":"Real Song"}]}"#;
    let pruned_sc = prune_soundcloud_json(sc_feed).expect("must prune soundcloud feed");
    assert_eq!(pruned_sc.stripped_keys, 1);
    assert!(String::from_utf8(pruned_sc.bytes).unwrap().contains("Real Song"));

    println!("[BATTLE ANTIADS_MATRIX] PASS: YouTube (player/get_watch/SSR) + Spotify Web + SoundCloud + Bank/Game Bypass");
}

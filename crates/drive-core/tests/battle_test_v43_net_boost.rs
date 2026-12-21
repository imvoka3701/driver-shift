//! Sprint 2 (v4.3) Hard Real-Machine Battle Tests for Game Net-Boost & Per-App Network X-Ray.
//! Measures REAL ICMP/TCP RTT, RFC 3550 Jitter, Packet Loss, live Win32 TCP/UDP socket tables,
//! Native Wi-Fi adapter inspection, and WAL enable/restore roundtrip on this Windows 11 PC.

use std::time::Instant;

use drive_core::net_boost::app_xray::{classify_app_network_category, AppNetCategory};
use drive_core::net_boost::{
    disable_game_net_boost, enable_game_net_boost, inspect_net_boost_status,
    inspect_wifi_adapters, probe_game_servers, sample_app_network_xray, GameRelayBackend,
    LocalOnlyRelayStub, NetBoostEnableOptions, RelayRegion,
};

#[test]
fn gate2_anticheat_game_protection_and_honest_relay_boundary() {
    for protected in [
        "VALORANT-Win64-Shipping.exe",
        "League of Legends.exe",
        "cs2.exe",
        "vgc.exe",
        "vgtray.exe",
        "EasyAntiCheat.exe",
        "EasyAntiCheat_EOS.exe",
        "BEService.exe",
        "audiodg.exe",
        "dwm.exe",
        "driveshift-app.exe",
    ] {
        let (cat, _) = classify_app_network_category(protected, 4242);
        assert!(
            !matches!(cat, AppNetCategory::BackgroundBandwidthHog),
            "CRITICAL: {protected} must NEVER be classified as throttled hog!"
        );
    }

    let stub = LocalOnlyRelayStub;
    assert!(!stub.status().available);
    assert!(stub.connect(RelayRegion::Singapore).is_err());
    println!("[GATE2 NET_BOOST_SAFETY] PASS: Games, Anti-Cheat, Audio & Relay honesty verified");
}

#[test]
fn gate3_live_multi_region_game_server_probe_real_internet() {
    let t0 = Instant::now();
    let rep = probe_game_servers(None, Some(4));
    let elapsed_ms = t0.elapsed().as_millis();
    println!(
        "[GATE3 SERVER_PROBE] elapsed={elapsed_ms}ms | targets={} | best={:?}",
        rep.results.len(),
        rep.best_region_id
    );
    let mut reachable_count = 0usize;
    for r in &rep.results {
        if r.avg_ms.is_some() {
            reachable_count += 1;
        }
        println!(
            "  -> {:7} [{:?}] {:22} | ip={:15} | proto={:4} | avg={:?}ms min={:?} p95={:?} jitter={:?}ms | loss={:.1}% | grade={:?}",
            r.id,
            r.game,
            r.region_label,
            r.resolved_ip.as_deref().unwrap_or("NONE"),
            r.protocol,
            r.avg_ms,
            r.min_ms,
            r.p95_ms,
            r.jitter_ms,
            r.packet_loss_percent,
            r.grade
        );
    }
    assert_eq!(rep.results.len(), 9);
    assert!(
        reachable_count >= 6,
        "Expected at least 6/9 real regional game endpoints reachable, got {reachable_count}/9"
    );
}

#[test]
fn gate3b_live_per_app_network_xray_and_wifi_adapters() {
    let t0 = Instant::now();
    let xray = sample_app_network_xray();
    let elapsed_ms = t0.elapsed().as_millis();
    println!(
        "[GATE3B APP_XRAY] elapsed={elapsed_ms}ms | apps={} | tcp_estab={} | udp={} | hogs={} | games={}",
        xray.apps.len(),
        xray.total_tcp_established,
        xray.total_udp_sockets,
        xray.background_hog_count,
        xray.detected_games.len()
    );
    for a in xray.apps.iter().take(10) {
        println!(
            "  -> PID {:6} {:28} [{:?}] tcp={} udp={} io={}B throttle={}",
            a.pid,
            a.process_name,
            a.category,
            a.tcp_established_count,
            a.udp_socket_count,
            a.io_total_bytes,
            a.can_throttle_ecoqos
        );
    }
    assert!(
        !xray.apps.is_empty(),
        "Expected live TCP/UDP network apps from Win32 IPHelper"
    );

    let wifi = inspect_wifi_adapters();
    println!("[GATE3B WIFI_NATIVE] adapters={}", wifi.len());
    for w in &wifi {
        println!(
            "  -> {} | guid={} | ssid={:?} | sig={:?}% | bg_scan={:?}",
            w.description,
            w.interface_guid,
            w.connected_ssid,
            w.signal_quality_percent,
            w.background_scan_enabled
        );
    }
}

#[test]
fn gate4_live_net_boost_wal_enable_and_clean_restore_roundtrip() {
    let before = inspect_net_boost_status();
    let orig_bg_scans: Vec<(String, Option<bool>)> = before
        .wifi_adapters
        .iter()
        .map(|w| (w.interface_guid.clone(), w.background_scan_enabled))
        .collect();

    let enabled = enable_game_net_boost(NetBoostEnableOptions {
        disable_wifi_bg_scan: Some(true),
        throttle_background_hogs: Some(true),
        include_browsers: Some(false),
    })
    .expect("enable_game_net_boost must succeed cleanly");
    println!(
        "[GATE4 ENABLE] active={} | wal={} | wifi_anti_spike={} | wifi_needs_uac={} | throttled={:?}",
        enabled.active,
        enabled.wal_present,
        enabled.wifi_anti_spike_active,
        enabled.wifi_needs_uac,
        enabled.throttled_names
    );
    assert!(enabled.active);
    assert!(enabled.wal_present);

    let after = disable_game_net_boost().expect("disable_game_net_boost must restore cleanly");
    let after_bg_scans: Vec<(String, Option<bool>)> = after
        .wifi_adapters
        .iter()
        .map(|w| (w.interface_guid.clone(), w.background_scan_enabled))
        .collect();
    println!(
        "[GATE4 RESTORE] active={} | wal={} | wifi_restored_exact={}",
        after.active,
        after.wal_present,
        orig_bg_scans == after_bg_scans
    );
    assert!(!after.active);
    assert!(!after.wal_present);
    assert_eq!(
        orig_bg_scans, after_bg_scans,
        "Wi-Fi background_scan_enabled MUST return to exact original state after disable!"
    );
}

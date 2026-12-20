use std::collections::HashSet;
use std::sync::Arc;

use drive_core::antiads::ca_cert::DriveShiftLocalCa;
use drive_core::antiads::config::default_bypass_mitm;
use drive_core::antiads::core_engine::CoreEngine;
use drive_core::antiads::local_proxy::{
    parse_blocked_domains_set, run_local_proxy_self_test, ConnectPolicy, LocalFilteringProxyServer,
};
use drive_core::antiads::stats_log::DomainStatsTracker;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const SAMPLE_FILTER_LIST: &str = "\
||ad.doubleclick.net^\n\
||pagead2.googlesyndication.com^\n\
||googleads.g.doubleclick.net^\n\
||logsbin.dantri.com.vn^\n\
||facebook.com^$third-party\n\
||tiktok.com^$third-party\n\
/pagead/interaction\n";

const SAMPLE_DNS_LIST: &str = "\
ad.doubleclick.net.\n\
pagead2.googlesyndication.com.\n\
googleads.g.doubleclick.net.\n\
logsbin.dantri.com.vn.\n\
youtube.com.\n\
googlevideo.com.\n";

#[tokio::test]
async fn proxy_policy_blocks_ads_and_protects_banks_ecommerce_and_shared_roots() {
    let engine = Arc::new(CoreEngine::compile_with_cache(SAMPLE_FILTER_LIST, &[], None).unwrap());
    let domains = Arc::new(parse_blocked_domains_set(SAMPLE_DNS_LIST));
    let (ca, _mat) = DriveShiftLocalCa::generate_new().unwrap();
    let stats = Arc::new(DomainStatsTracker::new());

    let proxy = LocalFilteringProxyServer::start(
        0,
        engine,
        domains,
        &["my-allowed-site.vn".into()],
        default_bypass_mitm(),
        Some(Arc::new(ca)),
        true,
        stats,
    )
    .await
    .expect("start proxy");

    let shared = proxy.shared_state();

    // 1. Ad domains MUST be blocked at CONNECT (zero TLS decryption, penetrates WARP & DoH!)
    assert_eq!(
        shared.evaluate_connect("ad.doubleclick.net", 443),
        ConnectPolicy::BlockAdDomain
    );
    assert_eq!(
        shared.evaluate_connect("sub.ad.doubleclick.net", 443),
        ConnectPolicy::BlockAdDomain
    );
    assert_eq!(
        shared.evaluate_connect("pagead2.googlesyndication.com", 443),
        ConnectPolicy::BlockAdDomain
    );
    assert_eq!(
        shared.evaluate_connect("logsbin.dantri.com.vn", 443),
        ConnectPolicy::BlockAdDomain
    );

    // 2. Banks, wallets, gov, games, e-commerce, user whitelist MUST ALWAYS bypass (never blocked, never decrypted!)
    for safe_host in [
        "vietcombank.com.vn",
        "vcbdigibank.vietcombank.com.vn",
        "techcombank.com.vn",
        "momo.vn",
        "zalopay.vn",
        "shopee.vn",
        "tiki.vn",
        "lazada.vn",
        "steampowered.com",
        "riotgames.com",
        "my-allowed-site.vn",
        "127.0.0.1",
        "localhost",
    ] {
        assert_eq!(
            shared.evaluate_connect(safe_host, 443),
            ConnectPolicy::BypassTunnel,
            "host {safe_host} MUST bypass tunnel"
        );
    }

    // 3. $third-party-only social sites and shared roots MUST NEVER be blocked at CONNECT!
    for direct_host in [
        "facebook.com",
        "tiktok.com",
        "github.com",
        "wikipedia.org",
        "googlevideo.com",
        "rr3---sn-a5mlrn7z.googlevideo.com",
        "accounts.google.com",
        "dantri.com.vn",
    ] {
        assert_eq!(
            shared.evaluate_connect(direct_host, 443),
            ConnectPolicy::DirectTunnel,
            "host {direct_host} MUST direct-tunnel (never blocked, never MITM)"
        );
    }

    // 4. ONLY allowlisted YouTube hosts enter SelectiveYoutubeMitm when CA enabled
    assert_eq!(
        shared.evaluate_connect("www.youtube.com", 443),
        ConnectPolicy::SelectiveYoutubeMitm
    );
    assert_eq!(
        shared.evaluate_connect("m.youtube.com", 443),
        ConnectPolicy::SelectiveYoutubeMitm
    );
    assert_eq!(
        shared.evaluate_connect("youtubei.googleapis.com", 443),
        ConnectPolicy::SelectiveYoutubeMitm
    );

    // Flipping YouTube MITM OFF dynamically immediately reverts www.youtube.com to DirectTunnel
    proxy.set_youtube_mitm(None, false);
    assert_eq!(
        shared.evaluate_connect("www.youtube.com", 443),
        ConnectPolicy::DirectTunnel
    );

    proxy.shutdown().await;
}

#[tokio::test]
async fn proxy_end_to_end_blocks_ad_connect_and_http_and_tunnels_local_echo() {
    let engine = Arc::new(CoreEngine::compile_with_cache(SAMPLE_FILTER_LIST, &[], None).unwrap());
    let domains = Arc::new(parse_blocked_domains_set(SAMPLE_DNS_LIST));
    let stats = Arc::new(DomainStatsTracker::new());

    let proxy = LocalFilteringProxyServer::start(
        0,
        engine,
        domains,
        &[],
        default_bypass_mitm(),
        None,
        false,
        Arc::clone(&stats),
    )
    .await
    .expect("start proxy");

    // 1. Live loopback self-test proves CONNECT ad & HTTP ad return 403
    let st = run_local_proxy_self_test(proxy.bound_addr(), &proxy.shared_state()).await;
    assert!(st.passed, "self-test failed: {:?}", st);
    assert!(st.ad_connect_blocked);
    assert!(st.ad_http_blocked);
    assert!(st.bank_bypass_verified);
    assert!(!st.youtube_mitm_eligible);

    // Counters incremented truthfully
    let snap = proxy.stats_snapshot();
    assert!(snap.blocked_total >= 2, "expected >=2 blocked, got {:?}", snap);
    assert!(stats.snapshot().total_blocked >= 2);

    // 2. Real TCP tunnel test against a local echo server (proves CONNECT 200 + bidirectional copy)
    let echo_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let echo_port = echo_listener.local_addr().unwrap().port();
    let echo_task = tokio::spawn(async move {
        if let Ok((mut sock, _)) = echo_listener.accept().await {
            let mut buf = [0u8; 64];
            if let Ok(n) = sock.read(&mut buf).await {
                let _ = sock.write_all(&buf[..n]).await;
            }
        }
    });

    let mut client = TcpStream::connect(proxy.bound_addr()).await.unwrap();
    let req = format!(
        "CONNECT 127.0.0.1:{echo_port} HTTP/1.1\r\nHost: 127.0.0.1:{echo_port}\r\n\r\n"
    );
    client.write_all(req.as_bytes()).await.unwrap();
    let mut hdr = [0u8; 256];
    let n = client.read(&mut hdr).await.unwrap();
    let hdr_text = String::from_utf8_lossy(&hdr[..n]);
    assert!(
        hdr_text.starts_with("HTTP/1.1 200"),
        "expected 200 tunnel, got: {hdr_text}"
    );

    client.write_all(b"DRIVESHIFT_PING").await.unwrap();
    let mut reply = [0u8; 64];
    let rn = client.read(&mut reply).await.unwrap();
    assert_eq!(&reply[..rn], b"DRIVESHIFT_PING");

    let _ = echo_task.await;
    proxy.shutdown().await;
}

#[test]
fn parse_blocked_domains_never_imports_protected_youtube_or_googlevideo() {
    let set: HashSet<String> = parse_blocked_domains_set(SAMPLE_DNS_LIST);
    assert!(set.contains("ad.doubleclick.net"));
    assert!(set.contains("logsbin.dantri.com.vn"));
    assert!(!set.contains("youtube.com"));
    assert!(!set.contains("googlevideo.com"));
}

#[tokio::test]
#[ignore = "Live real-list + real-network WARP verification test (run explicitly with --ignored --nocapture)"]
async fn live_real_list_proxy_through_warp() {
    let local_app = std::env::var("LOCALAPPDATA").expect("LOCALAPPDATA");
    let lists_dir = std::path::PathBuf::from(local_app)
        .join("DriveShift")
        .join("antiads")
        .join("lists");
    let merged_path = lists_dir.join("merged_real_lists.txt");
    let dns_path = lists_dir.join("antiads-domain-blocklist.txt");

    // Fallback to bundled resources if not yet provisioned in LOCALAPPDATA
    let merged_path = if merged_path.is_file() {
        merged_path
    } else {
        std::path::PathBuf::from(r"d:\DriverShift\crates\drive-core\assets\antiads\lists\merged_real_lists.txt")
    };
    let dns_path = if dns_path.is_file() {
        dns_path
    } else {
        std::path::PathBuf::from(r"d:\DriverShift\crates\drive-core\assets\antiads\lists\antiads-domain-blocklist.txt")
    };

    assert!(merged_path.is_file(), "missing {}", merged_path.display());
    assert!(dns_path.is_file(), "missing {}", dns_path.display());

    let engine = Arc::new(CoreEngine::from_file_with_cache(&merged_path, &[], None).unwrap());
    let dns_txt = std::fs::read_to_string(&dns_path).unwrap();
    let domains = Arc::new(parse_blocked_domains_set(&dns_txt));
    println!(
        "LIVE_LISTS_LOADED: layer_a_rules={} proxy_domains={}",
        engine.stats().valid_rule_count,
        domains.len()
    );
    assert!(engine.stats().valid_rule_count > 100_000);
    assert!(domains.len() > 80_000);

    let (ca, mat) = DriveShiftLocalCa::generate_new().unwrap();
    let stats = Arc::new(DomainStatsTracker::new());
    let proxy = LocalFilteringProxyServer::start(
        0,
        engine,
        domains,
        &[],
        default_bypass_mitm(),
        Some(Arc::new(ca)),
        true,
        stats,
    )
    .await
    .unwrap();
    let shared = proxy.shared_state();

    // 1. Verify ZERO false positives across 16 major real sites & banks on REAL 142k + 97k lists!
    for clean in [
        "github.com",
        "wikipedia.org",
        "google.com",
        "accounts.google.com",
        "googlevideo.com",
        "rr1---sn-a5mlrn7z.googlevideo.com",
        "facebook.com",
        "tiktok.com",
        "vnexpress.net",
        "dantri.com.vn",
        "kenh14.vn",
        "tuoitre.vn",
        "vietnamnet.vn",
        "zalo.me",
        "netflix.com",
        "microsoft.com",
    ] {
        let pol = shared.evaluate_connect(clean, 443);
        assert!(
            matches!(pol, ConnectPolicy::DirectTunnel | ConnectPolicy::BypassTunnel),
            "FALSE POSITIVE on real list for `{clean}`: got {:?}",
            pol
        );
    }

    for bank_or_ecom in [
        "vietcombank.com.vn",
        "techcombank.com.vn",
        "momo.vn",
        "shopee.vn",
        "tiki.vn",
        "lazada.vn",
    ] {
        assert_eq!(
            shared.evaluate_connect(bank_or_ecom, 443),
            ConnectPolicy::BypassTunnel,
            "bank/ecom `{bank_or_ecom}` must bypass"
        );
    }

    // 2. Verify live proxy blocks real ad networks over TCP (even with Cloudflare WARP ON!)
    for ad_host in [
        "ad.doubleclick.net",
        "pagead2.googlesyndication.com",
        "googleads.g.doubleclick.net",
        "logsbin.dantri.com.vn",
        "adservice.google.com",
    ] {
        let mut s = TcpStream::connect(proxy.bound_addr()).await.unwrap();
        let req = format!("CONNECT {ad_host}:443 HTTP/1.1\r\nHost: {ad_host}:443\r\n\r\n");
        s.write_all(req.as_bytes()).await.unwrap();
        let mut buf = [0u8; 512];
        let n = s.read(&mut buf).await.unwrap();
        let line = String::from_utf8_lossy(&buf[..n])
            .lines()
            .next()
            .unwrap_or("")
            .to_string();
        println!("LIVE_AD_CONNECT {ad_host} -> {line}");
        assert!(line.contains("403"), "expected 403 for {ad_host}, got {line}");
    }

    // 3. Verify live selective YouTube MITM over real network (through WARP!):
    //    Connect via proxy to www.youtube.com:443 trusting DriveShift CA, verify:
    //    (a) GET /pagead/interaction is short-circuited 204 No Content with x-driveshift-blocked
    //    (b) GET /watch?v=dQw4w9WgXcQ succeeds 200 OK from real YouTube upstream!
    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(rustls::pki_types::CertificateDer::from(mat.ca_cert_der.clone()))
        .unwrap();
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut client_cfg = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    client_cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
    let connector = tokio_rustls::TlsConnector::from(Arc::new(client_cfg));

    // (a) /pagead/interaction blocked 204
    {
        let mut s = TcpStream::connect(proxy.bound_addr()).await.unwrap();
        s.write_all(b"CONNECT www.youtube.com:443 HTTP/1.1\r\nHost: www.youtube.com:443\r\n\r\n")
            .await
            .unwrap();
        let mut hdr = [0u8; 256];
        let n = s.read(&mut hdr).await.unwrap();
        assert!(String::from_utf8_lossy(&hdr[..n]).starts_with("HTTP/1.1 200"));

        let sni = rustls::pki_types::ServerName::try_from("www.youtube.com".to_string()).unwrap();
        let mut tls = connector.connect(sni, s).await.expect("TLS to YT via proxy");
        tls.write_all(
            b"GET /pagead/interaction?ai=test HTTP/1.1\r\nHost: www.youtube.com\r\nConnection: close\r\n\r\n",
        )
        .await
        .unwrap();
        let mut resp = Vec::new();
        let _ = tls.read_to_end(&mut resp).await;
        let head = String::from_utf8_lossy(&resp);
        let first_line = head.lines().next().unwrap_or("");
        println!("LIVE_YT_PAGEAD -> {first_line}");
        assert!(first_line.contains("204"), "expected 204 for /pagead/, got {head}");
        assert!(head.to_ascii_lowercase().contains("x-driveshift-blocked"));
    }

    // (b) Live real YouTube GET /watch?v=dQw4w9WgXcQ through WARP + Selective MITM
    {
        let mut s = TcpStream::connect(proxy.bound_addr()).await.unwrap();
        s.write_all(b"CONNECT www.youtube.com:443 HTTP/1.1\r\nHost: www.youtube.com:443\r\n\r\n")
            .await
            .unwrap();
        let mut hdr = [0u8; 256];
        let n = s.read(&mut hdr).await.unwrap();
        assert!(String::from_utf8_lossy(&hdr[..n]).starts_with("HTTP/1.1 200"));

        let sni = rustls::pki_types::ServerName::try_from("www.youtube.com".to_string()).unwrap();
        let mut tls = connector.connect(sni, s).await.expect("TLS to YT watch");
        tls.write_all(
            b"GET /watch?v=dQw4w9WgXcQ HTTP/1.1\r\nHost: www.youtube.com\r\nUser-Agent: Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131.0.0.0 Safari/537.36\r\nAccept-Encoding: gzip\r\nConnection: close\r\n\r\n",
        )
        .await
        .unwrap();
        let mut resp = Vec::new();
        let _ = tokio::time::timeout(std::time::Duration::from_secs(15), tls.read_to_end(&mut resp)).await;
        let head_end = resp.windows(4).position(|w| w == b"\r\n\r\n").unwrap_or(resp.len().min(512));
        let headers_str = String::from_utf8_lossy(&resp[..head_end]);
        let status_line = headers_str.lines().next().unwrap_or("");
        let has_pruned_hdr = headers_str
            .to_ascii_lowercase()
            .contains("x-driveshift-yt-pruned");
        println!(
            "LIVE_YT_WATCH -> status=`{status_line}` total_bytes={} pruned_hdr={has_pruned_hdr}",
            resp.len()
        );
        assert!(
            status_line.contains("200") || status_line.contains("302") || status_line.contains("303"),
            "expected live YouTube response, got `{status_line}`"
        );
    }

    println!("LIVE_PROXY_FINAL_STATS={:?}", proxy.stats_snapshot());
    proxy.shutdown().await;
}

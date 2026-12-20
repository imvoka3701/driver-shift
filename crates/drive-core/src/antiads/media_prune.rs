//! Pure-Rust, fail-open Spotify Web & SoundCloud selective ad-filtering engine (zero Win32 dependencies).
//!
//! Security, legality & playback-safety invariants:
//! - Strictly network/HTTP ad-filtering (same category as uBlock Origin / AdGuard / Brave).
//! - NEVER patches desktop binaries (`Spotify.exe`), NEVER bypasses Widevine DRM,
//!   NEVER spoofs Premium subscription entitlements (`product_state`) or unlocks paid features.
//! - NEVER decrypts auth/login (`accounts.spotify.com`, `login5.spotify.com`, `secure.soundcloud.com`),
//!   checkout/billing, banks, wallets, or real music CDNs (`audio-ak-spotify-com.akamaized.net`,
//!   `audio4-fa.scdn.co`, `cf-hls-media.sndcdn.com`, `cf-media.sndcdn.com`).
//! - Desktop `Spotify.exe` TLS-pinning safety guard: `SelectiveMitmPlatform::SpotifyWeb` is ONLY
//!   applied when `CONNECT` comes from a web browser (`Mozilla/` without `Spotify/`). Non-browser
//!   `Spotify.exe` connections are automatically tunneled untouched so the desktop client never
//!   hits TLS pinning errors (`Error 4`).
//! - 100% fail-open: malformed JSON, oversized bodies, or unexpected shapes pass through untouched.

use std::sync::OnceLock;

use serde_json::Value;

use crate::antiads::youtube_prune::{is_youtube_mitm_host, PruneResult, MAX_INSPECT_BODY_BYTES};

const MAX_SC_DEPTH: usize = 16;
const MAX_SC_NODES: usize = 30_000;

/// Strict allowlisted streaming platforms eligible for selective HTTPS ad filtering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SelectiveMitmPlatform {
    YouTube,
    SpotifyWeb,
    SoundCloud,
}

impl SelectiveMitmPlatform {
    pub fn label(self) -> &'static str {
        match self {
            Self::YouTube => "youtube",
            Self::SpotifyWeb => "spotify_web",
            Self::SoundCloud => "soundcloud",
        }
    }
}

/// Pure ad-only / ad-telemetry hosts for Spotify & SoundCloud that are 100% safe to block at
/// Tier 1 SNI/CONNECT without breaking playback, login, likes, or comments.
pub const STREAMING_AD_ONLY_DOMAINS: &[&str] = &[
    "adeventtracker.spotify.com",
    "ads-fa.spotify.com",
    "analytics.spotify.com",
    "pixel.byspotify.com",
    "promoted.soundcloud.com",
    "ads.soundcloud.com",
    "eventlogger.soundcloud.com",
    "eventgateway.soundcloud.com",
    "telemetry.soundcloud.com",
];

/// SoundCloud anti-bot / core verification host that MUST NOT be hard-blocked at Tier 1
/// (blocking `dwt.soundcloud.com` triggers DataDome CAPTCHA / breaks likes & comments).
pub const STREAMING_NEVER_BLOCK_HOSTS: &[&str] = &[
    "dwt.soundcloud.com",
    "open.spotify.com",
    "accounts.spotify.com",
    "login5.spotify.com",
    "apresolve.spotify.com",
    "clienttoken.spotify.com",
    "api.spotify.com",
    "api-partner.spotify.com",
    "open.spotifycdn.com",
    "audio-ak-spotify-com.akamaized.net",
    "audio4-fa.scdn.co",
    "soundcloud.com",
    "m.soundcloud.com",
    "api-v2.soundcloud.com",
    "api.soundcloud.com",
    "secure.soundcloud.com",
    "cf-hls-media.sndcdn.com",
    "cf-media.sndcdn.com",
    "a-v2.sndcdn.com",
    "i1.sndcdn.com",
];

/// Exact SoundCloud hosts eligible for selective HTTPS ad filtering (NEVER auth/checkout/music CDN).
pub const SELECTIVE_SOUNDCLOUD_MITM_HOSTS: &[&str] = &[
    "api-v2.soundcloud.com",
    "api.soundcloud.com",
    "soundcloud.com",
    "m.soundcloud.com",
    "p-cdn.us",
];

/// Exact Spotify Web MP3 audio-ad CDN hosts (NEVER real Widevine music CDNs).
pub const SELECTIVE_SPOTIFY_AD_AUDIO_HOSTS: &[&str] = &[
    "audio-fa.scdn.co",
    "d7zatysqm84hv.cloudfront.net",
];

/// Returns `true` for `spclient.wg.spotify.com` or validated regional `<region>-spclient.spotify.com`
/// (e.g. `gae2-spclient.spotify.com`, `gue1-spclient.spotify.com`, `gew1-spclient.spotify.com`).
pub fn is_spotify_spclient_host(host: &str) -> bool {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if h == "spclient.wg.spotify.com" {
        return true;
    }
    if let Some(prefix) = h.strip_suffix("-spclient.spotify.com") {
        // Strictly single DNS label of 2..=8 lowercase ASCII alphanumerics (e.g. `gae2`, `gue1`, `ap`).
        return (2..=8).contains(&prefix.len())
            && prefix.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    }
    false
}

/// Returns `true` ONLY for allowlisted Spotify Web ad-API / ad-audio hosts.
pub fn is_spotify_web_mitm_host(host: &str) -> bool {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    is_spotify_spclient_host(&h) || SELECTIVE_SPOTIFY_AD_AUDIO_HOSTS.contains(&h.as_str())
}

/// Returns `true` ONLY for allowlisted SoundCloud API / web / ad-audio hosts.
pub fn is_soundcloud_mitm_host(host: &str) -> bool {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    SELECTIVE_SOUNDCLOUD_MITM_HOSTS.contains(&h.as_str())
}

/// Classifies `host` into its exact selective MITM platform, or `None` for every other domain
/// on the internet (banks, auth, social, wallets, video/music CDNs, etc.).
pub fn classify_selective_mitm_host(host: &str) -> Option<SelectiveMitmPlatform> {
    if is_youtube_mitm_host(host) {
        Some(SelectiveMitmPlatform::YouTube)
    } else if is_spotify_web_mitm_host(host) {
        Some(SelectiveMitmPlatform::SpotifyWeb)
    } else if is_soundcloud_mitm_host(host) {
        Some(SelectiveMitmPlatform::SoundCloud)
    } else {
        None
    }
}

/// Returns `true` ONLY for hosts in the strict selective MITM allowlist (YouTube, Spotify Web, SoundCloud).
/// Used by `DriveShiftLocalCa` to guarantee leaf certificates are NEVER minted for any other host.
pub fn is_selective_mitm_host(host: &str) -> bool {
    classify_selective_mitm_host(host).is_some()
}

/// Returns `true` if `host` is a pure ad-only Spotify/SoundCloud domain safe to block at Tier 1 SNI.
pub fn is_streaming_ad_only_domain(host: &str) -> bool {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    STREAMING_AD_ONLY_DOMAINS
        .iter()
        .any(|d| h == *d || h.ends_with(&format!(".{d}")))
}

/// Returns `true` if `host` is a critical Spotify/SoundCloud playback/auth/anti-bot host
/// that must NEVER be hard-blocked at Tier 1 SNI (e.g. `dwt.soundcloud.com`, `open.spotify.com`).
pub fn is_streaming_never_block_host(host: &str) -> bool {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    is_spotify_spclient_host(&h)
        || STREAMING_NEVER_BLOCK_HOSTS.contains(&h.as_str())
}

/// Returns `true` if a `CONNECT` request's `User-Agent` belongs to a standard web browser
/// (Chrome / Edge / Brave / Cốc Cốc / Firefox / Opera) and NOT the TLS-pinned `Spotify.exe` desktop client.
pub fn is_browser_connect_user_agent(user_agent: Option<&str>) -> bool {
    let Some(ua) = user_agent else {
        return false;
    };
    let lower = ua.to_ascii_lowercase();
    if lower.contains("spotify") {
        return false;
    }
    lower.contains("mozilla/")
}

/// Synthetic response action for a pure-ad endpoint on Spotify Web or SoundCloud.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaShortCircuit {
    /// Return `200 OK` `application/json` `{}` with echoed CORS headers.
    EmptyJsonObject(&'static str),
    /// Return `200 OK` `application/json` `{"collection":[],"next_href":null}` with echoed CORS headers.
    EmptyCollectionJson(&'static str),
    /// Return `204 No Content` with echoed CORS headers.
    NoContent(&'static str),
    /// Return `200 OK` `audio/mpeg` 0.1s valid silent MP3 with echoed CORS headers.
    SilentMp3(&'static str),
}

impl MediaShortCircuit {
    pub fn reason(self) -> &'static str {
        match self {
            Self::EmptyJsonObject(r)
            | Self::EmptyCollectionJson(r)
            | Self::NoContent(r)
            | Self::SilentMp3(r) => r,
        }
    }
}

/// Generates a 100% spec-compliant 0.104s silent MPEG-1 Layer III MP3 buffer (4 frames x 104 bytes
/// at 32 kbps, 44.1 kHz, Mono, zero CRC). Decodes cleanly in Chromium `<audio>` with zero MediaError
/// so players skip audio ad spots seamlessly without stalling.
pub fn silent_mp3_01s() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    BYTES.get_or_init(|| {
        // MPEG-1 (11) Layer III (01) No-CRC (1) -> 0xFF, 0xFB
        // Bitrate index 1 (32 kbps) | Sample rate index 0 (44100 Hz) | Padding 0 | Private 0 -> 0x10
        // Channel mode 11 (Mono) | Mode ext 00 | Copyright 0 | Original 1 | Emphasis 00 -> 0xC4
        // Exact frame size = floor(144 * 32000 / 44100) + 0 = 104 bytes; 4 frames = 104.5 ms.
        const FRAME_LEN: usize = 104;
        const FRAMES: usize = 4;
        let mut buf = vec![0u8; FRAME_LEN * FRAMES];
        for f in 0..FRAMES {
            let off = f * FRAME_LEN;
            buf[off] = 0xFF;
            buf[off + 1] = 0xFB;
            buf[off + 2] = 0x10;
            buf[off + 3] = 0xC4;
        }
        buf
    })
}

/// Evaluates whether a decrypted Spotify Web request should be surgically neutralized.
/// NEVER intercepts `OPTIONS` preflight, Widevine DRM, login/auth, playlist, or playback endpoints.
pub fn classify_spotify_web_request(
    host: &str,
    method: &str,
    path_and_query: &str,
) -> Option<MediaShortCircuit> {
    if method.eq_ignore_ascii_case("OPTIONS") {
        return None;
    }
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    let path = path_and_query
        .split('?')
        .next()
        .unwrap_or(path_and_query)
        .to_ascii_lowercase();

    // 1. MP3 audio-ad spot CDNs -> serve clean 0.1s silent MP3 so <audio> ends cleanly
    if h == "audio-fa.scdn.co" && path.starts_with("/audio/") {
        return Some(MediaShortCircuit::SilentMp3("spotify-audio-ad-silent-mp3"));
    }
    if h == "d7zatysqm84hv.cloudfront.net" && path.starts_with("/mp3-ad/") {
        return Some(MediaShortCircuit::SilentMp3("spotify-cloudfront-ad-silent-mp3"));
    }

    // 2. Surgical ad-logic / ads REST endpoints on spclient (NEVER touch connect-state, playback, DRM, metadata, lyrics!)
    if is_spotify_spclient_host(&h) {
        if path.starts_with("/ad-logic/") {
            return Some(MediaShortCircuit::EmptyJsonObject("spotify-spclient-ad-logic"));
        }
        if path.starts_with("/ads/v1/")
            || path.starts_with("/ads/v2/")
            || path.starts_with("/ads/v3/")
            || path == "/ads"
        {
            if method.eq_ignore_ascii_case("GET") || path.contains("config") || path.contains("slot") {
                return Some(MediaShortCircuit::EmptyJsonObject("spotify-spclient-ads-json"));
            }
            return Some(MediaShortCircuit::NoContent("spotify-spclient-ads-event"));
        }
        if path.starts_with("/display-ads/")
            || path.starts_with("/in-stream-ads/")
            || path.starts_with("/sponsorships/")
            || path.starts_with("/sponsored-playlists/")
        {
            return Some(MediaShortCircuit::EmptyJsonObject("spotify-spclient-sponsored"));
        }
    }

    None
}

/// Evaluates whether a decrypted SoundCloud request is a pure-ad endpoint safe to neutralize.
/// NEVER intercepts `OPTIONS` preflight, login/auth, DataDome verification, or real track streams.
pub fn classify_soundcloud_request(
    host: &str,
    method: &str,
    path_and_query: &str,
) -> Option<MediaShortCircuit> {
    if method.eq_ignore_ascii_case("OPTIONS") {
        return None;
    }
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    let path = path_and_query
        .split('?')
        .next()
        .unwrap_or(path_and_query)
        .to_ascii_lowercase();

    // 1. SoundCloud audio-ad CDN (`p-cdn.us/public/*`) -> serve clean 0.1s silent MP3
    if h == "p-cdn.us" && path.starts_with("/public/") {
        return Some(MediaShortCircuit::SilentMp3("soundcloud-audio-ad-silent-mp3"));
    }

    // 2. Pure SoundCloud audio-ad / promoted / display-ad API endpoints
    if matches!(
        h.as_str(),
        "api-v2.soundcloud.com" | "api.soundcloud.com" | "soundcloud.com" | "m.soundcloud.com"
    ) {
        if path.starts_with("/audio-ads")
            || path.starts_with("/audio-ad")
            || path.contains("/audio-ads")
        {
            return Some(MediaShortCircuit::EmptyCollectionJson("soundcloud-audio-ads-api"));
        }
        if path.starts_with("/promoted")
            || path.starts_with("/display-ads")
            || path.starts_with("/ads/")
            || path == "/ads"
        {
            return Some(MediaShortCircuit::EmptyCollectionJson("soundcloud-promoted-api"));
        }
        if path.starts_with("/track_analytics") {
            return Some(MediaShortCircuit::NoContent("soundcloud-track-analytics"));
        }
    }

    None
}

/// Returns `true` for SoundCloud `api-v2` JSON feed endpoints whose `collection` arrays can contain
/// inline promoted/sponsored tracks or ad slots.
pub fn is_soundcloud_prunable_json_path(host: &str, path_and_query: &str) -> bool {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if h != "api-v2.soundcloud.com" && h != "api.soundcloud.com" {
        return false;
    }
    let path = path_and_query
        .split('?')
        .next()
        .unwrap_or(path_and_query)
        .to_ascii_lowercase();
    path.starts_with("/stream")
        || path.starts_with("/mixed-selections")
        || path.starts_with("/selections")
        || path.starts_with("/search")
        || path.starts_with("/charts")
        || path.starts_with("/related")
        || path.starts_with("/featured_profiles")
        || path.starts_with("/discover")
        || path.starts_with("/tracks")
}

fn is_soundcloud_promoted_item(item: &Value) -> bool {
    let Some(obj) = item.as_object() else {
        return false;
    };
    if obj.get("is_promoted").and_then(Value::as_bool) == Some(true) {
        return true;
    }
    if obj.contains_key("promoted_track") || obj.contains_key("ad_urn") {
        return true;
    }
    if let Some(t) = obj.get("type").and_then(Value::as_str) {
        let tl = t.to_ascii_lowercase();
        if tl.contains("promoted") || tl == "audio-ad" || tl == "audio_ad" || tl == "display-ad" {
            return true;
        }
    }
    if let Some(k) = obj.get("kind").and_then(Value::as_str) {
        let kl = k.to_ascii_lowercase();
        if kl.contains("promoted") || kl == "audio_ad" || kl == "display_ad" || kl == "ad" {
            return true;
        }
    }
    false
}

fn prune_soundcloud_value_recursive(val: &mut Value, depth: usize, visited: &mut usize) -> usize {
    if depth > MAX_SC_DEPTH || *visited >= MAX_SC_NODES {
        return 0;
    }
    *visited += 1;

    match val {
        Value::Object(map) => {
            let mut removed = 0usize;
            for key in ["audio_ads", "display_ads", "promoted_tracks"] {
                if map.remove(key).is_some() {
                    removed += 1;
                }
            }
            for (k, child) in map.iter_mut() {
                // Never touch playback media/transcoding/auth fields
                if matches!(k.as_str(), "media" | "transcodings" | "publisher_metadata") {
                    continue;
                }
                if child.is_object() || child.is_array() {
                    removed += prune_soundcloud_value_recursive(child, depth + 1, visited);
                }
            }
            removed
        }
        Value::Array(items) => {
            let orig_len = items.len();
            items.retain(|it| !is_soundcloud_promoted_item(it));
            let mut removed = orig_len.saturating_sub(items.len());
            for it in items.iter_mut() {
                if *visited >= MAX_SC_NODES {
                    break;
                }
                if it.is_object() || it.is_array() {
                    removed += prune_soundcloud_value_recursive(it, depth + 1, visited);
                }
            }
            removed
        }
        _ => 0,
    }
}

/// Fail-open JSON pruner for SoundCloud `api-v2` feeds: removes promoted/sponsored tracks and
/// inline `audio_ads`/`display_ads` arrays while keeping all organic tracks & stream URLs intact.
pub fn prune_soundcloud_json(json_bytes: &[u8]) -> Option<PruneResult> {
    if json_bytes.is_empty() || json_bytes.len() > MAX_INSPECT_BODY_BYTES {
        return None;
    }
    let mut val: Value = serde_json::from_slice(json_bytes).ok()?;
    if !val.is_object() && !val.is_array() {
        return None;
    }
    let mut visited = 0usize;
    let removed = prune_soundcloud_value_recursive(&mut val, 0, &mut visited);
    if removed == 0 {
        return None;
    }
    let bytes = serde_json::to_vec(&val).ok()?;
    Some(PruneResult {
        bytes,
        stripped_keys: removed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selective_mitm_host_classification_is_airtight() {
        assert_eq!(
            classify_selective_mitm_host("www.youtube.com"),
            Some(SelectiveMitmPlatform::YouTube)
        );
        assert_eq!(
            classify_selective_mitm_host("spclient.wg.spotify.com"),
            Some(SelectiveMitmPlatform::SpotifyWeb)
        );
        assert_eq!(
            classify_selective_mitm_host("gae2-spclient.spotify.com"),
            Some(SelectiveMitmPlatform::SpotifyWeb)
        );
        assert_eq!(
            classify_selective_mitm_host("gue1-spclient.spotify.com"),
            Some(SelectiveMitmPlatform::SpotifyWeb)
        );
        assert_eq!(
            classify_selective_mitm_host("audio-fa.scdn.co"),
            Some(SelectiveMitmPlatform::SpotifyWeb)
        );
        assert_eq!(
            classify_selective_mitm_host("api-v2.soundcloud.com"),
            Some(SelectiveMitmPlatform::SoundCloud)
        );
        assert_eq!(
            classify_selective_mitm_host("soundcloud.com"),
            Some(SelectiveMitmPlatform::SoundCloud)
        );
        assert_eq!(
            classify_selective_mitm_host("p-cdn.us"),
            Some(SelectiveMitmPlatform::SoundCloud)
        );

        // Must NEVER decrypt login/auth, banks, DRM music CDNs, or arbitrary hosts!
        for forbidden in [
            "facebook.com",
            "vietcombank.com.vn",
            "accounts.google.com",
            "accounts.spotify.com",
            "login5.spotify.com",
            "www.spotify.com",
            "open.spotify.com",
            "audio-ak-spotify-com.akamaized.net",
            "audio4-fa.scdn.co",
            "secure.soundcloud.com",
            "cf-hls-media.sndcdn.com",
            "googlevideo.com",
            "evil-spclient.spotify.com.attacker.com",
            "a.b-spclient.spotify.com",
        ] {
            assert_eq!(
                classify_selective_mitm_host(forbidden),
                None,
                "forbidden host `{forbidden}` must NEVER enter selective MITM"
            );
        }
    }

    #[test]
    fn browser_ua_guard_protects_spotify_desktop_from_tls_pinning_breakage() {
        assert!(is_browser_connect_user_agent(Some(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/134.0.0.0 Safari/537.36"
        )));
        assert!(!is_browser_connect_user_agent(Some("Spotify/1.2.50.335 Win32/0")));
        assert!(!is_browser_connect_user_agent(Some(
            "Mozilla/5.0 Spotify/1.2.50"
        )));
        assert!(!is_browser_connect_user_agent(None));
    }

    #[test]
    fn spotify_web_rules_only_neutralize_ad_paths_and_preserve_core_playback() {
        assert!(matches!(
            classify_spotify_web_request("gae2-spclient.spotify.com", "GET", "/ad-logic/flashpoint"),
            Some(MediaShortCircuit::EmptyJsonObject(_))
        ));
        assert!(matches!(
            classify_spotify_web_request("spclient.wg.spotify.com", "GET", "/ads/v2/config"),
            Some(MediaShortCircuit::EmptyJsonObject(_))
        ));
        assert!(matches!(
            classify_spotify_web_request("spclient.wg.spotify.com", "POST", "/ads/v2/events"),
            Some(MediaShortCircuit::NoContent(_))
        ));
        assert!(matches!(
            classify_spotify_web_request("audio-fa.scdn.co", "GET", "/audio/abc123.mp3"),
            Some(MediaShortCircuit::SilentMp3(_))
        ));
        // Preflight OPTIONS & core playback/DRM/metadata MUST pass through untouched!
        assert_eq!(
            classify_spotify_web_request("gae2-spclient.spotify.com", "OPTIONS", "/ad-logic/state"),
            None
        );
        assert_eq!(
            classify_spotify_web_request(
                "gae2-spclient.spotify.com",
                "POST",
                "/remote-config-resolver/v3/unauth/configuration"
            ),
            None
        );
        assert_eq!(
            classify_spotify_web_request("gae2-spclient.spotify.com", "POST", "/widevine-license/v1/audio/license"),
            None
        );
        assert_eq!(
            classify_spotify_web_request("gae2-spclient.spotify.com", "GET", "/connect-state/v1/devices/hobs"),
            None
        );
    }

    #[test]
    fn soundcloud_rules_and_feed_pruner_strip_ads_and_preserve_real_tracks() {
        assert!(matches!(
            classify_soundcloud_request("api-v2.soundcloud.com", "GET", "/audio-ads?client_id=xyz"),
            Some(MediaShortCircuit::EmptyCollectionJson(_))
        ));
        assert!(matches!(
            classify_soundcloud_request("p-cdn.us", "GET", "/public/ad_spot_30s.mp3"),
            Some(MediaShortCircuit::SilentMp3(_))
        ));
        assert_eq!(
            classify_soundcloud_request("api-v2.soundcloud.com", "GET", "/tracks/123456"),
            None
        );

        let feed = serde_json::json!({
            "audio_ads": [{ "id": "ad1" }],
            "collection": [
                { "type": "track-promoted", "track": { "id": 111, "title": "Sponsored Track" } },
                { "type": "track", "is_promoted": true, "id": 222 },
                { "type": "track", "id": 333, "title": "Real NCS Song", "media": { "transcodings": [{ "url": "https://cf-hls-media.sndcdn.com/stream" }] } }
            ],
            "next_href": "https://api-v2.soundcloud.com/stream?offset=10"
        });
        let raw = serde_json::to_vec(&feed).unwrap();
        let res = prune_soundcloud_json(&raw).expect("must prune promoted items + audio_ads");
        assert_eq!(res.stripped_keys, 3);
        let parsed: Value = serde_json::from_slice(&res.bytes).unwrap();
        assert!(parsed.get("audio_ads").is_none());
        let coll = parsed["collection"].as_array().unwrap();
        assert_eq!(coll.len(), 1);
        assert_eq!(coll[0]["id"], 333);
        assert_eq!(
            coll[0]["media"]["transcodings"][0]["url"],
            "https://cf-hls-media.sndcdn.com/stream"
        );
    }

    #[test]
    fn silent_mp3_has_valid_mpeg1_layer3_frame_headers() {
        let mp3 = silent_mp3_01s();
        assert_eq!(mp3.len(), 416);
        for f in 0..4 {
            assert_eq!(&mp3[f * 104..f * 104 + 4], &[0xFF, 0xFB, 0x10, 0xC4]);
        }
    }
}

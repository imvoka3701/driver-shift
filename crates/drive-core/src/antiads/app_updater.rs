//! Pure-Rust GitHub Releases App Update Checker (zero Win32 dependencies, CSP-compliant).
//!
//! Fetches `https://api.github.com/repos/imvoka3701/driver-shift/releases/latest` over `rustls`
//! and compares semantic versions cleanly so users get notified when new YouTube/Spotify/app
//! releases are published without violating the frontend's strict `connect-src` CSP.

use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use http::{HeaderValue, Method, Request, StatusCode};
use http_body_util::{BodyExt, Empty};
use hyper_util::rt::TokioIo;
use serde::{Deserialize, Serialize};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

use crate::antiads::ca_cert::build_upstream_tls_client_config;
use crate::error::{DriveShiftError, Result};

const GITHUB_API_HOST: &str = "api.github.com";
const GITHUB_LATEST_PATH: &str = "/repos/imvoka3701/driver-shift/releases/latest";
const CHECK_TIMEOUT: Duration = Duration::from_secs(12);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_url: String,
    pub release_name: String,
    pub published_at: String,
    pub notes_preview: String,
}

#[derive(Debug, Deserialize)]
struct GithubLatestRelease {
    tag_name: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    published_at: String,
    #[serde(default)]
    body: String,
}

fn parse_semver_tuple(raw: &str) -> (u64, u64, u64) {
    let clean = raw
        .trim()
        .trim_start_matches('v')
        .trim_start_matches('V')
        .split('-')
        .next()
        .unwrap_or("0.0.0");
    let mut parts = clean.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

/// Returns `true` if `latest` is strictly greater than `current` under `major.minor.patch`.
pub fn is_newer_semver(current: &str, latest: &str) -> bool {
    parse_semver_tuple(latest) > parse_semver_tuple(current)
}

/// Queries GitHub Releases API over HTTPS (`rustls` + `webpki-roots`) for the latest DriveShift release.
pub async fn check_github_app_update(current_version: &str) -> Result<AppUpdateCheckResult> {
    let tls_cfg = build_upstream_tls_client_config()?;
    let tcp = tokio::time::timeout(CHECK_TIMEOUT, TcpStream::connect((GITHUB_API_HOST, 443)))
        .await
        .map_err(|_| DriveShiftError::Other("Timeout connecting to api.github.com".into()))?
        .map_err(|e| DriveShiftError::Other(format!("TCP connect error: {e}")))?;
    let _ = tcp.set_nodelay(true);

    let server_name = rustls::pki_types::ServerName::try_from(GITHUB_API_HOST.to_string())
        .map_err(|_| DriveShiftError::Other("Invalid SNI host".into()))?;
    let connector = TlsConnector::from(Arc::clone(&tls_cfg));
    let tls_stream = tokio::time::timeout(CHECK_TIMEOUT, connector.connect(server_name, tcp))
        .await
        .map_err(|_| DriveShiftError::Other("TLS timeout".into()))?
        .map_err(|e| DriveShiftError::Other(format!("TLS error: {e}")))?;

    let (mut sender, conn) =
        hyper::client::conn::http1::handshake(TokioIo::new(tls_stream))
            .await
            .map_err(|e| DriveShiftError::Other(format!("HTTP/1 handshake failed: {e}")))?;
    tokio::spawn(async move {
        let _ = conn.await;
    });

    let req = Request::builder()
        .method(Method::GET)
        .uri(GITHUB_LATEST_PATH)
        .header(http::header::HOST, GITHUB_API_HOST)
        .header(
            http::header::USER_AGENT,
            HeaderValue::from_static("DriveShift-Updater/4.1.0"),
        )
        .header(
            http::header::ACCEPT,
            HeaderValue::from_static("application/vnd.github+json"),
        )
        .header(http::header::CONNECTION, HeaderValue::from_static("close"))
        .body(Empty::<Bytes>::new())
        .map_err(|e| DriveShiftError::Other(e.to_string()))?;

    let resp = tokio::time::timeout(CHECK_TIMEOUT, sender.send_request(req))
        .await
        .map_err(|_| DriveShiftError::Other("GitHub API timeout".into()))?
        .map_err(|e| DriveShiftError::Other(format!("GitHub API request error: {e}")))?;

    if resp.status() == StatusCode::NOT_FOUND {
        return Ok(AppUpdateCheckResult {
            current_version: current_version.to_string(),
            latest_version: current_version.to_string(),
            has_update: false,
            release_url: "https://github.com/imvoka3701/driver-shift/releases".into(),
            release_name: format!("DriveShift v{current_version}"),
            published_at: String::new(),
            notes_preview: String::new(),
        });
    }
    if resp.status() != StatusCode::OK {
        return Err(DriveShiftError::Other(format!(
            "GitHub Releases API returned HTTP {}",
            resp.status()
        )));
    }

    let bytes = tokio::time::timeout(CHECK_TIMEOUT, resp.into_body().collect())
        .await
        .map_err(|_| DriveShiftError::Other("Body read timeout".into()))?
        .map_err(|e| DriveShiftError::Other(e.to_string()))?
        .to_bytes();

    let rel: GithubLatestRelease = serde_json::from_slice(&bytes)
        .map_err(|e| DriveShiftError::Other(format!("Invalid GitHub JSON: {e}")))?;

    let latest_clean = rel.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    let has_update = is_newer_semver(current_version, &latest_clean);
    let notes_preview = rel.body.chars().take(280).collect::<String>();

    Ok(AppUpdateCheckResult {
        current_version: current_version.to_string(),
        latest_version: latest_clean,
        has_update,
        release_url: if rel.html_url.is_empty() {
            "https://github.com/imvoka3701/driver-shift/releases".into()
        } else {
            rel.html_url
        },
        release_name: if rel.name.is_empty() {
            rel.tag_name
        } else {
            rel.name
        },
        published_at: rel.published_at,
        notes_preview,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_v_prefix_and_prerelease() {
        assert!(is_newer_semver("4.1.0", "4.1.1"));
        assert!(is_newer_semver("4.1.0", "v4.2.0"));
        assert!(is_newer_semver("4.1.0", "5.0.0"));
        assert!(!is_newer_semver("4.1.0", "4.1.0"));
        assert!(!is_newer_semver("4.1.0", "v4.0.9"));
        assert!(!is_newer_semver("4.1.0", "v4.1.0-beta.1"));
    }
}

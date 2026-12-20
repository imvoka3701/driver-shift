//! Machine-unique Local Root CA & Selective YouTube Leaf Certificate Minter.
//!
//! Pure-Rust, zero Win32 APIs (Windows `CurrentUser\Root` installation & DPAPI key storage
//! live strictly in `src-tauri/src/antiads/win_ca.rs` per D4).
//!
//! Hard Security Invariant:
//! - `server_config_for_host()` REFUSES to mint a TLS certificate for ANY host outside
//!   `SELECTIVE_YOUTUBE_MITM_HOSTS` OR matching `bypass_mitm` (banks, wallets, auth, games,
//!   Windows Update, `googlevideo.com`). Even if a caller bug invoked it on a bank host,
//!   it returns an explicit error and NEVER signs a certificate!

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use chrono::{Datelike, Duration as ChronoDuration, Utc};
use rcgen::{
    BasicConstraints, Certificate, CertificateParams, DistinguishedName, DnType,
    ExtendedKeyUsagePurpose, IsCa, KeyPair, KeyUsagePurpose, SerialNumber, PKCS_ECDSA_P256_SHA256,
};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{ClientConfig, RootCertStore, ServerConfig};
use sha2::{Digest, Sha256};

use crate::antiads::config::host_matches_bypass;
use crate::antiads::media_prune::is_selective_mitm_host;
use crate::error::{DriveShiftError, Result};

pub const DRIVESHIFT_CA_COMMON_NAME: &str = "DriveShift Local YouTube Filter CA";
pub const DRIVESHIFT_CA_ORG: &str = "DriveShift Local Security";

/// Exported material for persisting the machine-unique Root CA (caller encrypts `ca_key_pem` via DPAPI).
#[derive(Debug, Clone)]
pub struct GeneratedCaMaterial {
    pub ca_cert_der: Vec<u8>,
    pub ca_cert_pem: String,
    pub ca_key_pem: String,
    pub sha256_thumbprint: String,
}

/// Computes uppercase hex SHA-256 thumbprint of a DER-encoded X.509 certificate.
pub fn cert_sha256_thumbprint(der: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(der);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        out.push_str(&format!("{b:02X}"));
    }
    out
}

pub const ROOT_CA_NOT_BEFORE_YMD: (i32, u8, u8) = (2025, 1, 1);
pub const ROOT_CA_NOT_AFTER_YMD: (i32, u8, u8) = (2036, 12, 31);
pub const LEAF_CERT_BACKDATE_DAYS: i64 = 1;
pub const LEAF_CERT_FORWARD_DAYS: i64 = 365;
pub const MAX_LEAF_VALIDITY_DAYS: i64 = 398;

fn deterministic_serial_from_key(ca_key: &KeyPair) -> SerialNumber {
    let digest = Sha256::digest(ca_key.public_key_der());
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    // Ensure strictly positive ASN.1 INTEGER with non-zero MSB
    bytes[0] = (bytes[0] & 0x7F) | 0x01;
    SerialNumber::from_slice(&bytes)
}

fn build_deterministic_ca_params(ca_key: &KeyPair) -> CertificateParams {
    let mut params = CertificateParams::default();
    let mut dn = DistinguishedName::new();
    dn.push(DnType::CommonName, DRIVESHIFT_CA_COMMON_NAME);
    dn.push(DnType::OrganizationName, DRIVESHIFT_CA_ORG);
    params.distinguished_name = dn;
    params.serial_number = Some(deterministic_serial_from_key(ca_key));
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::CrlSign,
        KeyUsagePurpose::DigitalSignature,
    ];
    // Deterministic Root CA validity window (2025-01-01..2036-12-31 = 4,382 days, 2-level chain: no intermediate CA).
    let now = rcgen::date_time_ymd(
        ROOT_CA_NOT_BEFORE_YMD.0,
        ROOT_CA_NOT_BEFORE_YMD.1,
        ROOT_CA_NOT_BEFORE_YMD.2,
    );
    let end = rcgen::date_time_ymd(
        ROOT_CA_NOT_AFTER_YMD.0,
        ROOT_CA_NOT_AFTER_YMD.1,
        ROOT_CA_NOT_AFTER_YMD.2,
    );
    params.not_before = now;
    params.not_after = end;
    params
}

/// Thread-safe Local Root CA & cached selective leaf certificate minter.
pub struct DriveShiftLocalCa {
    ca_cert_der: Vec<u8>,
    ca_cert_pem: String,
    ca_thumbprint: String,
    issuer_cert: Certificate,
    ca_key: KeyPair,
    leaf_cache: RwLock<HashMap<String, Arc<ServerConfig>>>,
}

impl DriveShiftLocalCa {
    /// Generates a brand-new machine-unique ECDSA P-256 Root CA.
    pub fn generate_new() -> Result<(Self, GeneratedCaMaterial)> {
        let ca_key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)
            .map_err(|e| DriveShiftError::Other(format!("rcgen CA keygen failed: {e}")))?;
        let params = build_deterministic_ca_params(&ca_key);
        let issuer_cert = params
            .self_signed(&ca_key)
            .map_err(|e| DriveShiftError::Other(format!("rcgen CA self-sign failed: {e}")))?;

        let ca_cert_der = issuer_cert.der().to_vec();
        let ca_cert_pem = issuer_cert.pem();
        let ca_key_pem = ca_key.serialize_pem();
        let ca_thumbprint = cert_sha256_thumbprint(&ca_cert_der);

        let material = GeneratedCaMaterial {
            ca_cert_der: ca_cert_der.clone(),
            ca_cert_pem: ca_cert_pem.clone(),
            ca_key_pem,
            sha256_thumbprint: ca_thumbprint.clone(),
        };

        let instance = Self {
            ca_cert_der,
            ca_cert_pem,
            ca_thumbprint,
            issuer_cert,
            ca_key,
            leaf_cache: RwLock::new(HashMap::new()),
        };

        Ok((instance, material))
    }

    /// Reloads a previously persisted machine-unique Root CA from `(ca_cert_der, ca_cert_pem, ca_key_pem)`.
    /// Keeps the exact same DER bytes & thumbprint that Windows trusts in `CurrentUser\Root`.
    pub fn from_stored(
        ca_cert_der: Vec<u8>,
        ca_cert_pem: String,
        ca_key_pem: &str,
    ) -> Result<Self> {
        if ca_cert_der.is_empty() {
            return Err(DriveShiftError::Other(
                "Stored CA DER certificate is empty".into(),
            ));
        }
        let ca_key = KeyPair::from_pem(ca_key_pem)
            .map_err(|e| DriveShiftError::Other(format!("Invalid stored CA key PEM: {e}")))?;
        let params = build_deterministic_ca_params(&ca_key);
        let issuer_cert = params.self_signed(&ca_key).map_err(|e| {
            DriveShiftError::Other(format!("Failed to reconstruct CA issuer context: {e}"))
        })?;
        let ca_thumbprint = cert_sha256_thumbprint(&ca_cert_der);

        Ok(Self {
            ca_cert_der,
            ca_cert_pem,
            ca_thumbprint,
            issuer_cert,
            ca_key,
            leaf_cache: RwLock::new(HashMap::new()),
        })
    }

    pub fn ca_cert_der(&self) -> &[u8] {
        &self.ca_cert_der
    }

    pub fn ca_cert_pem(&self) -> &str {
        &self.ca_cert_pem
    }

    pub fn sha256_thumbprint(&self) -> &str {
        &self.ca_thumbprint
    }

    /// Mints leaf certificate `(leaf_der, leaf_key_pkcs8_der)` with explicit validity window
    /// `(now - backdate_days) .. (now + forward_days)` for an already-authorized host.
    fn mint_leaf_material(
        &self,
        normalized_host: &str,
        backdate_days: i64,
        forward_days: i64,
    ) -> Result<(Vec<u8>, Vec<u8>)> {
        let leaf_key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)
            .map_err(|e| DriveShiftError::Other(format!("leaf keygen failed: {e}")))?;

        let mut leaf_params = CertificateParams::new(vec![normalized_host.to_string()])
            .map_err(|e| DriveShiftError::Other(format!("leaf SAN invalid: {e}")))?;
        let mut dn = DistinguishedName::new();
        dn.push(DnType::CommonName, normalized_host.to_string());
        dn.push(DnType::OrganizationName, DRIVESHIFT_CA_ORG);
        leaf_params.distinguished_name = dn;
        leaf_params.is_ca = IsCa::ExplicitNoCa;
        leaf_params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        leaf_params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];

        let now = Utc::now();
        let nb = now - ChronoDuration::days(backdate_days);
        let na = now + ChronoDuration::days(forward_days);
        leaf_params.not_before = rcgen::date_time_ymd(nb.year(), nb.month() as u8, nb.day() as u8);
        leaf_params.not_after = rcgen::date_time_ymd(na.year(), na.month() as u8, na.day() as u8);

        let leaf_cert = leaf_params
            .signed_by(&leaf_key, &self.issuer_cert, &self.ca_key)
            .map_err(|e| DriveShiftError::Other(format!("leaf sign failed: {e}")))?;

        Ok((leaf_cert.der().to_vec(), leaf_key.serialize_der()))
    }

    fn build_server_config_from_leaf(
        &self,
        leaf_der: Vec<u8>,
        leaf_key_pkcs8_der: Vec<u8>,
    ) -> Result<Arc<ServerConfig>> {
        let chain = vec![
            CertificateDer::from(leaf_der),
            CertificateDer::from(self.ca_cert_der.clone()),
        ];
        let priv_key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(leaf_key_pkcs8_der));

        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let mut server_cfg = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|e| DriveShiftError::Other(format!("rustls versions error: {e}")))?
            .with_no_client_auth()
            .with_single_cert(chain, priv_key)
            .map_err(|e| DriveShiftError::Other(format!("rustls leaf config error: {e}")))?;

        // Force HTTP/1.1 inside selective YouTube MITM; all non-MITM hosts tunneled over HTTP CONNECT
        // negotiate TCP/HTTP/2 natively (QUIC/H3 over UDP is not carried through HTTP CONNECT).
        server_cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
        Ok(Arc::new(server_cfg))
    }

    /// Mints a fresh DER-encoded production leaf certificate for an allowlisted YouTube host
    /// (`now - 1d .. now + 365d`, strictly `<= 398` days). Enforces the exact same allowlist/bypass refusal.
    pub fn mint_leaf_der_for_host(
        &self,
        host: &str,
        bypass_patterns: &[String],
    ) -> Result<Vec<u8>> {
        let normalized = host.trim().trim_end_matches('.').to_ascii_lowercase();
        if !is_selective_mitm_host(&normalized) || host_matches_bypass(&normalized, bypass_patterns) {
            return Err(DriveShiftError::Other(format!(
                "MITM certificate refused for non-allowlisted or bypassed host `{normalized}`"
            )));
        }
        let (leaf_der, _) = self.mint_leaf_material(
            &normalized,
            LEAF_CERT_BACKDATE_DAYS,
            LEAF_CERT_FORWARD_DAYS,
        )?;
        Ok(leaf_der)
    }

    /// Test-only helper for C11(c) negative verification: mints a leaf with custom validity days
    /// ONLY for synthetic `*.driveshift.local` test hosts (strictly refuses all real domains).
    pub fn mint_synthetic_local_test_leaf(
        &self,
        host: &str,
        backdate_days: i64,
        forward_days: i64,
    ) -> Result<(Arc<ServerConfig>, Vec<u8>)> {
        let normalized = host.trim().trim_end_matches('.').to_ascii_lowercase();
        if !normalized.ends_with(".driveshift.local") {
            return Err(DriveShiftError::Other(format!(
                "Synthetic test leaf refused for non-local host `{normalized}`"
            )));
        }
        let (leaf_der, leaf_key_der) =
            self.mint_leaf_material(&normalized, backdate_days, forward_days)?;
        let cfg = self.build_server_config_from_leaf(leaf_der.clone(), leaf_key_der)?;
        Ok((cfg, leaf_der))
    }

    /// Mints (or fetches cached) TLS `ServerConfig` ONLY for allowlisted YouTube hosts.
    /// Hard-fails for any non-YouTube or bypassed host (defense-in-depth).
    pub fn server_config_for_host(
        &self,
        host: &str,
        bypass_patterns: &[String],
    ) -> Result<Arc<ServerConfig>> {
        let normalized = host.trim().trim_end_matches('.').to_ascii_lowercase();
        if !is_selective_mitm_host(&normalized) || host_matches_bypass(&normalized, bypass_patterns) {
            return Err(DriveShiftError::Other(format!(
                "MITM certificate refused for non-allowlisted or bypassed host `{normalized}`"
            )));
        }

        if let Ok(guard) = self.leaf_cache.read() {
            if let Some(cfg) = guard.get(&normalized) {
                return Ok(Arc::clone(cfg));
            }
        }

        let (leaf_der, leaf_key_der) = self.mint_leaf_material(
            &normalized,
            LEAF_CERT_BACKDATE_DAYS,
            LEAF_CERT_FORWARD_DAYS,
        )?;
        let arc_cfg = self.build_server_config_from_leaf(leaf_der, leaf_key_der)?;

        if let Ok(mut guard) = self.leaf_cache.write() {
            guard.insert(normalized, Arc::clone(&arc_cfg));
        }
        Ok(arc_cfg)
    }
}

/// Builds a shared `rustls::ClientConfig` trusting Mozilla's `webpki-roots` for upstream YouTube TLS.
pub fn build_upstream_tls_client_config() -> Result<Arc<ClientConfig>> {
    let mut root_store = RootCertStore::empty();
    root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut cfg = ClientConfig::builder_with_provider(provider)
    .with_safe_default_protocol_versions()
    .map_err(|e| DriveShiftError::Other(format!("rustls client versions error: {e}")))?
    .with_root_certificates(root_store)
    .with_no_client_auth();

    cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(Arc::new(cfg))
}

/// Spawns an ephemeral localhost HTTPS responder using `server_cfg` (used by C11c real-Chrome cert tests).
pub async fn spawn_ephemeral_tls_responder(
    server_cfg: Arc<ServerConfig>,
    body: &'static str,
) -> Result<(u16, tokio::task::JoinHandle<()>)> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio_rustls::TlsAcceptor;

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| DriveShiftError::Other(format!("bind tls test server: {e}")))?;
    let port = listener
        .local_addr()
        .map_err(|e| DriveShiftError::Other(format!("local_addr: {e}")))?
        .port();
    let acceptor = TlsAcceptor::from(server_cfg);
    let handle = tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let acc = acceptor.clone();
            tokio::spawn(async move {
                if let Ok(mut tls) = acc.accept(tcp).await {
                    let mut buf = [0u8; 2048];
                    let _ = tls.read(&mut buf).await;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = tls.write_all(resp.as_bytes()).await;
                    let _ = tls.shutdown().await;
                }
            });
        }
    });
    Ok((port, handle))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::antiads::config::default_bypass_mitm;

    #[test]
    fn refuses_banks_and_non_youtube_hosts_always() {
        let (ca, mat) = DriveShiftLocalCa::generate_new().expect("generate CA");
        assert_eq!(mat.sha256_thumbprint.len(), 64);

        let bypass = default_bypass_mitm();
        assert!(ca.server_config_for_host("vietcombank.com.vn", &bypass).is_err());
        assert!(ca.server_config_for_host("momo.vn", &bypass).is_err());
        assert!(ca.server_config_for_host("github.com", &bypass).is_err());
        assert!(ca.server_config_for_host("rr1---sn-abc.googlevideo.com", &bypass).is_err());
        assert!(ca.server_config_for_host("accounts.google.com", &bypass).is_err());

        // Allowed YouTube host succeeds and caches
        let cfg1 = ca
            .server_config_for_host("www.youtube.com", &bypass)
            .expect("mint www.youtube.com");
        let cfg2 = ca
            .server_config_for_host("www.youtube.com", &bypass)
            .expect("cached www.youtube.com");
        assert!(Arc::ptr_eq(&cfg1, &cfg2));
    }

    #[tokio::test]
    async fn reloaded_ca_mints_valid_tls_leaf_verified_by_client() {
        let (_orig, mat) = DriveShiftLocalCa::generate_new().expect("generate CA");
        let reloaded = DriveShiftLocalCa::from_stored(
            mat.ca_cert_der.clone(),
            mat.ca_cert_pem.clone(),
            &mat.ca_key_pem,
        )
        .expect("reload CA");
        assert_eq!(reloaded.sha256_thumbprint(), mat.sha256_thumbprint);

        let server_cfg = reloaded
            .server_config_for_host("www.youtube.com", &default_bypass_mitm())
            .expect("mint leaf after reload");

        // Build a rustls ClientConfig trusting ONLY the original stored CA DER
        let mut roots = RootCertStore::empty();
        roots
            .add(CertificateDer::from(mat.ca_cert_der.clone()))
            .expect("add CA root");
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let client_cfg = Arc::new(
            ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth(),
        );

        let (c_io, s_io) = tokio::io::duplex(16 * 1024);
        let acceptor = tokio_rustls::TlsAcceptor::from(server_cfg);
        let connector = tokio_rustls::TlsConnector::from(client_cfg);
        let sni = rustls::pki_types::ServerName::try_from("www.youtube.com".to_string()).unwrap();

        let (c_res, s_res) = tokio::join!(connector.connect(sni, c_io), acceptor.accept(s_io));
        assert!(c_res.is_ok(), "client TLS verify failed: {:?}", c_res.err());
        assert!(s_res.is_ok(), "server TLS accept failed: {:?}", s_res.err());
    }
}

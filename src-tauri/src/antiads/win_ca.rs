//! Windows `CurrentUser\Root` CA store & DPAPI private-key storage for Tier 2 Selective YouTube Filtering.
//!
//! Security & UX invariants:
//! - Installs ONLY into `CurrentUser\Root` (NO UAC Admin required; standard Windows security prompt once).
//! - Machine-unique ECDSA P-256 Root CA private key is encrypted on disk via Windows DPAPI
//!   (`CryptProtectData` bound to current Windows user) — NEVER stored in plaintext!
//! - Completely reversible: `remove_driveshift_ca_from_current_user_root()` cleans every trace on disable/uninstall.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use drive_core::antiads::ca_cert::{DriveShiftLocalCa, DRIVESHIFT_CA_COMMON_NAME};
use serde::{Deserialize, Serialize};

const CA_DIR_NAME: &str = "ca";
const CA_DER_FILE: &str = "driveshift-youtube-ca.der";
const CA_PEM_FILE: &str = "driveshift-youtube-ca.pem";
const CA_KEY_DPAPI_FILE: &str = "driveshift-youtube-ca.key.dpapi";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CaInstallOutcome {
    AlreadyTrusted,
    Installed,
    UserDeclined,
    UnsupportedPlatform,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaStatusSnapshot {
    pub exists_on_disk: bool,
    pub trusted_in_user_root: bool,
    pub sha256_thumbprint: Option<String>,
    pub cert_path: String,
}

pub fn ca_dir_for(state_root: &Path) -> PathBuf {
    state_root.join(CA_DIR_NAME)
}

#[cfg(windows)]
fn dpapi_protect(plain: &[u8]) -> Result<Vec<u8>, String> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(plain.len()).map_err(|_| "CA key too large".to_string())?,
        pbData: plain.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();
    let ok = unsafe {
        CryptProtectData(
            &in_blob,
            windows::core::w!("DriveShift AntiAds Local CA Key"),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if let Err(err) = ok {
        return Err(format!("CryptProtectData failed: {err}"));
    }
    let slice = unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) };
    let protected = slice.to_vec();
    unsafe {
        let _ = LocalFree(HLOCAL(out_blob.pbData as *mut core::ffi::c_void));
    }
    Ok(protected)
}

#[cfg(windows)]
fn dpapi_unprotect(cipher: &[u8]) -> Result<Vec<u8>, String> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(cipher.len()).map_err(|_| "DPAPI blob too large".to_string())?,
        pbData: cipher.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();
    let ok = unsafe {
        CryptUnprotectData(
            &in_blob,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if let Err(err) = ok {
        return Err(format!("CryptUnprotectData failed: {err}"));
    }
    let slice = unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) };
    let plain = slice.to_vec();
    unsafe {
        let _ = LocalFree(HLOCAL(out_blob.pbData as *mut core::ffi::c_void));
    }
    Ok(plain)
}

#[cfg(not(windows))]
fn dpapi_protect(plain: &[u8]) -> Result<Vec<u8>, String> {
    Ok(plain.to_vec())
}

#[cfg(not(windows))]
fn dpapi_unprotect(cipher: &[u8]) -> Result<Vec<u8>, String> {
    Ok(cipher.to_vec())
}

/// Loads existing machine-unique Root CA from `%APPDATA%\DriveShift\antiads\ca\` (decrypting key via DPAPI),
/// or generates & persists a brand-new CA if missing/corrupt.
pub fn load_or_create_machine_ca(state_root: &Path) -> Result<Arc<DriveShiftLocalCa>, String> {
    let dir = ca_dir_for(state_root);
    let der_path = dir.join(CA_DER_FILE);
    let pem_path = dir.join(CA_PEM_FILE);
    let key_path = dir.join(CA_KEY_DPAPI_FILE);

    if der_path.is_file() && pem_path.is_file() && key_path.is_file() {
        if let (Ok(der), Ok(pem), Ok(enc_key)) = (
            fs::read(&der_path),
            fs::read_to_string(&pem_path),
            fs::read(&key_path),
        ) {
            if let Ok(plain_key) = dpapi_unprotect(&enc_key) {
                if let Ok(key_pem) = String::from_utf8(plain_key) {
                    if let Ok(ca) = DriveShiftLocalCa::from_stored(der, pem, &key_pem) {
                        return Ok(Arc::new(ca));
                    }
                }
            }
        }
    }

    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create CA dir {}: {e}", dir.display()))?;
    let (ca, mat) = DriveShiftLocalCa::generate_new().map_err(|e| e.to_string())?;
    let enc_key = dpapi_protect(mat.ca_key_pem.as_bytes())?;

    fs::write(&der_path, &mat.ca_cert_der)
        .map_err(|e| format!("Write CA DER failed: {e}"))?;
    fs::write(&pem_path, &mat.ca_cert_pem)
        .map_err(|e| format!("Write CA PEM failed: {e}"))?;
    fs::write(&key_path, &enc_key)
        .map_err(|e| format!("Write DPAPI CA key failed: {e}"))?;

    Ok(Arc::new(ca))
}

/// Inspects CA status on disk and in Windows `CurrentUser\Root` without modifying anything.
pub fn inspect_ca_status(state_root: &Path) -> CaStatusSnapshot {
    let dir = ca_dir_for(state_root);
    let der_path = dir.join(CA_DER_FILE);
    if !der_path.is_file() {
        return CaStatusSnapshot {
            exists_on_disk: false,
            trusted_in_user_root: false,
            sha256_thumbprint: None,
            cert_path: der_path.to_string_lossy().to_string(),
        };
    }
    match fs::read(&der_path) {
        Ok(der) if !der.is_empty() => {
            let thumb = drive_core::antiads::ca_cert::cert_sha256_thumbprint(&der);
            let trusted = is_ca_trusted_in_current_user_root(&der);
            CaStatusSnapshot {
                exists_on_disk: true,
                trusted_in_user_root: trusted,
                sha256_thumbprint: Some(thumb),
                cert_path: der_path.to_string_lossy().to_string(),
            }
        }
        _ => CaStatusSnapshot {
            exists_on_disk: false,
            trusted_in_user_root: false,
            sha256_thumbprint: None,
            cert_path: der_path.to_string_lossy().to_string(),
        },
    }
}

/// Returns `true` if `ca_der` is already installed in `CurrentUser\Root`.
#[cfg(windows)]
pub fn is_ca_trusted_in_current_user_root(ca_der: &[u8]) -> bool {
    use windows::Win32::Security::Cryptography::{
        CertCloseStore, CertEnumCertificatesInStore, CertOpenSystemStoreW,
    };

    if ca_der.is_empty() {
        return false;
    }

    let store = match unsafe { CertOpenSystemStoreW(None, windows::core::w!("ROOT")) } {
        Ok(s) if !s.is_invalid() => s,
        _ => return false,
    };

    let mut found = false;
    let mut prev: *const windows::Win32::Security::Cryptography::CERT_CONTEXT = std::ptr::null();
    loop {
        let ctx = unsafe { CertEnumCertificatesInStore(store, Some(prev)) };
        if ctx.is_null() {
            break;
        }
        let encoded = unsafe {
            std::slice::from_raw_parts((*ctx).pbCertEncoded, (*ctx).cbCertEncoded as usize)
        };
        if encoded == ca_der {
            found = true;
            // CertEnumCertificatesInStore frees `prev` on next call; free current explicitly before break
            unsafe {
                let _ = windows::Win32::Security::Cryptography::CertFreeCertificateContext(Some(ctx));
            }
            break;
        }
        prev = ctx;
    }

    let _ = unsafe { CertCloseStore(store, 0) };
    found
}

#[cfg(not(windows))]
pub fn is_ca_trusted_in_current_user_root(_ca_der: &[u8]) -> bool {
    false
}

/// Installs `ca_der` into Windows `CurrentUser\Root` (idempotent, NO UAC Admin needed).
/// Windows presents its standard 1-time user confirmation prompt; if user declines (`ERROR_CANCELLED`),
/// returns `Ok(CaInstallOutcome::UserDeclined)` cleanly without throwing an error.
#[cfg(windows)]
pub fn install_ca_to_current_user_root(ca_der: &[u8]) -> Result<CaInstallOutcome, String> {
    use windows::Win32::Security::Cryptography::{
        CertAddEncodedCertificateToStore, CertCloseStore, CertOpenSystemStoreW,
        CERT_STORE_ADD_REPLACE_EXISTING, PKCS_7_ASN_ENCODING, X509_ASN_ENCODING,
    };

    if ca_der.is_empty() {
        return Err("CA DER bytes are empty".into());
    }
    if is_ca_trusted_in_current_user_root(ca_der) {
        return Ok(CaInstallOutcome::AlreadyTrusted);
    }

    let store = unsafe { CertOpenSystemStoreW(None, windows::core::w!("ROOT")) }
        .map_err(|e| format!("CertOpenSystemStoreW(ROOT) failed: {e}"))?;

    let add_res = unsafe {
        CertAddEncodedCertificateToStore(
            store,
            X509_ASN_ENCODING | PKCS_7_ASN_ENCODING,
            ca_der,
            CERT_STORE_ADD_REPLACE_EXISTING,
            None,
        )
    };
    let _ = unsafe { CertCloseStore(store, 0) };

    match add_res {
        Ok(()) => Ok(CaInstallOutcome::Installed),
        Err(err) => {
            // HRESULT_FROM_WIN32(ERROR_CANCELLED = 1223) = 0x800704C7
            let code = err.code().0 as u32;
            if code == 0x8007_04C7 || (code & 0xFFFF) == 1223 {
                Ok(CaInstallOutcome::UserDeclined)
            } else {
                Err(format!("CertAddEncodedCertificateToStore failed ({code:#010x}): {err}"))
            }
        }
    }
}

#[cfg(not(windows))]
pub fn install_ca_to_current_user_root(_ca_der: &[u8]) -> Result<CaInstallOutcome, String> {
    Ok(CaInstallOutcome::UnsupportedPlatform)
}

/// Removes all DriveShift Local YouTube Filter CA certificates from `CurrentUser\Root`.
/// If `delete_disk_files` is true (e.g., on full uninstall), also removes `%APPDATA%\DriveShift\antiads\ca\`.
#[cfg(windows)]
pub fn remove_driveshift_ca_from_current_user_root(
    state_root: &Path,
    delete_disk_files: bool,
) -> Result<usize, String> {
    use windows::Win32::Security::Cryptography::{
        CertCloseStore, CertDeleteCertificateFromStore, CertDuplicateCertificateContext,
        CertEnumCertificatesInStore, CertGetNameStringW, CertOpenSystemStoreW,
        CERT_NAME_SIMPLE_DISPLAY_TYPE,
    };

    let expected_der = fs::read(ca_dir_for(state_root).join(CA_DER_FILE)).ok();
    let store = unsafe { CertOpenSystemStoreW(None, windows::core::w!("ROOT")) }
        .map_err(|e| format!("CertOpenSystemStoreW(ROOT) failed: {e}"))?;

    let mut to_delete = Vec::new();
    let mut prev: *const windows::Win32::Security::Cryptography::CERT_CONTEXT = std::ptr::null();
    loop {
        let ctx = unsafe { CertEnumCertificatesInStore(store, Some(prev)) };
        if ctx.is_null() {
            break;
        }
        let encoded = unsafe {
            std::slice::from_raw_parts((*ctx).pbCertEncoded, (*ctx).cbCertEncoded as usize)
        };
        let mut matched = expected_der
            .as_deref()
            .map(|d| d == encoded)
            .unwrap_or(false);

        if !matched {
            let mut buf = [0u16; 256];
            let len = unsafe {
                CertGetNameStringW(
                    ctx,
                    CERT_NAME_SIMPLE_DISPLAY_TYPE,
                    0,
                    None,
                    Some(&mut buf),
                )
            };
            if len > 1 {
                let name = String::from_utf16_lossy(&buf[..(len as usize - 1)]);
                if name.contains(DRIVESHIFT_CA_COMMON_NAME) {
                    matched = true;
                }
            }
        }

        if matched {
            let dup = unsafe { CertDuplicateCertificateContext(Some(ctx)) };
            if !dup.is_null() {
                to_delete.push(dup);
            }
        }
        prev = ctx;
    }

    let mut removed = 0usize;
    for dup in to_delete {
        // CertDeleteCertificateFromStore always frees the context handle passed to it.
        if unsafe { CertDeleteCertificateFromStore(dup) }.is_ok() {
            removed += 1;
        }
    }
    let _ = unsafe { CertCloseStore(store, 0) };

    if delete_disk_files {
        let dir = ca_dir_for(state_root);
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
    }

    Ok(removed)
}

#[cfg(not(windows))]
pub fn remove_driveshift_ca_from_current_user_root(
    state_root: &Path,
    delete_disk_files: bool,
) -> Result<usize, String> {
    if delete_disk_files {
        let dir = ca_dir_for(state_root);
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpapi_ca_roundtrip_persists_and_reloads_exact_thumbprint() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "driveshift-ca-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&tmp_dir).unwrap();
        let ca1 = load_or_create_machine_ca(&tmp_dir).expect("create CA");
        let ca2 = load_or_create_machine_ca(&tmp_dir).expect("reload CA");
        assert_eq!(ca1.sha256_thumbprint(), ca2.sha256_thumbprint());
        assert_eq!(ca1.ca_cert_der(), ca2.ca_cert_der());

        // Key file on disk MUST NOT contain plaintext PEM header on Windows (DPAPI encrypted!)
        let raw_key_file = fs::read(ca_dir_for(&tmp_dir).join(CA_KEY_DPAPI_FILE)).unwrap();
        #[cfg(windows)]
        assert!(
            !String::from_utf8_lossy(&raw_key_file).contains("BEGIN PRIVATE KEY"),
            "CA private key MUST be DPAPI-encrypted on Windows, never plaintext!"
        );
        let _ = fs::remove_dir_all(&tmp_dir);
    }

    /// P0.8-CONT C11(c) Negative Pair on REAL HEADED Chrome:
    /// Uses the REAL machine DriveShift Root CA installed in `CurrentUser\Root`, serves:
    ///   - Positive control: 366-day leaf (`ok-366d.driveshift.local`)
    ///   - Negative pair:  1,460-day leaf (`bad-1460d.driveshift.local`)
    /// Launches real headed Chrome (`--log-net-log`, ZERO `--ignore-certificate-errors`)
    /// and prints Chrome's exact real verdict + net-log evidence, then removes temp leaf files.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "Launches real headed Chrome against CurrentUser\\Root CA; run explicitly with --ignored --nocapture"]
    async fn p08_c11c_real_chrome_366d_vs_1460d_leaf() {
        use drive_core::antiads::ca_cert::spawn_ephemeral_tls_responder;

        let state_root = PathBuf::from(std::env::var("APPDATA").unwrap_or_else(|_| ".".into()))
            .join("DriveShift")
            .join("antiads");
        let ca = load_or_create_machine_ca(&state_root).expect("load machine CA");
        let trusted = is_ca_trusted_in_current_user_root(ca.ca_cert_der());
        println!("C11C_CA_THUMBPRINT={} TRUSTED_IN_CURRENTUSER_ROOT={}", ca.sha256_thumbprint(), trusted);
        assert!(
            trusted,
            "DriveShift Root CA must be installed in CurrentUser\\Root before running C11(c)!"
        );

        let (cfg_366, der_366) = ca
            .mint_synthetic_local_test_leaf("ok-366d.driveshift.local", 1, 365)
            .expect("mint 366d test leaf");
        let (cfg_1460, der_1460) = ca
            .mint_synthetic_local_test_leaf("bad-1460d.driveshift.local", 1, 1459)
            .expect("mint 1460d test leaf");

        // Verify actual validity_days of the 1460d negative leaf via Windows X509Certificate2, then delete temp .cer
        let tmp_dir = std::env::temp_dir().join(format!(
            "ds-c11c-{}",
            &uuid::Uuid::new_v4().simple().to_string()[..8]
        ));
        fs::create_dir_all(&tmp_dir).unwrap();
        let cer_366 = tmp_dir.join("leaf_366d.cer");
        let cer_1460 = tmp_dir.join("leaf_1460d.cer");
        fs::write(&cer_366, &der_366).unwrap();
        fs::write(&cer_1460, &der_1460).unwrap();

        let ps_inspect = format!(
            r#"
$c1 = New-Object System.Security.Cryptography.X509Certificates.X509Certificate2("{}")
$c2 = New-Object System.Security.Cryptography.X509Certificates.X509Certificate2("{}")
Write-Output ("TEST_LEAF_366D_DAYS=" + [math]::Round(($c1.NotAfter - $c1.NotBefore).TotalDays, 2) + " NOT_BEFORE=" + $c1.NotBefore.ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ") + " NOT_AFTER=" + $c1.NotAfter.ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ"))
Write-Output ("TEST_LEAF_1460D_DAYS=" + [math]::Round(($c2.NotAfter - $c2.NotBefore).TotalDays, 2) + " NOT_BEFORE=" + $c2.NotBefore.ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ") + " NOT_AFTER=" + $c2.NotAfter.ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ"))
"#,
            cer_366.display().to_string().replace('\\', "\\\\"),
            cer_1460.display().to_string().replace('\\', "\\\\")
        );
        let inspect_out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps_inspect])
            .output()
            .unwrap();
        println!("{}", String::from_utf8_lossy(&inspect_out.stdout).trim());
        // Immediately remove temp leaf .cer files
        let _ = fs::remove_file(&cer_366);
        let _ = fs::remove_file(&cer_1460);

        let (p366, h366) = spawn_ephemeral_tls_responder(cfg_366, "OK_366D_ACCEPTED")
            .await
            .unwrap();
        let (p1460, h1460) = spawn_ephemeral_tls_responder(cfg_1460, "BAD_1460D_ACCEPTED")
            .await
            .unwrap();

        let js_path = tmp_dir.join("c11c_chrome.cjs");
        let ud_path = tmp_dir.join("ud");
        let netlog_path = tmp_dir.join("c11c_netlog.json");
        let js_code = r#"
const fs = require("node:fs");
const { spawn, execSync } = require("node:child_process");
(async () => {
  const p366 = process.argv[2];
  const p1460 = process.argv[3];
  const ud = process.argv[4];
  const netlog = process.argv[5];
  const cdpPort = 9645;
  const proc = spawn("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe", [
    `--user-data-dir=${ud}`,
    `--remote-debugging-port=${cdpPort}`,
    "--host-resolver-rules=MAP *.driveshift.local 127.0.0.1",
    `--log-net-log=${netlog}`,
    "--net-log-capture-mode=IncludeSensitive",
    "--no-first-run",
    "--no-default-browser-check",
    "--window-size=960,640",
    "about:blank"
  ], { stdio: "ignore" });
  try {
    let target = null;
    for (let i = 0; i < 60; i++) {
      try {
        const r = await fetch(`http://127.0.0.1:${cdpPort}/json/list`);
        const list = await r.json();
        target = list.find(t => t.type === "page");
        if (target) break;
      } catch {}
      await new Promise(r => setTimeout(r, 250));
    }
    if (!target) throw new Error("CDP target missing");
    const ws = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
    let id = 1; const pending = new Map();
    let curRec = null;
    ws.onmessage = (ev) => {
      const m = JSON.parse(ev.data.toString());
      if (m.id && pending.has(m.id)) { pending.get(m.id)(m.result); pending.delete(m.id); }
      if (!curRec) return;
      if (m.method === "Network.responseReceived" && m.params.type === "Document") {
        const r = m.params.response;
        curRec.status = r.status;
        curRec.securityState = r.securityState;
        curRec.securityDetails = r.securityDetails ? {
          subjectName: r.securityDetails.subjectName,
          issuer: r.securityDetails.issuer,
          protocol: r.securityDetails.protocol,
          validFrom: r.securityDetails.validFrom,
          validTo: r.securityDetails.validTo,
          sanList: r.securityDetails.sanList,
          certValidityDays: Math.round(((r.securityDetails.validTo - r.securityDetails.validFrom) / 86400) * 100) / 100
        } : null;
      }
      if (m.method === "Network.loadingFailed" && m.params.type === "Document") {
        curRec.errorText = m.params.errorText;
        curRec.canceled = m.params.canceled;
      }
    };
    const send = (method, params={}) => new Promise((res, rej) => {
      const i = id++;
      const t = setTimeout(() => { pending.delete(i); rej(new Error("timeout " + method)); }, 15000);
      pending.set(i, (v) => { clearTimeout(t); res(v); });
      ws.send(JSON.stringify({ id: i, method, params }));
    });
    await send("Page.enable"); await send("Network.enable"); await send("Runtime.enable");

    async function probe(label, url) {
      curRec = { label, url, status: null, securityState: null, securityDetails: null, errorText: null, body: "" };
      await send("Page.navigate", { url });
      await new Promise(r => setTimeout(r, 2500));
      const body = (await send("Runtime.evaluate", {
        returnByValue: true,
        expression: "document.body ? document.body.innerText.replace(/\\s+/g, ' ').trim().slice(0, 260) : ''"
      }))?.result?.value || "";
      curRec.body = body;
      console.log(`C11C_RESULT[${label}]=` + JSON.stringify(curRec));
    }

    await probe("LEAF_366D", `https://ok-366d.driveshift.local:${p366}/`);
    await probe("LEAF_1460D", `https://bad-1460d.driveshift.local:${p1460}/`);
    ws.close();
  } finally {
    try { execSync(`taskkill /PID ${proc.pid} /T /F`, { stdio: "ignore" }); } catch {}
    await new Promise(r => setTimeout(r, 600));
    try {
      const raw = fs.readFileSync(netlog, "utf8");
      const nl = JSON.parse(raw.endsWith("]}") ? raw : raw.replace(/,\s*$/, "") + "]}");
      const revType = {};
      for (const [k, v] of Object.entries(nl.constants?.logEventTypes || {})) revType[v] = k;
      const certEvents = (nl.events || []).filter(e => {
        const name = revType[e.type] || "";
        const ps = JSON.stringify(e.params || {});
        return (name.includes("CERT_VERIFIER") || name.includes("SSL_CONNECT")) && (ps.includes("driveshift.local") || ps.includes("DriveShift") || (e.params && (e.params.cert_status !== undefined || e.params.net_error !== undefined)));
      }).map(e => ({ type: revType[e.type] || e.type, phase: e.phase, params: e.params })).slice(0, 25);
      console.log("C11C_NETLOG_CERT_EVENTS=" + JSON.stringify(certEvents));
    } catch (e) {
      console.log("C11C_NETLOG_PARSE_ERR=" + e.message);
    }
  }
})();
"#;
        fs::write(&js_path, js_code).unwrap();

        let js_arg = js_path.to_string_lossy().to_string();
        let p366_arg = p366.to_string();
        let p1460_arg = p1460.to_string();
        let ud_arg = ud_path.to_string_lossy().to_string();
        let nl_arg = netlog_path.to_string_lossy().to_string();
        let out = tokio::task::spawn_blocking(move || {
            std::process::Command::new("node")
                .args([&js_arg, &p366_arg, &p1460_arg, &ud_arg, &nl_arg])
                .output()
        })
        .await
        .unwrap()
        .expect("run node C11c Chrome test");

        h366.abort();
        h1460.abort();
        let _ = fs::remove_dir_all(&tmp_dir);

        println!("{}", String::from_utf8_lossy(&out.stdout));
        if !out.stderr.is_empty() {
            eprintln!("{}", String::from_utf8_lossy(&out.stderr));
        }
        assert!(out.status.success(), "C11(c) node harness failed");
    }
}

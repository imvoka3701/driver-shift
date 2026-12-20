//! Zero-Developer-Mode Chromium Extension Store Auto-Registration & Browser Detection.
//!
//! Compliant with official Google Chrome & Microsoft Edge External Extensions policy:
//! - Writes `HKCU\Software\Google\Chrome\Extensions\<store-id>\update_url` (and Edge/Brave/Cốc Cốc)
//!   strictly pointing to official Chrome Web Store (`https://clients2.google.com/service/update2/crx`)
//!   or Edge Add-ons Store (`https://edge.microsoft.com/extensionwebstorebase/v1/crx`).
//! - NEVER attempts banned off-store `.crx` sideloading or fake enterprise policies on consumer Windows.
//! - Also auto-registers Native Messaging hosts for Chrome, Edge, Brave, and Cốc Cốc in HKCU.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::dns_control::write_json_atomic;
use super::nm_host::{
    is_valid_chromium_extension_id, load_allowed_chromium_origins, nm_manifest_dir,
};

pub const CHROME_WEB_STORE_UPDATE_URL: &str = "https://clients2.google.com/service/update2/crx";
pub const EDGE_ADDONS_UPDATE_URL: &str =
    "https://edge.microsoft.com/extensionwebstorebase/v1/crx";
pub const STORE_IDS_FILENAME: &str = "store_ids.json";

/// Optional build-time Store IDs (set via env `DRIVESHIFT_CHROME_STORE_ID` / `DRIVESHIFT_EDGE_STORE_ID`
/// once published to Chrome Web Store / Microsoft Edge Add-ons Store).
pub const BUILTIN_CHROME_STORE_ID: Option<&str> = option_env!("DRIVESHIFT_CHROME_STORE_ID");
pub const BUILTIN_EDGE_STORE_ID: Option<&str> = option_env!("DRIVESHIFT_EDGE_STORE_ID");

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoreExtensionIdsConfig {
    pub chrome_web_store_id: Option<String>,
    pub edge_addons_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedBrowserInfo {
    pub id: String,
    pub display_name: String,
    pub installed: bool,
    pub extension_installed: bool,
    pub matched_extension_id: Option<String>,
    pub store_registry_registered: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoreRegistrySyncResult {
    pub store_ids_configured: bool,
    pub chrome_store_id: Option<String>,
    pub edge_store_id: Option<String>,
    pub registered_browsers: Vec<String>,
    pub native_hosts_synced: Vec<String>,
    pub detail: String,
}

pub fn store_ids_path(state_root: &Path) -> PathBuf {
    state_root.join(STORE_IDS_FILENAME)
}

pub fn load_store_ids(state_root: &Path) -> StoreExtensionIdsConfig {
    let mut cfg = StoreExtensionIdsConfig {
        chrome_web_store_id: BUILTIN_CHROME_STORE_ID
            .filter(|id| is_valid_chromium_extension_id(id))
            .map(str::to_string),
        edge_addons_id: BUILTIN_EDGE_STORE_ID
            .filter(|id| is_valid_chromium_extension_id(id))
            .map(str::to_string),
    };

    let p = store_ids_path(state_root);
    if let Ok(raw) = fs::read_to_string(&p) {
        if let Ok(disk) =
            serde_json::from_str::<StoreExtensionIdsConfig>(raw.trim_start_matches('\u{feff}'))
        {
            if let Some(id) = disk
                .chrome_web_store_id
                .filter(|s| is_valid_chromium_extension_id(s))
            {
                cfg.chrome_web_store_id = Some(id);
            }
            if let Some(id) = disk
                .edge_addons_id
                .filter(|s| is_valid_chromium_extension_id(s))
            {
                cfg.edge_addons_id = Some(id);
            }
        }
    }
    cfg
}

struct BrowserSpec {
    id: &'static str,
    name: &'static str,
    rel_user_data: &'static str,
    reg_extensions_subkey: &'static str,
    reg_nm_subkey: &'static str,
    uses_edge_store: bool,
}

const CHROMIUM_BROWSERS: &[BrowserSpec] = &[
    BrowserSpec {
        id: "chrome",
        name: "Google Chrome",
        rel_user_data: r"Google\Chrome\User Data",
        reg_extensions_subkey: r"Software\Google\Chrome\Extensions",
        reg_nm_subkey: r"Software\Google\Chrome\NativeMessagingHosts\com.driveshift.antiads",
        uses_edge_store: false,
    },
    BrowserSpec {
        id: "edge",
        name: "Microsoft Edge",
        rel_user_data: r"Microsoft\Edge\User Data",
        reg_extensions_subkey: r"Software\Microsoft\Edge\Extensions",
        reg_nm_subkey: r"Software\Microsoft\Edge\NativeMessagingHosts\com.driveshift.antiads",
        uses_edge_store: true,
    },
    BrowserSpec {
        id: "brave",
        name: "Brave",
        rel_user_data: r"BraveSoftware\Brave-Browser\User Data",
        reg_extensions_subkey: r"Software\BraveSoftware\Brave-Browser\Extensions",
        reg_nm_subkey: r"Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\com.driveshift.antiads",
        uses_edge_store: false,
    },
    BrowserSpec {
        id: "coccoc",
        name: "Cốc Cốc",
        rel_user_data: r"CocCoc\Browser\User Data",
        reg_extensions_subkey: r"Software\CocCoc\Browser\Extensions",
        reg_nm_subkey: r"Software\CocCoc\Browser\NativeMessagingHosts\com.driveshift.antiads",
        uses_edge_store: false,
    },
];

fn collect_known_extension_ids(state_root: &Path) -> Vec<String> {
    let mut ids: Vec<String> = load_allowed_chromium_origins()
        .into_iter()
        .filter_map(|origin| {
            origin
                .strip_prefix("chrome-extension://")
                .map(|s| s.trim_end_matches('/').to_string())
        })
        .filter(|id| is_valid_chromium_extension_id(id))
        .collect();

    let store_cfg = load_store_ids(state_root);
    for id in [store_cfg.chrome_web_store_id, store_cfg.edge_addons_id]
        .into_iter()
        .flatten()
    {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

fn find_extension_in_user_data(user_data_dir: &Path, known_ids: &[String]) -> Option<String> {
    for profile in ["Default", "Profile 1", "Profile 2", "Profile 3"] {
        let pdir = user_data_dir.join(profile);
        if !pdir.is_dir() {
            continue;
        }
        let ext_dir = pdir.join("Extensions");
        for id in known_ids {
            if ext_dir.join(id).is_dir() {
                return Some(id.clone());
            }
        }
        // Also check Preferences JSON for unpacked/active extension settings
        let pref_path = pdir.join("Preferences");
        if let Ok(raw) = fs::read_to_string(&pref_path) {
            for id in known_ids {
                let needle = format!("\"{id}\"");
                if raw.contains(&needle) {
                    return Some(id.clone());
                }
            }
        }
    }
    None
}

#[cfg(windows)]
fn hkcu_write_sz(subkey: &str, value_name: Option<&str>, data: &str) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
        REG_OPTION_NON_VOLATILE, REG_SZ,
    };

    let subkey_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let mut hkey = HKEY::default();
    let st = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut hkey,
            None,
        )
    };
    if st.is_err() {
        return Err(format!("RegCreateKeyExW({subkey}) failed: {:?}", st));
    }

    let name_w: Option<Vec<u16>> =
        value_name.map(|n| n.encode_utf16().chain(std::iter::once(0)).collect());
    let name_pcwstr = match &name_w {
        Some(v) => PCWSTR(v.as_ptr()),
        None => PCWSTR::null(),
    };
    let data_w: Vec<u16> = data.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes =
        unsafe { std::slice::from_raw_parts(data_w.as_ptr() as *const u8, data_w.len() * 2) };
    let wr = unsafe { RegSetValueExW(hkey, name_pcwstr, 0, REG_SZ, Some(bytes)) };
    let _ = unsafe { RegCloseKey(hkey) };
    if wr.is_ok() {
        Ok(())
    } else {
        Err(format!("RegSetValueExW({subkey}) failed: {:?}", wr))
    }
}

#[cfg(windows)]
fn hkcu_key_exists(subkey: &str) -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    };
    let subkey_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let mut hkey = HKEY::default();
    let st = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
    };
    if st.is_ok() {
        let _ = unsafe { RegCloseKey(hkey) };
        true
    } else {
        false
    }
}

#[cfg(windows)]
fn hkcu_delete_tree(subkey: &str) {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{RegDeleteTreeW, HKEY_CURRENT_USER};
    let subkey_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(subkey_w.as_ptr())) };
}

#[cfg(not(windows))]
fn hkcu_write_sz(_subkey: &str, _value_name: Option<&str>, _data: &str) -> Result<(), String> {
    Ok(())
}

#[cfg(not(windows))]
fn hkcu_key_exists(_subkey: &str) -> bool {
    false
}

#[cfg(not(windows))]
fn hkcu_delete_tree(_subkey: &str) {}

/// Scans installed Chromium browsers on Windows (Chrome, Edge, Brave, Cốc Cốc) and checks
/// whether DriveShift's extension is present in user profiles or registered via Store `update_url`.
pub fn detect_installed_browsers(state_root: &Path) -> Vec<DetectedBrowserInfo> {
    let local_app_data = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let known_ids = collect_known_extension_ids(state_root);
    let store_cfg = load_store_ids(state_root);

    CHROMIUM_BROWSERS
        .iter()
        .map(|b| {
            let user_data = local_app_data.as_ref().map(|root| root.join(b.rel_user_data));
            let installed = user_data.as_ref().map(|p| p.is_dir()).unwrap_or(false);
            let matched = if installed {
                user_data
                    .as_ref()
                    .and_then(|p| find_extension_in_user_data(p, &known_ids))
            } else {
                None
            };
            let store_id = if b.uses_edge_store {
                store_cfg
                    .edge_addons_id
                    .as_deref()
                    .or(store_cfg.chrome_web_store_id.as_deref())
            } else {
                store_cfg.chrome_web_store_id.as_deref()
            };
            let reg_present = store_id
                .map(|id| hkcu_key_exists(&format!("{}\\{id}", b.reg_extensions_subkey)))
                .unwrap_or(false);

            DetectedBrowserInfo {
                id: b.id.to_string(),
                display_name: b.name.to_string(),
                installed,
                extension_installed: matched.is_some(),
                matched_extension_id: matched,
                store_registry_registered: reg_present,
            }
        })
        .collect()
}

/// Syncs HKCU Native Messaging hosts (Chrome/Edge/Brave/Cốc Cốc) AND official Store External Extension
/// `update_url` registry keys (Zero Developer Mode!) whenever Store IDs are configured.
pub fn sync_browsers_and_store_registry(state_root: &Path) -> StoreRegistrySyncResult {
    let nm_manifest = nm_manifest_dir().join("com.driveshift.antiads.chromium.json");
    let store_cfg = load_store_ids(state_root);

    // Ensure configured Store IDs are appended to `extra_origins.json` so Native Messaging trusts them
    let extra_origins_path = nm_manifest_dir().join("extra_origins.json");
    let mut extra_ids: Vec<String> = fs::read_to_string(&extra_origins_path)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        .unwrap_or_default();
    let mut extra_changed = false;
    for id in [&store_cfg.chrome_web_store_id, &store_cfg.edge_addons_id]
        .into_iter()
        .flatten()
    {
        let origin = format!("chrome-extension://{id}/");
        if !extra_ids.iter().any(|x| x.eq_ignore_ascii_case(&origin)) {
            extra_ids.push(origin);
            extra_changed = true;
        }
    }
    if extra_changed {
        let _ = write_json_atomic(&extra_origins_path, &extra_ids);
    }

    let mut native_hosts_synced = Vec::new();
    let mut registered_browsers = Vec::new();
    let local_app_data = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);

    for b in CHROMIUM_BROWSERS {
        let installed = local_app_data
            .as_ref()
            .map(|r| r.join(b.rel_user_data).is_dir())
            .unwrap_or(false);
        if !installed {
            continue;
        }
        if nm_manifest.is_file() {
            let manifest_str = nm_manifest.to_string_lossy();
            if hkcu_write_sz(b.reg_nm_subkey, None, &manifest_str).is_ok() {
                native_hosts_synced.push(b.id.to_string());
            }
        }

        let (target_id, update_url) = if b.uses_edge_store {
            if let Some(ref eid) = store_cfg.edge_addons_id {
                (Some(eid.as_str()), EDGE_ADDONS_UPDATE_URL)
            } else {
                (
                    store_cfg.chrome_web_store_id.as_deref(),
                    CHROME_WEB_STORE_UPDATE_URL,
                )
            }
        } else {
            (
                store_cfg.chrome_web_store_id.as_deref(),
                CHROME_WEB_STORE_UPDATE_URL,
            )
        };

        if let Some(ext_id) = target_id {
            let reg_path = format!("{}\\{ext_id}", b.reg_extensions_subkey);
            if hkcu_write_sz(&reg_path, Some("update_url"), update_url).is_ok() {
                registered_browsers.push(b.name.to_string());
            }
        }
    }

    let configured =
        store_cfg.chrome_web_store_id.is_some() || store_cfg.edge_addons_id.is_some();
    let detail = if !registered_browsers.is_empty() {
        format!(
            "Đã tự động đăng ký Extension Store (không cần Developer Mode) cho: {}",
            registered_browsers.join(", ")
        )
    } else if !configured {
        "Đang dùng bộ lọc Rust Local Proxy (không cần Extension). Đẩy gói Store lên Chrome Web Store / Edge Add-ons và điền Store ID để bật tự nạp Extension 1-click.".to_string()
    } else {
        "Đã đồng bộ Native Messaging cho trình duyệt đã cài.".to_string()
    };

    StoreRegistrySyncResult {
        store_ids_configured: configured,
        chrome_store_id: store_cfg.chrome_web_store_id,
        edge_store_id: store_cfg.edge_addons_id,
        registered_browsers,
        native_hosts_synced,
        detail,
    }
}

/// Removes HKCU External Extension Store keys & Brave/Cốc Cốc NM keys on full uninstall.
pub fn cleanup_store_registry_on_uninstall(state_root: &Path) {
    let store_cfg = load_store_ids(state_root);
    for b in CHROMIUM_BROWSERS {
        hkcu_delete_tree(b.reg_nm_subkey);
        for id in [&store_cfg.chrome_web_store_id, &store_cfg.edge_addons_id]
            .into_iter()
            .flatten()
        {
            hkcu_delete_tree(&format!("{}\\{id}", b.reg_extensions_subkey));
        }
    }
}

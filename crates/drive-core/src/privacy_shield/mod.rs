//! Phase 3: Windows 11 Privacy Shield & Curated Safe Debloater (Pure Rust + Win32 Registry, zero Admin).
//!
//! Safety invariants:
//! - All 10 privacy rules operate strictly under `HKEY_CURRENT_USER` (`asInvoker`, zero UAC).
//! - Before writing ANY key, automatically persists both a structured JSON backup AND a standard
//!   UTF-16LE `Windows Registry Editor Version 5.00` `.reg` Undo file under
//!   `%LOCALAPPDATA%\DriveShift\privacy_undo\` so 1-click Restore returns Windows to its exact original state.
//! - Debloater ONLY lists strictly curated non-essential inbox apps and hard-blocks critical OS/Store/Xbox packages.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::error::{DriveShiftError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PrivacyTier {
    Recommended,
    Deep,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivacyRuleStatus {
    pub id: String,
    pub tier: PrivacyTier,
    pub title_vi: String,
    pub title_en: String,
    pub desc_vi: String,
    pub desc_en: String,
    pub reg_subkey: String,
    pub reg_value_name: String,
    pub protected: bool,
    pub current_value: Option<u32>,
    pub target_value: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BloatwareAppItem {
    pub package_name: String,
    pub package_full_name: String,
    pub display_name: String,
    pub desc_vi: String,
    pub desc_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivacyShieldAudit {
    pub rules: Vec<PrivacyRuleStatus>,
    pub protected_count: usize,
    pub total_count: usize,
    pub score_percent: u32,
    pub has_undo_backup: bool,
    pub undo_reg_path: Option<String>,
    pub bloatware_apps: Vec<BloatwareAppItem>,
    pub audited_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivacyApplyResult {
    pub applied_count: usize,
    pub undo_reg_path: Option<String>,
    pub audit: PrivacyShieldAudit,
    pub message_vi: String,
    pub message_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BloatwareRemoveResult {
    pub removed: Vec<String>,
    pub failed: Vec<String>,
    pub message_vi: String,
    pub message_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RuleOriginalEntry {
    id: String,
    subkey: String,
    value_name: String,
    original_value: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PrivacyUndoSnapshot {
    created_at: String,
    reg_file_path: String,
    entries: Vec<RuleOriginalEntry>,
}

struct PrivacyRuleSpec {
    id: &'static str,
    tier: PrivacyTier,
    title_vi: &'static str,
    title_en: &'static str,
    desc_vi: &'static str,
    desc_en: &'static str,
    subkey: &'static str,
    value_name: &'static str,
    target_value: u32,
}

const PRIVACY_RULES: &[PrivacyRuleSpec] = &[
    PrivacyRuleSpec {
        id: "start_ads",
        tier: PrivacyTier::Recommended,
        title_vi: "Tắt quảng cáo & đề xuất trong Start Menu",
        title_en: "Disable Start Menu app ads & suggestions",
        desc_vi: "Ẩn các ứng dụng tài trợ và đề xuất cài đặt trong Start Menu Windows 11.",
        desc_en: "Hides sponsored app tiles and install recommendations in Start Menu.",
        subkey: r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager",
        value_name: "SubscribedContent-338388Enabled",
        target_value: 0,
    },
    PrivacyRuleSpec {
        id: "start_tips",
        tier: PrivacyTier::Recommended,
        title_vi: "Tắt mẹo & thông báo gợi ý Windows",
        title_en: "Disable Windows tips & spotlight nags",
        desc_vi: "Ngăn Windows bật thông báo gợi ý dịch vụ Microsoft khi đang làm việc.",
        desc_en: "Stops Windows from popping promotional tips while you work.",
        subkey: r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager",
        value_name: "SubscribedContent-338389Enabled",
        target_value: 0,
    },
    PrivacyRuleSpec {
        id: "settings_ads",
        tier: PrivacyTier::Recommended,
        title_vi: "Tắt nội dung quảng cáo trong Settings",
        title_en: "Disable suggested content in Settings",
        desc_vi: "Loại bỏ các thẻ gợi ý OneDrive/Microsoft 365 trong cửa sổ Cài đặt.",
        desc_en: "Removes promotional cards inside the Windows Settings app.",
        subkey: r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager",
        value_name: "SubscribedContent-338393Enabled",
        target_value: 0,
    },
    PrivacyRuleSpec {
        id: "lockscreen_ads",
        tier: PrivacyTier::Recommended,
        title_vi: "Tắt gợi ý quảng cáo trên Màn hình khóa",
        title_en: "Disable Lock Screen Spotlight facts & ads",
        desc_vi: "Giữ màn hình khóa sạch sẽ, không hiện dòng chữ quảng cáo dịch vụ.",
        desc_en: "Keeps your Windows lock screen clean without promotional overlays.",
        subkey: r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager",
        value_name: "RotatingLockScreenOverlayEnabled",
        target_value: 0,
    },
    PrivacyRuleSpec {
        id: "silent_installed_apps",
        tier: PrivacyTier::Recommended,
        title_vi: "Chặn Windows tự tải ngầm ứng dụng rác",
        title_en: "Block silent background bloatware installs",
        desc_vi: "Ngăn Windows tự động tải cài game/app tài trợ sau mỗi đợt cập nhật.",
        desc_en: "Prevents Windows from silently installing sponsored apps after updates.",
        subkey: r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager",
        value_name: "SilentInstalledAppsEnabled",
        target_value: 0,
    },
    PrivacyRuleSpec {
        id: "advertising_id",
        tier: PrivacyTier::Recommended,
        title_vi: "Tắt Mã định danh Quảng cáo (Advertising ID)",
        title_en: "Disable Windows Advertising ID",
        desc_vi: "Ngăn ứng dụng theo dõi chéo thói quen sử dụng để phân phát quảng cáo.",
        desc_en: "Prevents apps from using your Windows Advertising ID for ad targeting.",
        subkey: r"Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo",
        value_name: "Enabled",
        target_value: 0,
    },
    PrivacyRuleSpec {
        id: "bing_search_start",
        tier: PrivacyTier::Deep,
        title_vi: "Tắt tìm kiếm web Bing trong Start Menu",
        title_en: "Disable Bing web search in Start Menu",
        desc_vi: "Gõ tìm trong Start Menu nhanh hơn, chỉ tìm tệp và ứng dụng trên máy.",
        desc_en: "Makes Start Menu search instant and local-only without Bing web queries.",
        subkey: r"Software\Microsoft\Windows\CurrentVersion\Search",
        value_name: "BingSearchEnabled",
        target_value: 0,
    },
    PrivacyRuleSpec {
        id: "tailored_experiences",
        tier: PrivacyTier::Deep,
        title_vi: "Tắt Trải nghiệm Cá nhân hóa bằng Dữ liệu chẩn đoán",
        title_en: "Disable Tailored Experiences with diagnostic data",
        desc_vi: "Không dùng dữ liệu chẩn đoán hệ thống để hiển thị gợi ý cá nhân hóa.",
        desc_en: "Stops Microsoft from using diagnostic telemetry for personalized ads.",
        subkey: r"Software\Microsoft\Windows\CurrentVersion\Privacy",
        value_name: "TailoredExperiencesWithDiagnosticDataEnabled",
        target_value: 0,
    },
    PrivacyRuleSpec {
        id: "app_launch_tracking",
        tier: PrivacyTier::Deep,
        title_vi: "Tắt theo dõi lịch sử khởi chạy ứng dụng",
        title_en: "Disable Windows app launch tracking",
        desc_vi: "Ngăn Windows ghi nhật ký các ứng dụng bạn mở thường xuyên.",
        desc_en: "Stops Windows from tracking which apps you launch.",
        subkey: r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced",
        value_name: "Start_TrackProgs",
        target_value: 0,
    },
    PrivacyRuleSpec {
        id: "feedback_nag",
        tier: PrivacyTier::Deep,
        title_vi: "Tắt thông báo hỏi đánh giá Windows (SIUF)",
        title_en: "Disable Windows feedback frequency prompts",
        desc_vi: "Đặt tần suất hỏi phản hồi Windows về 0 (không làm phiền).",
        desc_en: "Sets Windows feedback prompt frequency to never.",
        subkey: r"Software\Microsoft\Siuf\Rules",
        value_name: "NumberOfSIUFInPeriod",
        target_value: 0,
    },
];

/// Strictly curated non-essential inbox apps safe to uninstall per-user (NEVER Store/Xbox/Photos/Calc/Terminal).
const CURATED_BLOATWARE: &[(&str, &str, &str, &str)] = &[
    (
        "Clipchamp.Clipchamp",
        "Microsoft Clipchamp",
        "Trình dựng video cài sẵn (nếu bạn không dùng).",
        "Preinstalled video editor (safe to remove if unused).",
    ),
    (
        "Microsoft.BingNews",
        "Microsoft News",
        "Ứng dụng tin tức Bing cài sẵn.",
        "Preinstalled Bing News app.",
    ),
    (
        "Microsoft.BingWeather",
        "MSN Weather",
        "Ứng dụng thời tiết cài sẵn.",
        "Preinstalled MSN Weather app.",
    ),
    (
        "Microsoft.MicrosoftSolitaireCollection",
        "Microsoft Solitaire Collection",
        "Bộ game bài cài sẵn có quảng cáo.",
        "Preinstalled ad-supported Solitaire games.",
    ),
    (
        "Microsoft.WindowsFeedbackHub",
        "Feedback Hub",
        "Ứng dụng gửi phản hồi Microsoft.",
        "Windows Feedback Hub telemetry reporter.",
    ),
    (
        "Microsoft.GetHelp",
        "Get Help",
        "Ứng dụng trợ giúp trực tuyến cài sẵn.",
        "Preinstalled Microsoft Get Help app.",
    ),
    (
        "Microsoft.Getstarted",
        "Microsoft Tips",
        "Ứng dụng hướng dẫn mẹo Windows.",
        "Preinstalled Windows Tips app.",
    ),
    (
        "Microsoft.MicrosoftOfficeHub",
        "Microsoft 365 (Office Hub)",
        "Cổng quảng cáo đăng ký Microsoft 365.",
        "Preinstalled Microsoft 365 promotional hub.",
    ),
    (
        "Microsoft.People",
        "Microsoft People",
        "Ứng dụng danh bạ cũ không cần thiết.",
        "Legacy Microsoft People app.",
    ),
    (
        "Microsoft.ZuneVideo",
        "Movies & TV",
        "Trình xem phim cũ (nếu dùng VLC/Media Player).",
        "Legacy Movies & TV app.",
    ),
];

fn undo_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("DriveShift").join("privacy_undo")
}

fn snapshot_json_path(dir: &Path) -> PathBuf {
    dir.join("privacy_undo_snapshot.json")
}

#[cfg(windows)]
fn read_hkcu_dword(subkey: &str, value_name: &str) -> Option<u32> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_DWORD,
        REG_VALUE_TYPE,
    };
    let sk_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let vn_w: Vec<u16> = value_name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut hkey = HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sk_w.as_ptr()), 0, KEY_READ, &mut hkey) }
        .is_err()
    {
        return None;
    }
    let mut val: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    let mut rtype = REG_VALUE_TYPE(0);
    let ok = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(vn_w.as_ptr()),
            None,
            Some(&mut rtype),
            Some(&mut val as *mut u32 as *mut u8),
            Some(&mut size),
        )
    }
    .is_ok();
    let _ = unsafe { RegCloseKey(hkey) };
    if ok && rtype == REG_DWORD {
        Some(val)
    } else {
        None
    }
}

#[cfg(windows)]
fn write_hkcu_dword(subkey: &str, value_name: &str, value: u32) -> Result<()> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
        REG_DWORD, REG_OPTION_NON_VOLATILE,
    };
    let sk_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let vn_w: Vec<u16> = value_name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut hkey = HKEY::default();
    unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(sk_w.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut hkey,
            None,
        )
    }
    .ok()
    .map_err(|e| DriveShiftError::Other(format!("RegCreateKeyExW({subkey}) failed: {e}")))?;

    let bytes = value.to_le_bytes();
    let res = unsafe { RegSetValueExW(hkey, PCWSTR(vn_w.as_ptr()), 0, REG_DWORD, Some(&bytes)) };
    let _ = unsafe { RegCloseKey(hkey) };
    res.ok()
        .map_err(|e| DriveShiftError::Other(format!("RegSetValueExW({value_name}) failed: {e}")))
}

#[cfg(windows)]
fn delete_hkcu_value(subkey: &str, value_name: &str) {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
    };
    let sk_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let vn_w: Vec<u16> = value_name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut hkey = HKEY::default();
    if unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(sk_w.as_ptr()),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
    }
    .is_ok()
    {
        let _ = unsafe { RegDeleteValueW(hkey, PCWSTR(vn_w.as_ptr())) };
        let _ = unsafe { RegCloseKey(hkey) };
    }
}

#[cfg(not(windows))]
fn read_hkcu_dword(_subkey: &str, _value_name: &str) -> Option<u32> {
    None
}
#[cfg(not(windows))]
fn write_hkcu_dword(_subkey: &str, _value_name: &str, _value: u32) -> Result<()> {
    Ok(())
}
#[cfg(not(windows))]
fn delete_hkcu_value(_subkey: &str, _value_name: &str) {}

fn write_utf16le_reg_undo(path: &Path, entries: &[RuleOriginalEntry]) -> Result<()> {
    let mut script = String::from("Windows Registry Editor Version 5.00\r\n\r\n");
    script.push_str("; DriveShift Privacy Shield — Automatic Original Registry Undo Snapshot\r\n\r\n");
    for e in entries {
        script.push_str(&format!("[HKEY_CURRENT_USER\\{}]\r\n", e.subkey));
        match e.original_value {
            Some(v) => script.push_str(&format!("\"{}\"=dword:{v:08x}\r\n\r\n", e.value_name)),
            None => script.push_str(&format!("\"{}\"=-\r\n\r\n", e.value_name)),
        }
    }
    let mut bytes = Vec::with_capacity(2 + script.len() * 2);
    bytes.extend_from_slice(&[0xFF, 0xFE]); // UTF-16LE BOM required by regedit.exe
    for u in script.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    fs::write(path, bytes)
        .map_err(|e| DriveShiftError::Other(format!("Failed writing undo .reg file: {e}")))
}

#[cfg(windows)]
fn run_ps_with_timeout(script: &str, timeout: std::time::Duration) -> Option<(bool, String)> {
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;
    use std::time::Instant;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let mut child = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    let mut stdout_pipe = child.stdout.take();
    let out_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut r) = stdout_pipe {
            let _ = r.read_to_end(&mut buf);
        }
        buf
    });

    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = out_thread.join();
                    return None;
                }
                std::thread::sleep(std::time::Duration::from_millis(60));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = out_thread.join();
                return None;
            }
        }
    };
    let bytes = out_thread.join().unwrap_or_default();
    Some((status.success(), String::from_utf8_lossy(&bytes).to_string()))
}

#[cfg(windows)]
fn scan_installed_curated_bloatware() -> Vec<BloatwareAppItem> {
    let Some((ok, stdout)) = run_ps_with_timeout(
        "Get-AppxPackage | Select-Object Name, PackageFullName | ForEach-Object { \"$($_.Name)|$($_.PackageFullName)\" }",
        std::time::Duration::from_secs(15),
    ) else {
        return Vec::new();
    };
    if !ok {
        return Vec::new();
    }
    let mut found = Vec::new();
    for line in stdout.lines() {
        let Some((name, full)) = line.trim().split_once('|') else {
            continue;
        };
        if let Some(&(_, display, desc_vi, desc_en)) = CURATED_BLOATWARE
            .iter()
            .find(|&&(pkg, _, _, _)| pkg.eq_ignore_ascii_case(name))
        {
            found.push(BloatwareAppItem {
                package_name: name.to_string(),
                package_full_name: full.to_string(),
                display_name: display.to_string(),
                desc_vi: desc_vi.to_string(),
                desc_en: desc_en.to_string(),
            });
        }
    }
    found
}

#[cfg(not(windows))]
fn scan_installed_curated_bloatware() -> Vec<BloatwareAppItem> {
    Vec::new()
}

/// Audits all 10 Windows 11 privacy rules + curated removable bloatware (100% read-only).
pub fn audit_privacy_shield(include_bloatware: bool) -> PrivacyShieldAudit {
    let dir = undo_dir();
    let existing_snap = fs::read_to_string(snapshot_json_path(&dir))
        .ok()
        .and_then(|s| serde_json::from_str::<PrivacyUndoSnapshot>(&s).ok());

    let mut rules = Vec::with_capacity(PRIVACY_RULES.len());
    let mut protected_count = 0usize;

    for spec in PRIVACY_RULES {
        let cur = read_hkcu_dword(spec.subkey, spec.value_name);
        let protected = cur == Some(spec.target_value);
        if protected {
            protected_count += 1;
        }
        rules.push(PrivacyRuleStatus {
            id: spec.id.into(),
            tier: spec.tier,
            title_vi: spec.title_vi.into(),
            title_en: spec.title_en.into(),
            desc_vi: spec.desc_vi.into(),
            desc_en: spec.desc_en.into(),
            reg_subkey: spec.subkey.into(),
            reg_value_name: spec.value_name.into(),
            protected,
            current_value: cur,
            target_value: spec.target_value,
        });
    }

    let total_count = rules.len();
    let score_percent = if total_count > 0 {
        ((protected_count as f64 / total_count as f64) * 100.0).round() as u32
    } else {
        0
    };
    let bloatware_apps = if include_bloatware {
        scan_installed_curated_bloatware()
    } else {
        Vec::new()
    };

    PrivacyShieldAudit {
        rules,
        protected_count,
        total_count,
        score_percent,
        has_undo_backup: existing_snap.is_some(),
        undo_reg_path: existing_snap.map(|s| s.reg_file_path),
        bloatware_apps,
        audited_at: Utc::now().to_rfc3339(),
    }
}

/// Applies the selected privacy rule IDs (after creating a UTF-16LE `.reg` + JSON undo snapshot
/// on the first apply so the user's true original Windows defaults are preserved!).
pub fn apply_privacy_rules(rule_ids: &[String]) -> Result<PrivacyApplyResult> {
    let dir = undo_dir();
    let _ = fs::create_dir_all(&dir);
    let snap_path = snapshot_json_path(&dir);

    let mut undo_reg_path: Option<String> = None;
    if !snap_path.exists() {
        let orig_entries: Vec<RuleOriginalEntry> = PRIVACY_RULES
            .iter()
            .map(|r| RuleOriginalEntry {
                id: r.id.into(),
                subkey: r.subkey.into(),
                value_name: r.value_name.into(),
                original_value: read_hkcu_dword(r.subkey, r.value_name),
            })
            .collect();
        let reg_path = dir.join(format!(
            "driveshift_privacy_undo_{}.reg",
            Utc::now().format("%Y%m%d_%H%M%S")
        ));
        write_utf16le_reg_undo(&reg_path, &orig_entries)?;
        let snap = PrivacyUndoSnapshot {
            created_at: Utc::now().to_rfc3339(),
            reg_file_path: reg_path.display().to_string(),
            entries: orig_entries,
        };
        let js = serde_json::to_string_pretty(&snap)
            .map_err(|e| DriveShiftError::Other(e.to_string()))?;
        fs::write(&snap_path, js).map_err(|e| DriveShiftError::Other(e.to_string()))?;
        undo_reg_path = Some(snap.reg_file_path);
    } else if let Ok(raw) = fs::read_to_string(&snap_path) {
        if let Ok(snap) = serde_json::from_str::<PrivacyUndoSnapshot>(&raw) {
            undo_reg_path = Some(snap.reg_file_path);
        }
    }

    let mut applied_count = 0usize;
    for id in rule_ids {
        if let Some(spec) = PRIVACY_RULES.iter().find(|r| r.id == id.as_str()) {
            write_hkcu_dword(spec.subkey, spec.value_name, spec.target_value)?;
            applied_count += 1;
        }
    }

    let audit = audit_privacy_shield(false);
    Ok(PrivacyApplyResult {
        applied_count,
        undo_reg_path,
        audit,
        message_vi: format!(
            "Đã áp dụng {applied_count} lá chắn riêng tư Windows 11 (đã lưu bản sao lưu .reg hoàn tác 1 chạm)."
        ),
        message_en: format!(
            "Applied {applied_count} Windows 11 privacy shields (UTF-16LE .reg undo backup saved)."
        ),
    })
}

/// Restores all Windows privacy registry values to the exact original values captured in the undo snapshot.
pub fn restore_privacy_defaults() -> Result<PrivacyApplyResult> {
    let dir = undo_dir();
    let snap_path = snapshot_json_path(&dir);
    let raw = fs::read_to_string(&snap_path).map_err(|_| {
        DriveShiftError::Other("Chưa có bản sao lưu hoàn tác nào (bạn chưa áp dụng thay đổi).".into())
    })?;
    let snap: PrivacyUndoSnapshot = serde_json::from_str(&raw)
        .map_err(|e| DriveShiftError::Other(format!("Snapshot hoàn tác không hợp lệ: {e}")))?;

    let mut restored_count = 0usize;
    for entry in &snap.entries {
        match entry.original_value {
            Some(v) => {
                write_hkcu_dword(&entry.subkey, &entry.value_name, v)?;
            }
            None => {
                delete_hkcu_value(&entry.subkey, &entry.value_name);
            }
        }
        restored_count += 1;
    }

    let audit = audit_privacy_shield(false);
    Ok(PrivacyApplyResult {
        applied_count: restored_count,
        undo_reg_path: Some(snap.reg_file_path),
        audit,
        message_vi: format!(
            "Đã khôi phục nguyên trạng {restored_count} thiết lập mặc định của Windows."
        ),
        message_en: format!("Restored {restored_count} original Windows privacy defaults."),
    })
}

/// Reverts a single privacy rule back to its exact original value captured in the undo snapshot
/// (or restores Windows default by removing/inverting the key if no snapshot exists yet).
pub fn revert_privacy_rule(rule_id: &str) -> Result<PrivacyApplyResult> {
    let spec = PRIVACY_RULES
        .iter()
        .find(|r| r.id == rule_id)
        .ok_or_else(|| DriveShiftError::Other(format!("Không tìm thấy mục privacy '{rule_id}'.")))?;

    let dir = undo_dir();
    let snap_path = snapshot_json_path(&dir);
    let snap = fs::read_to_string(&snap_path)
        .ok()
        .and_then(|s| serde_json::from_str::<PrivacyUndoSnapshot>(&s).ok());

    let orig_entry = snap
        .as_ref()
        .and_then(|s| s.entries.iter().find(|e| e.id == rule_id));

    match orig_entry {
        Some(entry) => match entry.original_value {
            Some(v) if v != spec.target_value => {
                write_hkcu_dword(spec.subkey, spec.value_name, v)?;
            }
            Some(_) => {
                // Original was already protected; user explicitly toggled it OFF -> set Windows default
                let default_val = if spec.target_value == 0 { 1 } else { 0 };
                write_hkcu_dword(spec.subkey, spec.value_name, default_val)?;
            }
            None => {
                delete_hkcu_value(spec.subkey, spec.value_name);
            }
        },
        None => {
            let default_val = if spec.target_value == 0 { 1 } else { 0 };
            write_hkcu_dword(spec.subkey, spec.value_name, default_val)?;
        }
    }

    let audit = audit_privacy_shield(false);
    Ok(PrivacyApplyResult {
        applied_count: 1,
        undo_reg_path: snap.map(|s| s.reg_file_path),
        audit,
        message_vi: format!("Đã tắt bảo vệ mục '{}' và trả về mặc định Windows.", spec.title_vi),
        message_en: format!("Reverted '{}' back to Windows default.", spec.title_en),
    })
}

/// Uninstalls strictly curated non-essential inbox Appx packages for the current user (zero Admin).
pub fn remove_curated_bloatware(package_names: &[String]) -> Result<BloatwareRemoveResult> {
    let mut removed = Vec::new();
    let mut failed = Vec::new();

    for raw_pkg in package_names {
        // Normalize in case a caller passed PackageFullName (`Microsoft.BingNews_4.55...`) -> `Microsoft.BingNews`
        let canonical = raw_pkg.split('_').next().unwrap_or(raw_pkg.as_str()).trim();
        // Strict allowlist check: NEVER allow removing Store, Xbox, Photos, Calculator, Terminal, or arbitrary packages!
        let allowed = CURATED_BLOATWARE
            .iter()
            .find(|&&(p, _, _, _)| p.eq_ignore_ascii_case(canonical));
        let Some(&(exact_name, _, _, _)) = allowed else {
            failed.push(format!("{raw_pkg} (bị chặn bởi danh sách bảo vệ hệ thống)"));
            continue;
        };

        #[cfg(windows)]
        {
            let cmd = format!(
                "Get-AppxPackage -Name '{}' | Remove-AppxPackage -ErrorAction Stop",
                exact_name
            );
            match run_ps_with_timeout(&cmd, std::time::Duration::from_secs(25)) {
                Some((true, _)) => removed.push(exact_name.to_string()),
                _ => failed.push(exact_name.to_string()),
            }
        }
        #[cfg(not(windows))]
        {
            failed.push(exact_name.to_string());
        }
    }

    Ok(BloatwareRemoveResult {
        message_vi: format!(
            "Đã gỡ {} ứng dụng rác cài sẵn{}.",
            removed.len(),
            if failed.is_empty() {
                String::new()
            } else {
                format!(" ({} mục không gỡ được)", failed.len())
            }
        ),
        message_en: format!(
            "Removed {} preinstalled bloatware app(s){}.",
            removed.len(),
            if failed.is_empty() {
                String::new()
            } else {
                format!(" ({} failed)", failed.len())
            }
        ),
        removed,
        failed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curated_bloatware_never_contains_critical_store_or_xbox() {
        for &(pkg, _, _, _) in CURATED_BLOATWARE {
            let l = pkg.to_ascii_lowercase();
            assert!(!l.contains("windowsstore"));
            assert!(!l.contains("xbox"));
            assert!(!l.contains("calculator"));
            assert!(!l.contains("photos"));
            assert!(!l.contains("terminal"));
            assert!(!l.contains("sechealth"));
        }
    }

    #[test]
    fn utf16le_reg_undo_has_valid_bom_and_header() {
        let dir = tempfile::tempdir().unwrap();
        let reg_path = dir.path().join("undo.reg");
        write_utf16le_reg_undo(
            &reg_path,
            &[
                RuleOriginalEntry {
                    id: "test1".into(),
                    subkey: r"Software\DriveShift\Test".into(),
                    value_name: "Enabled".into(),
                    original_value: Some(1),
                },
                RuleOriginalEntry {
                    id: "test2".into(),
                    subkey: r"Software\DriveShift\Test".into(),
                    value_name: "MissingKey".into(),
                    original_value: None,
                },
            ],
        )
        .unwrap();
        let bytes = fs::read(&reg_path).unwrap();
        assert_eq!(&bytes[..2], &[0xFF, 0xFE]);
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        let text = String::from_utf16(&units).unwrap();
        assert!(text.starts_with("Windows Registry Editor Version 5.00"));
        assert!(text.contains("\"Enabled\"=dword:00000001"));
        assert!(text.contains("\"MissingKey\"=-"));
    }

    #[test]
    fn isolated_hkcu_write_read_delete_roundtrip() {
        let subkey = r"Software\DriveShift\PrivacyShieldIsoTest";
        write_hkcu_dword(subkey, "TestFlag", 0).unwrap();
        assert_eq!(read_hkcu_dword(subkey, "TestFlag"), Some(0));
        write_hkcu_dword(subkey, "TestFlag", 1).unwrap();
        assert_eq!(read_hkcu_dword(subkey, "TestFlag"), Some(1));
        delete_hkcu_value(subkey, "TestFlag");
        assert_eq!(read_hkcu_dword(subkey, "TestFlag"), None);
    }

    #[test]
    fn audit_privacy_shield_read_only_returns_all_10_rules() {
        let audit = audit_privacy_shield(false);
        assert_eq!(audit.total_count, 10);
        assert!(audit.score_percent <= 100);
    }
}

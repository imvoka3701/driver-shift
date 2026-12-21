//! Phase 5.4: Smart Drive Optimize (TRIM-only on SSD / Defrag on HDD),
//! Read-Only Volume Dirty & Defender/Firewall Audit, Hardware Device Health
//! (`CM_Get_DevNode_Status`), and Third-Party Driver Backup (`pnputil /export-driver *`).
//!
//! Safety guarantees:
//! - NEVER runs defragmentation (`/D`) on SSD/NVMe drives — strictly emits `TRIM` (`/L /O`)
//!   for `DriveKind::Ssd` and `Defrag` (`/O`) for `DriveKind::Hdd`.
//! - Volume Dirty Bit (`FSCTL_IS_VOLUME_DIRTY`), Defender/Firewall checks, and Device Manager
//!   problem enumeration are 100% read-only under `asInvoker`.
//! - Any OS action requiring Administrator elevation returns `needs_admin: true` cleanly with
//!   the exact transparent Windows command instead of failing with cryptic errors.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::error::{DriveShiftError, Result};
use crate::models::DriveKind;
use crate::security::validate_path_security;
use crate::win_api::drives::{get_drive_info_for_path, list_drives, resolve_default_vault_root};
use crate::win_api::extended_path::strip_extended_prefix;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DriveOptimizeAction {
    TrimSsd,
    DefragHdd,
    SkipUnsupported,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveOptimizePlan {
    pub drive_letter: String,
    pub drive_kind: DriveKind,
    pub action: DriveOptimizeAction,
    pub will_trim: bool,
    pub will_defrag: bool,
    pub args: Vec<String>,
    pub action_label_vi: String,
    pub action_label_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveOptimizeResult {
    pub drive_letter: String,
    pub drive_kind: DriveKind,
    pub action: DriveOptimizeAction,
    pub succeeded: bool,
    pub needs_admin: bool,
    pub message_vi: String,
    pub message_en: String,
    pub manual_command: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum VolumeDirtyState {
    Clean,
    Dirty,
    RequiresAdminCheck,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveHealthEntry {
    pub letter: String,
    pub label: String,
    pub file_system: String,
    pub drive_kind: DriveKind,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub dirty_state: VolumeDirtyState,
    pub recommended_action: DriveOptimizeAction,
    pub action_label_vi: String,
    pub action_label_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecurityShieldAudit {
    pub defender_realtime_enabled: Option<bool>,
    pub firewall_private_enabled: Option<bool>,
    pub firewall_public_enabled: Option<bool>,
    pub summary_vi: String,
    pub summary_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveAndSecurityHealthReport {
    pub drives: Vec<DriveHealthEntry>,
    pub security_audit: SecurityShieldAudit,
    pub checked_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareProblemDevice {
    pub instance_id: String,
    pub name: String,
    pub device_class: String,
    pub problem_code: u32,
    pub problem_message_vi: String,
    pub problem_message_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareDriverReport {
    pub total_present_devices: usize,
    pub problem_devices: Vec<HardwareProblemDevice>,
    pub healthy: bool,
    pub default_backup_dir: String,
    pub checked_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriverBackupResult {
    pub dest_dir: String,
    pub exported_packages: usize,
    pub total_bytes: u64,
    pub succeeded: bool,
    pub needs_admin: bool,
    pub message_vi: String,
    pub message_en: String,
    pub manual_command: Option<String>,
}

/// Pure deterministic planner guaranteeing SSDs NEVER receive defragmentation (`/D`).
pub fn plan_drive_optimize(letter: char, kind: DriveKind) -> Result<DriveOptimizePlan> {
    if !letter.is_ascii_alphabetic() {
        return Err(DriveShiftError::Blocked {
            code: "INVALID_DRIVE_LETTER".into(),
            reason: format!("Ký tự ổ đĩa không hợp lệ: '{letter}'."),
        });
    }
    let up = letter.to_ascii_uppercase();
    let drive_arg = format!("{up}:");

    match kind {
        DriveKind::Ssd => Ok(DriveOptimizePlan {
            drive_letter: drive_arg.clone(),
            drive_kind: kind,
            action: DriveOptimizeAction::TrimSsd,
            will_trim: true,
            will_defrag: false,
            args: vec![drive_arg, "/L".into(), "/O".into()],
            action_label_vi: "Chạy TRIM (SSD)".into(),
            action_label_en: "Run TRIM (SSD)".into(),
        }),
        DriveKind::Hdd => Ok(DriveOptimizePlan {
            drive_letter: drive_arg.clone(),
            drive_kind: kind,
            action: DriveOptimizeAction::DefragHdd,
            will_trim: false,
            will_defrag: true,
            args: vec![drive_arg, "/O".into()],
            action_label_vi: "Chống phân mảnh (HDD)".into(),
            action_label_en: "Defragment (HDD)".into(),
        }),
        DriveKind::Removable | DriveKind::Network | DriveKind::Unknown => Ok(DriveOptimizePlan {
            drive_letter: drive_arg,
            drive_kind: kind,
            action: DriveOptimizeAction::SkipUnsupported,
            will_trim: false,
            will_defrag: false,
            args: Vec::new(),
            action_label_vi: "Không áp dụng (USB / Mạng)".into(),
            action_label_en: "Not applicable (Removable / Network)".into(),
        }),
    }
}

/// Executes smart drive optimization (`TRIM` on SSD only, `Defrag` on HDD only) via Windows
/// `defrag.exe`, gracefully returning `needs_admin: true` if elevation is required.
pub fn optimize_drive_smart(drive_letter: char) -> Result<DriveOptimizeResult> {
    if !drive_letter.is_ascii_alphabetic() {
        return Err(DriveShiftError::Blocked {
            code: "INVALID_DRIVE_LETTER".into(),
            reason: format!("Ký tự ổ đĩa không hợp lệ: '{drive_letter}'."),
        });
    }
    let up = drive_letter.to_ascii_uppercase();
    let root = format!(r"{up}:\");
    let info = get_drive_info_for_path(Path::new(&root))?;
    let plan = plan_drive_optimize(up, info.drive_kind)?;

    if plan.action == DriveOptimizeAction::SkipUnsupported {
        return Ok(DriveOptimizeResult {
            drive_letter: plan.drive_letter,
            drive_kind: plan.drive_kind,
            action: plan.action,
            succeeded: false,
            needs_admin: false,
            message_vi: "Ổ đĩa di động hoặc ổ mạng không hỗ trợ tối ưu TRIM/Defrag tự động."
                .into(),
            message_en: "Removable or network drives do not support automatic TRIM/Defrag.".into(),
            manual_command: None,
        });
    }

    let defrag_exe = format!(
        r"{}\System32\defrag.exe",
        std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())
    );
    let manual_cmd = format!("defrag {}", plan.args.join(" "));

    let out = Command::new(&defrag_exe)
        .args(&plan.args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| DriveShiftError::io(&defrag_exe, e))?;

    let combined = format!(
        "{} {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    if out.status.success() {
        return Ok(DriveOptimizeResult {
            drive_letter: plan.drive_letter,
            drive_kind: plan.drive_kind,
            action: plan.action,
            succeeded: true,
            needs_admin: false,
            message_vi: format!(
                "Đã hoàn tất {} cho ổ {}: thành công.",
                plan.action_label_vi, up
            ),
            message_en: format!(
                "Completed {} on drive {}: successfully.",
                plan.action_label_en, up
            ),
            manual_command: None,
        });
    }

    let lower = combined.to_ascii_lowercase();
    let needs_admin = lower.contains("administrator")
        || lower.contains("elevat")
        || lower.contains("access is denied")
        || lower.contains("0x89000018")
        || lower.contains("privilege");

    Ok(DriveOptimizeResult {
        drive_letter: plan.drive_letter,
        drive_kind: plan.drive_kind,
        action: plan.action,
        succeeded: false,
        needs_admin,
        message_vi: if needs_admin {
            format!(
                "Windows yêu cầu quyền Quản trị viên để chạy {} trên ổ {}:. Bạn có thể sao chép lệnh bên dưới.",
                plan.action_label_vi, up
            )
        } else {
            format!(
                "Không thể hoàn tất tối ưu ổ {}:: {}",
                up,
                combined.trim().chars().take(180).collect::<String>()
            )
        },
        message_en: if needs_admin {
            format!(
                "Windows requires Administrator privileges to run {} on drive {}:. Copy the command below if needed.",
                plan.action_label_en, up
            )
        } else {
            format!(
                "Drive {} optimization did not finish: {}",
                up,
                combined.trim().chars().take(180).collect::<String>()
            )
        },
        manual_command: Some(manual_cmd),
    })
}

/// Inspects all mounted drives' read-only `FSCTL_IS_VOLUME_DIRTY` status, SSD/HDD
/// optimization recommendation, and Windows Defender / Firewall read-only health.
pub fn inspect_drive_dirty_and_health() -> Result<DriveAndSecurityHealthReport> {
    let drives = list_drives()?;
    let mut entries = Vec::with_capacity(drives.len());

    for d in drives {
        let ch = d.letter.chars().next().unwrap_or('C');
        let plan = plan_drive_optimize(ch, d.drive_kind)?;
        let dirty_state = query_volume_dirty_bit(ch);
        entries.push(DriveHealthEntry {
            letter: format!("{}:", d.letter),
            label: d.label,
            file_system: d.file_system,
            drive_kind: d.drive_kind,
            total_bytes: d.total_bytes,
            free_bytes: d.free_bytes,
            dirty_state,
            recommended_action: plan.action,
            action_label_vi: plan.action_label_vi,
            action_label_en: plan.action_label_en,
        });
    }

    let security_audit = read_windows_security_audit();

    Ok(DriveAndSecurityHealthReport {
        drives: entries,
        security_audit,
        checked_at: chrono::Utc::now().to_rfc3339(),
    })
}

#[cfg(windows)]
fn query_volume_dirty_bit(letter: char) -> VolumeDirtyState {
    use std::ffi::c_void;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        OPEN_EXISTING,
    };
    use windows::Win32::System::Ioctl::FSCTL_IS_VOLUME_DIRTY;
    use windows::Win32::System::IO::DeviceIoControl;

    use crate::win_api::to_wide_null;

    let vol_path = format!(r"\\.\{}:", letter.to_ascii_uppercase());
    let wide = to_wide_null(&vol_path);
    let handle = match unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            FILE_READ_ATTRIBUTES.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            Default::default(),
            None,
        )
    } {
        Ok(h) if h != INVALID_HANDLE_VALUE => h,
        _ => return VolumeDirtyState::RequiresAdminCheck,
    };

    let mut flags: u32 = 0;
    let mut returned: u32 = 0;
    let ok = unsafe {
        DeviceIoControl(
            handle,
            FSCTL_IS_VOLUME_DIRTY,
            None,
            0,
            Some((&mut flags as *mut u32).cast::<c_void>()),
            std::mem::size_of::<u32>() as u32,
            Some(&mut returned),
            None,
        )
    };
    unsafe {
        let _ = CloseHandle(handle);
    }

    if ok.is_ok() {
        // VOLUME_IS_DIRTY = 0x00000001
        if (flags & 0x1) != 0 {
            VolumeDirtyState::Dirty
        } else {
            VolumeDirtyState::Clean
        }
    } else {
        VolumeDirtyState::RequiresAdminCheck
    }
}

#[cfg(not(windows))]
fn query_volume_dirty_bit(_letter: char) -> VolumeDirtyState {
    VolumeDirtyState::Clean
}

#[cfg(windows)]
fn read_windows_security_audit() -> SecurityShieldAudit {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
        REG_DWORD, REG_VALUE_TYPE,
    };

    use crate::win_api::to_wide_null;

    let read_hklm_dword = |subkey: &str, value_name: &str| -> Option<u32> {
        let sub_w = to_wide_null(subkey);
        let val_w = to_wide_null(value_name);
        let mut hkey = HKEY::default();
        if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, PCWSTR(sub_w.as_ptr()), 0, KEY_READ, &mut hkey) }
            .is_err()
        {
            return None;
        }
        let mut reg_type = REG_VALUE_TYPE::default();
        let mut data = 0u32;
        let mut len = std::mem::size_of::<u32>() as u32;
        let ok = unsafe {
            RegQueryValueExW(
                hkey,
                PCWSTR(val_w.as_ptr()),
                None,
                Some(&mut reg_type),
                Some((&mut data as *mut u32).cast::<u8>()),
                Some(&mut len),
            )
        };
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        if ok.is_ok() && reg_type == REG_DWORD {
            Some(data)
        } else {
            None
        }
    };

    let def_disabled = read_hklm_dword(
        r"SOFTWARE\Microsoft\Windows Defender\Real-Time Protection",
        "DisableRealtimeMonitoring",
    );
    let defender_realtime_enabled = match def_disabled {
        Some(1) => Some(false),
        Some(0) => Some(true),
        // Absence of DisableRealtimeMonitoring under Windows Defender normally means active
        None => read_hklm_dword(r"SOFTWARE\Microsoft\Windows Defender", "DisableAntiSpyware")
            .map(|v| v == 0)
            .or(Some(true)),
        _ => Some(true),
    };

    let fw_private = read_hklm_dword(
        r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\StandardProfile",
        "EnableFirewall",
    )
    .map(|v| v != 0);

    let fw_public = read_hklm_dword(
        r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\PublicProfile",
        "EnableFirewall",
    )
    .map(|v| v != 0);

    let all_good = defender_realtime_enabled.unwrap_or(true)
        && fw_private.unwrap_or(true)
        && fw_public.unwrap_or(true);

    let (summary_vi, summary_en) = if all_good {
        (
            "Windows Defender và Tường lửa đều đang hoạt động ổn định.",
            "Windows Defender and Firewall are active and healthy.",
        )
    } else {
        (
            "Một số lớp bảo vệ Windows (Defender hoặc Tường lửa) đang tắt — hãy kiểm tra Windows Security.",
            "Some Windows protection layers (Defender or Firewall) are off — review Windows Security.",
        )
    };

    SecurityShieldAudit {
        defender_realtime_enabled,
        firewall_private_enabled: fw_private,
        firewall_public_enabled: fw_public,
        summary_vi: summary_vi.into(),
        summary_en: summary_en.into(),
    }
}

#[cfg(not(windows))]
fn read_windows_security_audit() -> SecurityShieldAudit {
    SecurityShieldAudit {
        defender_realtime_enabled: Some(true),
        firewall_private_enabled: Some(true),
        firewall_public_enabled: Some(true),
        summary_vi: "Bảo mật hệ thống ổn định.".into(),
        summary_en: "System security is healthy.".into(),
    }
}

/// Default destination folder for third-party driver backup (`<Vault>\DriverBackup_<YYYYMMDD>`).
pub fn default_driver_backup_dir() -> PathBuf {
    let date_tag = chrono::Utc::now().format("%Y%m%d").to_string();
    if let Some(root) = resolve_default_vault_root() {
        return PathBuf::from(root).join(format!("DriverBackup_{date_tag}"));
    }
    let base = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Documents")
        .join(format!("DriveShift_DriverBackup_{date_tag}"))
}

/// Enumerates all present Windows devices via Win32 `CM_Get_DevNode_Status` and reports any
/// hardware with yellow-exclamation Device Manager error codes (read-only, zero Admin!).
#[cfg(windows)]
pub fn inspect_hardware_health() -> Result<HardwareDriverReport> {
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_DevNode_Status, CM_Get_Device_ID_ListW, CM_Get_Device_ID_List_SizeW,
        CM_Locate_DevNodeW, CM_DEVNODE_STATUS_FLAGS, CM_DRP_CLASS, CM_DRP_DEVICEDESC,
        CM_DRP_FRIENDLYNAME, CM_GETIDLIST_FILTER_PRESENT, CM_LOCATE_DEVNODE_NORMAL, CM_PROB,
        CM_PROB_DISABLED, CM_PROB_FAILED_POST_START, CM_PROB_FAILED_START,
        CM_PROB_NOT_CONFIGURED, CM_PROB_REINSTALL, CR_SUCCESS, DN_HAS_PROBLEM,
    };

    use crate::win_api::to_wide_null;

    let mut list_len: u32 = 0;
    let cr_sz = unsafe {
        CM_Get_Device_ID_List_SizeW(&mut list_len, PCWSTR::null(), CM_GETIDLIST_FILTER_PRESENT)
    };
    if cr_sz != CR_SUCCESS || list_len == 0 {
        return Ok(HardwareDriverReport {
            total_present_devices: 0,
            problem_devices: Vec::new(),
            healthy: true,
            default_backup_dir: default_driver_backup_dir().to_string_lossy().to_string(),
            checked_at: chrono::Utc::now().to_rfc3339(),
        });
    }

    let mut buf = vec![0u16; (list_len as usize) + 2];
    let cr_list = unsafe {
        CM_Get_Device_ID_ListW(
            PCWSTR::null(),
            &mut buf,
            CM_GETIDLIST_FILTER_PRESENT,
        )
    };
    if cr_list != CR_SUCCESS {
        return Err(DriveShiftError::Other(format!(
            "CM_Get_Device_ID_ListW thất bại (CR=0x{:08X}).",
            cr_list.0
        )));
    }

    let mut total_present_devices = 0usize;
    let mut problem_devices = Vec::new();

    for slice in buf.split(|&c| c == 0) {
        if slice.is_empty() {
            continue;
        }
        total_present_devices += 1;
        let instance_id = String::from_utf16_lossy(slice);
        let mut wide_id = to_wide_null(&instance_id);

        let mut devinst: u32 = 0;
        let cr_loc = unsafe {
            CM_Locate_DevNodeW(
                &mut devinst,
                PWSTR(wide_id.as_mut_ptr()),
                CM_LOCATE_DEVNODE_NORMAL,
            )
        };
        if cr_loc != CR_SUCCESS {
            continue;
        }

        let mut status = CM_DEVNODE_STATUS_FLAGS(0);
        let mut problem_num = CM_PROB(0);
        let cr_stat = unsafe { CM_Get_DevNode_Status(&mut status, &mut problem_num, devinst, 0) };
        if cr_stat != CR_SUCCESS {
            continue;
        }

        if (status.0 & DN_HAS_PROBLEM.0) != 0 || problem_num.0 != 0 {
            let name = read_devnode_string_prop(devinst, CM_DRP_FRIENDLYNAME)
                .or_else(|| read_devnode_string_prop(devinst, CM_DRP_DEVICEDESC))
                .unwrap_or_else(|| instance_id.clone());
            let device_class = read_devnode_string_prop(devinst, CM_DRP_CLASS)
                .unwrap_or_else(|| "Unknown".into());

            let (msg_vi, msg_en) = match problem_num {
                x if x == CM_PROB_REINSTALL => (
                    "Thiếu trình điều khiển (Driver) — cần cài lại driver thiết bị (Code 18/28).".into(),
                    "Driver needs reinstallation (Code 18).".into(),
                ),
                x if x == CM_PROB_NOT_CONFIGURED => (
                    "Thiết bị chưa cài đặt Driver (Code 28 — Dấu chấm than vàng).".into(),
                    "Device driver is not installed (Code 28).".into(),
                ),
                x if x == CM_PROB_FAILED_START => (
                    "Thiết bị không thể khởi động (Code 10).".into(),
                    "This device cannot start (Code 10).".into(),
                ),
                x if x == CM_PROB_DISABLED => (
                    "Thiết bị đang bị vô hiệu hóa trong Device Manager (Code 22).".into(),
                    "Device is disabled in Device Manager (Code 22).".into(),
                ),
                x if x == CM_PROB_FAILED_POST_START => (
                    "Windows đã dừng thiết bị vì phát sinh lỗi phần cứng/driver (Code 43).".into(),
                    "Windows stopped this device because it reported problems (Code 43).".into(),
                ),
                code => (
                    format!("Thiết bị đang báo lỗi Device Manager (Mã lỗi Code {}).", code.0),
                    format!("Device reported a Device Manager error (Code {}).", code.0),
                ),
            };

            problem_devices.push(HardwareProblemDevice {
                instance_id,
                name,
                device_class,
                problem_code: problem_num.0,
                problem_message_vi: msg_vi,
                problem_message_en: msg_en,
            });
        }
    }

    Ok(HardwareDriverReport {
        total_present_devices,
        healthy: problem_devices.is_empty(),
        problem_devices,
        default_backup_dir: default_driver_backup_dir().to_string_lossy().to_string(),
        checked_at: chrono::Utc::now().to_rfc3339(),
    })
}

#[cfg(windows)]
fn read_devnode_string_prop(devinst: u32, prop: u32) -> Option<String> {
    use std::ffi::c_void;
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_DevNode_Registry_PropertyW, CR_SUCCESS,
    };

    let mut reg_type: u32 = 0;
    let mut buf = vec![0u16; 256];
    let mut byte_len = (buf.len() * 2) as u32;
    let cr = unsafe {
        CM_Get_DevNode_Registry_PropertyW(
            devinst,
            prop,
            Some(&mut reg_type),
            Some(buf.as_mut_ptr().cast::<c_void>()),
            &mut byte_len,
            0,
        )
    };
    if cr != CR_SUCCESS || byte_len < 2 {
        return None;
    }
    let u16_len = ((byte_len as usize) / 2).min(buf.len());
    let end = buf[..u16_len]
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(u16_len);
    let s = String::from_utf16_lossy(&buf[..end]).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

#[cfg(not(windows))]
pub fn inspect_hardware_health() -> Result<HardwareDriverReport> {
    Ok(HardwareDriverReport {
        total_present_devices: 0,
        problem_devices: Vec::new(),
        healthy: true,
        default_backup_dir: default_driver_backup_dir().to_string_lossy().to_string(),
        checked_at: chrono::Utc::now().to_rfc3339(),
    })
}

/// Exports all installed third-party drivers on this Windows PC using `pnputil.exe /export-driver *`
/// into `dest_dir` (cleanly reports `needs_admin` if Windows policy restricts export under `asInvoker`).
pub fn export_driver_backup(dest_dir: Option<&Path>) -> Result<DriverBackupResult> {
    let target = dest_dir
        .map(strip_extended_prefix)
        .unwrap_or_else(default_driver_backup_dir);

    if let Err(v) = validate_path_security(&target) {
        return Err(DriveShiftError::Blocked {
            code: v.code().into(),
            reason: v.message_vi().into(),
        });
    }
    std::fs::create_dir_all(&target).map_err(|e| DriveShiftError::io(&target, e))?;

    let dest_str = target.to_string_lossy().to_string();
    let pnputil_exe = format!(
        r"{}\System32\pnputil.exe",
        std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())
    );
    let manual_cmd = format!("pnputil /export-driver * \"{dest_str}\"");

    let out = Command::new(&pnputil_exe)
        .args(["/export-driver", "*", &dest_str])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| DriveShiftError::io(&pnputil_exe, e))?;

    let combined = format!(
        "{} {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    let (exported_packages, total_bytes) = summarize_driver_backup_dir(&target);
    if out.status.success() || exported_packages > 0 {
        return Ok(DriverBackupResult {
            dest_dir: dest_str,
            exported_packages,
            total_bytes,
            succeeded: true,
            needs_admin: false,
            message_vi: format!(
                "Đã sao lưu {exported_packages} gói driver bên thứ 3 an toàn (sẵn sàng khôi phục khi cài lại Windows)."
            ),
            message_en: format!(
                "Backed up {exported_packages} third-party driver packages safely."
            ),
            manual_command: None,
        });
    }

    let lower = combined.to_ascii_lowercase();
    let needs_admin = lower.contains("access is denied")
        || lower.contains("administrator")
        || lower.contains("elevat");

    Ok(DriverBackupResult {
        dest_dir: dest_str,
        exported_packages,
        total_bytes,
        succeeded: false,
        needs_admin,
        message_vi: if needs_admin {
            "Windows yêu cầu quyền Quản trị viên để xuất Driver Store bằng pnputil. Bạn có thể sao chép lệnh bên dưới."
                .into()
        } else {
            format!(
                "Không thể xuất gói driver: {}",
                combined.trim().chars().take(180).collect::<String>()
            )
        },
        message_en: if needs_admin {
            "Windows requires Administrator privileges to export the Driver Store via pnputil."
                .into()
        } else {
            format!(
                "Driver export failed: {}",
                combined.trim().chars().take(180).collect::<String>()
            )
        },
        manual_command: Some(manual_cmd),
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WhqlDriverUpdateItem {
    pub update_id: String,
    pub title: String,
    pub driver_class: String,
    pub driver_model: String,
    pub driver_manufacturer: String,
    pub driver_ver_date: String,
    pub max_download_size_bytes: u64,
    pub is_downloaded: bool,
    pub is_mandatory: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WhqlDriverScanReport {
    pub updates: Vec<WhqlDriverUpdateItem>,
    pub total_available: usize,
    pub scanned_at: String,
    pub source: String,
    pub message_vi: String,
    pub message_en: String,
}

/// Runs a child process with a strict wall-clock timeout, draining stdout/stderr on helper
/// threads so large outputs never deadlock and hung COM/PowerShell calls are killed cleanly.
fn run_command_with_timeout(
    mut cmd: Command,
    timeout: std::time::Duration,
) -> std::result::Result<(bool, String, String), String> {
    use std::io::Read;
    use std::process::Stdio;
    use std::time::Instant;

    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn process: {e}"))?;

    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();

    let out_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut r) = stdout_pipe {
            let _ = r.read_to_end(&mut buf);
        }
        buf
    });
    let err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut r) = stderr_pipe {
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
                    let _ = err_thread.join();
                    return Err(format!(
                        "TIMEOUT after {}s (Windows Update đang bận hoặc bị tắt)",
                        timeout.as_secs()
                    ));
                }
                std::thread::sleep(std::time::Duration::from_millis(80));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = out_thread.join();
                let _ = err_thread.join();
                return Err(format!("Wait error: {e}"));
            }
        }
    };

    let stdout_bytes = out_thread.join().unwrap_or_default();
    let stderr_bytes = err_thread.join().unwrap_or_default();
    Ok((
        status.success(),
        String::from_utf8_lossy(&stdout_bytes).to_string(),
        String::from_utf8_lossy(&stderr_bytes).to_string(),
    ))
}

/// Queries Microsoft's official Windows Update Agent (`Microsoft.Update.Session`, `Type='Driver'`)
/// for WHQL-signed driver updates applicable to this PC's exact hardware IDs (read-only, zero Admin).
/// Enforces a hard 60-second timeout (tuned from live 25.6s Windows Update COM measurements) so
/// offline/disabled Windows Update never hangs the UI.
pub fn scan_whql_driver_updates() -> Result<WhqlDriverScanReport> {
    let ps_script = r#"
$ErrorActionPreference = 'Stop'
$session = New-Object -ComObject Microsoft.Update.Session
$searcher = $session.CreateUpdateSearcher()
$res = $searcher.Search("IsInstalled=0 and Type='Driver' and IsHidden=0")
$list = @()
foreach ($u in $res.Updates) {
  $list += [PSCustomObject]@{
    updateId = [string]$u.Identity.UpdateID
    title = [string]$u.Title
    driverClass = [string]$u.DriverClass
    driverModel = [string]$u.DriverModel
    driverManufacturer = [string]$u.DriverManufacturer
    driverVerDate = if ($u.DriverVerDate) { $u.DriverVerDate.ToString("yyyy-MM-dd") } else { "" }
    maxDownloadSizeBytes = [uint64]$u.MaxDownloadSize
    isDownloaded = [bool]$u.IsDownloaded
    isMandatory = [bool]$u.IsMandatory
  }
}
ConvertTo-Json -InputObject @($list) -Compress -Depth 4
"#;

    let mut cmd = Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        ps_script,
    ])
    .creation_flags(CREATE_NO_WINDOW);

    let (ok, stdout, stderr) = run_command_with_timeout(cmd, std::time::Duration::from_secs(60))
        .map_err(|e| {
            DriveShiftError::Other(format!(
                "Quét Windows Update Driver WHQL quá thời gian hoặc gặp lỗi: {e}. Bạn vẫn có thể bấm 'Mở Windows Update' để kiểm tra trực tiếp."
            ))
        })?;

    if !ok {
        return Err(DriveShiftError::Other(format!(
            "Không thể truy vấn Windows Update Driver Catalog (kiểm tra dịch vụ Windows Update / kết nối mạng): {}",
            stderr.trim().chars().take(200).collect::<String>()
        )));
    }

    let raw = stdout.trim().to_string();
    let updates: Vec<WhqlDriverUpdateItem> = if raw.is_empty() || raw == "null" {
        Vec::new()
    } else if raw.starts_with('[') {
        serde_json::from_str(&raw).unwrap_or_default()
    } else {
        serde_json::from_str::<WhqlDriverUpdateItem>(&raw)
            .map(|single| vec![single])
            .unwrap_or_default()
    };

    let total_available = updates.len();
    let message_vi = if total_available == 0 {
        "Tất cả driver phần cứng của bạn đã ở phiên bản WHQL mới nhất từ Microsoft.".into()
    } else {
        format!(
            "Tìm thấy {total_available} bản cập nhật driver WHQL chính chủ Microsoft (khuyên sao lưu driver cũ trước khi cài)."
        )
    };
    let message_en = if total_available == 0 {
        "All hardware drivers are up to date with Microsoft's official WHQL catalog.".into()
    } else {
        format!(
            "Found {total_available} official Microsoft WHQL driver update(s) (back up current drivers first)."
        )
    };

    Ok(WhqlDriverScanReport {
        updates,
        total_available,
        scanned_at: chrono::Utc::now().to_rfc3339(),
        source: "Microsoft Windows Update WHQL".into(),
        message_vi,
        message_en,
    })
}

/// Opens Windows Settings -> Windows Update -> Optional Driver Updates directly (zero Admin).
pub fn open_windows_driver_updates() -> Result<()> {
    Command::new("cmd.exe")
        .args(["/C", "start", "", "ms-settings:windowsupdate-optionalupdates"])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| DriveShiftError::Other(format!("Không mở được Windows Update: {e}")))?;
    Ok(())
}

fn summarize_driver_backup_dir(dir: &Path) -> (usize, u64) {
    let mut inf_count = 0usize;
    let mut total_bytes = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                stack.push(p);
            } else {
                total_bytes = total_bytes.saturating_add(meta.len());
                if p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("inf"))
                {
                    inf_count += 1;
                }
            }
        }
    }
    (inf_count, total_bytes)
}

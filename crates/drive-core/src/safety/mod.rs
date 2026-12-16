use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::error::{DriveShiftError, Result};
use crate::models::{
    DriveInfo, DriveKind, DropInspection, JobRequest, MoveMode, ReparseSummary, SafetyIssue,
    SafetySeverity,
};
use crate::security::{probe_relocation_write_acl, validate_path_security};
use crate::win_api::drives::get_drive_info_for_path;
use crate::win_api::extended_path::{
    extract_drive_letter, is_same_or_subpath, is_same_volume, normalize_for_compare,
    strip_extended_prefix,
};
use crate::win_api::known_folder::{detect_known_folder, is_under_onedrive};
use crate::win_api::reparse::{inspect_reparse_point, ReparseKind};

pub const FAT32_MAX_FILE_BYTES: u64 = 4_294_967_295; // 4 GiB - 1 byte
pub const MIN_FREE_SPACE_BUFFER_BYTES: u64 = 512 * 1024 * 1024; // 512 MiB

/// Performs fast inspection of a dropped file/folder without scanning all descendants
/// (so UI never freezes on 200 GB directories).
pub fn inspect_drop_fast(
    source_path: &Path,
    target_root: &Path,
    existing_targets: &HashSet<String>,
) -> Result<DropInspection> {
    let clean_source = strip_extended_prefix(source_path);
    let clean_target_root = strip_extended_prefix(target_root);

    let meta = std::fs::symlink_metadata(&clean_source)
        .map_err(|e| DriveShiftError::io(&clean_source, e))?;
    let is_dir = meta.is_dir();

    let known_match = if is_dir {
        detect_known_folder(&clean_source)
    } else {
        None
    };

    let suggested_target = resolve_unique_target(&clean_source, &clean_target_root, existing_targets);

    let source_drive = get_drive_info_for_path(&clean_source).ok();
    let target_drive = get_drive_info_for_path(&suggested_target).ok();

    let (suggested_mode, allowed_modes) = recommend_modes(
        &clean_source,
        &suggested_target,
        is_dir,
        known_match.is_some(),
        source_drive.as_ref(),
        target_drive.as_ref(),
    );

    let issues = evaluate_safety_rules(
        &clean_source,
        &suggested_target,
        is_dir,
        suggested_mode,
        known_match.is_some(),
        source_drive.as_ref(),
        target_drive.as_ref(),
    );

    let safety_status = aggregate_severity(&issues);

    // If it's a single file, we know the exact size immediately!
    let (size_bytes, file_count) = if !is_dir {
        (Some(meta.len()), Some(1))
    } else {
        (None, None)
    };

    Ok(DropInspection {
        source_path: clean_source.to_string_lossy().to_string(),
        suggested_target_path: suggested_target.to_string_lossy().to_string(),
        is_dir,
        suggested_mode,
        allowed_modes,
        known_folder_guid: known_match.as_ref().map(|k| k.guid_str.to_string()),
        known_folder_name: known_match.as_ref().map(|k| k.name.to_string()),
        size_bytes,
        file_count,
        safety_status,
        issues,
        reparse_summary: ReparseSummary::default(),
    })
}

/// Evaluates all Red Block and Amber Warning rules for a concrete `(source, target, mode)` triple.
pub fn evaluate_safety_rules(
    source: &Path,
    target: &Path,
    is_dir: bool,
    mode: MoveMode,
    is_known_folder: bool,
    source_drive: Option<&DriveInfo>,
    target_drive: Option<&DriveInfo>,
) -> Vec<SafetyIssue> {
    let mut issues = Vec::new();
    let src_norm = normalize_for_compare(source);
    let dst_norm = normalize_for_compare(target);

    // 0. Adversarial Path Security Check (BiDi spoof, UNC share, Win32 device namespace, DOS reserved)
    if let Err(v) = validate_path_security(source) {
        issues.push(blocked(
            v.code(),
            v.message_vi(),
            Some("Chỉ chọn thư mục/tệp hợp lệ nằm trên ổ đĩa cục bộ của máy."),
        ));
    }
    if let Err(v) = validate_path_security(target) {
        issues.push(blocked(
            v.code(),
            v.message_vi(),
            Some("Chọn đường dẫn đích hợp lệ trên ổ đĩa cục bộ của máy."),
        ));
    }

    // 1. Source == Target or Target nested inside Source
    if src_norm == dst_norm {
        issues.push(blocked(
            "SAME_SOURCE_AND_TARGET",
            "Đường dẫn nguồn và đích trùng nhau.",
            Some("Chọn thư mục đích khác."),
        ));
    } else if is_same_or_subpath(source, target) {
        issues.push(blocked(
            "TARGET_INSIDE_SOURCE",
            "Không thể di chuyển một thư mục vào bên trong chính nó.",
            Some("Chọn thư mục đích nằm ngoài thư mục nguồn."),
        ));
    } else if is_same_or_subpath(target, source) {
        issues.push(blocked(
            "SOURCE_INSIDE_TARGET",
            "Đường dẫn đích đang là thư mục cha chứa nguồn.",
            Some("Chọn một thư mục đích độc lập."),
        ));
    }

    // 2. Drive root check (e.g. "c:\")
    if is_drive_root(&src_norm) {
        issues.push(blocked(
            "DRIVE_ROOT",
            "Không được phép di chuyển toàn bộ gốc ổ đĩa.",
            Some("Chỉ chọn các thư mục hoặc tệp cụ thể bên trong ổ đĩa."),
        ));
    }

    // 3. Absolute system Red Block paths + Kernel Anti-Cheat Red-Block Shield
    check_system_red_blocks(source, &src_norm, &mut issues);
    check_anticheat_red_blocks(&src_norm, &mut issues);

    // 4. Cloud sync roots (OneDrive / Dropbox / Google Drive)
    if is_under_onedrive(source) {
        issues.push(blocked(
            "ONEDRIVE_MANAGED",
            "Thư mục nằm trong vùng đồng bộ OneDrive. Di chuyển trực tiếp có thể gây hỏng đồng bộ hoặc xóa tệp trên đám mây.",
            Some("Tắt sao lưu OneDrive (Manage Backup) cho thư mục này trước khi di chuyển."),
        ));
    } else if is_under_other_cloud_sync(&src_norm) {
        issues.push(blocked(
            "CLOUD_SYNC_FOLDER",
            "Phát hiện thư mục đồng bộ đám mây (Dropbox / Google Drive / iCloud).",
            Some("Đổi thư mục đồng bộ trực tiếp trong cài đặt ứng dụng đám mây tương ứng."),
        ));
    }

    // 5. Top-level reparse point inspection
    if let Ok(reparse) = inspect_reparse_point(source) {
        match reparse {
            ReparseKind::None => {}
            ReparseKind::CloudPlaceholder(tag) => {
                issues.push(blocked(
                    "CLOUD_PLACEHOLDER",
                    &format!("Mục nguồn là tệp đám mây Files On-Demand (tag {tag:#010x})."),
                    Some("Tải đầy đủ tệp về máy trước hoặc tắt đồng bộ đám mây."),
                ));
            }
            ReparseKind::AppExecLink => {
                issues.push(blocked(
                    "APP_EXEC_LINK",
                    "Đây là App Execution Alias của Windows Store, không thể di chuyển.",
                    None,
                ));
            }
            ReparseKind::Junction => {
                issues.push(blocked(
                    "ALREADY_JUNCTION",
                    "Thư mục nguồn hiện đã là một NTFS Junction (liên kết ảo).",
                    Some("Dùng tab Đã chuyển (Vault) để quản lý hoặc hoàn tác mục này."),
                ));
            }
            ReparseKind::Symlink => {
                issues.push(blocked(
                    "SOURCE_IS_SYMLINK",
                    "Mục nguồn là Symbolic Link; không nên di chuyển trực tiếp.",
                    Some("Hãy di chuyển thư mục đích thật mà liên kết này trỏ tới."),
                ));
            }
            ReparseKind::Other(tag) => {
                issues.push(warning(
                    "UNKNOWN_REPARSE_POINT",
                    &format!("Mục nguồn có thuộc tính Reparse Point đặc biệt (tag {tag:#010x})."),
                    Some("Kiểm tra kỹ trước khi di chuyển."),
                ));
            }
        }
    }

    // 6. Mode-specific constraints
    match mode {
        MoveMode::Junction => {
            if !is_dir {
                issues.push(blocked(
                    "JUNCTION_FILE_UNSUPPORTED",
                    "NTFS Junction chỉ hỗ trợ thư mục, không áp dụng cho tệp đơn lẻ.",
                    Some("Chuyển sang chế độ Di chuyển Tiêu chuẩn (Standard)."),
                ));
            }
            if is_same_volume(source, target) {
                issues.push(blocked(
                    "JUNCTION_SAME_DRIVE",
                    "Chế độ Junction không dành cho nguồn và đích trên cùng một ổ đĩa.",
                    Some("Chọn ổ đĩa đích khác hoặc dùng chế độ Standard Move."),
                ));
            }
            if let Some(sd) = source_drive {
                if !sd.supports_junction {
                    issues.push(blocked(
                        "SOURCE_FS_NO_JUNCTION",
                        &format!(
                            "Ổ nguồn ({}: - {}) không hỗ trợ tạo NTFS Junction.",
                            sd.letter, sd.file_system
                        ),
                        Some("Chuyển sang chế độ Standard Move."),
                    ));
                }
            }
            if let Some(td) = target_drive {
                if !td.supports_junction {
                    issues.push(blocked(
                        "TARGET_FS_NO_NTFS",
                        &format!(
                            "Ổ đích ({}: - {}) không phải NTFS nên không bảo toàn được quyền ACL/metadata cho chế độ Junction.",
                            td.letter, td.file_system
                        ),
                        Some("Chọn ổ đích định dạng NTFS hoặc dùng chế độ Standard Move."),
                    ));
                }
                if td.drive_kind == DriveKind::Removable {
                    issues.push(warning(
                        "JUNCTION_REMOVABLE_DRIVE",
                        "Ổ đích là ổ rời (USB/Removable). Nếu tháo ổ hoặc Windows đổi ký tự ổ, ứng dụng dùng Junction sẽ không truy cập được.",
                        Some("Ưu tiên ổ cứng gắn trong cố định cho chế độ Junction."),
                    ));
                }
            }
        }
        MoveMode::KnownFolder => {
            if !is_dir || !is_known_folder {
                issues.push(blocked(
                    "NOT_KNOWN_FOLDER",
                    "Đường dẫn này không phải là Thư mục Hệ thống Windows (Downloads, Documents, Desktop, Videos, Pictures, Music).",
                    Some("Chuyển sang chế độ Junction hoặc Standard Move."),
                ));
            }
        }
        MoveMode::Standard => {
            if let Some(td) = target_drive {
                if td.file_system.eq_ignore_ascii_case("FAT32") {
                    issues.push(warning(
                        "TARGET_FAT32",
                        "Ổ đích định dạng FAT32 không hỗ trợ tệp lớn hơn 4 GB.",
                        Some("Tệp >= 4 GB sẽ bị chặn ở bước Pre-Flight."),
                    ));
                } else if td.file_system.eq_ignore_ascii_case("exFAT") {
                    issues.push(warning(
                        "TARGET_EXFAT",
                        "Ổ đích định dạng exFAT không lưu quyền bảo mật NTFS ACL.",
                        None,
                    ));
                }
            }
        }
    }

    // 7. Pre-Flight Zero-Write Kernel ACL Probe (catches Program Files Access Denied in <0.1ms
    //    BEFORE copying tens of GBs!)
    let already_blocked = issues.iter().any(|i| i.severity == SafetySeverity::Blocked);
    if !already_blocked
        && matches!(mode, MoveMode::Junction | MoveMode::Standard)
        && source.exists()
    {
        if let Err(acl_reason) = probe_relocation_write_acl(source) {
            issues.push(blocked(
                "SOURCE_ACL_ACCESS_DENIED",
                &acl_reason,
                Some("Thư mục được Windows khóa quyền ghi với tài khoản User (asInvoker). Hãy chuyển bằng tính năng Move tích hợp của ứng dụng hoặc giữ nguyên trên ổ C: và nén LZX."),
            ));
        }
    }

    // 8. Amber Warnings for sensitive paths
    check_amber_warnings(source, &src_norm, target_drive, &mut issues);

    issues
}

/// Validates that a batch of queued jobs has no overlapping parent/child source paths
/// and no duplicate target destinations.
pub fn validate_queue_consistency(jobs: &[JobRequest]) -> Result<()> {
    let mut seen_targets: HashMap<String, usize> = HashMap::new();
    for (i, job) in jobs.iter().enumerate() {
        let dst_norm = normalize_for_compare(Path::new(&job.target_path));
        if let Some(prev) = seen_targets.insert(dst_norm, i) {
            return Err(DriveShiftError::Blocked {
                code: "DUPLICATE_TARGET_IN_QUEUE".into(),
                reason: format!(
                    "Mục #{} và mục #{} có cùng đường dẫn đích '{}'",
                    prev + 1,
                    i + 1,
                    job.target_path
                ),
            });
        }
    }

    for i in 0..jobs.len() {
        for j in (i + 1)..jobs.len() {
            let a = Path::new(&jobs[i].source_path);
            let b = Path::new(&jobs[j].source_path);
            if is_same_or_subpath(a, b) || is_same_or_subpath(b, a) {
                return Err(DriveShiftError::Blocked {
                    code: "OVERLAPPING_QUEUE_PATHS".into(),
                    reason: format!(
                        "Hai mục trong hàng đợi chồng lấn cha-con: '{}' và '{}'",
                        jobs[i].source_path, jobs[j].source_path
                    ),
                });
            }
        }
    }
    Ok(())
}

/// Verifies sufficient free space on target volume including safety buffer `max(5%, 512 MiB)`.
pub fn validate_target_space(target_path: &Path, required_data_bytes: u64) -> Result<()> {
    let drive = get_drive_info_for_path(target_path)?;
    let five_percent = required_data_bytes / 20;
    let buffer = five_percent.max(MIN_FREE_SPACE_BUFFER_BYTES);
    let required_total = required_data_bytes.saturating_add(buffer);

    if drive.free_bytes < required_total {
        return Err(DriveShiftError::InsufficientSpace {
            drive: drive.letter,
            required_bytes: required_total,
            available_bytes: drive.free_bytes,
        });
    }
    Ok(())
}

/// Computes a collision-free target path inside `target_root`.
pub fn resolve_unique_target(
    source_path: &Path,
    target_root: &Path,
    existing_targets: &HashSet<String>,
) -> PathBuf {
    let base_name = source_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "MovedItem".to_string());

    let candidate = target_root.join(&base_name);
    if !path_taken(&candidate, existing_targets) {
        return candidate;
    }

    // Try parent-qualified name first (e.g., "ProjA_node_modules")
    if let Some(parent_name) = source_path
        .parent()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().to_string())
    {
        let qualified = target_root.join(format!("{parent_name}_{base_name}"));
        if !path_taken(&qualified, existing_targets) {
            return qualified;
        }
    }

    // Numeric suffix fallback
    let stem = source_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| base_name.clone());
    let ext = source_path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();

    for idx in 2..10_000 {
        let numbered = if source_path.is_dir() || ext.is_empty() {
            target_root.join(format!("{base_name}_{idx}"))
        } else {
            target_root.join(format!("{stem}_{idx}{ext}"))
        };
        if !path_taken(&numbered, existing_targets) {
            return numbered;
        }
    }

    target_root.join(format!("{base_name}_{}", uuid::Uuid::new_v4()))
}

fn path_taken(candidate: &Path, existing_targets: &HashSet<String>) -> bool {
    let norm = normalize_for_compare(candidate);
    if existing_targets.contains(&norm) {
        return true;
    }
    candidate.exists()
}

pub fn aggregate_severity(issues: &[SafetyIssue]) -> SafetySeverity {
    if issues.iter().any(|i| i.severity == SafetySeverity::Blocked) {
        SafetySeverity::Blocked
    } else if issues.iter().any(|i| i.severity == SafetySeverity::Warning) {
        SafetySeverity::Warning
    } else {
        SafetySeverity::Ok
    }
}

fn recommend_modes(
    source: &Path,
    target: &Path,
    is_dir: bool,
    is_known_folder: bool,
    source_drive: Option<&DriveInfo>,
    target_drive: Option<&DriveInfo>,
) -> (MoveMode, Vec<MoveMode>) {
    let junction_possible = is_dir
        && !is_same_volume(source, target)
        && source_drive.map(|d| d.supports_junction).unwrap_or(false)
        && target_drive.map(|d| d.supports_junction).unwrap_or(false);

    if is_known_folder && !is_under_onedrive(source) {
        let mut allowed = vec![MoveMode::KnownFolder];
        if junction_possible {
            allowed.push(MoveMode::Junction);
        }
        return (MoveMode::KnownFolder, allowed);
    }

    if !is_dir {
        return (MoveMode::Standard, vec![MoveMode::Standard]);
    }

    let mut allowed = Vec::new();
    let looks_like_app_or_dev = is_app_or_dev_directory(source);

    if junction_possible {
        allowed.push(MoveMode::Junction);
    }
    allowed.push(MoveMode::Standard);

    let suggested = if looks_like_app_or_dev && junction_possible {
        MoveMode::Junction
    } else {
        MoveMode::Standard
    };
    (suggested, allowed)
}

fn is_app_or_dev_directory(path: &Path) -> bool {
    let norm = normalize_for_compare(path);
    if norm.contains(r"\appdata\roaming\")
        || norm.contains(r"\appdata\local\")
        || norm.contains(r"\appdata\local\programs\")
    {
        return true;
    }
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        if name.starts_with('.') {
            return true;
        }
    }
    // Check common dev project markers inside the folder
    const MARKERS: &[&str] = &[
        ".git",
        "package.json",
        "Cargo.toml",
        "pyproject.toml",
        "pom.xml",
        "build.gradle",
        "go.mod",
        "node_modules",
    ];
    for m in MARKERS {
        if path.join(m).exists() {
            return true;
        }
    }
    false
}

fn check_system_red_blocks(source: &Path, src_norm: &str, issues: &mut Vec<SafetyIssue>) {
    let sys_drive = std::env::var("SystemDrive")
        .unwrap_or_else(|_| "C:".to_string())
        .to_ascii_lowercase();
    let sys_root = std::env::var("SystemRoot")
        .unwrap_or_else(|_| format!(r"{sys_drive}\Windows"))
        .to_ascii_lowercase();

    // Critical OS trees (block the folder AND anything inside it)
    let deep_blocked = [
        sys_root,
        format!(r"{sys_drive}\boot"),
        format!(r"{sys_drive}\recovery"),
        format!(r"{sys_drive}\programdata"),
        format!(r"{sys_drive}\$windows.~bt"),
        format!(r"{sys_drive}\$windows.~ws"),
    ];

    for b in &deep_blocked {
        if is_same_or_subpath(Path::new(b), source) {
            issues.push(blocked(
                "SYSTEM_CRITICAL_DIR",
                "Thư mục hệ thống cốt lõi của Windows, tuyệt đối không được di chuyển.",
                None,
            ));
            return;
        }
    }

    // Per-volume protected directories/files
    if let Some(letter) = extract_drive_letter(source) {
        let l = letter.to_ascii_lowercase();
        let vol_blocked = [
            format!(r"{l}:\system volume information"),
            format!(r"{l}:\$recycle.bin"),
            format!(r"{l}:\pagefile.sys"),
            format!(r"{l}:\hiberfil.sys"),
            format!(r"{l}:\swapfile.sys"),
        ];
        for b in &vol_blocked {
            if is_same_or_subpath(Path::new(b), source) {
                issues.push(blocked(
                    "VOLUME_SYSTEM_FILE",
                    "Tệp/thư mục hệ thống đặc biệt của ổ đĩa Windows.",
                    None,
                ));
                return;
            }
        }
    }

    // Exact-match profile & AppData root directories (allow moving SAFE subfolders inside AppData,
    // NEVER allow moving AppData/Users/UserProfile itself!)
    let mut exact_blocked = vec![format!(r"{sys_drive}\users")];
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let p = normalize_for_compare(Path::new(&profile));
        exact_blocked.push(p.clone());
        exact_blocked.push(format!(r"{p}\appdata"));
        exact_blocked.push(format!(r"{p}\appdata\local"));
        exact_blocked.push(format!(r"{p}\appdata\roaming"));
        exact_blocked.push(format!(r"{p}\appdata\locallow"));
        exact_blocked.push(format!(r"{p}\appdata\local\microsoft"));

        // Deep-blocked AppData subtrees (UWP/MSIX AppContainer ACLs, Windows shell internals, DriveShift own dir)
        let appdata_deep_blocked = [
            format!(r"{p}\appdata\local\packages"),
            format!(r"{p}\appdata\local\microsoft\windows"),
            format!(r"{p}\appdata\local\microsoft\windowsapps"),
            format!(r"{p}\appdata\local\driveshift"),
        ];
        for b in &appdata_deep_blocked {
            if is_same_or_subpath(Path::new(b), source) {
                issues.push(blocked(
                    "PROTECTED_APPDATA_SUBTREE",
                    "Thư mục hệ thống AppData/UWP (Packages/WindowsApps) hoặc dữ liệu của chính DriveShift không thể di chuyển an toàn.",
                    Some("Với ứng dụng Microsoft Store, hãy dùng Windows Settings > Apps > Move."),
                ));
                return;
            }
        }
    }

    if exact_blocked.iter().any(|b| b == src_norm) {
        issues.push(blocked(
            "USER_PROFILE_ROOT",
            "Không được di chuyển nguyên thư mục gốc Users/Profile/AppData.",
            Some("Chỉ chọn từng thư mục ứng dụng cụ thể bên trong (ví dụ ZaloData, Telegram Desktop...)."),
        ));
    }
}

/// Hard-blocks kernel Anti-Cheat driver directories and core launcher runtimes (e.g. Riot Vanguard,
/// Riot Client, EasyAntiCheat, BattlEye, FACEIT AC, GameGuard, XIGNCODE) to guarantee DriveShift
/// can never trigger anti-cheat errors (VAN 1067) or break kernel boot drivers.
fn check_anticheat_red_blocks(src_norm: &str, issues: &mut Vec<SafetyIssue>) {
    let protected_markers: &[(&str, &str)] = &[
        (
            r"\riot vanguard",
            "Riot Vanguard (vgk.sys) là trình chống gian lận mức nhân Windows — tuyệt đối phải giữ nguyên trên ổ C: để tránh lỗi VAN 1067.",
        ),
        (
            r"\riot games\riot client",
            "Riot Client (~500 MB) quản lý bản cập nhật và đường dẫn game Riot — hãy giữ nguyên trên ổ C: và chỉ chuyển riêng thư mục VALORANT / League of Legends.",
        ),
        (
            r"\easyanticheat",
            "EasyAntiCheat là dịch vụ chống gian lận nhân Windows — không được di chuyển thư mục driver này.",
        ),
        (
            r"\battleye",
            "BattlEye là dịch vụ chống gian lận nhân Windows — không được di chuyển thư mục driver này.",
        ),
        (
            r"\faceit ac",
            "FACEIT Anti-Cheat là driver mức nhân hệ điều hành — tuyệt đối giữ nguyên trên ổ C:.",
        ),
        (
            r"\gameguard",
            "nProtect GameGuard là trình chống gian lận mức nhân — không được di chuyển.",
        ),
        (
            r"\xigncode",
            "XIGNCODE là trình chống gian lận mức nhân — không được di chuyển.",
        ),
    ];

    for (needle, reason) in protected_markers {
        if src_norm.ends_with(needle) || src_norm.contains(&format!("{needle}\\")) {
            issues.push(blocked(
                "KERNEL_ANTICHEAT_BLOCKED",
                reason,
                Some("Chỉ di chuyển thư mục dữ liệu game (assets) riêng biệt; luôn giữ nguyên thư mục Anti-Cheat trên ổ C:."),
            ));
            return;
        }
    }
}

fn check_amber_warnings(
    source: &Path,
    src_norm: &str,
    target_drive: Option<&DriveInfo>,
    issues: &mut Vec<SafetyIssue>,
) {
    let sys_drive = std::env::var("SystemDrive")
        .unwrap_or_else(|_| "C:".to_string())
        .to_ascii_lowercase();
    let pf = format!(r"{sys_drive}\program files");
    let pf86 = format!(r"{sys_drive}\program files (x86)");
    if is_same_or_subpath(Path::new(&pf), source) || is_same_or_subpath(Path::new(&pf86), source) {
        issues.push(warning(
            "PROGRAM_FILES",
            "Thư mục nằm trong Program Files thường cần quyền Administrator và có thể ảnh hưởng bộ cập nhật tự động của phần mềm.",
            Some("Cân nhắc gỡ và cài lại phần mềm sang ổ đĩa đích nếu có thể."),
        ));
    }

    if src_norm.contains("docker")
        || src_norm.contains("wsl")
        || source
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("vhdx"))
            .unwrap_or(false)
    {
        issues.push(warning(
            "DOCKER_OR_WSL_VHDX",
            "Phát hiện dữ liệu Docker/WSL (.vhdx). Các máy ảo này thường giữ khóa tệp và có cơ chế chuyển vị trí riêng.",
            Some("Khuyến nghị đổi Disk Image Location trực tiếp trong Docker Desktop hoặc dùng wsl --manage --move."),
        ));
    }

    if (src_norm.contains(r"\.android") || src_norm.contains(r"\.gradle"))
        && target_drive
            .map(|d| d.drive_kind == DriveKind::Hdd)
            .unwrap_or(false)
    {
        issues.push(warning(
            "ANDROID_ON_HDD",
            "Di chuyển máy ảo Android (.android) hoặc cache Gradle lên ổ cứng cơ HDD sẽ làm chậm tốc độ build đáng kể.",
            Some("Ưu tiên chuyển sang ổ SSD/NVMe nếu có."),
        ));
    }
}

fn is_drive_root(norm: &str) -> bool {
    let b = norm.as_bytes();
    (b.len() == 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\')
        || (b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':')
}

fn is_under_other_cloud_sync(norm: &str) -> bool {
    norm.contains(r"\dropbox\")
        || norm.ends_with(r"\dropbox")
        || norm.contains(r"\google drive\")
        || norm.ends_with(r"\google drive")
        || norm.contains(r"\icloudrive\")
        || norm.contains(r"\icloud drive\")
}

fn blocked(code: &str, message: &str, suggestion: Option<&str>) -> SafetyIssue {
    SafetyIssue {
        code: code.to_string(),
        severity: SafetySeverity::Blocked,
        message: message.to_string(),
        suggestion: suggestion.map(|s| s.to_string()),
    }
}

fn warning(code: &str, message: &str, suggestion: Option<&str>) -> SafetyIssue {
    SafetyIssue {
        code: code.to_string(),
        severity: SafetySeverity::Warning,
        message: message.to_string(),
        suggestion: suggestion.map(|s| s.to_string()),
    }
}

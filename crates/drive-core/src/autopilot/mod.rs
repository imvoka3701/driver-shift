//! Offline Deterministic Rule Engine & USB Volume Serial GUID Auto-Relinker (`asInvoker`).
//!
//! Enables DriveShift v3.0 to act as a proactive 24/7 Windows Storage Guardian without any LLM,
//! server, or token cost:
//! - Evaluates local SQLite rules (Low C: free space, Heavy Dev/AI cache spikes, Cold Downloads,
//!   Stale 24h Safety Net backups).
//! - Detects USB / removable drive letter reassignment (`E:` -> `F:`) using Win32 Volume Serial
//!   numbers + relative vault path verification and offers 1-click Auto-Relink.

use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::engine::TransferEngine;
use crate::error::Result;
use crate::models::JobStatus;
use crate::presets::{discover_presets, PresetCategory};
use crate::win_api::drives::list_drives;
use crate::win_api::extended_path::{extract_drive_letter, strip_extended_prefix};
use crate::win_api::known_folder::{get_known_folder_path, guid_from_str};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AutopilotRuleKind {
    LowDriveSpace,
    HeavyCacheThreshold,
    ColdDownloads,
    StaleSafetyBackup,
}

impl AutopilotRuleKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::LowDriveSpace => "LOW_DRIVE_SPACE",
            Self::HeavyCacheThreshold => "HEAVY_CACHE_THRESHOLD",
            Self::ColdDownloads => "COLD_DOWNLOADS",
            Self::StaleSafetyBackup => "STALE_SAFETY_BACKUP",
        }
    }
}

impl FromStr for AutopilotRuleKind {
    type Err = String;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s {
            "LOW_DRIVE_SPACE" => Ok(Self::LowDriveSpace),
            "HEAVY_CACHE_THRESHOLD" => Ok(Self::HeavyCacheThreshold),
            "COLD_DOWNLOADS" => Ok(Self::ColdDownloads),
            "STALE_SAFETY_BACKUP" => Ok(Self::StaleSafetyBackup),
            other => Err(format!("Unknown AutopilotRuleKind: {other}")),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutopilotRule {
    pub id: String,
    pub kind: AutopilotRuleKind,
    pub name_vi: String,
    pub name_en: String,
    pub description_vi: String,
    pub description_en: String,
    pub enabled: bool,
    pub threshold_bytes: u64,
    pub min_age_days: u32,
    pub target_root: String,
    pub last_triggered_at: Option<DateTime<Utc>>,
    pub updated_at: DateTime<Utc>,
}

/// Minimum anti-spam interval (6 hours) between native Windows notifications for the same rule.
pub const NOTIFICATION_COOLDOWN_SECS: i64 = 6 * 3600;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriggeredRuleAlert {
    pub rule_id: String,
    pub kind: AutopilotRuleKind,
    pub severity: String, // "INFO" | "WARNING" | "CRITICAL"
    pub title_vi: String,
    pub title_en: String,
    pub detail_vi: String,
    pub detail_en: String,
    pub reclaimable_bytes: u64,
    pub suggested_paths: Vec<String>,
    #[serde(default)]
    pub notify_recommended: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VolumeRelinkCandidate {
    pub relocated_id: String,
    pub original_path: String,
    pub old_target_path: String,
    pub detected_new_target_path: String,
    pub old_drive_letter: String,
    pub new_drive_letter: String,
    pub volume_serial: u32,
    pub matched_by_serial: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleEvaluationReport {
    pub evaluated_at: DateTime<Utc>,
    pub enabled_rule_count: usize,
    pub alerts: Vec<TriggeredRuleAlert>,
    pub volume_relink_candidates: Vec<VolumeRelinkCandidate>,
}

/// Ensures the 4 built-in offline Autopilot rules exist in SQLite (idempotent).
pub fn ensure_default_rules(db: &Database, default_target_root: &str) -> Result<Vec<AutopilotRule>> {
    let existing = db.list_autopilot_rules()?;
    if !existing.is_empty() {
        return Ok(existing);
    }

    let now = Utc::now();
    let defaults = vec![
        AutopilotRule {
            id: "rule-low-c-space".into(),
            kind: AutopilotRuleKind::LowDriveSpace,
            name_vi: "Canh dung lượng trống ổ C:".into(),
            name_en: "Watch System Drive C: Free Space".into(),
            description_vi: "Cảnh báo và dựng sẵn kế hoạch giải phóng khi ổ C: tụt dưới ngưỡng trống cài đặt.".into(),
            description_en: "Alert and pre-stage a Goal Solver plan whenever C: drops below your free-space threshold.".into(),
            enabled: true,
            threshold_bytes: 20 * 1024 * 1024 * 1024, // 20 GB
            min_age_days: 0,
            target_root: default_target_root.to_string(),
            last_triggered_at: None,
            updated_at: now,
        },
        AutopilotRule {
            id: "rule-heavy-dev-ai-cache".into(),
            kind: AutopilotRuleKind::HeavyCacheThreshold,
            name_vi: "Phát hiện Cache Dev / AI / Creative phình to".into(),
            name_en: "Detect Heavy Dev / AI / Creative Cache Spikes".into(),
            description_vi: "Thông báo 1 chạm khi Android SDK, Gradle, Ollama, HuggingFace hoặc Adobe Cache trên ổ C: vượt ngưỡng.".into(),
            description_en: "Notify for 1-click relocation when Android SDK, Gradle, Ollama, HuggingFace, or Adobe Caches on C: exceed threshold.".into(),
            enabled: true,
            threshold_bytes: 5 * 1024 * 1024 * 1024, // 5 GB
            min_age_days: 0,
            target_root: default_target_root.to_string(),
            last_triggered_at: None,
            updated_at: now,
        },
        AutopilotRule {
            id: "rule-cold-downloads".into(),
            kind: AutopilotRuleKind::ColdDownloads,
            name_vi: "Gom tệp Downloads lớn lâu không mở".into(),
            name_en: "Archive Cold Large Downloads".into(),
            description_vi: "Phát hiện tệp tải về lớn hơn ngưỡng và không động tới quá số ngày cài đặt để chuyển sang ổ phụ.".into(),
            description_en: "Flag large untouched Downloads exceeding your size and age thresholds for safe archiving.".into(),
            enabled: true,
            threshold_bytes: 500 * 1024 * 1024, // 500 MB
            min_age_days: 14,
            target_root: default_target_root.to_string(),
            last_triggered_at: None,
            updated_at: now,
        },
        AutopilotRule {
            id: "rule-safety-net-24h".into(),
            kind: AutopilotRuleKind::StaleSafetyBackup,
            name_vi: "Nhắc dọn bản dự phòng 24h (Safety Net)".into(),
            name_en: "Prompt 24h Safety Net Cleanup".into(),
            description_vi: "Nhắc giải phóng bản sao lưu gốc ._driveshift_bak sau khi ứng dụng đã chạy ổn định trên ổ mới.".into(),
            description_en: "Remind to purge temporary ._driveshift_bak backups once relocated apps run cleanly past 24 hours.".into(),
            enabled: true,
            threshold_bytes: 0,
            min_age_days: 1,
            target_root: default_target_root.to_string(),
            last_triggered_at: None,
            updated_at: now,
        },
    ];

    for rule in &defaults {
        db.upsert_autopilot_rule(rule)?;
    }
    db.list_autopilot_rules()
}

/// Evaluates all enabled offline Autopilot rules and checks for USB Volume Serial auto-relink
/// opportunities in a single read-only pass (zero files mutated).
pub fn evaluate_autopilot_rules(
    db: &Database,
    default_target_root: &str,
    cancel: &Arc<AtomicBool>,
) -> Result<RuleEvaluationReport> {
    let rules = ensure_default_rules(db, default_target_root)?;
    let enabled_rules: Vec<&AutopilotRule> = rules.iter().filter(|r| r.enabled).collect();
    let drives = list_drives().unwrap_or_default();
    let mut alerts = Vec::new();

    for rule in &enabled_rules {
        match rule.kind {
            AutopilotRuleKind::LowDriveSpace => {
                if let Some(sys) = drives.iter().find(|d| d.is_system_drive) {
                    if sys.free_bytes < rule.threshold_bytes {
                        let deficit = rule.threshold_bytes.saturating_sub(sys.free_bytes);
                        let suggested = deficit.max(15 * 1024 * 1024 * 1024);
                        alerts.push(TriggeredRuleAlert {
                            rule_id: rule.id.clone(),
                            kind: rule.kind,
                            severity: if sys.free_bytes < 10 * 1024 * 1024 * 1024 {
                                "CRITICAL".into()
                            } else {
                                "WARNING".into()
                            },
                            title_vi: format!(
                                "Ổ {}: chỉ còn trống {}",
                                sys.letter,
                                fmt_size(sys.free_bytes)
                            ),
                            title_en: format!(
                                "Drive {}: is down to {} free",
                                sys.letter,
                                fmt_size(sys.free_bytes)
                            ),
                            detail_vi: format!(
                                "Thấp hơn ngưỡng {} — đề xuất giải phóng ngay {} bằng Goal Solver.",
                                fmt_size(rule.threshold_bytes),
                                fmt_size(suggested)
                            ),
                            detail_en: format!(
                                "Below your {} threshold — recommended to free {} via Goal Solver.",
                                fmt_size(rule.threshold_bytes),
                                fmt_size(suggested)
                            ),
                            reclaimable_bytes: suggested,
                            suggested_paths: Vec::new(),
                            notify_recommended: is_rule_cooldown_elapsed(
                                db,
                                &rule.id,
                                NOTIFICATION_COOLDOWN_SECS,
                            ),
                        });
                        let _ = db.mark_autopilot_rule_triggered(&rule.id);
                    }
                }
            }
            AutopilotRuleKind::HeavyCacheThreshold => {
                if let Ok(presets) = discover_presets(Some(db), rule.threshold_bytes, cancel) {
                    let sys_letter = drives
                        .iter()
                        .find(|d| d.is_system_drive)
                        .map(|d| format!("{}:", d.letter))
                        .unwrap_or_else(|| "C:".into());
                    let heavy: Vec<_> = presets
                        .into_iter()
                        .filter(|p| {
                            !p.already_relocated
                                && p.drive_letter.eq_ignore_ascii_case(&sys_letter)
                                && matches!(
                                    p.category,
                                    PresetCategory::Developer
                                        | PresetCategory::AiModels
                                        | PresetCategory::Creative
                                        | PresetCategory::WslDocker
                                )
                        })
                        .collect();
                    if !heavy.is_empty() {
                        let total: u64 = heavy.iter().map(|p| p.size_bytes).sum();
                        let names: Vec<String> =
                            heavy.iter().take(3).map(|p| p.name.clone()).collect();
                        alerts.push(TriggeredRuleAlert {
                            rule_id: rule.id.clone(),
                            kind: rule.kind,
                            severity: "INFO".into(),
                            title_vi: format!(
                                "Phát hiện {} mục Dev/AI/Creative nặng ({})",
                                heavy.len(),
                                fmt_size(total)
                            ),
                            title_en: format!(
                                "Detected {} heavy Dev/AI/Creative caches ({})",
                                heavy.len(),
                                fmt_size(total)
                            ),
                            detail_vi: format!("Nổi bật: {}", names.join(", ")),
                            detail_en: format!("Top items: {}", names.join(", ")),
                            reclaimable_bytes: total,
                            suggested_paths: heavy.into_iter().map(|p| p.path).collect(),
                            notify_recommended: is_rule_cooldown_elapsed(
                                db,
                                &rule.id,
                                NOTIFICATION_COOLDOWN_SECS,
                            ),
                        });
                        let _ = db.mark_autopilot_rule_triggered(&rule.id);
                    }
                }
            }
            AutopilotRuleKind::ColdDownloads => {
                let sys_letter = drives
                    .iter()
                    .find(|d| d.is_system_drive)
                    .and_then(|d| d.letter.chars().next())
                    .map(|c| c.to_ascii_uppercase())
                    .unwrap_or('C');
                let target_letter = extract_drive_letter(Path::new(&rule.target_root))
                    .and_then(|s| s.chars().next())
                    .map(|c| c.to_ascii_uppercase());
                let downloads_dir = guid_from_str("374DE290-123F-4565-9164-39C4925E467B")
                    .and_then(|g| get_known_folder_path(&g).ok())
                    .or_else(|| {
                        std::env::var_os("USERPROFILE")
                            .map(|u| PathBuf::from(u).join("Downloads"))
                    });
                if let Some(dir) = downloads_dir {
                    // Only flag cold Downloads if Downloads still resides on the system drive (C:)
                    // and is NOT already relocated onto the destination drive!
                    let dir_letter = extract_drive_letter(&dir)
                        .and_then(|s| s.chars().next())
                        .map(|c| c.to_ascii_uppercase());
                    let still_on_system_drive = dir_letter == Some(sys_letter)
                        && target_letter.map(|tl| dir_letter != Some(tl)).unwrap_or(true);
                    if !still_on_system_drive {
                        continue;
                    }
                    if let Some((total, paths)) =
                        scan_cold_large_files(&dir, rule.threshold_bytes, rule.min_age_days)
                    {
                        alerts.push(TriggeredRuleAlert {
                            rule_id: rule.id.clone(),
                            kind: rule.kind,
                            severity: "INFO".into(),
                            title_vi: format!(
                                "{} tệp Downloads cũ trên {} ngày ({})",
                                paths.len(),
                                rule.min_age_days,
                                fmt_size(total)
                            ),
                            title_en: format!(
                                "{} cold Downloads untouched for {}+ days ({})",
                                paths.len(),
                                rule.min_age_days,
                                fmt_size(total)
                            ),
                            detail_vi: format!(
                                "Nằm trong {} — có thể lưu trữ sang ổ phụ mà không mất tệp.",
                                dir.display()
                            ),
                            detail_en: format!(
                                "Located in {} — ready to archive to a secondary drive.",
                                dir.display()
                            ),
                            reclaimable_bytes: total,
                            suggested_paths: paths,
                            notify_recommended: is_rule_cooldown_elapsed(
                                db,
                                &rule.id,
                                NOTIFICATION_COOLDOWN_SECS,
                            ),
                        });
                        let _ = db.mark_autopilot_rule_triggered(&rule.id);
                    }
                }
            }
            AutopilotRuleKind::StaleSafetyBackup => {
                if let Ok(jobs) = db.list_jobs() {
                    let cutoff = Utc::now() - chrono::Duration::days(rule.min_age_days as i64);
                    let stale: Vec<_> = jobs
                        .into_iter()
                        .filter(|j| j.status == JobStatus::SafetyHold && j.updated_at <= cutoff)
                        .collect();
                    if !stale.is_empty() {
                        let total: u64 = stale.iter().map(|j| j.total_bytes).sum();
                        alerts.push(TriggeredRuleAlert {
                            rule_id: rule.id.clone(),
                            kind: rule.kind,
                            severity: "INFO".into(),
                            title_vi: format!(
                                "{} bản dự phòng 24h sẵn sàng dọn ({})",
                                stale.len(),
                                fmt_size(total)
                            ),
                            title_en: format!(
                                "{} 24h safety backup(s) ready to purge ({})",
                                stale.len(),
                                fmt_size(total)
                            ),
                            detail_vi: "Mở Vault để dọn các thư mục ._driveshift_bak và thu hồi dung lượng ngay.".into(),
                            detail_en: "Open Vault to purge temporary ._driveshift_bak folders and reclaim space immediately.".into(),
                            reclaimable_bytes: total,
                            suggested_paths: stale.into_iter().map(|j| j.id).collect(),
                            notify_recommended: is_rule_cooldown_elapsed(
                                db,
                                &rule.id,
                                NOTIFICATION_COOLDOWN_SECS,
                            ),
                        });
                        let _ = db.mark_autopilot_rule_triggered(&rule.id);
                    }
                }
            }
        }
    }

    let volume_relink_candidates = scan_volume_relink_opportunities(db).unwrap_or_default();

    Ok(RuleEvaluationReport {
        evaluated_at: Utc::now(),
        enabled_rule_count: enabled_rules.len(),
        alerts,
        volume_relink_candidates,
    })
}

/// Scans Vault records whose target drive letter vanished (e.g., USB drive changed from `E:` to `F:`)
/// and locates the exact moved data on another mounted drive via Win32 Volume Serial Number + relative path.
pub fn scan_volume_relink_opportunities(db: &Database) -> Result<Vec<VolumeRelinkCandidate>> {
    let items = db.list_relocated_items()?;
    let drives = list_drives()?;
    let mut found = Vec::new();

    for item in items {
        let old_target = strip_extended_prefix(Path::new(&item.current_target_path));
        if old_target.exists() {
            continue;
        }
        let Some(old_letter) = extract_drive_letter(&old_target) else {
            continue;
        };
        let old_str = old_target.to_string_lossy();
        // Relative suffix after "E:\"
        let rel_suffix = old_str.get(3..).unwrap_or("");
        if rel_suffix.is_empty() {
            continue;
        }
        let saved_serial = db.get_relocated_volume_serial(&item.id).unwrap_or(0);

        // Pass 1: exact Volume Serial Number match on a different drive letter (highest confidence!)
        let mut matched: Option<(String, u32, bool, PathBuf)> = None;
        if saved_serial != 0 {
            for d in &drives {
                if d.letter.eq_ignore_ascii_case(&old_letter) {
                    continue;
                }
                if d.volume_serial == saved_serial {
                    let probe = PathBuf::from(format!("{}:\\{rel_suffix}", d.letter));
                    if probe.is_dir() {
                        matched = Some((d.letter.clone(), d.volume_serial, true, probe));
                        break;
                    }
                }
            }
        }

        // Pass 2: fallback exact vault subpath match on another non-system NTFS drive
        if matched.is_none() {
            for d in &drives {
                if d.is_system_drive || d.letter.eq_ignore_ascii_case(&old_letter) {
                    continue;
                }
                let probe = PathBuf::from(format!("{}:\\{rel_suffix}", d.letter));
                if probe.is_dir() {
                    matched = Some((d.letter.clone(), d.volume_serial, false, probe));
                    break;
                }
            }
        }

        if let Some((new_letter, serial, matched_by_serial, new_path)) = matched {
            found.push(VolumeRelinkCandidate {
                relocated_id: item.id,
                original_path: item.original_path,
                old_target_path: item.current_target_path,
                detected_new_target_path: new_path.to_string_lossy().into_owned(),
                old_drive_letter: format!("{old_letter}:"),
                new_drive_letter: format!("{new_letter}:"),
                volume_serial: serial,
                matched_by_serial,
            });
        }
    }

    Ok(found)
}

/// Applies confirmed USB Volume Serial auto-relink updates atomically via `TransferEngine::relink_relocated_item`.
pub fn apply_volume_auto_relink(
    db: &Database,
    candidates: &[VolumeRelinkCandidate],
) -> Result<usize> {
    let engine = TransferEngine::new(db.clone());
    let mut fixed = 0usize;
    for c in candidates {
        if engine
            .relink_relocated_item(&c.relocated_id, Path::new(&c.detected_new_target_path))
            .is_ok()
        {
            fixed += 1;
        }
    }
    Ok(fixed)
}

/// Scans `dir` for direct files exceeding `min_bytes` and unmodified for `min_age_days`.
pub fn scan_cold_large_files(
    dir: &Path,
    min_bytes: u64,
    min_age_days: u32,
) -> Option<(u64, Vec<String>)> {
    if !dir.is_dir() {
        return None;
    }
    let cutoff = SystemTime::now()
        .checked_sub(Duration::from_secs((min_age_days as u64).saturating_mul(86_400)))?;
    let rd = std::fs::read_dir(dir).ok()?;
    let mut total = 0u64;
    let mut paths = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let Ok(meta) = std::fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.len() < min_bytes {
            continue;
        }
        if let Ok(mtime) = meta.modified() {
            if mtime <= cutoff {
                total = total.saturating_add(meta.len());
                paths.push(p.to_string_lossy().into_owned());
            }
        }
    }
    if paths.is_empty() {
        None
    } else {
        Some((total, paths))
    }
}

fn fmt_size(bytes: u64) -> String {
    let gb = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    if gb >= 1.0 {
        format!("{gb:.1} GB")
    } else {
        format!("{:.0} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// Checks whether at least `cooldown_secs` have elapsed since the last Windows notification for `rule_id`.
pub fn is_rule_cooldown_elapsed(db: &Database, rule_id: &str, cooldown_secs: i64) -> bool {
    let key = format!("guardian_notified:{rule_id}");
    let Ok(Some(ts)) = db.get_setting(&key) else {
        return true;
    };
    let Ok(last) = chrono::DateTime::parse_from_rfc3339(&ts) else {
        return true;
    };
    let elapsed = Utc::now().signed_duration_since(last.with_timezone(&Utc));
    elapsed.num_seconds() >= cooldown_secs
}

/// Records that a Windows notification was just delivered for `rule_id` (starts the 6h cooldown timer).
pub fn mark_rule_notified(db: &Database, rule_id: &str) -> Result<()> {
    let key = format!("guardian_notified:{rule_id}");
    db.set_setting(&key, &Utc::now().to_rfc3339())
}

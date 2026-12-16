//! Reinstall Windows Survival Kit — Portable Vault Manifest (`.driveshift-vault.json`).
//!
//! Automatically persists a self-contained manifest inside each vault root (e.g.
//! `D:\DriveShift_Vault\.driveshift-vault.json`) using atomic write-to-temp + fsync + rename.
//! After reinstalling Windows on `C:` (or moving a vault drive to another PC), users can
//! inspect the vault and re-attach all NTFS Junctions & Known Folders in 1 click without
//! ever overwriting existing non-empty source paths.

use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::error::{DriveShiftError, Result};
use crate::models::{
    HealthStatus, JobRequest, JobStatus, LinkType, MoveMode, RelocatedItem, SafetySeverity,
    VerifyLevel,
};
use crate::safety::evaluate_safety_rules;
use crate::security::DpapiIntegrityKey;
use crate::win_api::extended_path::{
    is_same_or_subpath, normalize_for_compare, strip_extended_prefix, to_extended_path,
};
use crate::win_api::junction::{create_junction, get_junction_target, is_junction};
use crate::win_api::known_folder::{
    detect_known_folder, get_known_folder_path, guid_from_str, set_known_folder_path,
};

pub const VAULT_MANIFEST_FILENAME: &str = ".driveshift-vault.json";
const VAULT_MANIFEST_MAC_DOMAIN: &[u8] = b"DriveShift:v4:PortableVaultManifest:v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ManifestIntegrityStatus {
    /// DPAPI-backed keyed-BLAKE3 MAC verified cleanly for this Windows user.
    Verified,
    /// Manifest was written without an integrity MAC (legacy v2/v3 vault or unkeyed export).
    UnsignedLegacy,
    /// Manifest content was modified externally after signing (or signed by a different Windows profile).
    Tampered,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortableVaultManifest {
    pub schema_version: u32,
    pub app_version: String,
    pub vault_root: String,
    pub updated_at: DateTime<Utc>,
    pub entries: Vec<PortableVaultEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub integrity_mac: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortableVaultEntry {
    pub id: String,
    pub label: String,
    pub relative_vault_path: String,
    pub original_source_path: String,
    pub link_type: LinkType,
    pub known_folder_guid: Option<String>,
    pub size_bytes: u64,
    pub moved_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReattachStatus {
    AlreadyHealthy,
    ReadyToReattach,
    ConflictSourceExists,
    MissingVaultData,
    BlockedBySafety,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectedVaultEntry {
    pub entry: PortableVaultEntry,
    pub resolved_vault_path: String,
    pub status: ReattachStatus,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortableVaultInspection {
    pub vault_root: String,
    pub manifest_path: String,
    pub manifest_found: bool,
    pub updated_at: Option<DateTime<Utc>>,
    pub integrity_status: ManifestIntegrityStatus,
    pub items: Vec<InspectedVaultEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReattachFailure {
    pub entry_id: String,
    pub original_path: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReattachSummary {
    pub reattached_count: u64,
    pub skipped_count: u64,
    pub failures: Vec<ReattachFailure>,
}

/// Exports / synchronizes `.driveshift-vault.json` inside `vault_root` from all `relocated_items`
/// in SQLite whose `current_target_path` lives inside `vault_root`, signed with DPAPI Keyed-MAC.
pub fn sync_portable_vault_manifest(db: &Database, vault_root: &Path) -> Result<PathBuf> {
    let key = DpapiIntegrityKey::default_for_current_user().ok();
    sync_portable_vault_manifest_with_key(db, vault_root, key.as_ref())
}

/// Deterministic variant accepting an explicit `DpapiIntegrityKey` (used in isolated tests).
pub fn sync_portable_vault_manifest_with_key(
    db: &Database,
    vault_root: &Path,
    integrity_key: Option<&DpapiIntegrityKey>,
) -> Result<PathBuf> {
    let clean_root = strip_extended_prefix(vault_root);
    if !clean_root.exists() {
        std::fs::create_dir_all(to_extended_path(&clean_root))
            .map_err(|e| DriveShiftError::io(&clean_root, e))?;
    }

    let items = db.list_relocated_items()?;
    let mut entries = Vec::new();

    for item in items {
        let target_path = strip_extended_prefix(Path::new(&item.current_target_path));
        if !is_same_or_subpath(&clean_root, &target_path) {
            continue;
        }
        // Compute relative path inside vault_root (case-insensitive prefix strip).
        let rel = compute_relative_subpath(&clean_root, &target_path);
        if rel.is_empty() {
            continue;
        }
        let label = target_path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| rel.clone());

        entries.push(PortableVaultEntry {
            id: item.id,
            label,
            relative_vault_path: rel,
            original_source_path: item.original_path,
            link_type: item.link_type,
            known_folder_guid: item.known_folder_guid,
            size_bytes: item.size_bytes,
            moved_at: item.moved_at,
        });
    }

    let mut manifest = PortableVaultManifest {
        schema_version: 2,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        vault_root: clean_root.to_string_lossy().into_owned(),
        updated_at: Utc::now(),
        entries,
        integrity_mac: None,
    };

    if let Some(k) = integrity_key {
        let payload = canonical_manifest_payload(&manifest);
        manifest.integrity_mac = Some(k.sign_mac(VAULT_MANIFEST_MAC_DOMAIN, &payload));
    }

    write_manifest_atomic(&clean_root, &manifest)
}

/// Synchronizes portable vault manifests for every unique parent vault directory referenced by `db`.
pub fn sync_all_vault_manifests(db: &Database) -> Vec<PathBuf> {
    let Ok(items) = db.list_relocated_items() else {
        return Vec::new();
    };
    let mut roots: HashSet<String> = HashSet::new();
    let mut written = Vec::new();

    for item in items {
        let target = strip_extended_prefix(Path::new(&item.current_target_path));
        if let Some(parent) = target.parent() {
            if parent.parent().is_some() {
                let norm = normalize_for_compare(parent);
                if roots.insert(norm) {
                    if let Ok(path) = sync_portable_vault_manifest(db, parent) {
                        written.push(path);
                    }
                }
            }
        }
    }
    written
}

/// Inspects `<vault_root>\.driveshift-vault.json`, verifies its DPAPI Keyed-MAC integrity, and
/// classifies every entry's re-attach readiness.
pub fn inspect_portable_vault(vault_root: &Path) -> Result<PortableVaultInspection> {
    let key = DpapiIntegrityKey::default_for_current_user().ok();
    inspect_portable_vault_with_key(vault_root, key.as_ref())
}

/// Deterministic variant accepting an explicit `DpapiIntegrityKey` (used in isolated tests).
pub fn inspect_portable_vault_with_key(
    vault_root: &Path,
    integrity_key: Option<&DpapiIntegrityKey>,
) -> Result<PortableVaultInspection> {
    let clean_root = strip_extended_prefix(vault_root);
    let manifest_path = clean_root.join(VAULT_MANIFEST_FILENAME);
    if !manifest_path.is_file() {
        return Ok(PortableVaultInspection {
            vault_root: clean_root.to_string_lossy().into_owned(),
            manifest_path: manifest_path.to_string_lossy().into_owned(),
            manifest_found: false,
            updated_at: None,
            integrity_status: ManifestIntegrityStatus::UnsignedLegacy,
            items: Vec::new(),
        });
    }

    let raw = std::fs::read_to_string(to_extended_path(&manifest_path))
        .map_err(|e| DriveShiftError::io(&manifest_path, e))?;
    let manifest: PortableVaultManifest = serde_json::from_str(&raw).map_err(|e| {
        DriveShiftError::Other(format!(
            "Tệp manifest {} không hợp lệ: {e}",
            manifest_path.display()
        ))
    })?;

    let integrity_status = match (&manifest.integrity_mac, integrity_key) {
        (None, _) => ManifestIntegrityStatus::UnsignedLegacy,
        (Some(mac), Some(k)) => {
            let payload = canonical_manifest_payload(&manifest);
            if k.verify_mac(VAULT_MANIFEST_MAC_DOMAIN, &payload, mac) {
                ManifestIntegrityStatus::Verified
            } else {
                ManifestIntegrityStatus::Tampered
            }
        }
        (Some(_), None) => ManifestIntegrityStatus::Tampered,
    };

    let mut items = Vec::with_capacity(manifest.entries.len());
    for entry in manifest.entries {
        let resolved_vault = clean_root.join(&entry.relative_vault_path);
        let original = PathBuf::from(&entry.original_source_path);
        let (status, reason) = classify_entry(&entry, &original, &resolved_vault);
        items.push(InspectedVaultEntry {
            entry,
            resolved_vault_path: resolved_vault.to_string_lossy().into_owned(),
            status,
            reason,
        });
    }

    Ok(PortableVaultInspection {
        vault_root: clean_root.to_string_lossy().into_owned(),
        manifest_path: manifest_path.to_string_lossy().into_owned(),
        manifest_found: true,
        updated_at: Some(manifest.updated_at),
        integrity_status,
        items,
    })
}

/// Safely re-attaches selected entries from `<vault_root>\.driveshift-vault.json` onto the current
/// Windows system and registers them in local SQLite `state.db`.
///
/// Strict Zero-Data-Loss rule: NEVER overwrites or deletes an existing file/folder at
/// `original_source_path`, and rejects manifests whose DPAPI Keyed-MAC fails verification!
pub fn reattach_portable_vault(
    vault_root: &Path,
    entry_ids: &[String],
    db: &Database,
) -> Result<ReattachSummary> {
    let key = DpapiIntegrityKey::default_for_current_user().ok();
    reattach_portable_vault_with_key(vault_root, entry_ids, db, key.as_ref())
}

/// Deterministic variant accepting an explicit `DpapiIntegrityKey` (used in isolated tests).
pub fn reattach_portable_vault_with_key(
    vault_root: &Path,
    entry_ids: &[String],
    db: &Database,
    integrity_key: Option<&DpapiIntegrityKey>,
) -> Result<ReattachSummary> {
    let inspection = inspect_portable_vault_with_key(vault_root, integrity_key)?;
    if !inspection.manifest_found {
        return Err(DriveShiftError::NotFound(inspection.manifest_path));
    }
    if inspection.integrity_status == ManifestIntegrityStatus::Tampered {
        return Err(DriveShiftError::Blocked {
            code: "VAULT_MANIFEST_TAMPERED".into(),
            reason: "Chữ ký toàn vẹn DPAPI của tệp .driveshift-vault.json không khớp (tệp có thể đã bị chỉnh sửa bên ngoài).".into(),
        });
    }

    let selected: HashSet<&str> = entry_ids.iter().map(String::as_str).collect();
    let mut reattached_count = 0u64;
    let mut skipped_count = 0u64;
    let mut failures = Vec::new();

    for item in inspection.items {
        if !selected.is_empty() && !selected.contains(item.entry.id.as_str()) {
            continue;
        }

        let original = PathBuf::from(&item.entry.original_source_path);
        let resolved_vault = PathBuf::from(&item.resolved_vault_path);

        match item.status {
            ReattachStatus::AlreadyHealthy => {
                // Ensure it is tracked in local SQLite state.db cleanly.
                let _ = register_reattached_in_db(db, &item.entry, &resolved_vault);
                skipped_count += 1;
                continue;
            }
            ReattachStatus::ReadyToReattach => {}
            _ => {
                failures.push(ReattachFailure {
                    entry_id: item.entry.id,
                    original_path: item.entry.original_source_path,
                    reason: item.reason,
                });
                continue;
            }
        }

        // Zero-TOCTOU re-check right before creating the link!
        if !resolved_vault.is_dir() {
            failures.push(ReattachFailure {
                entry_id: item.entry.id,
                original_path: item.entry.original_source_path,
                reason: "Thư mục dữ liệu trên ổ Vault không còn tồn tại.".into(),
            });
            continue;
        }

        let res: Result<()> = match item.entry.link_type {
            LinkType::Junction => {
                if original.exists() || is_junction(&original) {
                    Err(DriveShiftError::TargetExists {
                        path: original.clone(),
                    })
                } else {
                    if let Some(parent) = original.parent() {
                        std::fs::create_dir_all(to_extended_path(parent))
                            .map_err(|e| DriveShiftError::io(parent, e))?;
                    }
                    create_junction(&original, &resolved_vault)?;
                    // Verify readable through the newly created junction.
                    let _ = std::fs::read_dir(to_extended_path(&original))
                        .map_err(|e| DriveShiftError::io(&original, e))?;
                    Ok(())
                }
            }
            LinkType::KnownFolder => {
                let guid_str = item
                    .entry
                    .known_folder_guid
                    .clone()
                    .or_else(|| detect_known_folder(&original).map(|d| d.guid_str.to_string()));
                if let Some(g) = guid_str {
                    set_known_folder_path(&g, &resolved_vault)
                } else {
                    Err(DriveShiftError::Other(
                        "Không nhận diện được Known Folder GUID để gắn lại.".into(),
                    ))
                }
            }
        };

        match res {
            Ok(()) => {
                if let Err(db_err) = register_reattached_in_db(db, &item.entry, &resolved_vault) {
                    failures.push(ReattachFailure {
                        entry_id: item.entry.id,
                        original_path: item.entry.original_source_path,
                        reason: format!("Đã gắn liên kết nhưng lỗi lưu DB: {db_err}"),
                    });
                } else {
                    reattached_count += 1;
                }
            }
            Err(e) => failures.push(ReattachFailure {
                entry_id: item.entry.id,
                original_path: item.entry.original_source_path,
                reason: e.to_string(),
            }),
        }
    }

    Ok(ReattachSummary {
        reattached_count,
        skipped_count,
        failures,
    })
}

fn classify_entry(
    entry: &PortableVaultEntry,
    original: &Path,
    resolved_vault: &Path,
) -> (ReattachStatus, String) {
    // Path traversal guard: relative_vault_path must stay inside vault_root!
    if entry.relative_vault_path.contains("..")
        || Path::new(&entry.relative_vault_path).is_absolute()
    {
        return (
            ReattachStatus::BlockedBySafety,
            "Đường dẫn tương đối trong manifest không hợp lệ.".into(),
        );
    }

    if !resolved_vault.is_dir() {
        return (
            ReattachStatus::MissingVaultData,
            format!(
                "Không tìm thấy dữ liệu nguồn tại {}",
                resolved_vault.display()
            ),
        );
    }

    // Safety check against Red Block system directories (ignore SOURCE_NOT_FOUND / TARGET_EXISTS).
    let safety = evaluate_safety_rules(
        original,
        resolved_vault,
        true,
        MoveMode::Junction,
        false,
        None,
        None,
    );
    if let Some(blocker) = safety.iter().find(|i| {
        i.severity == SafetySeverity::Blocked
            && !matches!(
                i.code.as_str(),
                "SOURCE_NOT_FOUND"
                    | "TARGET_EXISTS"
                    | "ALREADY_JUNCTION"
                    | "JUNCTION_SAME_DRIVE"
            )
    }) {
        return (
            ReattachStatus::BlockedBySafety,
            format!("Bị chặn an toàn ({}): {}", blocker.code, blocker.message),
        );
    }

    match entry.link_type {
        LinkType::Junction => {
            if is_junction(original) {
                if let Ok(existing_target) = get_junction_target(original) {
                    if normalize_for_compare(&existing_target)
                        == normalize_for_compare(resolved_vault)
                    {
                        return (
                            ReattachStatus::AlreadyHealthy,
                            "Liên kết Junction đã hoạt động đúng đích.".into(),
                        );
                    }
                }
                return (
                    ReattachStatus::ConflictSourceExists,
                    "Tại vị trí gốc đang tồn tại một Junction khác — không ghi đè để tránh mất liên kết cũ.".into(),
                );
            }
            if original.exists() {
                return (
                    ReattachStatus::ConflictSourceExists,
                    format!(
                        "Đã có thư mục hoặc tệp tồn tại sẵn tại {} — hãy đổi tên/dọn thủ công trước để tránh mất dữ liệu.",
                        original.display()
                    ),
                );
            }
            (
                ReattachStatus::ReadyToReattach,
                "Sẵn sàng gắn lại NTFS Junction trong 1 chạm.".into(),
            )
        }
        LinkType::KnownFolder => {
            if let Some(guid) = entry
                .known_folder_guid
                .as_deref()
                .and_then(guid_from_str)
            {
                if let Ok(cur) = get_known_folder_path(&guid) {
                    if normalize_for_compare(&cur) == normalize_for_compare(resolved_vault) {
                        return (
                            ReattachStatus::AlreadyHealthy,
                            "Known Folder Windows đã trỏ đúng vào Vault.".into(),
                        );
                    }
                }
            }
            (
                ReattachStatus::ReadyToReattach,
                "Sẵn sàng trỏ lại Windows Known Folder về thư mục trên Vault.".into(),
            )
        }
    }
}

fn register_reattached_in_db(
    db: &Database,
    entry: &PortableVaultEntry,
    resolved_vault: &Path,
) -> Result<()> {
    // Check if an identical original_path is already tracked in relocated_items.
    let existing = db.list_relocated_items()?;
    let norm_orig = normalize_for_compare(Path::new(&entry.original_source_path));
    if existing
        .iter()
        .any(|i| normalize_for_compare(Path::new(&i.original_path)) == norm_orig)
    {
        return Ok(());
    }

    let mode = match entry.link_type {
        LinkType::Junction => MoveMode::Junction,
        LinkType::KnownFolder => MoveMode::KnownFolder,
    };

    let job = db.create_job(&JobRequest {
        source_path: entry.original_source_path.clone(),
        target_path: resolved_vault.to_string_lossy().into_owned(),
        mode,
        verify_level: VerifyLevel::Blake3,
        keep_safety_backup: false,
        known_folder_guid: entry.known_folder_guid.clone(),
    })?;
    db.update_job_status(&job.id, JobStatus::Completed, None, None)?;

    db.insert_relocated_item(&RelocatedItem {
        id: uuid::Uuid::new_v4().to_string(),
        job_id: job.id,
        original_path: entry.original_source_path.clone(),
        current_target_path: resolved_vault.to_string_lossy().into_owned(),
        link_type: entry.link_type,
        known_folder_guid: entry.known_folder_guid.clone(),
        size_bytes: entry.size_bytes,
        health_status: HealthStatus::Healthy,
        moved_at: entry.moved_at,
    })
}

fn write_manifest_atomic(vault_root: &Path, manifest: &PortableVaultManifest) -> Result<PathBuf> {
    let final_path = vault_root.join(VAULT_MANIFEST_FILENAME);
    let tmp_path = vault_root.join(format!(
        "{VAULT_MANIFEST_FILENAME}.tmp_{}",
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    ));

    let payload = serde_json::to_vec_pretty(manifest).map_err(|e| {
        DriveShiftError::Other(format!("Không thể tuần tự hóa vault manifest: {e}"))
    })?;

    {
        let mut f = std::fs::File::create(to_extended_path(&tmp_path))
            .map_err(|e| DriveShiftError::io(&tmp_path, e))?;
        f.write_all(&payload)
            .map_err(|e| DriveShiftError::io(&tmp_path, e))?;
        f.sync_all().map_err(|e| DriveShiftError::io(&tmp_path, e))?;
    }

    let ext_final = to_extended_path(&final_path);
    let ext_tmp = to_extended_path(&tmp_path);
    if ext_final.exists() {
        let _ = std::fs::remove_file(&ext_final);
    }
    std::fs::rename(&ext_tmp, &ext_final).map_err(|e| DriveShiftError::io(&final_path, e))?;
    Ok(final_path)
}

fn compute_relative_subpath(root: &Path, child: &Path) -> String {
    let root_norm = normalize_for_compare(root);
    let child_str = strip_extended_prefix(child).to_string_lossy().into_owned();
    let child_norm = normalize_for_compare(child);
    if !child_norm.starts_with(&root_norm) {
        return String::new();
    }
    let trimmed = child_str
        .get(root_norm.len()..)
        .unwrap_or("")
        .trim_start_matches(['\\', '/']);
    trimmed.to_string()
}

fn canonical_manifest_payload(manifest: &PortableVaultManifest) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&manifest.schema_version.to_le_bytes());
    out.push(0);
    out.extend_from_slice(manifest.vault_root.as_bytes());
    out.push(0);
    out.extend_from_slice(&(manifest.entries.len() as u64).to_le_bytes());
    for e in &manifest.entries {
        out.push(0x1f);
        out.extend_from_slice(e.id.as_bytes());
        out.push(0);
        out.extend_from_slice(e.relative_vault_path.as_bytes());
        out.push(0);
        out.extend_from_slice(e.original_source_path.as_bytes());
        out.push(0);
        out.extend_from_slice(e.link_type.as_str().as_bytes());
        out.push(0);
        if let Some(ref g) = e.known_folder_guid {
            out.extend_from_slice(g.as_bytes());
        }
        out.push(0);
        out.extend_from_slice(&e.size_bytes.to_le_bytes());
    }
    out
}

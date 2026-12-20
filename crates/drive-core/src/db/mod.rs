use std::path::Path;
use std::str::FromStr;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::{DriveShiftError, Result};
use crate::models::{
    FileEntryKind, HealthStatus, JobEvent, JobFileRecord, JobFileStatus, JobRequest, JobStatus,
    LinkType, MoveMode, RelocatedItem, TransferJob, VerifyLevel,
};

const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS transfer_jobs (
    id                 TEXT PRIMARY KEY NOT NULL,
    source_path        TEXT NOT NULL,
    target_path        TEXT NOT NULL,
    mode               TEXT NOT NULL,
    verify_level       TEXT NOT NULL,
    keep_safety_backup INTEGER NOT NULL DEFAULT 0,
    status             TEXT NOT NULL,
    total_files        INTEGER NOT NULL DEFAULT 0,
    total_bytes        INTEGER NOT NULL DEFAULT 0,
    copied_files       INTEGER NOT NULL DEFAULT 0,
    copied_bytes       INTEGER NOT NULL DEFAULT 0,
    verified_files     INTEGER NOT NULL DEFAULT 0,
    verified_bytes     INTEGER NOT NULL DEFAULT 0,
    target_created     INTEGER NOT NULL DEFAULT 0,
    backup_temp_path   TEXT,
    known_folder_guid  TEXT,
    error_code         TEXT,
    error_message      TEXT,
    created_at         TEXT NOT NULL,
    updated_at         TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS job_files (
    job_id          TEXT NOT NULL,
    relative_path   TEXT NOT NULL,
    entry_kind      TEXT NOT NULL,
    size_bytes      INTEGER NOT NULL DEFAULT 0,
    mtime_secs      INTEGER NOT NULL DEFAULT 0,
    file_attributes INTEGER NOT NULL DEFAULT 0,
    source_blake3   TEXT,
    target_blake3   TEXT,
    reparse_target  TEXT,
    status          TEXT NOT NULL,
    PRIMARY KEY (job_id, relative_path),
    FOREIGN KEY (job_id) REFERENCES transfer_jobs(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_job_files_status ON job_files(job_id, status);

CREATE TABLE IF NOT EXISTS relocated_items (
    id                  TEXT PRIMARY KEY NOT NULL,
    job_id              TEXT NOT NULL,
    original_path       TEXT NOT NULL,
    current_target_path TEXT NOT NULL,
    link_type           TEXT NOT NULL,
    known_folder_guid   TEXT,
    size_bytes          INTEGER NOT NULL DEFAULT 0,
    health_status       TEXT NOT NULL,
    moved_at            TEXT NOT NULL,
    FOREIGN KEY (job_id) REFERENCES transfer_jobs(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS job_events (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    job_id    TEXT NOT NULL,
    level     TEXT NOT NULL,
    stage     TEXT NOT NULL,
    message   TEXT NOT NULL,
    timestamp TEXT NOT NULL,
    FOREIGN KEY (job_id) REFERENCES transfer_jobs(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_job_events_job ON job_events(job_id, id);

CREATE TABLE IF NOT EXISTS app_settings (
    key        TEXT PRIMARY KEY NOT NULL,
    value      TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS storage_snapshots (
    id          TEXT PRIMARY KEY NOT NULL,
    taken_at    TEXT NOT NULL,
    drive_root  TEXT NOT NULL,
    scan_root   TEXT NOT NULL,
    total_bytes INTEGER NOT NULL DEFAULT 0,
    free_bytes  INTEGER NOT NULL DEFAULT 0,
    used_bytes  INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_storage_snapshots_root ON storage_snapshots(scan_root, taken_at DESC);

CREATE TABLE IF NOT EXISTS folder_snapshots (
    snapshot_id TEXT NOT NULL,
    folder_path TEXT NOT NULL,
    size_bytes  INTEGER NOT NULL DEFAULT 0,
    file_count  INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (snapshot_id, folder_path),
    FOREIGN KEY (snapshot_id) REFERENCES storage_snapshots(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS autopilot_rules (
    id                TEXT PRIMARY KEY NOT NULL,
    kind              TEXT NOT NULL,
    name_vi           TEXT NOT NULL,
    name_en           TEXT NOT NULL,
    description_vi    TEXT NOT NULL,
    description_en    TEXT NOT NULL,
    enabled           INTEGER NOT NULL DEFAULT 1,
    threshold_bytes   INTEGER NOT NULL DEFAULT 0,
    min_age_days      INTEGER NOT NULL DEFAULT 0,
    target_root       TEXT NOT NULL DEFAULT '',
    last_triggered_at TEXT,
    updated_at        TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS plan_sessions (
    id              TEXT PRIMARY KEY NOT NULL,
    goal_label      TEXT NOT NULL,
    requested_bytes INTEGER NOT NULL DEFAULT 0,
    planned_bytes   INTEGER NOT NULL DEFAULT 0,
    reclaimed_bytes INTEGER NOT NULL DEFAULT 0,
    status          TEXT NOT NULL,
    steps_json      TEXT NOT NULL,
    created_at      TEXT NOT NULL,
    completed_at    TEXT
);

CREATE TABLE IF NOT EXISTS startup_audit_log (
    id                TEXT PRIMARY KEY,
    approved_subkey   TEXT NOT NULL,
    entry_name        TEXT NOT NULL,
    old_blob_hex      TEXT,
    new_blob_hex      TEXT NOT NULL,
    changed_at        TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS boost_sessions (
    id                  TEXT PRIMARY KEY NOT NULL,
    mode                TEXT NOT NULL,
    prev_power_guid     TEXT,
    throttled_pids_json TEXT NOT NULL,
    status              TEXT NOT NULL,
    started_at          TEXT NOT NULL,
    restored_at         TEXT
);

CREATE TABLE IF NOT EXISTS registry_undo_snapshots (
    id              TEXT PRIMARY KEY NOT NULL,
    label           TEXT NOT NULL,
    reg_backup_path TEXT NOT NULL,
    affected_count  INTEGER NOT NULL DEFAULT 0,
    created_at      TEXT NOT NULL,
    restored_at     TEXT
);

CREATE TABLE IF NOT EXISTS install_manifests (
    id                      TEXT PRIMARY KEY NOT NULL,
    app_name                TEXT NOT NULL,
    installer_path          TEXT NOT NULL,
    created_dirs_json       TEXT NOT NULL,
    created_shortcuts_json  TEXT NOT NULL,
    created_reg_keys_json   TEXT NOT NULL,
    installed_at            TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS safe_vault_config (
    id                  TEXT PRIMARY KEY NOT NULL,
    pw_salt_b64         TEXT NOT NULL,
    pw_nonce_b64        TEXT NOT NULL,
    pw_wrapped_mvk_b64  TEXT NOT NULL,
    rk_salt_b64         TEXT NOT NULL,
    rk_nonce_b64        TEXT NOT NULL,
    rk_wrapped_mvk_b64  TEXT NOT NULL,
    created_at          TEXT NOT NULL,
    updated_at          TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS safe_vault_entries (
    id               TEXT PRIMARY KEY NOT NULL,
    mode             TEXT NOT NULL,
    original_path    TEXT NOT NULL,
    vault_path       TEXT NOT NULL,
    size_bytes       INTEGER NOT NULL,
    blake3_original  TEXT,
    status           TEXT NOT NULL,
    locked_at        TEXT NOT NULL
);
"#;

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    /// Opens (or creates) the SQLite database with WAL + `synchronous = FULL` for power-loss safety.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| DriveShiftError::io(parent, e))?;
            }
        }
        let conn = Connection::open(path)?;
        Self::configure_and_migrate(conn)
    }

    /// Opens an in-memory SQLite database (ideal for fast unit tests).
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        Self::configure_and_migrate(conn)
    }

    fn configure_and_migrate(conn: Connection) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = FULL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )?;
        conn.execute_batch(SCHEMA_SQL)?;
        // Idempotent migration for existing state.db files created prior to target_created tracking
        let _ = conn.execute(
            "ALTER TABLE transfer_jobs ADD COLUMN target_created INTEGER NOT NULL DEFAULT 0",
            [],
        );
        // Idempotent migration for v3.0 USB Volume Serial GUID auto-relink tracking
        let _ = conn.execute(
            "ALTER TABLE relocated_items ADD COLUMN target_volume_serial INTEGER NOT NULL DEFAULT 0",
            [],
        );
        // Idempotent migration for v4.0 DPAPI Keyed-MAC row integrity protection
        let _ = conn.execute(
            "ALTER TABLE relocated_items ADD COLUMN integrity_mac TEXT",
            [],
        );
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn create_job(&self, req: &JobRequest) -> Result<TransferJob> {
        let now = Utc::now();
        let job = TransferJob {
            id: uuid::Uuid::new_v4().to_string(),
            source_path: req.source_path.clone(),
            target_path: req.target_path.clone(),
            mode: req.mode,
            verify_level: req.verify_level,
            keep_safety_backup: req.keep_safety_backup,
            status: JobStatus::Queued,
            total_files: 0,
            total_bytes: 0,
            copied_files: 0,
            copied_bytes: 0,
            verified_files: 0,
            verified_bytes: 0,
            target_created_by_job: false,
            backup_temp_path: None,
            known_folder_guid: req.known_folder_guid.clone(),
            error_code: None,
            error_message: None,
            created_at: now,
            updated_at: now,
        };

        let conn = self.lock();
        conn.execute(
            "INSERT INTO transfer_jobs (
                id, source_path, target_path, mode, verify_level, keep_safety_backup,
                status, total_files, total_bytes, copied_files, copied_bytes,
                verified_files, verified_bytes, target_created, backup_temp_path, known_folder_guid,
                error_code, error_message, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, 0, 0, 0, 0, 0, 0, NULL, ?8, NULL, NULL, ?9, ?10)",
            params![
                job.id,
                job.source_path,
                job.target_path,
                job.mode.as_str(),
                job.verify_level.as_str(),
                job.keep_safety_backup as i64,
                job.status.as_str(),
                job.known_folder_guid,
                job.created_at.to_rfc3339(),
                job.updated_at.to_rfc3339(),
            ],
        )?;
        Ok(job)
    }

    pub fn get_job(&self, job_id: &str) -> Result<TransferJob> {
        let conn = self.lock();
        conn.query_row(
            "SELECT id, source_path, target_path, mode, verify_level, keep_safety_backup,
                    status, total_files, total_bytes, copied_files, copied_bytes,
                    verified_files, verified_bytes, target_created, backup_temp_path, known_folder_guid,
                    error_code, error_message, created_at, updated_at
             FROM transfer_jobs WHERE id = ?1",
            params![job_id],
            row_to_job,
        )
        .optional()?
        .ok_or_else(|| DriveShiftError::NotFound(format!("Job {job_id}")))
    }

    pub fn list_jobs(&self) -> Result<Vec<TransferJob>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, source_path, target_path, mode, verify_level, keep_safety_backup,
                    status, total_files, total_bytes, copied_files, copied_bytes,
                    verified_files, verified_bytes, target_created, backup_temp_path, known_folder_guid,
                    error_code, error_message, created_at, updated_at
             FROM transfer_jobs ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map([], row_to_job)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn list_queued_jobs(&self) -> Result<Vec<TransferJob>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, source_path, target_path, mode, verify_level, keep_safety_backup,
                    status, total_files, total_bytes, copied_files, copied_bytes,
                    verified_files, verified_bytes, target_created, backup_temp_path, known_folder_guid,
                    error_code, error_message, created_at, updated_at
             FROM transfer_jobs WHERE status = 'QUEUED' ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map([], row_to_job)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn list_interrupted_jobs(&self) -> Result<Vec<TransferJob>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, source_path, target_path, mode, verify_level, keep_safety_backup,
                    status, total_files, total_bytes, copied_files, copied_bytes,
                    verified_files, verified_bytes, target_created, backup_temp_path, known_folder_guid,
                    error_code, error_message, created_at, updated_at
             FROM transfer_jobs
             WHERE status IN ('PREFLIGHT', 'COPYING', 'PAUSED', 'VERIFYING', 'SWAPPING', 'ROLLING_BACK', 'CLEANING')
             ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], row_to_job)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn delete_queued_job(&self, job_id: &str) -> Result<bool> {
        let conn = self.lock();
        let affected = conn.execute(
            "DELETE FROM transfer_jobs WHERE id = ?1 AND status IN ('QUEUED', 'BLOCKED')",
            params![job_id],
        )?;
        Ok(affected > 0)
    }

    pub fn update_job_status(
        &self,
        job_id: &str,
        status: JobStatus,
        error_code: Option<&str>,
        error_message: Option<&str>,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock();
        conn.execute(
            "UPDATE transfer_jobs
             SET status = ?1, error_code = ?2, error_message = ?3, updated_at = ?4
             WHERE id = ?5",
            params![status.as_str(), error_code, error_message, now, job_id],
        )?;
        Ok(())
    }

    pub fn set_job_totals(&self, job_id: &str, total_files: u64, total_bytes: u64) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock();
        conn.execute(
            "UPDATE transfer_jobs SET total_files = ?1, total_bytes = ?2, updated_at = ?3 WHERE id = ?4",
            params![total_files as i64, total_bytes as i64, now, job_id],
        )?;
        Ok(())
    }

    pub fn update_job_progress(
        &self,
        job_id: &str,
        copied_files: u64,
        copied_bytes: u64,
        verified_files: u64,
        verified_bytes: u64,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock();
        conn.execute(
            "UPDATE transfer_jobs
             SET copied_files = ?1, copied_bytes = ?2, verified_files = ?3, verified_bytes = ?4, updated_at = ?5
             WHERE id = ?6",
            params![
                copied_files as i64,
                copied_bytes as i64,
                verified_files as i64,
                verified_bytes as i64,
                now,
                job_id
            ],
        )?;
        Ok(())
    }

    pub fn set_target_created_by_job(&self, job_id: &str, created: bool) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock();
        conn.execute(
            "UPDATE transfer_jobs SET target_created = ?1, updated_at = ?2 WHERE id = ?3",
            params![created as i64, now, job_id],
        )?;
        Ok(())
    }

    pub fn set_backup_temp_path(&self, job_id: &str, backup_path: Option<&str>) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock();
        conn.execute(
            "UPDATE transfer_jobs SET backup_temp_path = ?1, updated_at = ?2 WHERE id = ?3",
            params![backup_path, now, job_id],
        )?;
        Ok(())
    }

    pub fn upsert_job_files_batch(&self, files: &[JobFileRecord]) -> Result<()> {
        if files.is_empty() {
            return Ok(());
        }
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO job_files (
                    job_id, relative_path, entry_kind, size_bytes, mtime_secs,
                    file_attributes, source_blake3, target_blake3, reparse_target, status
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 ON CONFLICT(job_id, relative_path) DO UPDATE SET
                    entry_kind = excluded.entry_kind,
                    size_bytes = excluded.size_bytes,
                    mtime_secs = excluded.mtime_secs,
                    file_attributes = excluded.file_attributes,
                    source_blake3 = COALESCE(excluded.source_blake3, job_files.source_blake3),
                    target_blake3 = COALESCE(excluded.target_blake3, job_files.target_blake3),
                    reparse_target = excluded.reparse_target,
                    status = excluded.status",
            )?;
            for f in files {
                stmt.execute(params![
                    f.job_id,
                    f.relative_path,
                    f.entry_kind.as_str(),
                    f.size_bytes as i64,
                    f.mtime_nanos,
                    f.file_attributes as i64,
                    f.source_blake3,
                    f.target_blake3,
                    f.reparse_target,
                    f.status.as_str(),
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn update_job_file_status(
        &self,
        job_id: &str,
        relative_path: &str,
        status: JobFileStatus,
        source_blake3: Option<&str>,
        target_blake3: Option<&str>,
    ) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "UPDATE job_files
             SET status = ?1,
                 source_blake3 = COALESCE(?2, source_blake3),
                 target_blake3 = COALESCE(?3, target_blake3)
             WHERE job_id = ?4 AND relative_path = ?5",
            params![
                status.as_str(),
                source_blake3,
                target_blake3,
                job_id,
                relative_path
            ],
        )?;
        Ok(())
    }

    /// Commits a batch of file status updates in a SINGLE SQLite WAL transaction (`synchronous = FULL`),
    /// reducing 100,000+ per-file fsyncs down to ~400 batched commits on massive 50k+ file trees.
    pub fn update_job_files_status_batch(
        &self,
        job_id: &str,
        updates: &[(String, JobFileStatus, Option<String>, Option<String>)],
    ) -> Result<()> {
        if updates.is_empty() {
            return Ok(());
        }
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached(
                "UPDATE job_files
                 SET status = ?1,
                     source_blake3 = COALESCE(?2, source_blake3),
                     target_blake3 = COALESCE(?3, target_blake3)
                 WHERE job_id = ?4 AND relative_path = ?5",
            )?;
            for (rel, status, src_h, dst_h) in updates {
                stmt.execute(params![
                    status.as_str(),
                    src_h.as_deref(),
                    dst_h.as_deref(),
                    job_id,
                    rel
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn get_job_files(&self, job_id: &str) -> Result<Vec<JobFileRecord>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT job_id, relative_path, entry_kind, size_bytes, mtime_secs,
                    file_attributes, source_blake3, target_blake3, reparse_target, status
             FROM job_files WHERE job_id = ?1 ORDER BY relative_path ASC",
        )?;
        let rows = stmt.query_map(params![job_id], row_to_job_file)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn delete_job_file(&self, job_id: &str, relative_path: &str) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "DELETE FROM job_files WHERE job_id = ?1 AND relative_path = ?2",
            params![job_id, relative_path],
        )?;
        Ok(())
    }

    pub fn record_event(
        &self,
        job_id: &str,
        level: &str,
        stage: &str,
        message: &str,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock();
        conn.execute(
            "INSERT INTO job_events (job_id, level, stage, message, timestamp)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![job_id, level, stage, message, now],
        )?;
        Ok(())
    }

    pub fn list_job_events(&self, job_id: &str) -> Result<Vec<JobEvent>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, job_id, level, stage, message, timestamp
             FROM job_events WHERE job_id = ?1 ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![job_id], |row| {
            let ts_str: String = row.get(5)?;
            let timestamp = parse_rfc3339(&ts_str);
            Ok(JobEvent {
                id: row.get(0)?,
                job_id: row.get(1)?,
                level: row.get(2)?,
                stage: row.get(3)?,
                message: row.get(4)?,
                timestamp,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn insert_relocated_item(&self, item: &RelocatedItem) -> Result<()> {
        let vol_serial = crate::win_api::drives::get_drive_info_for_path(Path::new(
            &item.current_target_path,
        ))
        .map(|d| d.volume_serial)
        .unwrap_or(0);
        let mac = crate::security::DpapiIntegrityKey::default_for_current_user()
            .ok()
            .map(|k| k.sign_mac(RELOCATED_ROW_MAC_DOMAIN, &relocated_item_mac_payload(item)));
        let conn = self.lock();
        conn.execute(
            "INSERT INTO relocated_items (
                id, job_id, original_path, current_target_path, link_type,
                known_folder_guid, size_bytes, health_status, moved_at, target_volume_serial,
                integrity_mac
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                item.id,
                item.job_id,
                item.original_path,
                item.current_target_path,
                item.link_type.as_str(),
                item.known_folder_guid,
                item.size_bytes as i64,
                item.health_status.as_str(),
                item.moved_at.to_rfc3339(),
                vol_serial as i64,
                mac,
            ],
        )?;
        Ok(())
    }

    pub fn list_relocated_items(&self) -> Result<Vec<RelocatedItem>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, job_id, original_path, current_target_path, link_type,
                    known_folder_guid, size_bytes, health_status, moved_at
             FROM relocated_items ORDER BY moved_at DESC",
        )?;
        let rows = stmt.query_map([], row_to_relocated)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_relocated_item(&self, id: &str) -> Result<RelocatedItem> {
        let conn = self.lock();
        conn.query_row(
            "SELECT id, job_id, original_path, current_target_path, link_type,
                    known_folder_guid, size_bytes, health_status, moved_at
             FROM relocated_items WHERE id = ?1",
            params![id],
            row_to_relocated,
        )
        .optional()?
        .ok_or_else(|| DriveShiftError::NotFound(format!("RelocatedItem {id}")))
    }

    pub fn update_relocated_health(&self, id: &str, health: HealthStatus) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "UPDATE relocated_items SET health_status = ?1 WHERE id = ?2",
            params![health.as_str(), id],
        )?;
        Ok(())
    }

    pub fn update_relocated_target(&self, id: &str, new_target_path: &str) -> Result<()> {
        let vol_serial = crate::win_api::drives::get_drive_info_for_path(Path::new(new_target_path))
            .map(|d| d.volume_serial)
            .unwrap_or(0);
        {
            let conn = self.lock();
            conn.execute(
                "UPDATE relocated_items SET current_target_path = ?1, target_volume_serial = ?2 WHERE id = ?3",
                params![new_target_path, vol_serial as i64, id],
            )?;
        }
        if let Ok(key) = crate::security::DpapiIntegrityKey::default_for_current_user() {
            let _ = self.sign_relocated_item_with_key(id, &key);
        }
        Ok(())
    }

    /// Re-signs a `relocated_items` row using an explicit `DpapiIntegrityKey`.
    pub fn sign_relocated_item_with_key(
        &self,
        id: &str,
        key: &crate::security::DpapiIntegrityKey,
    ) -> Result<()> {
        let item = self.get_relocated_item(id)?;
        let mac = key.sign_mac(RELOCATED_ROW_MAC_DOMAIN, &relocated_item_mac_payload(&item));
        let conn = self.lock();
        conn.execute(
            "UPDATE relocated_items SET integrity_mac = ?1 WHERE id = ?2",
            params![mac, id],
        )?;
        Ok(())
    }

    /// Verifies DPAPI Keyed-MAC signatures on every signed `relocated_items` row in SQLite.
    /// Returns the list of tampered item IDs whose paths/link metadata were modified externally.
    pub fn verify_relocated_items_integrity_with_key(
        &self,
        key: &crate::security::DpapiIntegrityKey,
    ) -> Result<Vec<String>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, job_id, original_path, current_target_path, link_type,
                    known_folder_guid, size_bytes, health_status, moved_at, integrity_mac
             FROM relocated_items",
        )?;
        let rows = stmt.query_map([], |row| {
            let item = row_to_relocated(row)?;
            let mac: Option<String> = row.get(9)?;
            Ok((item, mac))
        })?;
        let mut tampered_ids = Vec::new();
        for r in rows {
            let (item, mac_opt) = r?;
            if let Some(mac) = mac_opt {
                if !key.verify_mac(
                    RELOCATED_ROW_MAC_DOMAIN,
                    &relocated_item_mac_payload(&item),
                    &mac,
                ) {
                    tampered_ids.push(item.id);
                }
            }
        }
        Ok(tampered_ids)
    }

    pub fn get_relocated_volume_serial(&self, id: &str) -> Result<u32> {
        let conn = self.lock();
        let val: Option<i64> = conn
            .query_row(
                "SELECT target_volume_serial FROM relocated_items WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .optional()?;
        Ok(val.unwrap_or(0).max(0) as u32)
    }

    pub fn set_relocated_volume_serial(&self, id: &str, serial: u32) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "UPDATE relocated_items SET target_volume_serial = ?1 WHERE id = ?2",
            params![serial as i64, id],
        )?;
        Ok(())
    }

    pub fn delete_relocated_item(&self, id: &str) -> Result<()> {
        let conn = self.lock();
        conn.execute("DELETE FROM relocated_items WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock();
        conn.execute(
            "INSERT INTO app_settings (key, value, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![key, value, now],
        )?;
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let conn = self.lock();
        let val = conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = ?1",
                params![key],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        Ok(val)
    }

    pub fn get_pragma_string(&self, pragma: &str) -> Result<String> {
        let conn = self.lock();
        let sql = format!("PRAGMA {pragma};");
        let val: rusqlite::types::Value = conn.query_row(&sql, [], |row| row.get(0))?;
        Ok(match val {
            rusqlite::types::Value::Integer(i) => i.to_string(),
            rusqlite::types::Value::Text(s) => s,
            other => format!("{other:?}"),
        })
    }

    pub fn insert_storage_snapshot(
        &self,
        drive_root: &str,
        scan_root: &str,
        total_bytes: u64,
        free_bytes: u64,
        used_bytes: u64,
        folders: &[crate::growth::FolderSnapshotEntry],
    ) -> Result<crate::growth::StorageSnapshotSummary> {
        let id = uuid::Uuid::new_v4().to_string();
        let taken_at = Utc::now();
        let norm_root = crate::win_api::extended_path::normalize_for_compare(Path::new(scan_root));
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO storage_snapshots (id, taken_at, drive_root, scan_root, total_bytes, free_bytes, used_bytes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                id,
                taken_at.to_rfc3339(),
                drive_root,
                norm_root,
                total_bytes as i64,
                free_bytes as i64,
                used_bytes as i64,
            ],
        )?;
        {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO folder_snapshots (snapshot_id, folder_path, size_bytes, file_count)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for f in folders {
                stmt.execute(params![
                    id,
                    f.folder_path,
                    f.size_bytes as i64,
                    f.file_count as i64,
                ])?;
            }
        }
        tx.commit()?;

        Ok(crate::growth::StorageSnapshotSummary {
            id,
            taken_at,
            drive_root: drive_root.to_string(),
            scan_root: scan_root.to_string(),
            total_bytes,
            free_bytes,
            used_bytes,
            folder_count: folders.len() as u64,
        })
    }

    pub fn list_storage_snapshots(
        &self,
        scan_root: &str,
        limit: usize,
    ) -> Result<Vec<crate::growth::StorageSnapshotSummary>> {
        let norm_root = crate::win_api::extended_path::normalize_for_compare(Path::new(scan_root));
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT s.id, s.taken_at, s.drive_root, s.scan_root, s.total_bytes, s.free_bytes, s.used_bytes,
                    (SELECT COUNT(*) FROM folder_snapshots f WHERE f.snapshot_id = s.id)
             FROM storage_snapshots s
             WHERE s.scan_root = ?1
             ORDER BY s.taken_at DESC
             LIMIT ?2",
        )?;
        let rows = stmt
            .query_map(params![norm_root, limit as i64], |row| {
                Ok(crate::growth::StorageSnapshotSummary {
                    id: row.get(0)?,
                    taken_at: parse_rfc3339(&row.get::<_, String>(1)?),
                    drive_root: row.get(2)?,
                    scan_root: row.get(3)?,
                    total_bytes: row.get::<_, i64>(4)?.max(0) as u64,
                    free_bytes: row.get::<_, i64>(5)?.max(0) as u64,
                    used_bytes: row.get::<_, i64>(6)?.max(0) as u64,
                    folder_count: row.get::<_, i64>(7)?.max(0) as u64,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn list_folder_snapshots(
        &self,
        snapshot_id: &str,
    ) -> Result<Vec<crate::growth::FolderSnapshotEntry>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT folder_path, size_bytes, file_count
             FROM folder_snapshots
             WHERE snapshot_id = ?1
             ORDER BY size_bytes DESC",
        )?;
        let rows = stmt
            .query_map(params![snapshot_id], |row| {
                Ok(crate::growth::FolderSnapshotEntry {
                    folder_path: row.get(0)?,
                    size_bytes: row.get::<_, i64>(1)?.max(0) as u64,
                    file_count: row.get::<_, i64>(2)?.max(0) as u64,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    // ---- v3.0 Autopilot Rules & Plan Session Persistence ----

    pub fn list_autopilot_rules(&self) -> Result<Vec<crate::autopilot::AutopilotRule>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, kind, name_vi, name_en, description_vi, description_en,
                    enabled, threshold_bytes, min_age_days, target_root,
                    last_triggered_at, updated_at
             FROM autopilot_rules
             ORDER BY id ASC",
        )?;
        let rows = stmt
            .query_map([], |row| {
                let kind_s: String = row.get(1)?;
                let enabled_i: i64 = row.get(6)?;
                let last_trig: Option<String> = row.get(10)?;
                let updated: String = row.get(11)?;
                Ok(crate::autopilot::AutopilotRule {
                    id: row.get(0)?,
                    kind: crate::autopilot::AutopilotRuleKind::from_str(&kind_s)
                        .unwrap_or(crate::autopilot::AutopilotRuleKind::LowDriveSpace),
                    name_vi: row.get(2)?,
                    name_en: row.get(3)?,
                    description_vi: row.get(4)?,
                    description_en: row.get(5)?,
                    enabled: enabled_i != 0,
                    threshold_bytes: row.get::<_, i64>(7)?.max(0) as u64,
                    min_age_days: row.get::<_, i64>(8)?.max(0) as u32,
                    target_root: row.get(9)?,
                    last_triggered_at: last_trig.map(|s| parse_rfc3339(&s)),
                    updated_at: parse_rfc3339(&updated),
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn upsert_autopilot_rule(&self, rule: &crate::autopilot::AutopilotRule) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock();
        conn.execute(
            "INSERT INTO autopilot_rules (
                id, kind, name_vi, name_en, description_vi, description_en,
                enabled, threshold_bytes, min_age_days, target_root,
                last_triggered_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT(id) DO UPDATE SET
                enabled = excluded.enabled,
                threshold_bytes = excluded.threshold_bytes,
                min_age_days = excluded.min_age_days,
                target_root = excluded.target_root,
                updated_at = excluded.updated_at",
            params![
                rule.id,
                rule.kind.as_str(),
                rule.name_vi,
                rule.name_en,
                rule.description_vi,
                rule.description_en,
                if rule.enabled { 1i64 } else { 0i64 },
                rule.threshold_bytes as i64,
                rule.min_age_days as i64,
                rule.target_root,
                rule.last_triggered_at.map(|t| t.to_rfc3339()),
                now,
            ],
        )?;
        Ok(())
    }

    pub fn update_autopilot_rule_params(
        &self,
        id: &str,
        enabled: bool,
        threshold_bytes: u64,
        min_age_days: u32,
        target_root: &str,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock();
        conn.execute(
            "UPDATE autopilot_rules
             SET enabled = ?1, threshold_bytes = ?2, min_age_days = ?3, target_root = ?4, updated_at = ?5
             WHERE id = ?6",
            params![
                if enabled { 1i64 } else { 0i64 },
                threshold_bytes as i64,
                min_age_days as i64,
                target_root,
                now,
                id
            ],
        )?;
        Ok(())
    }

    pub fn mark_autopilot_rule_triggered(&self, id: &str) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock();
        conn.execute(
            "UPDATE autopilot_rules SET last_triggered_at = ?1 WHERE id = ?2",
            params![now, id],
        )?;
        Ok(())
    }

    pub fn insert_plan_session(&self, session: &crate::solver::PlanSessionRecord) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO plan_sessions (
                id, goal_label, requested_bytes, planned_bytes, reclaimed_bytes,
                status, steps_json, created_at, completed_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                session.id,
                session.goal_label,
                session.requested_bytes as i64,
                session.planned_bytes as i64,
                session.reclaimed_bytes as i64,
                session.status,
                session.steps_json,
                session.created_at.to_rfc3339(),
                session.completed_at.map(|t| t.to_rfc3339()),
            ],
        )?;
        Ok(())
    }

    pub fn complete_plan_session(
        &self,
        id: &str,
        status: &str,
        reclaimed_bytes: u64,
        steps_json: &str,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock();
        conn.execute(
            "UPDATE plan_sessions
             SET status = ?1, reclaimed_bytes = ?2, steps_json = ?3, completed_at = ?4
             WHERE id = ?5",
            params![status, reclaimed_bytes as i64, steps_json, now, id],
        )?;
        Ok(())
    }

    pub fn get_plan_session(&self, id: &str) -> Result<Option<crate::solver::PlanSessionRecord>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, goal_label, requested_bytes, planned_bytes, reclaimed_bytes,
                    status, steps_json, created_at, completed_at
             FROM plan_sessions
             WHERE id = ?1",
        )?;
        let row = stmt
            .query_row(params![id], |row| {
                let created_s: String = row.get(7)?;
                let completed_s: Option<String> = row.get(8)?;
                Ok(crate::solver::PlanSessionRecord {
                    id: row.get(0)?,
                    goal_label: row.get(1)?,
                    requested_bytes: row.get::<_, i64>(2)?.max(0) as u64,
                    planned_bytes: row.get::<_, i64>(3)?.max(0) as u64,
                    reclaimed_bytes: row.get::<_, i64>(4)?.max(0) as u64,
                    status: row.get(5)?,
                    steps_json: row.get(6)?,
                    created_at: parse_rfc3339(&created_s),
                    completed_at: completed_s.map(|s| parse_rfc3339(&s)),
                })
            })
            .optional()?;
        Ok(row)
    }

    pub fn update_plan_session_status(&self, id: &str, status: &str) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock();
        conn.execute(
            "UPDATE plan_sessions SET status = ?1, completed_at = ?2 WHERE id = ?3",
            params![status, now, id],
        )?;
        Ok(())
    }

    pub fn list_plan_sessions(&self, limit: usize) -> Result<Vec<crate::solver::PlanSessionRecord>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, goal_label, requested_bytes, planned_bytes, reclaimed_bytes,
                    status, steps_json, created_at, completed_at
             FROM plan_sessions
             ORDER BY created_at DESC
             LIMIT ?1",
        )?;
        let rows = stmt
            .query_map(params![limit as i64], |row| {
                let created_s: String = row.get(7)?;
                let completed_s: Option<String> = row.get(8)?;
                Ok(crate::solver::PlanSessionRecord {
                    id: row.get(0)?,
                    goal_label: row.get(1)?,
                    requested_bytes: row.get::<_, i64>(2)?.max(0) as u64,
                    planned_bytes: row.get::<_, i64>(3)?.max(0) as u64,
                    reclaimed_bytes: row.get::<_, i64>(4)?.max(0) as u64,
                    status: row.get(5)?,
                    steps_json: row.get(6)?,
                    created_at: parse_rfc3339(&created_s),
                    completed_at: completed_s.map(|s| parse_rfc3339(&s)),
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    // -------------------------------------------------------------------------
    // Phase 5.1: Startup Optimizer Audit Log (1-click Undo to pre-change state)
    // -------------------------------------------------------------------------

    pub fn insert_startup_audit(
        &self,
        id: &str,
        approved_subkey: &str,
        entry_name: &str,
        old_blob_hex: Option<&str>,
        new_blob_hex: &str,
        changed_at: &str,
    ) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO startup_audit_log
                (id, approved_subkey, entry_name, old_blob_hex, new_blob_hex, changed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, approved_subkey, entry_name, old_blob_hex, new_blob_hex, changed_at],
        )?;
        Ok(())
    }

    pub fn count_startup_audits(&self) -> Result<usize> {
        let conn = self.lock();
        let count: i64 =
            conn.query_row("SELECT COUNT(*) FROM startup_audit_log", [], |r| r.get(0))?;
        Ok(count.max(0) as usize)
    }

    /// Returns the earliest recorded pre-change `(approved_subkey, entry_name, old_blob_hex)`
    /// per `(approved_subkey, entry_name)` so 1-click Restore returns to the exact initial OS state.
    pub fn list_earliest_startup_audits(&self) -> Result<Vec<(String, String, Option<String>)>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT s.approved_subkey, s.entry_name, s.old_blob_hex
             FROM startup_audit_log s
             INNER JOIN (
                 SELECT approved_subkey, entry_name, MIN(changed_at) AS first_ts
                 FROM startup_audit_log
                 GROUP BY approved_subkey, entry_name
             ) first_rows
             ON s.approved_subkey = first_rows.approved_subkey
                AND s.entry_name = first_rows.entry_name
                AND s.changed_at = first_rows.first_ts
             GROUP BY s.approved_subkey, s.entry_name",
        )?;
        let rows = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn clear_startup_audits(&self) -> Result<()> {
        let conn = self.lock();
        conn.execute("DELETE FROM startup_audit_log", [])?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Phase 5.2: EcoQoS Boost Sessions & Surgical Registry Undo Snapshots
    // -------------------------------------------------------------------------

    pub fn insert_boost_session(
        &self,
        id: &str,
        mode: &str,
        prev_power_guid: Option<&str>,
        throttled_pids_json: &str,
        started_at: &str,
    ) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO boost_sessions
                (id, mode, prev_power_guid, throttled_pids_json, status, started_at, restored_at)
             VALUES (?1, ?2, ?3, ?4, 'ACTIVE', ?5, NULL)",
            params![id, mode, prev_power_guid, throttled_pids_json, started_at],
        )?;
        Ok(())
    }

    pub fn list_active_boost_sessions(&self) -> Result<Vec<ActiveBoostSessionRow>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, mode, prev_power_guid, throttled_pids_json, started_at
             FROM boost_sessions
             WHERE status = 'ACTIVE'
             ORDER BY started_at DESC",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn get_boost_session(&self, id: &str) -> Result<Option<BoostSessionDbRow>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, mode, prev_power_guid, throttled_pids_json, status, started_at
             FROM boost_sessions
             WHERE id = ?1",
        )?;
        let row = stmt
            .query_row(params![id], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            })
            .optional()?;
        Ok(row)
    }

    pub fn mark_boost_session_restored(&self, id: &str, restored_at: &str) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "UPDATE boost_sessions SET status = 'RESTORED', restored_at = ?1 WHERE id = ?2",
            params![restored_at, id],
        )?;
        Ok(())
    }

    pub fn insert_registry_undo_snapshot(
        &self,
        id: &str,
        label: &str,
        reg_backup_path: &str,
        affected_count: usize,
        created_at: &str,
    ) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO registry_undo_snapshots
                (id, label, reg_backup_path, affected_count, created_at, restored_at)
             VALUES (?1, ?2, ?3, ?4, ?5, NULL)",
            params![id, label, reg_backup_path, affected_count as i64, created_at],
        )?;
        Ok(())
    }

    pub fn list_registry_undo_snapshots(&self, limit: usize) -> Result<Vec<RegistrySnapshotDbRow>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, label, reg_backup_path, affected_count, created_at, restored_at
             FROM registry_undo_snapshots
             ORDER BY created_at DESC
             LIMIT ?1",
        )?;
        let rows = stmt
            .query_map(params![limit as i64], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get::<_, i64>(3)?.max(0) as usize,
                    row.get(4)?,
                    row.get(5)?,
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn get_registry_undo_snapshot(&self, id: &str) -> Result<Option<RegistrySnapshotDbRow>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, label, reg_backup_path, affected_count, created_at, restored_at
             FROM registry_undo_snapshots
             WHERE id = ?1",
        )?;
        let row = stmt
            .query_row(params![id], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get::<_, i64>(3)?.max(0) as usize,
                    row.get(4)?,
                    row.get(5)?,
                ))
            })
            .optional()?;
        Ok(row)
    }

    pub fn mark_registry_undo_snapshot_restored(&self, id: &str, restored_at: &str) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "UPDATE registry_undo_snapshots SET restored_at = ?1 WHERE id = ?2",
            params![restored_at, id],
        )?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Phase 5.3: Install Monitor Manifests (Pre/Post Snapshot Diff)
    // -------------------------------------------------------------------------

    pub fn insert_install_manifest(&self, rec: &NewInstallManifest<'_>) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO install_manifests
                (id, app_name, installer_path, created_dirs_json, created_shortcuts_json, created_reg_keys_json, installed_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                rec.id,
                rec.app_name,
                rec.installer_path,
                rec.created_dirs_json,
                rec.created_shortcuts_json,
                rec.created_reg_keys_json,
                rec.installed_at
            ],
        )?;
        Ok(())
    }

    pub fn list_install_manifests(&self) -> Result<Vec<InstallManifestDbRow>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, app_name, installer_path, created_dirs_json,
                    created_shortcuts_json, created_reg_keys_json, installed_at
             FROM install_manifests
             ORDER BY installed_at DESC",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn delete_install_manifest(&self, id: &str) -> Result<()> {
        let conn = self.lock();
        conn.execute("DELETE FROM install_manifests WHERE id = ?1", params![id])?;
        Ok(())
    }

    // -------------------------------------------------------------------------
    // Phase 5.4: Safe Vault (Master Key Wrapping & Locked/Encrypted Entries)
    // -------------------------------------------------------------------------

    pub fn get_safe_vault_config(&self) -> Result<Option<SafeVaultConfigRow>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, pw_salt_b64, pw_nonce_b64, pw_wrapped_mvk_b64,
                    rk_salt_b64, rk_nonce_b64, rk_wrapped_mvk_b64, created_at, updated_at
             FROM safe_vault_config
             WHERE id = 'primary'
             LIMIT 1",
        )?;
        let row = stmt
            .query_row([], |r| {
                Ok(SafeVaultConfigRow {
                    id: r.get(0)?,
                    pw_salt_b64: r.get(1)?,
                    pw_nonce_b64: r.get(2)?,
                    pw_wrapped_mvk_b64: r.get(3)?,
                    rk_salt_b64: r.get(4)?,
                    rk_nonce_b64: r.get(5)?,
                    rk_wrapped_mvk_b64: r.get(6)?,
                    created_at: r.get(7)?,
                    updated_at: r.get(8)?,
                })
            })
            .optional()?;
        Ok(row)
    }

    pub fn upsert_safe_vault_config(&self, cfg: &SafeVaultConfigRow) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO safe_vault_config
                (id, pw_salt_b64, pw_nonce_b64, pw_wrapped_mvk_b64,
                 rk_salt_b64, rk_nonce_b64, rk_wrapped_mvk_b64, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
                pw_salt_b64 = excluded.pw_salt_b64,
                pw_nonce_b64 = excluded.pw_nonce_b64,
                pw_wrapped_mvk_b64 = excluded.pw_wrapped_mvk_b64,
                rk_salt_b64 = excluded.rk_salt_b64,
                rk_nonce_b64 = excluded.rk_nonce_b64,
                rk_wrapped_mvk_b64 = excluded.rk_wrapped_mvk_b64,
                updated_at = excluded.updated_at",
            params![
                cfg.id,
                cfg.pw_salt_b64,
                cfg.pw_nonce_b64,
                cfg.pw_wrapped_mvk_b64,
                cfg.rk_salt_b64,
                cfg.rk_nonce_b64,
                cfg.rk_wrapped_mvk_b64,
                cfg.created_at,
                cfg.updated_at
            ],
        )?;
        Ok(())
    }

    pub fn insert_safe_vault_entry(&self, rec: &NewSafeVaultEntry<'_>) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO safe_vault_entries
                (id, mode, original_path, vault_path, size_bytes, blake3_original, status, locked_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                rec.id,
                rec.mode,
                rec.original_path,
                rec.vault_path,
                rec.size_bytes as i64,
                rec.blake3_original,
                rec.status,
                rec.locked_at
            ],
        )?;
        Ok(())
    }

    pub fn list_safe_vault_entries(&self) -> Result<Vec<SafeVaultEntryRow>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, mode, original_path, vault_path, size_bytes, blake3_original, status, locked_at
             FROM safe_vault_entries
             ORDER BY locked_at DESC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(SafeVaultEntryRow {
                    id: r.get(0)?,
                    mode: r.get(1)?,
                    original_path: r.get(2)?,
                    vault_path: r.get(3)?,
                    size_bytes: r.get::<_, i64>(4)?.max(0) as u64,
                    blake3_original: r.get(5)?,
                    status: r.get(6)?,
                    locked_at: r.get(7)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn get_safe_vault_entry(&self, id: &str) -> Result<Option<SafeVaultEntryRow>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(
            "SELECT id, mode, original_path, vault_path, size_bytes, blake3_original, status, locked_at
             FROM safe_vault_entries
             WHERE id = ?1
             LIMIT 1",
        )?;
        let row = stmt
            .query_row(params![id], |r| {
                Ok(SafeVaultEntryRow {
                    id: r.get(0)?,
                    mode: r.get(1)?,
                    original_path: r.get(2)?,
                    vault_path: r.get(3)?,
                    size_bytes: r.get::<_, i64>(4)?.max(0) as u64,
                    blake3_original: r.get(5)?,
                    status: r.get(6)?,
                    locked_at: r.get(7)?,
                })
            })
            .optional()?;
        Ok(row)
    }

    pub fn update_safe_vault_entry_status(&self, id: &str, status: &str) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "UPDATE safe_vault_entries SET status = ?1 WHERE id = ?2",
            params![status, id],
        )?;
        Ok(())
    }

    pub fn delete_safe_vault_entry(&self, id: &str) -> Result<()> {
        let conn = self.lock();
        conn.execute("DELETE FROM safe_vault_entries WHERE id = ?1", params![id])?;
        Ok(())
    }
}

pub type ActiveBoostSessionRow = (String, String, Option<String>, String, String);
pub type BoostSessionDbRow = (String, String, Option<String>, String, String, String);
pub type RegistrySnapshotDbRow = (String, String, String, usize, String, Option<String>);
pub type InstallManifestDbRow = (String, String, String, String, String, String, String);

#[derive(Debug, Clone)]
pub struct SafeVaultConfigRow {
    pub id: String,
    pub pw_salt_b64: String,
    pub pw_nonce_b64: String,
    pub pw_wrapped_mvk_b64: String,
    pub rk_salt_b64: String,
    pub rk_nonce_b64: String,
    pub rk_wrapped_mvk_b64: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone)]
pub struct SafeVaultEntryRow {
    pub id: String,
    pub mode: String,
    pub original_path: String,
    pub vault_path: String,
    pub size_bytes: u64,
    pub blake3_original: Option<String>,
    pub status: String,
    pub locked_at: String,
}

pub struct NewSafeVaultEntry<'a> {
    pub id: &'a str,
    pub mode: &'a str,
    pub original_path: &'a str,
    pub vault_path: &'a str,
    pub size_bytes: u64,
    pub blake3_original: Option<&'a str>,
    pub status: &'a str,
    pub locked_at: &'a str,
}

pub struct NewInstallManifest<'a> {
    pub id: &'a str,
    pub app_name: &'a str,
    pub installer_path: &'a str,
    pub created_dirs_json: &'a str,
    pub created_shortcuts_json: &'a str,
    pub created_reg_keys_json: &'a str,
    pub installed_at: &'a str,
}

fn parse_rfc3339(s: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(s)
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now())
}

fn row_to_job(row: &rusqlite::Row<'_>) -> rusqlite::Result<TransferJob> {
    let mode_s: String = row.get(3)?;
    let verify_s: String = row.get(4)?;
    let keep_i: i64 = row.get(5)?;
    let status_s: String = row.get(6)?;
    let target_created_i: i64 = row.get(13)?;
    let created_s: String = row.get(18)?;
    let updated_s: String = row.get(19)?;

    Ok(TransferJob {
        id: row.get(0)?,
        source_path: row.get(1)?,
        target_path: row.get(2)?,
        mode: MoveMode::from_str(&mode_s).unwrap_or(MoveMode::Standard),
        verify_level: VerifyLevel::from_str(&verify_s).unwrap_or(VerifyLevel::Blake3),
        keep_safety_backup: keep_i != 0,
        status: JobStatus::from_str(&status_s).unwrap_or(JobStatus::Queued),
        total_files: row.get::<_, i64>(7)?.max(0) as u64,
        total_bytes: row.get::<_, i64>(8)?.max(0) as u64,
        copied_files: row.get::<_, i64>(9)?.max(0) as u64,
        copied_bytes: row.get::<_, i64>(10)?.max(0) as u64,
        verified_files: row.get::<_, i64>(11)?.max(0) as u64,
        verified_bytes: row.get::<_, i64>(12)?.max(0) as u64,
        target_created_by_job: target_created_i != 0,
        backup_temp_path: row.get(14)?,
        known_folder_guid: row.get(15)?,
        error_code: row.get(16)?,
        error_message: row.get(17)?,
        created_at: parse_rfc3339(&created_s),
        updated_at: parse_rfc3339(&updated_s),
    })
}

fn row_to_job_file(row: &rusqlite::Row<'_>) -> rusqlite::Result<JobFileRecord> {
    let kind_s: String = row.get(2)?;
    let status_s: String = row.get(9)?;
    Ok(JobFileRecord {
        job_id: row.get(0)?,
        relative_path: row.get(1)?,
        entry_kind: FileEntryKind::from_str(&kind_s).unwrap_or(FileEntryKind::File),
        size_bytes: row.get::<_, i64>(3)?.max(0) as u64,
        mtime_nanos: row.get(4)?,
        file_attributes: row.get::<_, i64>(5)?.max(0) as u32,
        source_blake3: row.get(6)?,
        target_blake3: row.get(7)?,
        reparse_target: row.get(8)?,
        status: JobFileStatus::from_str(&status_s).unwrap_or(JobFileStatus::Pending),
    })
}

fn row_to_relocated(row: &rusqlite::Row<'_>) -> rusqlite::Result<RelocatedItem> {
    let link_s: String = row.get(4)?;
    let health_s: String = row.get(7)?;
    let moved_s: String = row.get(8)?;
    Ok(RelocatedItem {
        id: row.get(0)?,
        job_id: row.get(1)?,
        original_path: row.get(2)?,
        current_target_path: row.get(3)?,
        link_type: LinkType::from_str(&link_s).unwrap_or(LinkType::Junction),
        known_folder_guid: row.get(5)?,
        size_bytes: row.get::<_, i64>(6)?.max(0) as u64,
        health_status: HealthStatus::from_str(&health_s).unwrap_or(HealthStatus::Broken),
        moved_at: parse_rfc3339(&moved_s),
    })
}

const RELOCATED_ROW_MAC_DOMAIN: &[u8] = b"DriveShift:v4:RelocatedItemRow:v1";

fn relocated_item_mac_payload(item: &RelocatedItem) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(item.id.as_bytes());
    out.push(0);
    out.extend_from_slice(item.job_id.as_bytes());
    out.push(0);
    out.extend_from_slice(item.original_path.as_bytes());
    out.push(0);
    out.extend_from_slice(item.current_target_path.as_bytes());
    out.push(0);
    out.extend_from_slice(item.link_type.as_str().as_bytes());
    out.push(0);
    if let Some(ref g) = item.known_folder_guid {
        out.extend_from_slice(g.as_bytes());
    }
    out
}

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DriveKind {
    Ssd,
    Hdd,
    Removable,
    Network,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveInfo {
    pub letter: String,
    pub root_path: String,
    pub label: String,
    pub file_system: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub drive_kind: DriveKind,
    pub supports_junction: bool,
    pub is_system_drive: bool,
    #[serde(default)]
    pub volume_serial: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum MoveMode {
    Standard,
    Junction,
    KnownFolder,
}

impl MoveMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Standard => "STANDARD",
            Self::Junction => "JUNCTION",
            Self::KnownFolder => "KNOWN_FOLDER",
        }
    }
}

impl FromStr for MoveMode {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "STANDARD" => Ok(Self::Standard),
            "JUNCTION" => Ok(Self::Junction),
            "KNOWN_FOLDER" => Ok(Self::KnownFolder),
            other => Err(format!("Unknown MoveMode: {other}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum VerifyLevel {
    Fast,
    Blake3,
}

impl VerifyLevel {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Fast => "FAST",
            Self::Blake3 => "BLAKE3",
        }
    }
}

impl FromStr for VerifyLevel {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "FAST" => Ok(Self::Fast),
            "BLAKE3" => Ok(Self::Blake3),
            other => Err(format!("Unknown VerifyLevel: {other}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum JobStatus {
    Queued,
    Preflight,
    Blocked,
    Copying,
    Paused,
    Verifying,
    Swapping,
    RollingBack,
    Reverted,
    Cleaning,
    SafetyHold,
    Completed,
    FailedCopy,
    FailedVerify,
    Cancelled,
}

impl JobStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Queued => "QUEUED",
            Self::Preflight => "PREFLIGHT",
            Self::Blocked => "BLOCKED",
            Self::Copying => "COPYING",
            Self::Paused => "PAUSED",
            Self::Verifying => "VERIFYING",
            Self::Swapping => "SWAPPING",
            Self::RollingBack => "ROLLING_BACK",
            Self::Reverted => "REVERTED",
            Self::Cleaning => "CLEANING",
            Self::SafetyHold => "SAFETY_HOLD",
            Self::Completed => "COMPLETED",
            Self::FailedCopy => "FAILED_COPY",
            Self::FailedVerify => "FAILED_VERIFY",
            Self::Cancelled => "CANCELLED",
        }
    }

    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            Self::Completed
                | Self::Reverted
                | Self::FailedCopy
                | Self::FailedVerify
                | Self::Cancelled
        )
    }

    pub fn is_interrupted(&self) -> bool {
        matches!(
            self,
            Self::Preflight
                | Self::Copying
                | Self::Paused
                | Self::Verifying
                | Self::Swapping
                | Self::RollingBack
                | Self::Cleaning
        )
    }
}

impl fmt::Display for JobStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for JobStatus {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "QUEUED" => Ok(Self::Queued),
            "PREFLIGHT" => Ok(Self::Preflight),
            "BLOCKED" => Ok(Self::Blocked),
            "COPYING" => Ok(Self::Copying),
            "PAUSED" => Ok(Self::Paused),
            "VERIFYING" => Ok(Self::Verifying),
            "SWAPPING" => Ok(Self::Swapping),
            "ROLLING_BACK" => Ok(Self::RollingBack),
            "REVERTED" => Ok(Self::Reverted),
            "CLEANING" => Ok(Self::Cleaning),
            "SAFETY_HOLD" => Ok(Self::SafetyHold),
            "COMPLETED" => Ok(Self::Completed),
            "FAILED_COPY" => Ok(Self::FailedCopy),
            "FAILED_VERIFY" => Ok(Self::FailedVerify),
            "CANCELLED" => Ok(Self::Cancelled),
            other => Err(format!("Unknown JobStatus: {other}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FileEntryKind {
    File,
    Dir,
    Symlink,
    Junction,
}

impl FileEntryKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::File => "FILE",
            Self::Dir => "DIR",
            Self::Symlink => "SYMLINK",
            Self::Junction => "JUNCTION",
        }
    }
}

impl FromStr for FileEntryKind {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "FILE" => Ok(Self::File),
            "DIR" => Ok(Self::Dir),
            "SYMLINK" => Ok(Self::Symlink),
            "JUNCTION" => Ok(Self::Junction),
            other => Err(format!("Unknown FileEntryKind: {other}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum JobFileStatus {
    Pending,
    Copied,
    Verified,
    Skipped,
    Failed,
}

impl JobFileStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => "PENDING",
            Self::Copied => "COPIED",
            Self::Verified => "VERIFIED",
            Self::Skipped => "SKIPPED",
            Self::Failed => "FAILED",
        }
    }
}

impl FromStr for JobFileStatus {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "PENDING" => Ok(Self::Pending),
            "COPIED" => Ok(Self::Copied),
            "VERIFIED" => Ok(Self::Verified),
            "SKIPPED" => Ok(Self::Skipped),
            "FAILED" => Ok(Self::Failed),
            other => Err(format!("Unknown JobFileStatus: {other}")),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobFileRecord {
    pub job_id: String,
    pub relative_path: String,
    pub entry_kind: FileEntryKind,
    pub size_bytes: u64,
    /// Nanoseconds since Unix epoch (preserves full Windows NTFS 100ns FILETIME precision
    /// so sub-second same-size edits are ALWAYS caught by Zero-TOCTOU Final Delta Sync).
    pub mtime_nanos: i64,
    pub file_attributes: u32,
    pub source_blake3: Option<String>,
    pub target_blake3: Option<String>,
    pub reparse_target: Option<String>,
    pub status: JobFileStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferJob {
    pub id: String,
    pub source_path: String,
    pub target_path: String,
    pub mode: MoveMode,
    pub verify_level: VerifyLevel,
    pub keep_safety_backup: bool,
    pub status: JobStatus,
    pub total_files: u64,
    pub total_bytes: u64,
    pub copied_files: u64,
    pub copied_bytes: u64,
    pub verified_files: u64,
    pub verified_bytes: u64,
    pub target_created_by_job: bool,
    pub backup_temp_path: Option<String>,
    pub known_folder_guid: Option<String>,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobRequest {
    pub source_path: String,
    pub target_path: String,
    pub mode: MoveMode,
    pub verify_level: VerifyLevel,
    pub keep_safety_backup: bool,
    pub known_folder_guid: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LinkType {
    Junction,
    KnownFolder,
}

impl LinkType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Junction => "JUNCTION",
            Self::KnownFolder => "KNOWN_FOLDER",
        }
    }
}

impl FromStr for LinkType {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "JUNCTION" => Ok(Self::Junction),
            "KNOWN_FOLDER" => Ok(Self::KnownFolder),
            other => Err(format!("Unknown LinkType: {other}")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum HealthStatus {
    Healthy,
    DriveOffline,
    Broken,
}

impl HealthStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Healthy => "HEALTHY",
            Self::DriveOffline => "DRIVE_OFFLINE",
            Self::Broken => "BROKEN",
        }
    }
}

impl FromStr for HealthStatus {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "HEALTHY" => Ok(Self::Healthy),
            "DRIVE_OFFLINE" => Ok(Self::DriveOffline),
            "BROKEN" => Ok(Self::Broken),
            other => Err(format!("Unknown HealthStatus: {other}")),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelocatedItem {
    pub id: String,
    pub job_id: String,
    pub original_path: String,
    pub current_target_path: String,
    pub link_type: LinkType,
    pub known_folder_guid: Option<String>,
    pub size_bytes: u64,
    pub health_status: HealthStatus,
    pub moved_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobEvent {
    pub id: i64,
    pub job_id: String,
    pub level: String,
    pub stage: String,
    pub message: String,
    pub timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LockingProcess {
    pub pid: u32,
    pub name: String,
    pub executable_path: Option<String>,
    pub app_type: String,
    pub locked_file: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CloseOutcome {
    ClosedGracefully,
    Terminated,
    StillRunning,
    NotFound,
    AccessDenied,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloseResult {
    pub pid: u32,
    pub outcome: CloseOutcome,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SafetySeverity {
    Ok,
    Warning,
    Blocked,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SafetyIssue {
    pub code: String,
    pub severity: SafetySeverity,
    pub message: String,
    pub suggestion: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReparseSummary {
    pub internal_junctions: u64,
    pub internal_symlinks: u64,
    pub cloud_placeholders: u64,
    pub app_exec_links: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DropInspection {
    pub source_path: String,
    pub suggested_target_path: String,
    pub is_dir: bool,
    pub suggested_mode: MoveMode,
    pub allowed_modes: Vec<MoveMode>,
    pub known_folder_guid: Option<String>,
    pub known_folder_name: Option<String>,
    pub size_bytes: Option<u64>,
    pub file_count: Option<u64>,
    pub safety_status: SafetySeverity,
    pub issues: Vec<SafetyIssue>,
    pub reparse_summary: ReparseSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferProgress {
    pub job_id: String,
    pub stage: JobStatus,
    pub copied_bytes: u64,
    pub total_bytes: u64,
    pub copied_files: u64,
    pub total_files: u64,
    pub verified_bytes: u64,
    pub verified_files: u64,
    pub speed_bytes_per_sec: f64,
    pub eta_seconds: Option<f64>,
    pub current_file: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RecoveryAction {
    Resume,
    Rollback,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DetectedSwapFsState {
    /// Source intact, no backup temp path.
    SourceIntact,
    /// Source renamed to backup temp path, junction not yet created.
    RenamedNoJunction,
    /// Junction created pointing to target, backup temp path still exists.
    JunctionAndBackupPresent,
    /// Junction created pointing to target, backup already removed.
    JunctionOnly,
    /// Target already holds files (for Known Folder or Standard).
    PartialTargetOnly,
    /// Inconsistent / unexpected state requiring manual inspection.
    Inconsistent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InterruptedJobInfo {
    pub job: TransferJob,
    pub detected_fs_state: DetectedSwapFsState,
    pub recommended_action: RecoveryAction,
    pub explanation: String,
}

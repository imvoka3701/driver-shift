use std::path::PathBuf;
use thiserror::Error;

use crate::models::LockingProcess;

pub type Result<T> = std::result::Result<T, DriveShiftError>;

#[derive(Debug, Error)]
pub enum DriveShiftError {
    #[error("I/O error{}: {source}", path.as_ref().map(|p| format!(" at '{}'", p.display())).unwrap_or_default())]
    Io {
        path: Option<PathBuf>,
        #[source]
        source: std::io::Error,
    },

    #[error("Win32 API '{operation}' failed (code {code:#010x}): {message}")]
    Win32 {
        operation: String,
        code: u32,
        message: String,
    },

    #[error("Database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("Blocked by safety rule [{code}]: {reason}")]
    Blocked { code: String, reason: String },

    #[error("Insufficient space on drive {drive}: required {required_bytes} bytes, available {available_bytes} bytes")]
    InsufficientSpace {
        drive: String,
        required_bytes: u64,
        available_bytes: u64,
    },

    #[error("Path '{}' is locked by {} process(es)", path.display(), processes.len())]
    LockedByProcesses {
        path: PathBuf,
        processes: Vec<LockingProcess>,
    },

    #[error("Verification failed for '{}': {reason}", path.display())]
    VerificationFailed { path: PathBuf, reason: String },

    #[error("Cloud placeholder detected at '{}' (reparse tag {reparse_tag:#010x})", path.display())]
    CloudPlaceholderDetected { path: PathBuf, reparse_tag: u32 },

    #[error("Target path '{}' already exists and is not empty", path.display())]
    TargetExists { path: PathBuf },

    #[error("Invalid job state for {job_id}: expected {expected}, found {actual}")]
    InvalidState {
        job_id: String,
        expected: String,
        actual: String,
    },

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Operation paused by user")]
    Paused,

    #[error("Operation cancelled by user")]
    Cancelled,

    #[error("{0}")]
    Other(String),
}

impl DriveShiftError {
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: Some(path.into()),
            source,
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::Io { .. } => "IO_ERROR",
            Self::Win32 { .. } => "WIN32_ERROR",
            Self::Database(_) => "DB_ERROR",
            Self::Blocked { .. } => "SAFETY_BLOCKED",
            Self::InsufficientSpace { .. } => "INSUFFICIENT_SPACE",
            Self::LockedByProcesses { .. } => "LOCKED_BY_PROCESS",
            Self::VerificationFailed { .. } => "VERIFY_FAILED",
            Self::CloudPlaceholderDetected { .. } => "CLOUD_PLACEHOLDER",
            Self::TargetExists { .. } => "TARGET_EXISTS",
            Self::InvalidState { .. } => "INVALID_STATE",
            Self::NotFound(_) => "NOT_FOUND",
            Self::Paused => "PAUSED",
            Self::Cancelled => "CANCELLED",
            Self::Other(_) => "INTERNAL_ERROR",
        }
    }
}

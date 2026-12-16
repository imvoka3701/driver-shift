use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::error::{DriveShiftError, Result};
use crate::models::{JobStatus, TransferProgress};

/// Cooperative pause & cancel handle for a running transfer job.
#[derive(Debug, Clone, Default)]
pub struct TransferControl {
    pause_requested: Arc<AtomicBool>,
    cancel_requested: Arc<AtomicBool>,
}

impl TransferControl {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn request_pause(&self) {
        self.pause_requested.store(true, Ordering::SeqCst);
    }

    pub fn clear_pause(&self) {
        self.pause_requested.store(false, Ordering::SeqCst);
    }

    pub fn request_cancel(&self) {
        self.cancel_requested.store(true, Ordering::SeqCst);
    }

    pub fn is_paused(&self) -> bool {
        self.pause_requested.load(Ordering::SeqCst)
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel_requested.load(Ordering::SeqCst)
    }

    pub fn cancel_flag(&self) -> Arc<AtomicBool> {
        self.cancel_requested.clone()
    }

    pub fn check(&self) -> Result<()> {
        if self.is_cancelled() {
            Err(DriveShiftError::Cancelled)
        } else if self.is_paused() {
            Err(DriveShiftError::Paused)
        } else {
            Ok(())
        }
    }
}

/// Callback interface for receiving real-time progress and stage transitions (used by Tauri IPC or tests).
pub trait ProgressCallback: Send + Sync {
    fn on_stage_changed(&self, _job_id: &str, _from: JobStatus, _to: JobStatus, _message: &str) {}
    fn on_progress(&self, _progress: &TransferProgress) {}
}

pub struct NoopProgressCallback;
impl ProgressCallback for NoopProgressCallback {}

/// Deterministic fault injection points for automated Zero-Data-Loss testing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaultPoint {
    AfterCopyBeforeVerify,
    BeforeSwapRename,
    AfterSwapRenameBeforeDeltaSync,
    AfterSwapRenameBeforeJunction,
    AfterJunctionBeforeCleanup,
}

/// Hook allowing fault-injection tests to tamper with target bytes, simulate locks,
/// or abort abruptly at exact state-machine boundaries.
pub trait FaultInjector: Send + Sync {
    fn trigger(
        &self,
        _point: FaultPoint,
        _job_id: &str,
        _source_path: &Path,
        _target_path: &Path,
        _backup_path: Option<&Path>,
    ) -> Result<()> {
        Ok(())
    }
}

pub struct NoopFaultInjector;
impl FaultInjector for NoopFaultInjector {}

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use drive_core::db::Database;
use drive_core::engine::TransferControl;

pub struct AppState {
    pub db: Database,
    pub db_path: PathBuf,
    pub controls: Mutex<HashMap<String, TransferControl>>,
    pub scan_cancels: Mutex<HashMap<String, Arc<AtomicBool>>>,
    pub queue_running: Arc<AtomicBool>,
    pub pending_shift_paths: Mutex<Vec<String>>,
}

impl AppState {
    pub fn init(initial_shift_paths: Vec<String>) -> Result<Self, String> {
        let db_path = resolve_db_path();
        let db = Database::open(&db_path).map_err(|e| e.to_string())?;
        Ok(Self {
            db,
            db_path,
            controls: Mutex::new(HashMap::new()),
            scan_cancels: Mutex::new(HashMap::new()),
            queue_running: Arc::new(AtomicBool::new(false)),
            pending_shift_paths: Mutex::new(initial_shift_paths),
        })
    }

    pub fn get_or_create_control(&self, job_id: &str) -> TransferControl {
        let mut guard = self.controls.lock().expect("controls mutex poisoned");
        guard.entry(job_id.to_string()).or_default().clone()
    }

    pub fn remove_control(&self, job_id: &str) {
        let mut guard = self.controls.lock().expect("controls mutex poisoned");
        guard.remove(job_id);
    }

    pub fn take_pending_shift_paths(&self) -> Vec<String> {
        let mut guard = self
            .pending_shift_paths
            .lock()
            .expect("pending_shift_paths mutex poisoned");
        std::mem::take(&mut *guard)
    }
}

fn resolve_db_path() -> PathBuf {
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local_app_data)
            .join("DriveShift")
            .join("state.db")
    } else {
        std::env::temp_dir().join("DriveShift").join("state.db")
    }
}

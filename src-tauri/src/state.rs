use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use drive_core::db::Database;
use drive_core::engine::TransferControl;
use drive_core::security::ExecutionTokenManager;

pub struct AppState {
    pub db: Database,
    pub db_path: PathBuf,
    pub controls: Mutex<HashMap<String, TransferControl>>,
    pub autopilot_control: Mutex<Option<TransferControl>>,
    pub xray_cancel: Mutex<Option<Arc<AtomicBool>>>,
    pub photo_cancel: Mutex<Option<Arc<AtomicBool>>>,
    pub leftover_cancel: Mutex<Option<Arc<AtomicBool>>>,
    pub compactor_cancel: Mutex<Option<Arc<AtomicBool>>>,
    pub game_cancel: Mutex<Option<Arc<AtomicBool>>>,
    pub token_manager: ExecutionTokenManager,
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
            autopilot_control: Mutex::new(None),
            xray_cancel: Mutex::new(None),
            photo_cancel: Mutex::new(None),
            leftover_cancel: Mutex::new(None),
            compactor_cancel: Mutex::new(None),
            game_cancel: Mutex::new(None),
            token_manager: ExecutionTokenManager::default(),
            scan_cancels: Mutex::new(HashMap::new()),
            queue_running: Arc::new(AtomicBool::new(false)),
            pending_shift_paths: Mutex::new(initial_shift_paths),
        })
    }

    pub fn set_photo_cancel(&self, cancel: Option<Arc<AtomicBool>>) {
        let mut guard = self
            .photo_cancel
            .lock()
            .expect("photo_cancel mutex poisoned");
        *guard = cancel;
    }

    pub fn trigger_photo_cancel(&self) -> bool {
        let guard = self
            .photo_cancel
            .lock()
            .expect("photo_cancel mutex poisoned");
        if let Some(ref flag) = *guard {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    pub fn set_xray_cancel(&self, cancel: Option<Arc<AtomicBool>>) {
        let mut guard = self.xray_cancel.lock().expect("xray_cancel mutex poisoned");
        *guard = cancel;
    }

    pub fn trigger_xray_cancel(&self) -> bool {
        let guard = self.xray_cancel.lock().expect("xray_cancel mutex poisoned");
        if let Some(ref flag) = *guard {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    pub fn set_leftover_cancel(&self, cancel: Option<Arc<AtomicBool>>) {
        let mut guard = self
            .leftover_cancel
            .lock()
            .expect("leftover_cancel mutex poisoned");
        *guard = cancel;
    }

    pub fn trigger_leftover_cancel(&self) -> bool {
        let guard = self
            .leftover_cancel
            .lock()
            .expect("leftover_cancel mutex poisoned");
        if let Some(ref flag) = *guard {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    pub fn set_compactor_cancel(&self, cancel: Option<Arc<AtomicBool>>) {
        let mut guard = self
            .compactor_cancel
            .lock()
            .expect("compactor_cancel mutex poisoned");
        *guard = cancel;
    }

    pub fn trigger_compactor_cancel(&self) -> bool {
        let guard = self
            .compactor_cancel
            .lock()
            .expect("compactor_cancel mutex poisoned");
        if let Some(ref flag) = *guard {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    pub fn set_game_cancel(&self, cancel: Option<Arc<AtomicBool>>) {
        let mut guard = self.game_cancel.lock().expect("game_cancel mutex poisoned");
        *guard = cancel;
    }

    pub fn trigger_game_cancel(&self) -> bool {
        let guard = self.game_cancel.lock().expect("game_cancel mutex poisoned");
        if let Some(ref flag) = *guard {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    pub fn set_autopilot_control(&self, ctrl: Option<TransferControl>) {
        let mut guard = self
            .autopilot_control
            .lock()
            .expect("autopilot_control mutex poisoned");
        *guard = ctrl;
    }

    pub fn get_autopilot_control(&self) -> Option<TransferControl> {
        let guard = self
            .autopilot_control
            .lock()
            .expect("autopilot_control mutex poisoned");
        guard.clone()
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

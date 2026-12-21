use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use drive_core::boost::{recover_orphaned_boost_sessions_on_startup, AutoShutdownController};
use drive_core::db::Database;
use drive_core::engine::TransferControl;
use drive_core::security::ExecutionTokenManager;

pub struct AppState {
    pub db: Database,
    pub db_path: PathBuf,
    pub auto_shutdown: AutoShutdownController,
    pub controls: Mutex<HashMap<String, TransferControl>>,
    pub autopilot_control: Mutex<Option<TransferControl>>,
    pub xray_cancel: Mutex<Option<Arc<AtomicBool>>>,
    pub photo_cancel: Mutex<Option<Arc<AtomicBool>>>,
    pub leftover_cancel: Mutex<Option<Arc<AtomicBool>>>,
    pub compactor_cancel: Mutex<Option<Arc<AtomicBool>>>,
    pub game_cancel: Mutex<Option<Arc<AtomicBool>>>,
    pub space_audit_cancel: Mutex<Option<Arc<AtomicBool>>>,
    pub dev_artifact_cancel: Mutex<Option<Arc<AtomicBool>>>,
    pub browser_cancel: Mutex<Option<Arc<AtomicBool>>>,
    pub winget_cancel: Mutex<Option<Arc<AtomicBool>>>,
    pub shredder_cancel: Mutex<Option<Arc<AtomicBool>>>,
    pub vault_cancel: Mutex<Option<Arc<AtomicBool>>>,
    pub ai_cleaner_cancel: Mutex<Option<Arc<AtomicBool>>>,
    pub token_manager: ExecutionTokenManager,
    pub scan_cancels: Mutex<HashMap<String, Arc<AtomicBool>>>,
    pub queue_running: Arc<AtomicBool>,
    pub pending_shift_paths: Mutex<Vec<String>>,
    pub antiads: Arc<crate::antiads::AntiAdsManager>,
}

impl AppState {
    pub fn init(
        initial_shift_paths: Vec<String>,
        bench_list_dir: Option<PathBuf>,
    ) -> Result<Self, String> {
        let db_path = resolve_db_path();
        let db = Database::open(&db_path).map_err(|e| e.to_string())?;
        // Phase 5.2 Crash Safety: automatically restore any orphaned ACTIVE boost session
        // (e.g. Windows Power Scheme) left over from an abrupt power loss or app crash!
        if let Ok(recovered) = recover_orphaned_boost_sessions_on_startup(&db) {
            if !recovered.is_empty() {
                tracing::info!(
                    "Recovered {} orphaned Boost session(s) on startup",
                    recovered.len()
                );
            }
        }
        // Sprint 2 (v4.3) Crash Safety: restore Wi-Fi Background Scan & throttled apps if orphaned WAL exists
        if drive_core::net_boost::recover_orphaned_net_boost_on_startup() {
            tracing::info!("Recovered orphaned Game Net-Boost WAL on startup");
        }
        // Sprint 3 (v4.4) Crash Safety: auto-thaw any orphaned Deep-Freeze processes from prior crash
        let thawed = drive_core::deep_freeze::recover_orphaned_deep_freeze_wal();
        if thawed > 0 {
            tracing::info!("Auto-thawed {thawed} orphaned Deep-Freeze process(es) on startup");
        }
        // Phase G (D2c / G4) + P0.6 (D6.1 / Lỗ 1): Run Anti-Ads DNS WAL crash recovery BEFORE
        // any UI renders status. Strictly obeys L13 (never auto-enables Layer B at startup).
        let antiads = Arc::new(crate::antiads::AntiAdsManager::init_with_startup_recovery(
            bench_list_dir,
        ));
        Ok(Self {
            db,
            db_path,
            auto_shutdown: AutoShutdownController::new(),
            controls: Mutex::new(HashMap::new()),
            autopilot_control: Mutex::new(None),
            xray_cancel: Mutex::new(None),
            photo_cancel: Mutex::new(None),
            leftover_cancel: Mutex::new(None),
            compactor_cancel: Mutex::new(None),
            game_cancel: Mutex::new(None),
            space_audit_cancel: Mutex::new(None),
            dev_artifact_cancel: Mutex::new(None),
            browser_cancel: Mutex::new(None),
            winget_cancel: Mutex::new(None),
            shredder_cancel: Mutex::new(None),
            vault_cancel: Mutex::new(None),
            ai_cleaner_cancel: Mutex::new(None),
            token_manager: ExecutionTokenManager::default(),
            scan_cancels: Mutex::new(HashMap::new()),
            queue_running: Arc::new(AtomicBool::new(false)),
            pending_shift_paths: Mutex::new(initial_shift_paths),
            antiads,
        })
    }

    pub fn set_photo_cancel(&self, cancel: Option<Arc<AtomicBool>>) {
        let mut guard = self
            .photo_cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *guard = cancel;
    }

    pub fn trigger_photo_cancel(&self) -> bool {
        let guard = self
            .photo_cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(ref flag) = *guard {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    pub fn set_xray_cancel(&self, cancel: Option<Arc<AtomicBool>>) {
        let mut guard = self.xray_cancel.lock().unwrap_or_else(|e| e.into_inner());
        *guard = cancel;
    }

    pub fn trigger_xray_cancel(&self) -> bool {
        let guard = self.xray_cancel.lock().unwrap_or_else(|e| e.into_inner());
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
            .unwrap_or_else(|e| e.into_inner());
        *guard = cancel;
    }

    pub fn trigger_leftover_cancel(&self) -> bool {
        let guard = self
            .leftover_cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner());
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
            .unwrap_or_else(|e| e.into_inner());
        *guard = cancel;
    }

    pub fn trigger_compactor_cancel(&self) -> bool {
        let guard = self
            .compactor_cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(ref flag) = *guard {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    pub fn set_game_cancel(&self, cancel: Option<Arc<AtomicBool>>) {
        let mut guard = self.game_cancel.lock().unwrap_or_else(|e| e.into_inner());
        *guard = cancel;
    }

    pub fn trigger_game_cancel(&self) -> bool {
        let guard = self.game_cancel.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ref flag) = *guard {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    pub fn set_space_audit_cancel(&self, cancel: Option<Arc<AtomicBool>>) {
        let mut guard = self
            .space_audit_cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *guard = cancel;
    }

    pub fn trigger_space_audit_cancel(&self) -> bool {
        let guard = self
            .space_audit_cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(ref flag) = *guard {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    pub fn set_dev_artifact_cancel(&self, cancel: Option<Arc<AtomicBool>>) {
        let mut guard = self
            .dev_artifact_cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *guard = cancel;
    }

    pub fn trigger_dev_artifact_cancel(&self) -> bool {
        let guard = self
            .dev_artifact_cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(ref flag) = *guard {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    pub fn set_browser_cancel(&self, cancel: Option<Arc<AtomicBool>>) {
        let mut guard = self
            .browser_cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *guard = cancel;
    }

    pub fn trigger_browser_cancel(&self) -> bool {
        let guard = self
            .browser_cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(ref flag) = *guard {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    pub fn set_winget_cancel(&self, cancel: Option<Arc<AtomicBool>>) {
        let mut guard = self
            .winget_cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *guard = cancel;
    }

    pub fn trigger_winget_cancel(&self) -> bool {
        let guard = self
            .winget_cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(ref flag) = *guard {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    pub fn set_shredder_cancel(&self, cancel: Option<Arc<AtomicBool>>) {
        let mut guard = self
            .shredder_cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *guard = cancel;
    }

    pub fn trigger_shredder_cancel(&self) -> bool {
        let guard = self
            .shredder_cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(ref flag) = *guard {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    pub fn set_vault_cancel(&self, cancel: Option<Arc<AtomicBool>>) {
        let mut guard = self
            .vault_cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *guard = cancel;
    }

    pub fn trigger_vault_cancel(&self) -> bool {
        let guard = self
            .vault_cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(ref flag) = *guard {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            true
        } else {
            false
        }
    }

    pub fn set_ai_cleaner_cancel(&self, cancel: Option<Arc<AtomicBool>>) {
        let mut guard = self
            .ai_cleaner_cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *guard = cancel;
    }

    pub fn trigger_ai_cleaner_cancel(&self) -> bool {
        let guard = self
            .ai_cleaner_cancel
            .lock()
            .unwrap_or_else(|e| e.into_inner());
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
            .unwrap_or_else(|e| e.into_inner());
        *guard = ctrl;
    }

    pub fn get_autopilot_control(&self) -> Option<TransferControl> {
        let guard = self
            .autopilot_control
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.clone()
    }

    pub fn get_or_create_control(&self, job_id: &str) -> TransferControl {
        let mut guard = self.controls.lock().unwrap_or_else(|e| e.into_inner());
        guard.entry(job_id.to_string()).or_default().clone()
    }

    pub fn remove_control(&self, job_id: &str) {
        let mut guard = self.controls.lock().unwrap_or_else(|e| e.into_inner());
        guard.remove(job_id);
    }

    pub fn take_pending_shift_paths(&self) -> Vec<String> {
        let mut guard = self
            .pending_shift_paths
            .lock()
            .unwrap_or_else(|e| e.into_inner());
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

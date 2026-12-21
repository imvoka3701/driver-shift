//! DriveShift core engine (`drive-core`).
//!
//! Pure Rust library implementing Windows-native zero-data-loss relocation & storage management:
//! - Standard Safe Move (same-volume atomic rename & cross-volume BLAKE3 disk verify)
//! - Smart NTFS Junction Relocation (Zero-TOCTOU freeze -> delta sync -> verify -> swap)
//! - Windows Known Folder Relocation (`SHSetKnownFolderPath` + OneDrive KFM guard)
//! - SQLite WAL (`synchronous = FULL`) persistence + `job_files` manifest + idempotent crash recovery
//! - Safety Guardrails (Red Block, Amber Warning, Reparse Tag inspection, Process Lock detection)
//! - Parallel Smart Disk Scanner (native Win32 `FindFirstFileExW`)
//! - Smart App & Ecosystem Presets (Local AI, Steam/Epic/Riot, WSL2/Docker, iPhone Backup, Creative/Dev)
//! - 3-Stage BLAKE3 Duplicate Finder & Atomic-Safe NTFS Hardlink / Recycle Bin Resolver
//! - Reinstall Windows Survival Kit (Portable `.driveshift-vault.json` export & 1-click Re-Attach)
//! - Drive Growth Timeline (SQLite folder snapshots & signed growth delta reports)
//! - Per-user (`HKCU`) Windows Explorer right-click Context Menu integration (`asInvoker`)

pub mod ai_cleaner;
pub mod antiads;
pub mod autopilot;
pub mod boost;
pub mod browser_cleaner;
pub mod cleaner;
pub mod compactor;
pub mod db;
pub mod dedup;
pub mod deep_freeze;
pub mod dev_artifacts;
pub mod disk_driver;
pub mod engine;
pub mod error;
pub mod game_relocator;
pub mod growth;
pub mod intent;
pub mod leftovers;
pub mod media_dedup;
pub mod models;
pub mod net_boost;
pub mod network_dns;
pub mod presets;
pub mod privacy_shield;
pub mod recycle_mgr;
pub mod safe_vault;
pub mod safety;
pub mod scanner;
pub mod security;
pub mod shredder;
pub mod solver;
pub mod space_audit;
pub mod startup_mgr;
pub mod sys_monitor;
pub mod system_repair;
pub mod uninstaller;
pub mod unlocker;
pub mod updater;
pub mod vault_portable;
pub mod watchdog;
pub mod win_api;
pub mod xray;

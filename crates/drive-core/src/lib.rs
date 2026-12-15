//! DriveShift core engine (`drive-core`).
//!
//! Pure Rust library implementing Windows-native zero-data-loss relocation:
//! - Standard Safe Move (same-volume atomic rename & cross-volume BLAKE3 disk verify)
//! - Smart NTFS Junction Relocation (Zero-TOCTOU freeze -> delta sync -> verify -> swap)
//! - Windows Known Folder Relocation (`SHSetKnownFolderPath` + OneDrive KFM guard)
//! - SQLite WAL (`synchronous = FULL`) persistence + `job_files` manifest + idempotent crash recovery
//! - Safety Guardrails (Red Block, Amber Warning, Reparse Tag inspection, Process Lock detection)
//! - Parallel Smart Disk Scanner (`jwalk`)

pub mod db;
pub mod engine;
pub mod error;
pub mod models;
pub mod safety;
pub mod scanner;
pub mod win_api;

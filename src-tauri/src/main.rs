// Prevents additional console window on Windows in release builds
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    drive_core::security::harden_process_startup();
    driveshift_app_lib::run();
}

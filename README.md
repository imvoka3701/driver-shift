# DriveShift v3.0 — Pure-Rust Storage Autopilot for Windows 10/11

Zero-data-loss, 100% offline Windows 10/11 storage autopilot built with **Pure Rust + Tauri v2 + React 19 + Tailwind CSS v4**. Designed to beat cloud AI agents in speed (`<500 ms` vs minutes), cost (`$0 / 0 tokens`), safety (**0% hallucination**, **BLAKE3 disk re-read verification**, **SQLite WAL power-loss recovery**), and 24/7 OS integration (**System Tray Guardian**, **USB Volume Serial Auto-Relink**, **Post-Move 15s Crash Watchdog**, and **Headless `driveshift-cli.exe`**) — running strictly as a standard user (`asInvoker`, no Admin UAC required).

## What's New in v3.0.0

- **Goal-Based Storage Solver (`crates/drive-core/src/solver`)**: Pick how many GB you want back on `C:` (`+15 GB`, `+25 GB`, `+40 GB`, `+60 GB`, `Max`) and strategy (`Conservative` / `Balanced` / `Maximum`). Pure Rust ranks Safe Caches, BLAKE3 NTFS Hardlinks, and Smart App Presets by safety score and builds a verifiable Dry-Run plan in `<500 ms` before touching a single disk byte.
- **Zero-LLM `Ctrl+K` Command Omnibar (`crates/drive-core/src/intent`)**: Type natural Vietnamese (with or without diacritics) or English commands (`"trống 30gb ổ C"`, `"free 50gb max"`, `"dọn cache gpu"`, `"chuyển model ai"`, `"tìm file trùng > 20mb"`, `"khôi phục sau cài lại win"`) — deterministic `<1 ms` local parsing with zero cloud APIs or tokens.
- **Offline Autopilot Rule Engine & System Tray Guardian (`crates/drive-core/src/autopilot`, `src-tauri/src/lib.rs`)**: 4 SQLite-persisted local rules (Low `C:` Free Space, Heavy Dev/AI/Creative Cache Spikes, Cold Large Downloads, 24h Safety Net Cleanup) running silently in Windows System Tray with optional Close-to-Tray protection.
- **Win32 Volume Serial USB Auto-Relink**: Captures the hardware `Volume Serial` from `GetVolumeInformationW` on every relocation. When an external SSD or USB drive changes letter (`E:` → `F:`), DriveShift detects the exact Vault on the new letter and relinks every NTFS Junction in 1 click.
- **Post-Move 15s Crash Watchdog (`crates/drive-core/src/watchdog`)**: Test-launch relocated apps straight from Link Vault; monitors process exit code and Windows Application Event Log (`Event ID 1000/1001`) and surfaces immediate 1-click atomic rollback if anything crashes.
- **Headless `driveshift-cli.exe` (`crates/drive-cli`)**: Zero-dependency Pure-Rust CLI supporting `drives`, `plan`, `intent`, `rules evaluate`, `vault inspect`, `vault reattach`, and `vault auto-relink` with `--json` output for developers & automation scripts.
- **Graphite & Signal Vermilion Industrial Rebrand**: Bespoke geometric BrandMark SVG, custom frameless Tauri v2 TitleBar (`decorations: false`) with integrated `Ctrl+K` Omnibar, live bottom Hardware Telemetry Status Bar, 4 streamlined workspaces (*Autopilot*, *Cockpit*, *Vault*, *Guardian*), and a completely rebuilt bilingual (VI/EN) Landing Page with an interactive Goal Solver hero stage and a video-ready Demo Theater (`website/src/data/media.ts`).

## Core Zero-Data-Loss Architecture

- **True Disk Re-Read BLAKE3 SIMD Verification** (`2.24 GB/s` on NVMe SSD) before any source byte is ever removed.
- **Zero-TOCTOU** rename → 100ns NTFS final delta sync → verify → Junction swap.
- **SQLite `WAL + PRAGMA synchronous = FULL`** transaction log for instant resume or clean rollback after `SIGKILL` / sudden power loss.
- **Reinstall Windows Survival Kit (`.driveshift-vault.json`)**: Re-attaches all NTFS Junctions & Known Folders in 2 seconds after a fresh Windows reinstall, strictly refusing to overwrite existing folders.
- **3-Stage BLAKE3 Duplicate Finder + Atomic NTFS Hardlinks**: Reclaims gigabytes while preserving every file path and shortcut.
- **Win32 Safety Guardrails**: Preserves **NTFS Sparse** files, handles `\\?\` extended paths up to 32,767 chars, detects locked files via **Windows Restart Manager**, and blocks Windows OS folders + 16 **OneDrive Files On-Demand** cloud reparse tags.

## Repository Structure

- `crates/drive-core`: Pure Rust engine — Relocation, Win32 APIs, Goal Solver, Zero-LLM Intent Parser, Autopilot Rules, USB Volume Serial Relinker, Crash Watchdog, Smart Presets, BLAKE3 Dedup/Hardlink, Portable Vault, Growth Timeline, Safe Cache Cleaner, SQLite WAL, and **69 unit, integration & adversarial safety tests**.
- `crates/drive-cli`: Headless `driveshift-cli.exe` binary (`--json` support, zero external crates beyond `drive-core` + `serde_json`).
- `src-tauri`: Tauri v2 frameless desktop host, System Tray Guardian, background rule monitor, Win32 Single-Instance Named Pipe, and IPC layer.
- `src`: React 19 + Tailwind CSS v4 Desktop UI (*Graphite & Signal Vermilion* dark + warm-stone light, full VI/EN).
- `website`: Bilingual (VI/EN) Landing Page v3.0 with Interactive Goal Solver, *DriveShift vs AI Agents* comparison, Video-Ready Demo Theater, Power-Loss simulator, and SHA-256 Download Center.

## Development & Build

```powershell
# Run all 69 Rust tests & enforce 0 Clippy warnings
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Run headless CLI locally
cargo run -p drive-cli -- plan --free 25 --drive C: --vault D:\DriveShift_Vault
cargo run -p drive-cli -- intent "trống 30gb ổ C" --json

# Build release binaries & Windows MSI installer
cargo build --release -p drive-cli
npm install
npm run tauri build -- --bundles msi

# Run & build the Landing Page
cd website
npm install
npm run dev
npm run build
```

### Adding Your Recorded Demo Video to the Landing Page
1. Drop your 1080p screen recording at `website/public/media/driveshift-demo.mp4`.
2. Update `demoVideoUrl` in `website/src/data/media.ts` from `null` to `"./media/driveshift-demo.mp4"`.
3. Rebuild `website/` — the custom HD player + chapter timeline automatically activates!

## License
[MIT](LICENSE)

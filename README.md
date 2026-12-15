# DriveShift v2.0

![DriveShift — Zero-Data-Loss Windows Storage Relocation](docs/marketing/hero-drives.jpg)

Zero-data-loss Windows 10/11 desktop storage utility built with **Rust + Tauri v2 + React 19 + Tailwind CSS v4** to relocate heavy apps, games, developer caches, AI models, and folders off your `C:` drive onto `D:`/`E:` via **NTFS Directory Junctions**, **Windows Known Folder API**, **BLAKE3 disk re-read verification**, **BLAKE3 Deduplication + NTFS Hardlinks**, **Portable Vault Survival Kit**, and **SQLite WAL crash recovery** — running strictly as a standard user (`asInvoker`, no Admin UAC required).

## Marketing & Visual Pack
Ready-to-use high-resolution marketing visuals are located in `docs/marketing/` (and bundled in `website/public/marketing/`):
- `hero-drives.jpg` — Hero key visual / GitHub Social Preview (`og:image`)
- `audience-personas.jpg` — Gamers, Creators, Everyday Users & Developers showcase
- `feature-junction.jpg` — Seamless NTFS Junction linking visual
- `feature-vault.jpg` — Byte-verified cryptographic vault & crash-protection visual

## What's New in v2.0.0
- **Smart App & Ecosystem Presets (`crates/drive-core/src/presets`)**: Offline auto-discovery for **Steam** (`libraryfolders.vdf` + `appmanifest_*.acf`), **Epic Games**, **Riot Games**, **WSL2**, **Docker Desktop**, **Local AI Models** (`Ollama`, `HuggingFace`, `LM Studio`, `PyTorch`), **Apple iPhone/iPad Backups**, **Adobe / CapCut / Blender**, **Developer Caches** (`.gradle`, `.android`, `Android\Sdk`, `.m2`, `.cargo`, `.nuget`, `npm-cache`, `pnpm`, `pip`, `uv`), **Messaging** (`Zalo`, `Telegram`), and **Windows Known Folders** — with one-click relocation and OneDrive cloud-reparse protection.
- **3-Stage BLAKE3 Deduplicator & Atomic NTFS Hardlink (`crates/drive-core/src/dedup`)**: Finds exact duplicate files via `size → 8KB head+tail BLAKE3 → full BLAKE3` (with `GetFileInformationByHandle` hardlink identity checks), then safely reclaims space via **atomic NTFS Hardlinks** (same-volume rename-to-temp → `CreateHardLinkW` → identity verification → automatic rollback) or **Windows Recycle Bin** (`SHFileOperationW` + `FOF_ALLOWUNDO`), with Zero-TOCTOU full re-hashing before any disk mutation.
- **Reinstall Windows Survival Kit — Portable Vault (`crates/drive-core/src/vault_portable.rs`)**: Automatically maintains an atomic `.driveshift-vault.json` manifest inside every Vault root on move/relink/restore, allowing instant inspection and safe bulk Junction re-attachment after a fresh Windows reinstall (strictly refusing to overwrite existing files or accept path traversal).
- **Drive Growth Timeline (`crates/drive-core/src/growth`)**: Captures point-in-time SQLite snapshots of drive usage and top directories to show exact **Top Growers** and **Top Shrinkers** over time.
- **Windows Explorer Right-Click Context Menu (`crates/drive-core/src/win_api/context_menu.rs`)**: Per-user `HKCU\Software\Classes\Directory\shell\DriveShift` integration (`asInvoker`, no Admin required) launching directly into Move view via `--shift "%1"`.
- **Bilingual UI (Vietnamese / English) & GitHub Actions CI**: Full live VI/EN toggle across all 7 Fluent 2 tabs (`Move`, `Presets`, `Scanner`, `Dedup`, `Vault`, `History`, `Settings`) plus automated Windows CI & Release workflow (`.github/workflows/ci-release.yml`).

## Core Zero-Data-Loss Architecture
- **True Disk Re-Read BLAKE3 SIMD Verification** (`2.24 GB/s` measured on NVMe SSD) before any source byte is ever removed.
- **Zero-TOCTOU** rename → 100ns NTFS final delta sync → verify → Junction swap.
- **SQLite `WAL + PRAGMA synchronous = FULL`** transaction log for instant resume or clean rollback after `SIGKILL` / sudden power loss.
- **Win32 Safety Guardrails**: Preserves **NTFS Sparse** files (`FSCTL_SET_SPARSE`), handles extended `\\?\` paths up to 32,767 chars, detects locked files via **Windows Restart Manager**, and blocks Windows system directories + 16 **OneDrive Files On-Demand** cloud reparse tags.
- **Native Win32 Parallel Scanner**: `FindFirstFileExW` (`FindExInfoBasic | FIND_FIRST_EX_LARGE_FETCH`) + Rayon parallel traversal scanning 200,000+ AppData files in `< 2s`.
- **Multi-Drive Support**: Seamless relocation across 2, 3, 4+ fixed/removable drives, one-click Vault Link Health & Atomic Restore, and native drag-and-drop from Windows Explorer.
- **Landing Page (`website/`)**: Static React 19 + Tailwind CSS v4 marketing & download site featuring iOS 27 Liquid Glass surfaces, smooth scroll/hover animations, custom floating scrollbar, interactive Windows 11 simulator, crash-recovery & BLAKE3 bit-flip demos, and verified `SHA-256` checksums.

## Repository Structure
- `crates/drive-core`: Pure Rust relocation engine, Win32 APIs, Smart Presets, BLAKE3 Dedup/Hardlink, Portable Vault, Growth Timeline, Explorer Context Menu, SQLite WAL persistence, and **46 unit, integration & adversarial safety tests**.
- `src-tauri`: Tauri v2 desktop host, `--shift` CLI handler, and IPC command layer.
- `src`: Windows 11 Fluent 2 React 19 frontend (`MovePage`, `PresetsPage`, `ScannerPage`, `DedupPage`, `VaultPage`, `HistoryPage`, `SettingsPage`) with VI/EN i18n.
- `website`: Static landing page and download center (deployable directly to Cloudflare Pages, Vercel, or GitHub Pages).
- [docs/SPEC_v1.1.md](docs/SPEC_v1.1.md) & [docs/ROADMAP_V2_PROPOSAL.md](docs/ROADMAP_V2_PROPOSAL.md): Hardened technical architecture & v2.0 roadmap specifications.

## Development & Build

```powershell
# Run all 46 Rust core unit, integration & adversarial safety tests
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# Run desktop app in dev mode
npm install
npm run tauri dev

# Build optimized Windows MSI release bundle
npm run tauri build -- --bundles msi

# Run & build the landing page
cd website
npm install
npm run dev
npm run build
```

## License
[MIT](LICENSE)

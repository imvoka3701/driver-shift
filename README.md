# DriveShift

![DriveShift — Zero-Data-Loss Windows Storage Relocation](docs/marketing/hero-drives.jpg)

Zero-data-loss Windows 10/11 desktop utility built with **Rust + Tauri v2 + React 19 + Tailwind CSS v4** to relocate heavy apps, games, developer caches, and folders off your `C:` drive onto `D:`/`E:` via **NTFS Directory Junctions**, **Windows Known Folder API**, **BLAKE3 disk re-read verification**, and **SQLite WAL crash recovery** — running strictly as a standard user (`asInvoker`, no Admin UAC required).

## Marketing & Visual Pack
Ready-to-use high-resolution marketing visuals are located in `docs/marketing/` (and bundled in `website/public/marketing/`):
- `hero-drives.jpg` — Hero key visual / GitHub Social Preview (`og:image`)
- `audience-personas.jpg` — Gamers, Creators, Everyday Users & Developers showcase
- `feature-junction.jpg` — Seamless NTFS Junction linking visual
- `feature-vault.jpg` — Byte-verified cryptographic vault & crash-protection visual

## Key Highlights
- **Zero-Data-Loss Engine (`crates/drive-core`)**:
  - True disk re-read **BLAKE3 SIMD** verification (`2.24 GB/s` measured on NVMe SSD) before any source byte is ever removed.
  - **Zero-TOCTOU** rename → 100ns NTFS final delta sync → verify → Junction swap.
  - **SQLite `WAL + PRAGMA synchronous = FULL`** transaction log for instant resume or clean rollback after `SIGKILL` / sudden power loss.
  - Preserves **NTFS Sparse** files (`FSCTL_SET_SPARSE`), handles extended `\\?\` paths up to 32,767 chars, detects locked files via **Windows Restart Manager**, and blocks Windows system directories + 16 **OneDrive Files On-Demand** cloud reparse tags.
- **Native Win32 Scanner**: `FindFirstFileExW` (`FindExInfoBasic | FIND_FIRST_EX_LARGE_FETCH`) + Rayon parallel traversal scanning 200,000+ AppData files in `< 2s`.
- **Multi-Drive & Fluent 2 UI (`src/` + `src-tauri/`)**: Full support for 2, 3, 4+ drives and removable USB drives, one-click Vault Link Health & Atomic Restore, and native drag-and-drop from Windows Explorer (`asInvoker` avoids UIPI drag blocking).
- **Landing Page (`website/`)**: Static React 19 + Tailwind CSS v4 marketing & download site featuring an interactive Windows 11 simulator, crash-recovery demo, BLAKE3 bit-flip guard demo, and verified `SHA-256` checksums.

## Repository Structure
- `crates/drive-core`: Pure Rust relocation engine, Win32 APIs, safety guardrails, SQLite WAL persistence, and 31 unit/integration/adversarial tests.
- `src-tauri`: Tauri v2 desktop host and IPC command layer.
- `src`: Windows 11 Fluent 2 React frontend (`MovePage`, `ScannerPage`, `VaultPage`, `HistoryPage`, `SettingsPage`).
- `website`: Static landing page and download center (deployable directly to Cloudflare Pages, Vercel, or GitHub Pages).
- [docs/SPEC_v1.1.md](docs/SPEC_v1.1.md): Hardened technical architecture specification.

## Development & Build

```powershell
# Run all Rust core unit, integration & adversarial safety tests (31 tests)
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

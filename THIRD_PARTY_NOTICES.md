# Third-Party Notices & Open-Source Licenses — DriveShift Anti-Ads

This document lists the third-party software libraries, filter-list projects, and license attributions used by **DriveShift** (`v4.1.0`) and **DriveShift Anti-Ads Extension** (`v0.1.0`).

> **Scope note:** DriveShift is built on **Tauri v2** (system Microsoft Edge WebView2) and Rust — **Electron** and **FFmpeg** are **NOT** bundled in the application or extension.

---

## 1. Core Ad-Blocking Engine (Rust)

- **Project:** `adblock-rust` (`adblock` crate, version `0.13.7`)
- **Author / Maintainer:** Brave Software, Inc.
- **License:** **Mozilla Public License 2.0 (MPL-2.0)**
- **Source URL:** https://github.com/brave/adblock-rust
- **Usage in DriveShift:** Compiled into `crates/drive-core` (`Layer A` core filter matching engine, `FilterSet::new(false)` + SHA-256 binary cache). MPL-2.0 file-level notice preserved; unmodified upstream crate consumed via Cargo.

---

## 2. Filter Lists (Compiled at Build/Runtime; Raw Lists Excluded from Git per D6)

All filter lists below were downloaded on **`2026-12-17`** to compile the local MV3 DNR rulesets (`rules/*.json`), cosmetic CSS maps (`cosmetic/spec.json`, `cosmetic/generic.css`), and scriptlet target lookup table (`scriptlets/db.js`). In Batch B7 (`list_updater`), runtime subscription updates will display these exact sources and licenses in the app UI.

### 2.1 EasyList, EasyPrivacy & Fanboy's Social Blocking List
- **Projects:**
  - **EasyList** (`Version: 202612170912`, Commit `b53a593ab4b0c2f2de7d8425a4f94577d181d31b`)
  - **EasyPrivacy** (`Version: 202612170857`, Commit `a2ee6a7a2ac1069db37950b2c56c7b2a5a018464`)
  - **Fanboy's Social Blocking List** (`Version: 202612171052`, Commit `0bd7106f6381d503b97e996141b49f6bc9095876`)
- **Download Date:** `2026-12-17`
- **Source URLs:**
  - Homepage: https://easylist.to/
  - Repository: https://github.com/easylist/easylist
  - License Page: https://easylist.to/pages/licence.html
- **License:** Dual-licensed under **GNU General Public License v3.0 (GPLv3)** and **Creative Commons Attribution-ShareAlike 3.0 Unported (CC BY-SA 3.0)**.

### 2.2 ABPVN List (Vietnam Regional Filter List)
- **Project:** **ABPVN List** (`Version: 20261217092642057`)
- **Download Date:** `2026-12-17`
- **Source URLs:**
  - Homepage: https://abpvn.com/
  - Repository & License: https://github.com/abpvn/abpvn/blob/master/LICENSE
- **License:** **GNU General Public License v3.0 (GPLv3)**.

### 2.3 uBlock Origin / uAssets Filter Lists
- **Projects:**
  - **uBlock filters** (`ublock-filters.txt`)
  - **uBlock filters — Other Annoyances** (`ublock-annoyances.txt`)
- **Download Date:** `2026-12-17`
- **Source URLs:**
  - Repository: https://github.com/uBlockOrigin/uAssets
  - License: https://github.com/uBlockOrigin/uAssets/blob/master/LICENSE
- **License:** **GNU General Public License v3.0 (GPLv3)**.
- **Strict Clean-Room Attribution Notice (B4 Rule 2.10 / L7):**
  - **uBlock Origin (GPLv3):** **KHÔNG sử dụng code, chỉ tham khảo định dạng rule**.
  - All 6 MV3 scriptlets (`extensions/antiads-chromium/scriptlets/s1-no-popups-target.js` through `s6-prevent-fetch.js`), the scriptlet loader (`loader.js`), the popup counter bridge (`bridge.js`), and the YouTube JSON prune hook (`src/yt-hook.js`) are original clean-room implementations authored from scratch under DriveShift's MIT license with zero lines copied from uBlock Origin or AdGuard.

---

## 3. Additional Rust Crates & Frontend Libraries in Bundle

### 3.1 Rust Workspace Crates (`Cargo.toml`)
| Crate | Version | License | Purpose |
| :--- | :---: | :--- | :--- |
| `hickory-server` / `hickory-resolver` / `hickory-proto` | `0.26.4` | MIT OR Apache-2.0 | Layer B loopback DNS sinkhole (`BlocklistZoneHandler`) |
| `tauri` / `tauri-build` / `tauri-plugin-dialog` / `tauri-plugin-opener` | `2.x` | MIT OR Apache-2.0 | Desktop application shell & tray icon |
| `windows` | `0.58` | MIT OR Apache-2.0 | Win32 API bindings (filesystem, DPAPI, EcoQoS, network) |
| `rusqlite` (bundled SQLite) | `0.32` | MIT (SQLite: Public Domain) | Local state database & WAL crash recovery |
| `tokio` | `1.41` | MIT | Async runtime for Layer B DNS server |
| `blake3` | `1.5` | CC0-1.0 OR Apache-2.0 | Fast cryptographic hash verification for relocation |
| `chacha20poly1305` / `argon2` / `sha2` / `zeroize` | `0.10` / `0.5` / `0.10` / `1.8` | MIT OR Apache-2.0 | Safe Vault encryption & SHA-256 filter cache verification |
| `rayon` / `serde` / `serde_json` / `thiserror` / `tracing` / `chrono` / `uuid` / `once_cell` / `base64` / `image` / `junction` / `kamadak-exif` | workspace | MIT OR Apache-2.0 (or BSD-2-Clause for `kamadak-exif`) | Parallel scanning, serialization, media inspection |

### 3.2 Frontend Packages (`package.json`)
- **React & React DOM** (`19.0.0`) — MIT
- **Zustand** (`5.0.3`) — MIT
- **Tailwind CSS** (`4.0.9`) — MIT
- **Lucide React** (`0.475.0`) — ISC
- **Motion** (`12.4.7`) — MIT
- **@dnd-kit/core** (`6.3.1`) — MIT
- **@tauri-apps/api**, **@tauri-apps/plugin-dialog**, **@tauri-apps/plugin-opener** (`2.2.x`) — MIT OR Apache-2.0

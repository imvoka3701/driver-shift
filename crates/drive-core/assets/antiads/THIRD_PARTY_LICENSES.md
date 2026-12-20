# Third-Party Licenses & Filter List Attribution (DriveShift Anti-Ads)

## 1. Rust Core Crates

| Crate | Version | License | Source |
| :--- | :--- | :--- | :--- |
| `adblock` (`adblock-rust`, Brave Software) | `0.13.7` | **MPL-2.0** | https://github.com/brave/adblock-rust |
| `sha2` (RustCrypto) | `0.10.9` | **MIT OR Apache-2.0** | https://github.com/RustCrypto/hashes |

> Note on MPL-2.0 (`adblock`): MPL-2.0 is a file-level copyleft license. DriveShift links `adblock` unmodified from crates.io without altering MPL-2.0 source files; full MPL-2.0 text is available at https://www.mozilla.org/en-US/MPL/2.0/.

## 2. Runtime Filter Lists (Downloaded at Runtime — NOT Committed to Repository per D6)

DriveShift does **not** bundle full third-party GPLv3 / CC BY-SA filter lists inside this MIT repository. When the user enables filter list updates (Batch B7), lists are downloaded directly to `%APPDATA%\DriveShift\antiads\lists\` with SHA-256 verification and subject to their upstream licenses:

- **EasyList & EasyPrivacy**
  - Upstream: https://easylist.to/
  - Authors: The EasyList authors
  - License: Dual-licensed under **GNU General Public License v3.0 (GPLv3)** OR **Creative Commons Attribution-ShareAlike 3.0 Unported (CC BY-SA 3.0)** (or later).
- **uBlock Origin Filter Lists (`uAssets`)**
  - Upstream: https://github.com/uBlockOrigin/uAssets
  - License: **GNU General Public License v3.0 (GPLv3)**.

## 3. Built-in Offline Baseline

- `crates/drive-core/assets/antiads/baseline_filters.txt` is self-authored for DriveShift offline initialization and deterministic CI/CLI verification (MIT License).

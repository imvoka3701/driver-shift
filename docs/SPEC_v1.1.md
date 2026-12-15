# Tài liệu Thiết kế Kỹ thuật: DriveShift (Spec v1.1 — Production Hardened)

> [!NOTE]
> **Phiên bản tài liệu:** Final Hardened Spec v1.1 (Cập nhật toàn bộ kiểm định Win32/NTFS & Zero-Data-Loss)  
> **Nền tảng mục tiêu:** Windows 10 (1809+) & Windows 11 (x64 / ARM64)  
> **Tech Stack:** Tauri v2 + Rust Core (`crates/drive-core`) + React 19 (TypeScript + Tailwind CSS v4)  
> **Phạm vi v1.0:** Di chuyển an toàn (Standard / NTFS Junction / Known Folder), Xác minh BLAKE3 hai chiều (đọc lại đĩa đích), Bảo vệ OneDrive & Reparse Tags, Phát hiện khóa tiến trình, SQLite WAL (`FULL`) + Crash Recovery idempotent, Vault & Hoàn tác 1 chạm, và Smart Disk Scanner.

---

## 1. Tổng quan & Nguyên tắc Bắt buộc (Core Invariants)

**DriveShift** là ứng dụng desktop gọn nhẹ trên Windows 10/11 giúp giải phóng dung lượng ổ đĩa (đặc biệt là ổ hệ thống `C:`) bằng cách di chuyển tệp, thư mục, dữ liệu ứng dụng và dự án lập trình sang ổ đĩa khác một cách **nhanh chóng, trực quan và không bao giờ mất dữ liệu**.

### 1.1. Bốn Nguyên tắc Bắt buộc
1. **Zero-Data-Loss & True Disk Verification:**
   - Bản gốc chỉ bị xóa sau khi bản sao tại ổ đích được **đọc lại thực tế từ đĩa đích** (sau khi flush write buffer) và đối chiếu khớp 100% về số lượng tệp, kích thước từng byte và mã băm `BLAKE3` (`source_hash == target_hash`). Không bao giờ coi hash tính trên luồng đọc RAM là bằng chứng ghi thành công.
2. **Zero-TOCTOU Atomic Swap (Chống mất dữ liệu thay đổi giữa chừng):**
   - Ở chế độ `JUNCTION`, trước khi tạo liên kết ảo, nguồn được `Rename` sang `._driveshift_bak` để **đóng băng đường dẫn gốc ngay lập tức**. Nếu có bất kỳ file nào bị tiến trình khác sửa trong lúc sao chép lượt 1, hệ thống chạy **Final Delta Sync + BLAKE3 Verify** trên chính bản đã đóng băng trước khi tạo Junction.
3. **Power-Loss Durability & Idempotent Crash Recovery:**
   - Trạng thái giao dịch và bảng manifest từng file (`job_files`) được ghi vào SQLite ở chế độ `PRAGMA journal_mode = WAL; PRAGMA synchronous = FULL;`.
   - Mọi bước trong `SWAPPING` đều có thể suy luận và phục hồi idempotent dựa trên trạng thái thực tế của hệ thống tệp khi khởi động lại sau mất điện.
4. **Quyền User thường (`asInvoker`) để bảo toàn Kéo-Thả (UIPI):**
   - Windows UIPI chặn kéo-thả từ Explorer vào app chạy quyền Admin. DriveShift luôn chạy `asInvoker`: tạo NTFS Junction, gọi `SHSetKnownFolderPath`, truy vấn `STORAGE_PROPERTY_QUERY` (mở volume handle với `dwDesiredAccess = 0`), và dùng Restart Manager đều chạy hoàn hảo không cần UAC.

---

## 2. Stack Công nghệ

### 2.1. Backend — Tauri v2 & Rust Core
| Thành phần | Crate / Công nghệ | Vai trò |
| :--- | :--- | :--- |
| **App Framework** | `tauri` v2, `tauri-plugin-dialog`, `tauri-plugin-opener` | Desktop shell dùng WebView2, native Drag & Drop (`onDragDropEvent`), IPC bảo mật. |
| **Win32 & Shell API** | `windows` (Microsoft official crate) | `SHSetKnownFolderPath`, `SHGetKnownFolderPath`, `RmStartSession`/`RmRegisterResources`/`RmGetList`, `GetDiskFreeSpaceExW`, `GetVolumeInformationW`, `DeviceIoControl` (`IOCTL_STORAGE_QUERY_PROPERTY`), `GetFileAttributesW`/`SetFileAttributesW`, `FindFirstFileW` (đọc `dwReserved0` Reparse Tag). |
| **NTFS Junction** | `junction` (hoặc wrapper `FSCTL_SET_REPARSE_POINT`) | Tạo, đọc đích và xác minh NTFS Directory Junction không cần quyền Admin. |
| **Async & Đa luồng** | `tokio`, `rayon`, `jwalk` | Quét thư mục song song, Worker Pool thích ứng SSD/HDD, `spawn_blocking` cho SQLite/Win32 I/O. |
| **Xác minh mã băm** | `blake3` (feature `rayon`) | Tính `source_blake3` khi đọc nguồn và `target_blake3` khi đọc lại từ ổ đích. |
| **Cơ sở dữ liệu** | `rusqlite` (`bundled`, `WAL` + `synchronous = FULL`) | Lưu `transfer_jobs`, `job_files`, `relocated_items`, `job_events`, `app_settings`. |
| **Tiện ích** | `serde`, `serde_json`, `uuid`, `chrono`, `thiserror`, `tracing` | Tuần tự hóa, xử lý lỗi có cấu trúc và ghi nhật ký chẩn đoán. |

### 2.2. Frontend — React 19 & UI
| Thành phần | Gói npm | Vai trò |
| :--- | :--- | :--- |
| **Core UI** | `react` 19, `typescript`, `vite` | Giao diện phản hồi tức thì, chặt chẽ kiểu dữ liệu. |
| **Styling & Motion** | `tailwindcss` v4, `clsx`, `tailwind-merge`, `motion` | Phong cách Windows 11 Fluent Design 2, Dark/Light mode, hiệu ứng mượt tương thích React 19. |
| **State & Internal DnD** | `zustand`, `@dnd-kit/core` | Quản lý trạng thái và kéo-thả nội bộ (Scanner → Thẻ Ổ Đĩa) bằng Pointer Events (không xung đột với Tauri `dragDropEnabled: true`). |
| **Biểu tượng & Bridge** | `lucide-react`, `@tauri-apps/api`, `@tauri-apps/plugin-dialog`, `@tauri-apps/plugin-opener` | Icon đồng bộ và giao tiếp IPC typed. |

---

## 3. Tính năng & Quy tắc An toàn (Safety Guardrails)

### 3.1. Ba Chế độ Di chuyển Thông minh
1. **Standard Safe Move (`STANDARD`):**
   - *Áp dụng:* File đơn lẻ, thư mục media/tài liệu độc lập, hoặc di chuyển sang ổ `exFAT`/`FAT32`.
   - *Tối ưu cùng ổ đĩa:* Nếu nguồn và đích nằm trên **cùng một volume**, thực hiện đổi con trỏ nguyên tử tức thì qua `MoveFileExW` (không cần copy lại dữ liệu).
   - *Khác ổ đĩa:* `Scan` → `Copy` → `Verify (đọc lại đĩa đích bằng BLAKE3)` → `Strip Read-Only & Delete Source`.
2. **Smart Junction Mode (`JUNCTION`):**
   - *Điều kiện bắt buộc:* Đối tượng phải là **Thư mục** (không hỗ trợ file đơn lẻ); **ổ nguồn bắt buộc là NTFS/ReFS** (nơi đặt Junction) và **ổ đích bắt buộc là NTFS** (bảo toàn ACL/metadata).
   - *Tự nhận diện:* Thư mục con trong `AppData\Roaming`, `AppData\Local` (trừ vùng cấm), thư mục dấu chấm (`.gemini`, `.nuget`, `.jdks`, `.p2`, `.cargo`...), dự án code (`.git`, `package.json`, `Cargo.toml`, `*.sln`), `AppData\Local\Programs`.
   - *Quy trình Zero-TOCTOU:* `Copy (Pass 1)` → `Verify Pass 1` → `Rename nguồn sang ._driveshift_bak` → `Final Delta Sync + Verify delta` → `Tạo NTFS Junction` → `Probe Read qua Junction` → `Cleaning (hoặc SafetyNetHold 24h)`.
3. **Known Folder Relocation (`KNOWN_FOLDER`):**
   - *Tự nhận diện:* `Downloads`, `Documents`, `Desktop`, `Videos`, `Pictures`, `Music` (đối chiếu qua `SHGetKnownFolderPath` với `KNOWNFOLDERID`).
   - *Bảo vệ OneDrive KFM:* Tự động kiểm tra đường dẫn hiện tại có nằm trong thư mục đồng bộ OneDrive hay mang cờ Cloud Sync không; nếu có sẽ **chặn** và hướng dẫn tắt sao lưu OneDrive cho thư mục đó trước.
   - *Quy trình:* `Copy` → `Verify (đọc lại đĩa đích)` → bảo toàn/tạo `desktop.ini` (`HIDDEN|SYSTEM`) + cờ `READONLY` cho thư mục đích → gọi `SHSetKnownFolderPath(folderId, 0, HANDLE(0), targetPath)` → dọn các tệp cũ bên trong thư mục gốc.

### 3.2. Bộ Bảo vệ An toàn Nâng cao
- **Vùng cấm tuyệt đối (Red Block):**
  - Gốc ổ đĩa (`C:\`, `D:\`...), `C:\Windows`, `C:\System Volume Information`, `$Recycle.Bin`, `C:\Boot`, `C:\Recovery`, `C:\ProgramData`, `pagefile.sys`, `hiberfil.sys`, `swapfile.sys`.
  - Gốc hồ sơ người dùng & hệ thống AppData: `C:\Users`, `C:\Users\<User>`, `AppData`, `AppData\Local`, `AppData\Roaming`, `AppData\LocalLow`, `AppData\Local\Microsoft\Windows`, `AppData\Local\Packages` (UWP/MSIX cần ACL AppContainer), `AppData\Local\Microsoft\WindowsApps`.
  - Thư mục của chính DriveShift (`%LOCALAPPDATA%\DriveShift`).
  - Thư mục đang đồng bộ đám mây (OneDrive / Dropbox / Google Drive) hoặc chứa file placeholder đám mây (`IO_REPARSE_TAG_CLOUD*`).
  - Đường dẫn đích nằm bên trong đường dẫn nguồn, hoặc 2 mục trong cùng hàng đợi có quan hệ cha-con chồng lấn.
  - Ổ nguồn trùng ổ đích ở chế độ `JUNCTION`; file đơn lẻ ở chế độ `JUNCTION`; ổ nguồn không phải NTFS ở chế độ `JUNCTION`.
- **Vùng cảnh báo (Amber Warning — Yêu cầu xác nhận):**
  - `C:\Program Files`, `C:\Program Files (x86)`.
  - Dữ liệu Docker/WSL (`.vhdx`).
  - Thư mục giả lập Android (`.android`, `.gradle`) khi đích là HDD cơ.
  - Ổ đích `FAT32` (chặn nếu có file ≥ 4 GiB; chỉ cho phép `STANDARD`) hoặc `exFAT` (chỉ cho phép `STANDARD`).
  - Thư mục nguồn chứa **Symlink/Junction nội bộ** (hiển thị rõ số lượng liên kết nội bộ và chính sách tái tạo/bảo toàn).
- **Chống trùng tên đích & Kiểm tra dung lượng tổng:**
  - Nếu 2 mục trong hàng đợi có cùng tên thư mục cuối (ví dụ `ProjA\node_modules` và `ProjB\node_modules`), tự động giải xung đột (`node_modules_2` hoặc lấy thêm tên thư mục cha) và kiểm tra đích chưa tồn tại dữ liệu ghi đè.
  - Kiểm tra tổng dung lượng của toàn bộ hàng đợi trên cùng một ổ đích + dự phòng an toàn tối thiểu (`max(5%, 512 MB)`).
- **Phát hiện & Đóng Tiến trình Khóa File thực tế:**
  - Kết hợp: (1) Kiểm tra tiến trình đang chạy có đường dẫn thực thi nằm trong `source_path`, (2) Gọi `Restart Manager` có chọn lọc lên các tệp dễ bị khóa (`.db`, `.sqlite`, `.ldb`, `.lock`, `.exe`, `.dll`, `.log`, `.vhdx`) hoặc trực tiếp lên đúng file gây `ERROR_SHARING_VIOLATION` khi `Rename`/đọc.
  - Khi bấm đóng mềm (`WM_CLOSE`), chờ tối đa 4 giây và kiểm tra lại PID. Nếu app chỉ thu xuống khay hệ thống (Zalo, Telegram) hoặc là tiến trình console (`node.exe`), báo rõ trạng thái `STILL_RUNNING` để người dùng tự tắt hoặc xác nhận đóng cưỡng bức (`TerminateProcess`).

---

## 4. Máy Trạng thái Thống nhất & Phục hồi Sau Mất Điện

### 4.1. Trạng thái Giao dịch (Đồng bộ 1-1 giữa State Machine & SQLite)
`QUEUED` → `PREFLIGHT` → (`BLOCKED` | `COPYING`) → (`PAUSED` ↔ `COPYING`) → `VERIFYING` → `SWAPPING` → (`ROLLING_BACK` → `REVERTED` | `CLEANING` → (`SAFETY_HOLD` → `COMPLETED` | `COMPLETED`)).  
Trạng thái lỗi đầu cuối: `FAILED_COPY`, `FAILED_VERIFY`, `CANCELLED`.

### 4.2. Ma trận Phục hồi Idempotent sau Crash / Mất điện
Khi ứng dụng khởi động, truy vấn SQLite tìm job chưa ở trạng thái đầu cuối:

| Trạng thái DB lúc Crash | Trạng thái Thực tế trên Đĩa | Hành động Phục hồi An toàn |
| :--- | :--- | :--- |
| `COPYING` / `PAUSED` / `VERIFYING` | `source_path` nguyên vẹn; `target_path` có dữ liệu dở dang | Cho phép **Resume** (dựa vào `job_files` manifest) hoặc **Cancel & dọn `target_path`**. |
| `SWAPPING` (trước Rename) | `source_path` là thư mục thật; `backup_temp_path` chưa tồn tại | An toàn tuyệt đối — cho phép **Resume Swap** hoặc **Rollback** (dọn `target_path`). |
| `SWAPPING` (sau Rename, chưa tạo Junction) | `source_path` không tồn tại; `backup_temp_path` tồn tại | **Resume**: tiếp tục Final Delta Sync & tạo Junction; hoặc **Rollback**: rename `backup_temp_path` → `source_path`. |
| `SWAPPING` (đã tạo Junction) | `source_path` là Junction trỏ đúng `target_path`; `backup_temp_path` tồn tại | Xác minh đọc qua Junction thành công → chuyển sang `CLEANING` / `SAFETY_HOLD`; nếu Rollback thì xóa Junction và rename `backup_temp_path` → `source_path`. |
| `CLEANING` | Junction/Known Folder đã hoàn tất; `backup_temp_path` còn sót | Tiếp tục dọn sạch `backup_temp_path` (gỡ cờ Read-Only trước) → `COMPLETED`. |

---

## 5. Cơ sở Dữ liệu SQLite (`%LOCALAPPDATA%\DriveShift\state.db`)

Cấu hình bắt buộc khi mở kết nối:
```sql
PRAGMA journal_mode = WAL;
PRAGMA synchronous = FULL;
PRAGMA foreign_keys = ON;
PRAGMA busy_timeout = 5000;
```

### Các bảng chính:
1. **`transfer_jobs`**: Thông tin giao dịch (`id`, `source_path`, `target_path`, `mode`, `verify_level`, `keep_safety_backup`, `status`, `total_files`, `total_bytes`, `copied_files`, `copied_bytes`, `verified_files`, `verified_bytes`, `backup_temp_path`, `known_folder_guid`, `error_code`, `error_message`, `created_at`, `updated_at`).
2. **`job_files`**: Manifest & checkpoint cấp tệp (`job_id`, `relative_path`, `entry_kind` (`FILE`|`DIR`|`SYMLINK`|`JUNCTION`), `size_bytes`, `mtime_secs`, `file_attributes`, `source_blake3`, `target_blake3`, `reparse_target`, `status` (`PENDING`|`COPIED`|`VERIFIED`|`SKIPPED`|`FAILED`)).
3. **`relocated_items`**: Danh sách mục đang hoạt động trong Vault (`id`, `job_id`, `original_path`, `current_target_path`, `link_type`, `known_folder_guid`, `size_bytes`, `health_status`, `moved_at`).
4. **`job_events`**: Nhật ký sự kiện kiểm toán (`id`, `job_id`, `level`, `stage`, `message`, `timestamp`).
5. **`app_settings`**: Cấu hình người dùng dạng key-value (`key`, `value`, `updated_at`).

---

## 6. Hợp đồng IPC (Tauri v2 Commands & Events)

### 6.1. Commands (`invoke`)
- **Ổ đĩa & Kiểm tra:** `get_drives`, `inspect_drop_fast` (trả kết quả tức thì + chạy tính dung lượng bất đồng bộ), `check_locks`, `close_locking_apps`.
- **Hàng đợi & Thực thi:** `enqueue_jobs`, `remove_job`, `clear_queued_jobs`, `start_queue`, `pause_job`, `resume_job`, `cancel_job`.
- **Crash Recovery & Safety Backup:** `get_interrupted_jobs`, `recover_interrupted_job` (`RESUME` | `ROLLBACK`), `purge_safety_backup`.
- **Vault & Hoàn tác:** `list_relocated`, `recheck_vault_health`, `relink_relocated_item` (cập nhật đích khi ổ rời đổi ký tự ổ), `restore_item`.
- **Smart Disk Scanner:** `scan_drive`, `cancel_scan`.
- **Cài đặt:** `get_settings`, `update_settings`.

### 6.2. Events (`listen` / Webview Native)
- Native Tauri v2: `getCurrentWebview().onDragDropEvent(...)` (`enter` / `over` / `drop` / `leave`).
- `drop:size_updated`: Cập nhật dung lượng & số file bất đồng bộ cho mục vừa kéo-thả.
- `transfer:progress`, `transfer:stage_changed`, `transfer:blocked`, `transfer:completed`, `transfer:failed`.
- `scanner:progress`, `scanner:completed`, `scanner:cancelled`.

---

## 7. Cấu trúc Dự án

```text
DriveShift/
├── Cargo.toml                       # Cargo Workspace (drive-core + src-tauri)
├── docs/SPEC_v1.1.md                # Đặc tả kỹ thuật chính thức
├── crates/
│   └── drive-core/                  # Thư viện lõi Rust thuần (unit & fault-injection testable)
│       ├── Cargo.toml
│       └── src/
│           ├── lib.rs
│           ├── error.rs             # DriveShiftError (thiserror)
│           ├── models.rs            # DriveInfo, TransferJob, JobFile, RelocatedItem...
│           ├── db/                  # SQLite WAL FULL migrations & repository
│           ├── win_api/             # Safe Win32 wrappers (extended_path, drives, reparse, locks, junction, known_folder, fs_ops)
│           ├── safety/              # Red Block, Amber Warning, OneDrive KFM, collision & space guard
│           ├── engine/              # Copier, BLAKE3 disk verifier, Zero-TOCTOU swap, rollback, recovery, orchestrator
│           └── scanner/             # Smart Disk Scanner (jwalk + phân loại)
├── src-tauri/                       # Tauri v2 desktop wrapper (Phase tiếp theo)
└── src/                             # React 19 + Tailwind v4 Frontend (Phase tiếp theo)
```

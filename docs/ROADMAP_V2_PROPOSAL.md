# Đề Xuất Chiến Lược Mở Rộng Sản Phẩm — DriveShift V1.5 → V2.5

> **Mục tiêu:** Chuyển hóa **DriveShift** từ một *"tiện ích di chuyển thư mục an toàn dùng 1 lần"* thành **nền tảng quản trị & tối ưu dung lượng ổ đĩa toàn diện cho Windows** — có lợi thế cạnh tranh rõ rệt, giải quyết đúng nỗi đau thực tế của nhiều tệp người dùng, giữ vững triết lý **100% Rust Offline (0 đồng chi phí hạ tầng/AI)** và **Zero-Data-Loss**.

---

## 1. Chẩn đoán thẳng thắn: Vì sao V1.0 chưa đủ đột phá?

Bản **V1.0** đã xây xong phần khó nhất về mặt kỹ thuật lõi: động cơ Rust thuần, xác minh đọc lại đĩa BLAKE3 (`2.24 GB/s`), Zero-TOCTOU NTFS Junction, SQLite WAL phục hồi sau mất điện, chạy quyền User thường (`asInvoker`) và giao diện mượt. Tuy nhiên, xét ở góc độ sản phẩm thương mại, V1.0 đang có **4 giới hạn lớn**:

| Giới hạn của V1.0 | Hệ quả trên thị trường |
| :--- | :--- |
| **1. Tính phản ứng thụ động (1-time utility)** | Người dùng chỉ mở app khi ổ `C:` đã đỏ lòm, chuyển xong vài thư mục rồi quên luôn trong nhiều tháng → tỷ lệ giữ chân (retention) thấp, khó truyền miệng. |
| **2. Người dùng phải tự biết thư mục nào nặng & an toàn** | 85% người dùng Windows không biết dữ liệu iPhone Backup, WSL2/Docker VHDX, model AI (Ollama/HuggingFace), Steam/Epic/Riot hay Cache dựng phim nằm ở đâu trong `AppData`. |
| **3. Ma sát thao tác & rào cản niềm tin ban đầu** | Phải mở app riêng để chuyển 1 thư mục (chưa có menu chuột phải Explorer); chưa ký số Code Signing nên dính cảnh báo xanh Windows SmartScreen; mới chỉ có tiếng Việt (tự bó hẹp thị trường). |
| **4. Chỉ có đúng 1 động tác "Di chuyển"** | Khi ổ `C:` đầy, thực tế người dùng cần kết hợp **3 hành động**: *Di chuyển sang ổ khác* (giữ nguyên dữ liệu), *Dọn rác an toàn* (cache/temp), và *Gộp tệp trùng lặp* (dedup). |

### Khoảng trống thị trường (Market Gap) mà DriveShift có thể chiếm lĩnh

| Đối thủ hiện tại | Điểm mạnh | Điểm yếu chí mạng | Cơ hội cho DriveShift |
| :--- | :--- | :--- | :--- |
| **WizTree / TreeSize** | Quét toàn ổ 2 TB trong 1 giây, treemap trực quan | Chỉ cho xem & xóa, **không thể di chuyển ứng dụng hay giữ liên kết** | Kết hợp trực quan hóa dung lượng + **1 chạm di chuyển an toàn** |
| **FolderMove / Steam Mover / SymMover** | Tạo NTFS Junction miễn phí | Giao diện cũ kỹ, **không BLAKE3, không chống mất điện, hay làm hỏng app/OneDrive** | Đè bẹp bằng **UX hiện đại + Zero-Data-Loss + App Presets tự nhận diện** |
| **CCleaner / BleachBit / Storage Sense** | Dọn tệp tạm quen thuộc | Chỉ dọn được 1–5 GB rác, **bất lực trước 50–200 GB game, app, WSL2, model AI** | Giải phóng **hàng chục tới hàng trăm GB** nhờ chuyển ổ thông minh + dọn rác chọn lọc |
| **CleanMyMac (macOS)** | Trải nghiệm "chăm sóc máy" cao cấp, dễ dùng | Chỉ có trên macOS — **Windows chưa có sản phẩm tương đương gọn nhẹ & đáng tin** | Định vị là **"Trợ lý quản trị dung lượng chuẩn mực cho Windows 10/11"** |

---

## 2. 6 Trụ Cột Đột Phá Để Mở Rộng Sản Phẩm

```mermaid
flowchart LR
    V1["DriveShift v1.0\n(Lõi Rust Zero-Data-Loss)"]
    V1 --> P1["1. App Ecosystem Presets\n(1-Click không cần tìm đường dẫn)"]
    V1 --> P2["2. Explorer & Tray Guardian\n(Tích hợp sâu Windows)"]
    V1 --> P3["3. Storage Intelligence\n(Treemap + Dedup + Growth Diff)"]
    V1 --> P4["4. Reinstall Survival Kit\n(Khôi phục Vault sau cài lại Win)"]
    V1 --> P5["5. Storage Autopilot\n(Luật tự động 100% Offline)"]
    V1 --> P6["6. Global Trust & Dist\n(i18n + SignPath + Winget + CLI)"]
```

---

### Trụ cột 1: Smart App & Ecosystem Presets — *"Không cần biết thư mục nằm ở đâu"* (Tác động cao nhất)

Thay vì bắt người dùng tự lục `AppData`, xây dựng một **Bộ nhận diện hệ sinh thái ứng dụng (Offline Recipe Engine)** viết bằng cấu hình `profiles.toml` mở rộng được từ cộng đồng. Ngay khi mở app, tab **"Khám phá nhanh"** tự động quét Registry/Manifest và hiện danh sách ứng dụng nặng có thật trên máy kèm **icon thật + mức độ an toàn + nút chuyển 1 chạm**.

**5 nhóm "sát thủ ăn ổ C:" có sức hút truyền thông cực mạnh:**

1. **Local AI Models Hub (Cơn khát mới 2025–2026):** Tự phát hiện thư mục model của **Ollama** (`~/.ollama/models`), **LM Studio**, **HuggingFace Cache** (`~/.cache/huggingface`), **ComfyUI / Stable Diffusion** — thường ngốn **20–150 GB** trên ổ `C:`. Hỗ trợ chuyển an toàn bằng Junction hoặc cập nhật biến môi trường chuẩn (`OLLAMA_MODELS`, `HF_HOME`) mà không cần quyền Admin.
2. **WSL2 & Docker Desktop VHDX Relocator (Nỗi đau số 1 của Dev Windows):** Docker Desktop và Ubuntu/WSL2 mặc định lưu tệp ảnh đĩa ảo `ext4.vhdx` khổng lồ (`30–120 GB`) ngay trong `%LOCALAPPDATA%`. DriveShift tự thực hiện quy trình chuẩn: `wsl --shutdown` → sao chép & kiểm chứng BLAKE3 sang `D:` → cập nhật khóa `HKCU\Software\Microsoft\Windows\CurrentVersion\Lxss\{GUID}\BasePath` (quyền User thường, không cần Admin!).
3. **iPhone / iPad Local Backup Relocator (Tệp người dùng phổ thông rất lớn):** iTunes / Apple Devices mặc định khóa cứng bản sao lưu iPhone (`40–150 GB`) tại `%APPDATA%\Apple Computer\MobileSync\Backup` và Apple không cho đổi ổ trong cài đặt. DriveShift giải quyết trong **1 cú bấm**.
4. **Game Launcher Smart Relocator:** Tự đọc `libraryfolders.vdf` (Steam), `LauncherInstalled.dat` (Epic Games), manifest của Riot / HoYoverse / EA / Ubisoft — hiện trực tiếp từng tựa game nặng kèm dung lượng để chuyển sang ổ `D:`/`E:` mà không bị mất save hay phải tải lại.
5. **Creative & Dev Tooling Presets:** Adobe Media Cache (`Premiere`, `After Effects`), DaVinci Resolve Cache, Blender Assets, Unity/Unreal DerivedDataCache, Android SDK/AVD, Gradle/Maven/Cargo/NuGet/pnpm, Zalo/Telegram/Discord media cache.

> **Lợi thế kỹ thuật:** Hoàn toàn offline, không cần server AI, dễ mở rộng bằng Pull Request từ cộng đồng trên GitHub (giống mô hình `winget-pkgs`).

---

### Trụ cột 2: Tích hợp sâu hệ điều hành — Explorer Context Menu & System Tray Guardian

Giảm ma sát từ *"mở app → tìm thư mục → kéo vào"* xuống còn **1 cú chuột phải**:

- **Menu chuột phải Windows Explorer (`asInvoker`, không cần Admin):** Ghi vào `HKCU\Software\Classes\Directory\shell\DriveShift`. Người dùng bấm chuột phải vào bất kỳ thư mục nào → chọn **"Chuyển sang ổ D: với DriveShift"** → mở cửa sổ **Quick-Shift Mini** gọn nhẹ (hiện dung lượng, kiểm tra tiến trình đang khóa, 1 nút xác nhận).
- **System Tray Guardian (Tùy chọn bật/tắt, tiêu thụ < 8 MB RAM):**
  - Tự theo dõi dung lượng trống ổ `C:`. Khi xuống dưới ngưỡng cài đặt (ví dụ `< 15%` hoặc `< 20 GB`), bắn thông báo Windows Toast: *"Ổ C: chỉ còn 14 GB. Phát hiện 3 mục mới phình thêm 26 GB — Bấm để chuyển sang D:"*.
  - Lắng nghe sự kiện cắm/rút ổ cứng (`WM_DEVICECHANGE`): Khi người dùng cắm lại ổ cứng rời USB nhưng Windows cấp nhầm chữ cái ổ (`E:` thành `F:`), DriveShift tự hiện thông báo **1 chạm Relink toàn bộ Vault** trên ổ đó!

---

### Trụ cột 3: Storage Cockpit & Intelligence — *"Hiểu rõ ổ C: đang phình vì cái gì"*

Nâng cấp tab **Quét dung lượng** thành trung tâm phân tích lưu trữ thực sự để cạnh tranh trực tiếp với WizTree + CCleaner nhưng an toàn hơn nhiều:

1. **Biểu đồ Treemap tương tác + Hành động kép ("Chuyển ổ" vs "Dọn rác"):**
   - Hiển thị trực quan các khối chiếm dung lượng như WizTree (bổ sung tùy chọn chế độ **MFT Direct Scan** khi người dùng chủ động cấp quyền tạm để quét toàn ổ 2 TB trong ~1 giây).
   - Với từng mục, phân loại rõ:
     - **Nên chuyển sang ổ khác** (dữ liệu cần giữ: game, app, video, dự án).
     - **Có thể dọn sạch an toàn** (chỉ đưa vào Recycle Bin hoặc dọn cache tái tạo được: Shader Cache, Crash Dumps, `node_modules` / `target` dự án cũ > 60 ngày không đụng tới, bộ đệm trình duyệt/npm/pip).
2. **Dòng thời gian biến động dung lượng (*"Tuần qua ổ C: đầy thêm vì cái gì?"*):**
   - Lưu snapshot dung lượng các thư mục cấp cao vào `state.db` mỗi ngày (~50 KB/tháng).
   - Trả lời câu hỏi gây ức chế nhất của người dùng Windows: *"Hôm qua trống 35 GB, sao nay còn 12 GB?"* bằng danh sách chênh lệch tức thì (`+14.2 GB: Ollama`, `+6.8 GB: Downloads`, `+2.1 GB: Premiere Cache`).
3. **Trình tìm tệp trùng lặp siêu tốc bằng BLAKE3 + Gộp bằng NTFS Hardlink:**
   - Tận dụng ngay thư viện `blake3` SIMD (`2.24 GB/s`) đang có sẵn trong `drive-core`: Lọc theo kích thước → băm nhanh 4 KB đầu/cuối → băm toàn tệp BLAKE3 để tìm tệp trùng chính xác 100% (video tải 2 lần, bộ cài ISO, ảnh sao chép trùng).
   - **Tính năng độc đáo:** Với các bản trùng nằm trên cùng một phân vùng NTFS, cho phép **"Gộp bằng NTFS Hardlink"** — giảm dung lượng chiếm đĩa về còn 1 bản duy nhất nhưng cả 2 đường dẫn vẫn mở đọc bình thường!

---

### Trụ cột 4: Reinstall Windows Survival Kit — *"Cài lại Windows không mất 300 GB dữ liệu đã chuyển"* (Tính năng dễ viral)

**Nỗi đau chưa ai giải quyết:** Khi người dùng đã chuyển 200–300 GB game, phần mềm, dự án vào `D:\DriveShift_Vault` rồi đến lúc phải **cài lại Windows (Format ổ C:)** hoặc đổi máy mới, toàn bộ các Junction trên ổ `C:` sẽ biến mất.

**Giải pháp đột phá:**
- Tự động duy trì một tệp manifest di động gọn nhẹ `D:\DriveShift_Vault\.driveshift-vault.json` ngay bên trong ổ đích (chỉ lưu cấu trúc ánh xạ tương đối + loại liên kết, không lưu dữ liệu nhạy cảm).
- Sau khi cài mới Windows, người dùng chỉ cần cài DriveShift → chọn **"Gắn lại Kho cũ (Import Vault)"** → trỏ vào `D:\DriveShift_Vault` → DriveShift tự kiểm tra từng thư mục, tự tạo lại toàn bộ Junction & Known Folder trong **2 giây**!
- Kèm tính năng **Post-Move Smoke Check**: Sau khi chuyển 1 ứng dụng, có nút *"Mở thử ứng dụng"* — theo dõi trong 15 giây xem app có crash (`Event ID 1000/1001`) hay không; nếu có bất thường, bật ngay nút **"Hoàn tác 1 chạm về ổ C:"**.

---

### Trụ cột 5: Storage Autopilot (Luật tự động hóa 100% Offline)

Biến DriveShift từ công cụ dùng 1 lần thành **trợ lý chạy nền giữ ổ C: không bao giờ đầy lại** — sử dụng bộ luật xác định (deterministic rules) không tốn chi phí AI:

- *Ví dụ luật 1:* "Tự động nhắc (hoặc tự chuyển) các tệp trong `Downloads` lớn hơn `500 MB` và không mở trong `14 ngày` sang `D:\Archive\Downloads`."
- *Ví dụ luật 2:* "Khi thư mục bộ đệm (`Adobe Cache`, `Gradle`, `HuggingFace`) vượt quá `10 GB`, hiện thông báo chuyển 1 chạm."
- *Ví dụ luật 3:* "Tự động kiểm tra sức khỏe toàn bộ Vault mỗi tuần và dọn các bản dự phòng 24h (`__driveshift_old`) khi ứng dụng đã chạy ổn định."
- Mọi thao tác tự động vẫn tuân thủ tuyệt đối quy trình **BLAKE3 verify + SQLite WAL + không đụng tệp đang mở**.

---

### Trụ cột 6: Phá bỏ rào cản niềm tin & Phủ sóng toàn cầu (Chi phí 0 đồng)

| Hạng mục | Giải pháp cụ thể | Tác động thực tế |
| :--- | :--- | :--- |
| **Xóa bỏ cảnh báo Windows SmartScreen** | Đăng ký **SignPath Foundation** (chương trình ký số Code Signing **miễn phí 100%** cho dự án mã nguồn mở trên GitHub) + build tự động bằng GitHub Actions. | Gỡ bỏ rào cản mất niềm tin lớn nhất khi người dùng mới tải `.msi` / `.exe`. |
| **Đa ngôn ngữ (Tiếng Việt + English)** | Tích hợp `i18n` gọn nhẹ (JSON nội bộ) cho cả App và Website, tự nhận ngôn ngữ Windows. | Mở rộng tệp người dùng từ Việt Nam ra thị trường quốc tế (`r/Windows11`, `r/pcmasterrace`, GitHub Trending, Product Hunt). |
| **Phân phối qua trình quản lý gói chuẩn** | Đưa lên **Microsoft `winget`** (`winget install DriveShift.DriveShift`), **Scoop** và kích hoạt **Tauri Auto-Updater** (ký bằng khóa Ed25519). | Tăng mạnh độ uy tín với lập trình viên, IT và giúp người dùng luôn có bản vá mới nhất. |
| **Công cụ dòng lệnh `driveshift-cli.exe`** | Đóng gói CLI mỏng gọi trực tiếp `drive-core` (`scan`, `move`, `verify`, `restore`, `vault repair --json`). | Mở khóa tệp người dùng DevOps, quản trị hệ thống (IT Admin) và tự động hóa script. |

---

## 3. Lộ Trình Triển Khai Đề Xuất (Ưu tiên ROI cao nhất trước)

Để tránh ôm đồm và ra mắt được từng cột mốc rõ rệt thu hút người dùng ngay:

| Giai đoạn | Tên phiên bản | Tính năng cốt lõi | Thời gian ước tính | Giá trị cạnh tranh mang lại |
| :--- | :--- | :--- | :---: | :--- |
| **Phase 1** | **v1.5 — Smart Presets & Global Trust** | 1. **App Ecosystem Presets** (AI Models, WSL2/Docker, iPhone Backup, Steam/Epic/Riot, Creative/Dev)<br>2. **Menu chuột phải Windows Explorer** + cửa sổ Quick-Shift<br>3. **Song ngữ Anh – Việt (`i18n`)**<br>4. **GitHub Actions CI + SignPath Code Signing + `winget`** | 3 – 4 tuần | Biến DriveShift thành công cụ **dễ dùng cho cả người không rành kỹ thuật**, xóa SmartScreen và mở cửa thị trường quốc tế. |
| **Phase 2** | **v2.0 — Storage Cockpit & Survival Kit** | 1. **Treemap tương tác + Hành động kép** (*Chuyển ổ* vs *Dọn rác an toàn*)<br>2. **Drive Growth Timeline** (*"Ổ C: đầy thêm vì cái gì tuần qua?"*)<br>3. **BLAKE3 Duplicate Finder + Gộp NTFS Hardlink**<br>4. **Reinstall Windows Survival Kit** (Import Vault 1 chạm sau cài lại Win) | 4 – 6 tuần | Tạo **lợi thế độc quyền** (không đối thủ nào trên Windows kết hợp đủ 4 tính năng này cùng Zero-Data-Loss). |
| **Phase 3** | **v2.5 — Autopilot & Pro Ecosystem** | 1. **System Tray Guardian** (cảnh báo `C:` thấp + tự bắt sự kiện USB `WM_DEVICECHANGE` Relink)<br>2. **Storage Autopilot** (bộ luật tự động hóa offline)<br>3. **`driveshift-cli.exe`** + Post-Move Crash Check<br>4. *(Tùy chọn)* Tauri Auto-Updater | 3 – 4 tuần | Giữ chân người dùng lâu dài hằng tháng, xây hệ sinh thái hoàn chỉnh. |

---

## 4. Gợi ý Mô Hình Tăng Trưởng & Thương Mại Hóa (Không áp lực chi phí server)

Vì toàn bộ sản phẩm chạy **100% Offline trên máy người dùng**, chi phí vận hành gần như bằng **0 đồng**. Bạn có 2 hướng đi rất khỏe:

1. **Hướng 1 — Open-Source Brand First (Khuyên dùng giai đoạn v1.5 → v2.0):**
   - Miễn phí 100% toàn bộ tính năng để tối đa hóa lượng cài đặt, sao GitHub (target 1.000+ stars), bài review trên Reddit/YouTube/Tinhte/Voz và nhận chứng chỉ Code Signing miễn phí từ SignPath.
   - Mở nút **GitHub Sponsors / Buy Me a Coffee** ngay trong mục Cài đặt (nhẹ nhàng, không làm phiền).
2. **Hướng 2 — Open-Core (Khi đạt > 10.000 người dùng hoạt động ở v2.0+):**
   - **Bản Miễn phí mãi mãi (MIT):** Di chuyển không giới hạn, BLAKE3 verify, phục hồi mất điện, Presets cơ bản, Hoàn tác 1 chạm, Menu chuột phải.
   - **Bản Pro (Mua đứt 1 lần \$9–\$15, không thu phí tháng):** Storage Autopilot, Biểu đồ lịch sử tăng trưởng ổ đĩa, Gộp tệp trùng Hardlink, Bộ khôi phục Vault khi đổi máy/cài lại Windows, Xuất báo cáo cho IT.

---

## 5. Bước đi ngay lập tức được khuyến nghị

Nếu bắt tay làm **Phase 1 (v1.5)** ngay bây giờ, thứ tự triển khai mang lại hiệu ứng *"wow"* nhanh nhất cho người dùng là:

1. **Làm trước tiên:** **App Ecosystem Presets Engine** trong `crates/drive-core/src/presets/` (tự phát hiện Steam/Epic/Riot, Ollama/LM Studio/HuggingFace, WSL2/Docker VHDX, iPhone Backup, Adobe/CapCut/Gradle/Android SDK) + tab **"Gợi ý thông minh"** ngay trên giao diện chính.
2. **Làm thứ hai:** **Menu chuột phải Windows Explorer** (`HKCU` không cần Admin) + chế độ mở nhanh `--shift <path>`.
3. **Làm thứ ba:** **Song ngữ EN/VI** + **GitHub Actions đóng gói tự động & nộp hồ sơ SignPath.io** để gỡ cảnh báo SmartScreen.

> Khi bạn chốt hướng ưu tiên (chọn triển khai toàn bộ Phase 1 hay chọn 1–2 tính năng mũi nhọn làm trước), chúng ta sẽ viết đặc tả kỹ thuật `SPEC_v1.5.md` chi tiết cho `drive-core` và bắt tay vào code ngay.

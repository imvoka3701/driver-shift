# DriveShift Anti-Ads — Hướng dẫn Publish Extension lên Store (Zero Developer Mode)

Tài liệu này hướng dẫn phát hành tiện ích `extensions/antiads-chromium` lên **Chrome Web Store** (phí \$5 một lần, có thể chọn chế độ **Unlisted** nếu không muốn hiện công khai) và **Microsoft Edge Add-ons Store** (miễn phí \$0) để DriveShift tự động đăng ký khóa Registry `update_url` trên máy người dùng (giống cách IDM/McAfee hoạt động — **không cần Developer Mode, không giải nén `.zip`**).

---

## 1. Gói đóng gói sẵn chuẩn Store

Chạy lại bất kỳ lúc nào sau khi cập nhật extension:

```powershell
powershell -ExecutionPolicy Bypass -File d:\DriverShift\scripts\build-store-packages.ps1
```

Script tự động **gỡ trường `"key"` khỏi `manifest.json`** (Chrome Web Store & Edge Store từ chối gói còn chứa `"key"` dev) và xuất 2 file sẵn sàng tải lên:

- `dist/store/driveshift-antiads-chrome-web-store-0.1.0.zip`
- `dist/store/driveshift-antiads-edge-addons-0.1.0.zip`

---

## 2. Đăng tải & lấy Store Extension ID (32 ký tự `[a-p]`)

### Chrome Web Store (Chrome, Brave, Cốc Cốc)
1. Đăng nhập [Chrome Web Store Developer Dashboard](https://chrome.google.com/webstore/devconsole) (phí đăng ký developer \$5 một lần).
2. Chọn **Add new item** → tải lên `dist/store/driveshift-antiads-chrome-web-store-0.1.0.zip`.
3. Điền mô tả quyền:
   - `declarativeNetRequest`: Chặn URL quảng cáo và tracker cục bộ.
   - `scripting`: Ẩn khung quảng cáo (cosmetic) và cắt metadata quảng cáo trên YouTube.
   - `nativeMessaging`: Đồng bộ trạng thái bật/tắt với ứng dụng DriveShift trên Windows.
   - `storage`, `alarms`: Lưu trạng thái bật/tắt và heartbeat cục bộ.
4. Chọn **Visibility**: `Public` hoặc `Unlisted` → Submit duyệt.
5. Ghi lại **Chrome Store Extension ID** (32 ký tự, ví dụ `abcdef...`).

### Microsoft Edge Add-ons Store (Miễn phí \$0)
1. Đăng nhập [Microsoft Partner Center — Edge Add-ons](https://partner.microsoft.com/dashboard/microsoftedge).
2. Tạo tiện ích mới → tải lên `dist/store/driveshift-antiads-edge-addons-0.1.0.zip`.
3. Ghi lại **Edge Store Extension ID** (32 ký tự).

---

## 3. Kích hoạt Tự động nạp Extension không cần Developer Mode trong DriveShift

Khi đã có Store ID, bạn có **2 cách** kích hoạt (không cần sửa code):

### Cách 1 — Nhúng cứng vào bản build phát hành `.msi`
Đặt biến môi trường trước khi chạy `npx tauri build --bundles msi`:

```powershell
$env:DRIVESHIFT_CHROME_STORE_ID = "<32-char-chrome-store-id>"
$env:DRIVESHIFT_EDGE_STORE_ID   = "<32-char-edge-store-id>"
```

### Cách 2 — Cấu hình runtime (hoặc gọi IPC `antiads_sync_store_extension`)
Ghi tệp `%APPDATA%\DriveShift\antiads\store_ids.json`:

```json
{
  "chrome_web_store_id": "<32-char-chrome-store-id>",
  "edge_addons_id": "<32-char-edge-store-id>"
}
```

Ngay khi người dùng trượt **"Bật khiên"** trong DriveShift, hệ thống tự động:
1. Ghi `HKCU\Software\Google\Chrome\Extensions\<id>\update_url = https://clients2.google.com/service/update2/crx` (và Brave, Cốc Cốc).
2. Ghi `HKCU\Software\Microsoft\Edge\Extensions\<id>\update_url = https://edge.microsoft.com/extensionwebstorebase/v1/crx`.
3. Bổ sung `chrome-extension://<id>/` vào Native Messaging `extra_origins.json`.
4. Trình duyệt tự tải extension chính chủ từ Store và hiện popup **1 nút "Bật tiện ích"** — **0% Developer Mode**.
5. Khi gỡ cài đặt DriveShift (`--antiads-uninstall-cleanup`), toàn bộ khóa Registry + CA + System Proxy được dọn sạch 100%.

# DriveShift Anti-Ads — RULED OUT (`RULED_OUT.md`)

Tài liệu khoá các giả định đã bị bằng chứng thực nghiệm phủ định và các thành phần nằm ngoài phạm vi bảo vệ. Mọi báo cáo, tài liệu kỹ thuật, UI copy và phiên làm việc sau **cấm** lặp lại hoặc đề xuất lại các mục dưới đây.

---

## 1. Chứng chỉ Local Root CA & Giới hạn 398 ngày (Item 3.1 / L27)

> Giới hạn 398 ngày của Chromium KHÔNG áp dụng cho leaf ký bởi local root
> (đã đo: Chrome accept leaf 1.460 ngày, cert_status=0). Vì vậy KHÔNG được
> dùng 'ERR_CERT_VALIDITY_TOO_LONG' làm lý do kỹ thuật trong bất kỳ báo cáo
> hay copy nào. Việc đặt 366 ngày là hygiene tự chọn, không phải bắt buộc.

- Bằng chứng thực nghiệm (`[ran]` P0.8-CONT C11c, `task-7048`): `C11C_RESULT[LEAF_1460D]` trên Google Chrome headed thật với `DriveShift Local YouTube Filter CA` trong `CurrentUser\Root` trả `status=200`, `securityState="secure"`, NetLog `CERT_VERIFIER_JOB` ghi `"cert_status":0`, `"is_issued_by_known_root":false`.

---

## 2. Giao thức HTTP/3 (QUIC) qua HTTP CONNECT Proxy

- Qua WinINET HTTP `CONNECT` proxy (`127.0.0.1:49217`), Chrome/Edge không tunnel QUIC/UDP:443 mà đàm phán TCP/HTTP/2 (`NETSTAT_UDP_443=0`, `CHROME_CDP_H3_QUIC_RESPONSES=0`).
- **Cấm** ghi `"giữ nguyên H2/H3"` trong comment, tài liệu hay UI.

---

## 3. Process nền ngoài phạm vi bảo vệ của WinINET System Proxy (Item 5.4 / L29)

WinINET System Proxy user-mode chỉ áp dụng cho trình duyệt và ứng dụng Windows đọc `HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings` trên kết nối mới. Các process hệ thống / ứng dụng native dùng socket trực tiếp sau đây nằm **NGOÀI PHẠM VI** (cấm tuyên bố `"chặn toàn máy"` / `"mọi ứng dụng"` / `"all apps"` / `"system-wide"`):

- `svchost.exe` — Windows system services (Windows Update, telemetry, NCSI, CryptSvc...)
- `warp-svc.exe` — Cloudflare WARP tunnel daemon (mở socket trực tiếp ra Cloudflare edge)
- `nvcontainer.exe` — NVIDIA Driver / Container background service
- `language_server.exe` — IDE / developer language server dùng gRPC/TLS trực tiếp
- `msedgewebview2.exe` — WebView2 runtime giữ kết nối nền hoặc socket mở trước khi bật proxy
- `Telegram.exe` — Ứng dụng nhắn tin desktop dùng MTProto/TCP socket riêng (trừ khi cấu hình proxy thủ công trong app)
- `MpDefenderCoreService.exe` — Windows Defender Core Service (kết nối trực tiếp dịch vụ bảo mật Microsoft)
- Kết nối TCP đã `ESTABLISHED` **trước** thời điểm bật khiên trên mọi trình duyệt (chỉ kết nối mới sau khi `InternetSetOptionW` refresh mới đi qua `127.0.0.1:49217`)

---

## 4. Các quyết định kiến trúc đã loại từ các batch trước (B1–P0.8)

- Không bundle file `.txt` EasyList/EasyPrivacy/uAssets vào git (D6).
- Không dùng `requireAdministrator` trong PE manifest (giữ `asInvoker`, D2).
- Không dùng `2×host` wildcard entries trong `BlocklistZoneHandler` (tốn `+23.11 MB` RAM; D8.2 chốt Option 2 `1×host` + parent-walk).
- Không dùng `TcpStream::connect((host, port))` tuần tự không có Happy Eyeballs dưới Cloudflare WARP (gây timeout `12s` cho Google/YouTube IPv6 SYN drop).
- Không thả `OwnedSemaphorePermit` trước khi tunnel `CONNECT`/MITM kết thúc (đã thay bằng `Arc<ActiveConnGuard>` + watchdog phân tách `overload` vs `permit_leak_detected`).
- Không khẳng định `"Lớp B hoạt động"` khi Cloudflare WARP đang bật (`warp_dns_active=true`).
- **P0.10 (vĩnh viễn, L33–L44):** Cấm tin vào WAL chỉ hồi phục khi user mở lại app (`L39`); cấm bật `ProxyEnable=1` khi chưa có `driveshift-watchdog.exe` chạy độc lập ngoài process tree (`L33`); cấm bật proxy auto-start lúc boot (`L43`); cấm trả HTTP `503` khi watchdog chết (`L44`); cấm chạy test bật proxy trên máy thật của user/leader (`L41`).

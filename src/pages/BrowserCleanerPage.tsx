import { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  Database,
  FolderOpen,
  Globe,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  Square,
} from "lucide-react";
import { PageMascotHero } from "../components/MascotHeroStage";
import {
  IosAppIcon,
  IosListRow,
  IosSection,
  IosSegmentedControl,
  IosSwitch,
} from "../components/ios/IosPrimitives";
import { cn, formatBytes } from "../lib/format";
import { useLanguage } from "../lib/i18n";
import { AnimatedBytesText } from "../lib/motionPresets";
import { api } from "../lib/tauri";
import { useAppStore } from "../stores/useAppStore";

type BrowserTab = "clean" | "audit";

export function BrowserCleanerPage() {
  const lang = useLanguage();
  const isEn = lang === "en";

  const report = useAppStore((s) => s.browserReport);
  const token = useAppStore((s) => s.browserToken);
  const scanning = useAppStore((s) => s.browserScanning);
  const cleaning = useAppStore((s) => s.browserCleaning);
  const lastResult = useAppStore((s) => s.browserLastResult);
  const audit = useAppStore((s) => s.browserAudit);
  const auditLoading = useAppStore((s) => s.browserAuditLoading);

  const scanBrowsers = useAppStore((s) => s.scanBrowsers);
  const cancelActiveBrowserScan = useAppStore((s) => s.cancelActiveBrowserScan);
  const runBrowserClean = useAppStore((s) => s.runBrowserClean);
  const runBrowserSecurityAudit = useAppStore((s) => s.runBrowserSecurityAudit);

  const [tab, setTab] = useState<BrowserTab>("clean");
  const [safeCacheOn, setSafeCacheOn] = useState<Record<string, boolean>>({});
  const [privacyOn, setPrivacyOn] = useState<Record<string, boolean>>({});

  useEffect(() => {
    if (!report && !scanning) {
      void scanBrowsers();
    }
  }, [report, scanning, scanBrowsers]);

  useEffect(() => {
    if (tab === "audit" && !audit && !auditLoading) {
      void runBrowserSecurityAudit();
    }
  }, [tab, audit, auditLoading, runBrowserSecurityAudit]);

  useEffect(() => {
    if (!report) return;
    const nextSafe: Record<string, boolean> = {};
    const nextPrivacy: Record<string, boolean> = {};
    for (const b of report.browsers) {
      nextSafe[b.browserId] = true;
      nextPrivacy[b.browserId] = false;
    }
    setSafeCacheOn(nextSafe);
    setPrivacyOn(nextPrivacy);
  }, [report]);

  const selectionSummary = useMemo(() => {
    const itemPaths: string[] = [];
    const vacuumPaths: string[] = [];
    let bytes = 0;

    for (const browser of report?.browsers ?? []) {
      const wantSafe = safeCacheOn[browser.browserId] ?? true;
      const wantPrivacy = privacyOn[browser.browserId] ?? false;

      for (const item of browser.items) {
        if (item.kind === "CACHE_DIR" && wantSafe) {
          itemPaths.push(item.path);
          bytes += item.sizeBytes;
        } else if (item.kind === "SQLITE_VACUUM" && wantSafe) {
          vacuumPaths.push(item.path);
        } else if (
          (item.kind === "HISTORY_DB" || item.kind === "COOKIES_DB") &&
          wantPrivacy
        ) {
          itemPaths.push(item.path);
          bytes += item.sizeBytes;
        }
      }
    }

    return { itemPaths, vacuumPaths, bytes };
  }, [report, safeCacheOn, privacyOn]);

  const handleCleanNow = async () => {
    if (
      selectionSummary.itemPaths.length === 0 &&
      selectionSummary.vacuumPaths.length === 0
    ) {
      return;
    }
    await runBrowserClean({
      itemPaths: selectionSummary.itemPaths,
      vacuumPaths: selectionSummary.vacuumPaths,
      useRecycleBin: true,
    });
  };

  return (
    <div className="space-y-5">
      <PageMascotHero
        variant="browser"
        state={scanning || cleaning || auditLoading ? "scanning" : "idle"}
        eyebrow={
          isEn
            ? "Vivaldi · Chrome · Edge · Brave · Firefox · SQLite VACUUM"
            : "Vivaldi · Chrome · Edge · Brave · Firefox · Nén SQLite"
        }
        title={
          isEn
            ? "Browser Cleaner & SQLite Speedup"
            : "Dọn Trình duyệt & Tối ưu SQLite"
        }
        subtitle={
          isEn
            ? "Safely clear browser caches and defragment SQLite databases — passwords, logins, and bookmarks are strictly shielded."
            : "Dọn bộ đệm trình duyệt & tối ưu tốc độ cơ sở dữ liệu SQLite — bảo vệ tuyệt đối mật khẩu, phiên đăng nhập và dấu trang."
        }
        actions={
          tab === "clean" ? (
            scanning ? (
              <button
                type="button"
                onClick={() => void cancelActiveBrowserScan()}
                className="inline-flex items-center gap-1.5 rounded-[9px] bg-[var(--danger-soft)] px-3.5 py-2 text-[12.5px] font-semibold text-[var(--danger)]"
              >
                <Square className="h-3.5 w-3.5" />
                <span>{isEn ? "Stop" : "Dừng"}</span>
              </button>
            ) : (
              <button
                type="button"
                onClick={() => void scanBrowsers()}
                className="btn-ios-secondary rounded-[8px] px-3.5 py-2 text-[12.5px] font-medium"
              >
                {isEn ? "Rescan" : "Quét lại"}
              </button>
            )
          ) : (
            <button
              type="button"
              disabled={auditLoading}
              onClick={() => void runBrowserSecurityAudit()}
              className="btn-ios-secondary rounded-[8px] px-3.5 py-2 text-[12.5px] font-medium"
            >
              {isEn ? "Re-audit" : "Kiểm tra lại"}
            </button>
          )
        }
      >
        <IosSegmentedControl<BrowserTab>
          value={tab}
          onChange={setTab}
          options={[
            { id: "clean", label: isEn ? "Clean & Optimize" : "Dọn dẹp & Tối ưu" },
            {
              id: "audit",
              label: isEn ? "Extensions & Home" : "Tiện ích & Trang chủ",
            },
          ]}
        />
      </PageMascotHero>

      {/* TAB 1: CLEAN & SQLITE VACUUM */}
      {tab === "clean" && (
        <div className="space-y-5">
          {/* Hero Action Card */}
          <section className="surface-hero-glass rounded-2xl p-5 flex flex-wrap items-center justify-between gap-4">
            <div className="space-y-1">
              <p className="text-[12.5px] font-medium text-[var(--text-muted)]">
                {isEn
                  ? "Safe browser cache & SQLite optimization"
                  : "Dung lượng bộ đệm sẵn sàng dọn an toàn"}
              </p>
              <p className="text-[30px] font-bold leading-none tracking-tight text-[var(--text-primary)]">
                <AnimatedBytesText bytes={selectionSummary.bytes} />
              </p>
              <p className="text-[12.5px] text-[var(--text-secondary)] tabular-nums">
                {selectionSummary.vacuumPaths.length}{" "}
                {isEn
                  ? "SQLite database(s) ready for safe VACUUM defrag"
                  : "cơ sở dữ liệu SQLite sẵn sàng nén gọn tăng tốc"}
              </p>
            </div>

            <button
              type="button"
              disabled={
                scanning ||
                cleaning ||
                !token ||
                (selectionSummary.itemPaths.length === 0 &&
                  selectionSummary.vacuumPaths.length === 0)
              }
              onClick={() => void handleCleanNow()}
              className="btn-ios-primary inline-flex items-center gap-2 px-5 py-3 text-[14px]"
            >
              <Sparkles className="h-4 w-4" />
              <span>
                {cleaning
                  ? isEn
                    ? "Cleaning..."
                    : "Đang dọn..."
                  : isEn
                    ? "Clean & Optimize"
                    : "Dọn & Tối ưu ngay"}
              </span>
            </button>
          </section>

          {/* Running Browser Safe Warning Banner */}
          {(report?.runningBrowsers ?? []).length > 0 && (
            <div className="surface-card flex items-start gap-3 rounded-2xl bg-[var(--warn-soft)] px-4 py-3.5 text-[var(--warn)]">
              <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" />
              <div className="text-[13px] leading-snug">
                <p className="font-semibold">
                  {(report?.runningBrowsers ?? []).join(", ")}{" "}
                  {isEn ? "currently running" : "đang mở"}
                </p>
                <p className="mt-0.5 text-[var(--text-secondary)]">
                  {isEn
                    ? "Close running browsers before optimizing so SQLite VACUUM can defrag databases safely without skipping."
                    : "Hãy đóng trình duyệt đang chạy trước khi bấm dọn để tối ưu cơ sở dữ liệu SQLite trọn vẹn (DriveShift tự động bỏ qua tệp đang mở để tránh lỗi hồ sơ)."}
                </p>
              </div>
            </div>
          )}

          {/* Hard Password & Bookmark Protection Pill */}
          <div className="surface-card flex items-center gap-3 rounded-2xl px-4 py-3">
            <ShieldCheck className="h-4 w-4 shrink-0 text-[var(--ok)]" />
            <p className="text-[12.5px] text-[var(--text-secondary)]">
              {isEn
                ? "Saved passwords (Login Data) and Bookmarks are permanently locked in Rust core and will never be deleted."
                : "Mật khẩu đã lưu (Login Data) và Dấu trang (Bookmarks) được khóa cứng bảo vệ trong lõi Rust — tuyệt đối không bao giờ bị xóa."}
            </p>
          </div>

          {/* Last Result */}
          {lastResult && (
            <div className="surface-card flex items-center gap-3 rounded-2xl px-4 py-3.5">
              <IosAppIcon color="green">
                <CheckCircle2 className="h-4 w-4" />
              </IosAppIcon>
              <div className="min-w-0 flex-1">
                <p className="text-[14px] font-semibold text-[var(--text-primary)]">
                  {isEn
                    ? `Freed ${formatBytes(lastResult.freedBytes + lastResult.vacuumSavedBytes)} · ${lastResult.vacuumedDbs} DB(s) optimized`
                    : `Đã giải phóng ${formatBytes(lastResult.freedBytes + lastResult.vacuumSavedBytes)} · tối ưu ${lastResult.vacuumedDbs} CSDL SQLite`}
                </p>
                {lastResult.skippedRunning > 0 && (
                  <p className="text-[12.5px] text-[var(--warn)]">
                    {isEn
                      ? `Safely skipped ${lastResult.skippedRunning} item(s) belonging to open browsers.`
                      : `Đã bỏ qua an toàn ${lastResult.skippedRunning} mục do trình duyệt vẫn đang mở.`}
                  </p>
                )}
              </div>
            </div>
          )}

          {/* Per-Browser Grouped Profile Sections */}
          {(report?.browsers ?? []).length === 0 ? (
            <div className="surface-card rounded-2xl py-10 text-center text-[14px] text-[var(--text-secondary)]">
              {scanning
                ? isEn
                  ? "Scanning installed browser profiles..."
                  : "Đang quét hồ sơ Vivaldi, Chrome, Edge, Brave, Firefox..."
                : isEn
                  ? "No supported browser profiles found."
                  : "Chưa phát hiện hồ sơ trình duyệt nào trên máy."}
            </div>
          ) : (
            (report?.browsers ?? []).map((browser) => {
              const hasPrivacyItems = browser.items.some(
                (i) => i.kind === "HISTORY_DB" || i.kind === "COOKIES_DB"
              );
              const privacyChecked = Boolean(privacyOn[browser.browserId]);
              return (
                <IosSection
                  key={browser.browserId}
                  title={`${browser.browserName} · ${browser.profileCount} ${isEn ? "profile(s)" : "hồ sơ"}`}
                  action={
                    browser.isRunning ? (
                      <span className="rounded-full bg-[var(--warn-soft)] px-2.5 py-0.5 text-[11px] font-semibold text-[var(--warn)]">
                        {isEn ? "Running" : "Đang mở"}
                      </span>
                    ) : (
                      <span className="text-[11.5px] font-medium text-[var(--ok)]">
                        {isEn ? "Ready" : "Sẵn sàng"}
                      </span>
                    )
                  }
                >
                  <IosListRow
                    icon={
                      <IosAppIcon color="orange">
                        <Database className="h-4 w-4" />
                      </IosAppIcon>
                    }
                    title={
                      isEn
                        ? "Web Cache, GPU Cache & SQLite Speedup (Safe)"
                        : "Cache, GPU Cache & Tối ưu SQLite (An toàn)"
                    }
                    subtitle={
                      isEn
                        ? `${browser.vacuumDbCount} database(s) verified with PRAGMA integrity_check before swapping`
                        : `Dọn bộ đệm vào Thùng rác & nén gọn ${browser.vacuumDbCount} CSDL có sao lưu dự phòng`
                    }
                    value={formatBytes(browser.safeReclaimableBytes)}
                    onClick={() =>
                      setSafeCacheOn((prev) => ({
                        ...prev,
                        [browser.browserId]: !(prev[browser.browserId] ?? true),
                      }))
                    }
                    trailing={
                      <IosSwitch
                        checked={safeCacheOn[browser.browserId] ?? true}
                        onChange={(next) =>
                          setSafeCacheOn((prev) => ({
                            ...prev,
                            [browser.browserId]: next,
                          }))
                        }
                        ariaLabel={`${browser.browserName} Safe Cache`}
                      />
                    }
                  />

                  {hasPrivacyItems && (
                    <IosListRow
                      icon={
                        <IosAppIcon color="gray">
                          <Globe className="h-4 w-4" />
                        </IosAppIcon>
                      }
                      title={
                        isEn
                          ? "Browsing History & Cookies (May sign out)"
                          : "Lịch sử & Cookies theo dõi (Có thể đăng xuất web)"
                      }
                      subtitle={
                        privacyChecked ? (
                          <span className="text-[var(--warn)]">
                            {isEn
                              ? "Enabled — you may need to sign back into websites."
                              : "Đang bật — các trang web đã đăng nhập có thể yêu cầu đăng nhập lại."}
                          </span>
                        ) : isEn ? (
                          "Off by default to keep your active sessions signed in"
                        ) : (
                          "Tắt mặc định để giữ nguyên phiên đăng nhập web của bạn"
                        )
                      }
                      onClick={() =>
                        setPrivacyOn((prev) => ({
                          ...prev,
                          [browser.browserId]: !prev[browser.browserId],
                        }))
                      }
                      trailing={
                        <IosSwitch
                          checked={privacyChecked}
                          onChange={(next) =>
                            setPrivacyOn((prev) => ({
                              ...prev,
                              [browser.browserId]: next,
                            }))
                          }
                          ariaLabel={`${browser.browserName} Privacy`}
                        />
                      }
                    />
                  )}
                </IosSection>
              );
            })
          )}
        </div>
      )}

      {/* TAB 2: EXTENSIONS & HOMEPAGE SECURITY AUDIT */}
      {tab === "audit" && (
        <div className="space-y-5">
          {/* Homepage Audit */}
          <IosSection
            title={
              isEn
                ? "Homepage & Search Hijack Check"
                : "Kiểm tra Trang chủ & Công cụ tìm kiếm"
            }
          >
            {!audit || audit.homepages.length === 0 ? (
              <div className="px-5 py-8 text-center text-[14px] text-[var(--text-secondary)]">
                {auditLoading
                  ? isEn
                    ? "Auditing browser preferences..."
                    : "Đang kiểm tra cấu hình trang chủ trình duyệt..."
                  : isEn
                    ? "No browser homepage settings found."
                    : "Chưa tìm thấy cấu hình trang chủ trình duyệt."}
              </div>
            ) : (
              audit.homepages.map((hp, idx) => (
                <IosListRow
                  key={`${hp.browserName}-${hp.profileName}-${idx}`}
                  icon={
                    <IosAppIcon color={hp.suspicious ? "red" : "green"}>
                      {hp.suspicious ? (
                        <ShieldAlert className="h-4 w-4" />
                      ) : (
                        <ShieldCheck className="h-4 w-4" />
                      )}
                    </IosAppIcon>
                  }
                  title={`${hp.browserName} (${hp.profileName})`}
                  subtitle={
                    <span className="block truncate">
                      {hp.homepage ? `${hp.homepage} · ` : ""}
                      {isEn ? hp.noteEn : hp.noteVi}
                    </span>
                  }
                  trailing={
                    <span
                      className={cn(
                        "rounded-full px-2.5 py-0.5 text-[11px] font-semibold",
                        hp.suspicious
                          ? "bg-[var(--danger-soft)] text-[var(--danger)]"
                          : "bg-[var(--ok-soft)] text-[var(--ok)]"
                      )}
                    >
                      {hp.suspicious
                        ? isEn
                          ? "Review"
                          : "Cần xem"
                        : isEn
                          ? "Safe"
                          : "An toàn"}
                    </span>
                  }
                />
              ))
            )}
          </IosSection>

          {/* Extension Permissions Audit */}
          <IosSection
            title={
              isEn
                ? `Installed Extensions (${audit?.extensions.length ?? 0})`
                : `Tiện ích mở rộng đã cài (${audit?.extensions.length ?? 0})`
            }
            footer={
              isEn
                ? "Extensions requesting <all_urls>, cookies, or webRequest can read content across websites. Review unfamiliar items and remove them inside your browser."
                : "Các tiện ích xin quyền <all_urls>, cookies hoặc webRequest có thể đọc dữ liệu trên mọi trang web. Hãy mở thư mục hoặc gỡ tiện ích lạ trực tiếp trong trình duyệt."
            }
          >
            {!audit || audit.extensions.length === 0 ? (
              <div className="px-5 py-8 text-center text-[14px] text-[var(--text-secondary)]">
                {auditLoading
                  ? isEn
                    ? "Scanning extension manifests..."
                    : "Đang rà soát quyền hạn tiện ích mở rộng..."
                  : isEn
                    ? "No Chromium extensions detected."
                    : "Không phát hiện tiện ích mở rộng nào cần rà soát."}
              </div>
            ) : (
              audit.extensions.map((ext) => {
                const isHigh = ext.riskLevel.toUpperCase() === "HIGH";
                return (
                  <IosListRow
                    key={`${ext.browserName}-${ext.extensionId}`}
                    icon={
                      <IosAppIcon color={isHigh ? "orange" : "gray"}>
                        {isHigh ? (
                          <AlertTriangle className="h-4 w-4" />
                        ) : (
                          <Globe className="h-4 w-4" />
                        )}
                      </IosAppIcon>
                    }
                    title={
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="truncate font-semibold">{ext.name}</span>
                        <span className="text-[11.5px] text-[var(--text-muted)]">
                          v{ext.version}
                        </span>
                        {isHigh && (
                          <span className="rounded-full bg-[var(--warn-soft)] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--warn)]">
                            {isEn ? "Broad permissions" : "Quyền truy cập rộng"}
                          </span>
                        )}
                      </div>
                    }
                    subtitle={
                      <span className="block truncate">
                        {ext.browserName} ·{" "}
                        {ext.sensitivePermissions.length > 0
                          ? ext.sensitivePermissions.join(", ")
                          : isEn
                            ? "Standard permissions"
                            : "Quyền tiêu chuẩn"}
                      </span>
                    }
                    trailing={
                      <button
                        type="button"
                        onClick={() => void api.openPathInExplorer(ext.path)}
                        className="btn-ios-secondary inline-flex items-center gap-1 px-3 py-1.5 text-[12px]"
                      >
                        <FolderOpen className="h-3.5 w-3.5" />
                        <span>{isEn ? "Folder" : "Mở"}</span>
                      </button>
                    }
                  />
                );
              })
            )}
          </IosSection>
        </div>
      )}
    </div>
  );
}

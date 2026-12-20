import type {
  AppBootstrapInfo,
  AutoShutdownRequest,
  AutoShutdownStatus,
  AutopilotRule,
  BoostApplyRequest,
  BoostMode,
  BoostPlan,
  BoostRestoreReport,
  BoostSessionRecord,
  BrowserCleanReport,
  BrowserCleanRequest,
  BrowserCleanResult,
  BrowserSecurityAudit,
  ContextMenuDetails,
  DetectedPreset,
  DevArtifactPurgeResult,
  DevArtifactScanReport,
  DnsApplyResult,
  DnsFlushResult,
  DnsPreset,
  DnsStatusReport,
  DriveAndSecurityHealthReport,
  DriveInfo,
  DriveOptimizeResult,
  DriverBackupResult,
  EcoQosToggleResult,
  GameDiscoveryReport,
  HardwareDriverReport,
  InstallManifestRecord,
  InstalledAppInfo,
  InstalledAppsReport,
  LeftoverScanReport,
  LiveSystemSnapshot,
  LockInspectionReport,
  MultiDriveDiagnosisReport,
  ParsedIntent,
  PasswordStrengthReport,
  RecycleBinSummary,
  RecycledItemSummary,
  RecycledRestoreResult,
  RecyclePurgeResult,
  RegistryUndoSnapshot,
  RelocatedItem,
  RuleEvaluationReport,
  SafeCacheCandidate,
  SafeSystemTweak,
  SafeVaultEntry,
  SafeVaultStatus,
  ShellContextMenuEntry,
  ShredResult,
  SignedAutopilotPlan,
  SignedBrowserCleanReport,
  SignedDevArtifactReport,
  SignedGameDiscoveryReport,
  SignedLeftoverReport,
  SignedLockInspectionReport,
  SignedPhotoScanReport,
  SignedRecycleBinSummary,
  SignedShredInspection,
  SignedSoftwareUpdateReport,
  SignedSurgicalRepairReport,
  SignedUninstallFollowupReport,
  SignedXrayReport,
  SoftwareUpdateExecution,
  SoftwareUpdateReport,
  SolveGoalRequest,
  StartupEntry,
  StartupInventory,
  SurgicalRepairReport,
  SurgicalRepairResult,
  UninstallLeftoverCleanResult,
  UnlockRequest,
  UnlockResult,
  VaultDecryptResult,
  VaultEncryptResult,
  VaultInitResult,
  WindowsStartupDetails,
} from "../types";

export function isTauriRuntime(): boolean {
  return (
    typeof window !== "undefined" &&
    ("__TAURI_INTERNALS__" in window || "__TAURI__" in window)
  );
}

const GB = 1024 ** 3;
const MB = 1024 ** 2;

const PREVIEW_DRIVES: DriveInfo[] = [
  {
    letter: "C",
    rootPath: "C:\\",
    label: "Windows SSD",
    fileSystem: "NTFS",
    driveKind: "SSD",
    totalBytes: 512 * GB,
    freeBytes: 38 * GB,
    isSystemDrive: true,
    supportsJunction: true,
    volumeSerial: 0x63f53cb0,
  },
  {
    letter: "D",
    rootPath: "D:\\",
    label: "Data NVMe",
    fileSystem: "NTFS",
    driveKind: "SSD",
    totalBytes: 1000 * GB,
    freeBytes: 642 * GB,
    isSystemDrive: false,
    supportsJunction: true,
    volumeSerial: 0x91a24e11,
  },
];

let previewSettings = {
  defaultTargetRoot: "D:\\DriveShift_Vault",
  defaultVerifyLevel: "BLAKE3" as const,
  defaultKeepSafetyBackup: false,
  theme: "light" as "system" | "light" | "dark",
  language: "vi" as "vi" | "en",
  minimizeToTray: true,
};

const PREVIEW_BOOTSTRAP: AppBootstrapInfo = {
  appVersion: "5.0.0-p1",
  dbPath: "C:\\Users\\Demo\\AppData\\Local\\DriveShift\\state.db",
  userProfilePath: "C:\\Users\\Demo",
  localAppDataPath: "C:\\Users\\Demo\\AppData\\Local",
  roamingAppDataPath: "C:\\Users\\Demo\\AppData\\Roaming",
  settings: previewSettings,
};

const PREVIEW_RELOCATED: RelocatedItem[] = [
  {
    id: "rel-preview-1",
    jobId: "job-1",
    originalPath: "C:\\Users\\Demo\\.gradle",
    currentTargetPath: "D:\\DriveShift_Vault\\.gradle",
    linkType: "JUNCTION",
    knownFolderGuid: null,
    sizeBytes: 14.2 * GB,
    healthStatus: "HEALTHY",
    movedAt: new Date(Date.now() - 86_400_000 * 3).toISOString(),
  },
  {
    id: "rel-preview-2",
    jobId: "job-2",
    originalPath: "C:\\Users\\Demo\\AppData\\Local\\CapCut",
    currentTargetPath: "D:\\DriveShift_Vault\\CapCut",
    linkType: "JUNCTION",
    knownFolderGuid: null,
    sizeBytes: 18.6 * GB,
    healthStatus: "HEALTHY",
    movedAt: new Date(Date.now() - 86_400_000 * 7).toISOString(),
  },
];

const PREVIEW_RULES: AutopilotRule[] = [
  {
    id: "rule-low-c-space",
    kind: "LOW_DRIVE_SPACE",
    nameVi: "Canh dung lượng trống ổ C:",
    nameEn: "Watch System Drive C: Free Space",
    descriptionVi: "Nhắc dọn dẹp sớm khi dung lượng trống ổ C: tụt xuống thấp.",
    descriptionEn: "Notify early when C: free space drops below your threshold.",
    enabled: true,
    thresholdBytes: 25 * GB,
    minAgeDays: 0,
    targetRoot: "D:\\DriveShift_Vault",
    lastTriggeredAt: null,
    updatedAt: new Date().toISOString(),
  },
  {
    id: "rule-heavy-dev-ai-cache",
    kind: "HEAVY_CACHE_THRESHOLD",
    nameVi: "Phát hiện bộ đệm ứng dụng phình to",
    nameEn: "Detect Heavy App & Media Caches",
    descriptionVi: "Báo khi bộ đệm đồ họa, AI hoặc công cụ lập trình tăng đột biến.",
    descriptionEn: "Alert when creative, AI, or developer caches spike.",
    enabled: true,
    thresholdBytes: 5 * GB,
    minAgeDays: 0,
    targetRoot: "D:\\DriveShift_Vault",
    lastTriggeredAt: null,
    updatedAt: new Date().toISOString(),
  },
  {
    id: "rule-cold-downloads",
    kind: "COLD_DOWNLOADS",
    nameVi: "Gom tệp Downloads cũ không mở",
    nameEn: "Archive Old Untouched Downloads",
    descriptionVi: "Đề xuất chuyển tệp tải về dung lượng lớn lâu ngày không dùng.",
    descriptionEn: "Suggest moving large old Downloads to secondary drive.",
    enabled: true,
    thresholdBytes: 500 * MB,
    minAgeDays: 14,
    targetRoot: "D:\\DriveShift_Vault",
    lastTriggeredAt: null,
    updatedAt: new Date().toISOString(),
  },
  {
    id: "rule-safety-net-24h",
    kind: "STALE_SAFETY_BACKUP",
    nameVi: "Nhắc dọn bản sao lưu 24 giờ",
    nameEn: "Remind to Clean 24h Safety Backups",
    descriptionVi: "Tự nhắc giải phóng bản dự phòng sau khi ứng dụng chạy ổn định.",
    descriptionEn: "Remind to free temporary safety backups after 24 hours.",
    enabled: true,
    thresholdBytes: 0,
    minAgeDays: 1,
    targetRoot: "D:\\DriveShift_Vault",
    lastTriggeredAt: null,
    updatedAt: new Date().toISOString(),
  },
];

const PREVIEW_GAMES: GameDiscoveryReport = {
  totalBytes: 88.4 * GB,
  hasSecondaryNtfsDrive: true,
  durationMs: 142,
  games: [
    {
      id: "riot-valorant-live",
      platform: "RIOT_GAMES",
      title: "VALORANT (Riot Games)",
      appId: "valorant.live",
      installPath: "C:\\Riot Games\\VALORANT\\live",
      driveLetter: "C:",
      sizeBytes: 42.6 * GB,
      fileCount: 1842,
      manifestPath:
        "C:\\ProgramData\\Riot Games\\Metadata\\valorant.live\\valorant.live.product_settings.yaml",
      anticheatName: "Riot Vanguard (giữ nguyên trên C:)",
      recommendedStrategy: "NATIVE_MANIFEST_RELOCATE",
      advisories: [
        {
          code: "RIOT_VANGUARD_SHIELDED",
          severity: "INFO",
          messageVi:
            "Riot Vanguard & Riot Client được giữ nguyên trên C:, chỉ chuyển bộ dữ liệu game và cập nhật cấu hình gốc.",
          messageEn:
            "Riot Vanguard & Riot Client stay safely on C:; only game data moves with native config sync.",
        },
      ],
    },
    {
      id: "steam-730",
      platform: "STEAM",
      title: "Counter-Strike 2",
      appId: "730",
      installPath: "C:\\Program Files (x86)\\Steam\\steamapps\\common\\Counter-Strike Global Offensive",
      driveLetter: "C:",
      sizeBytes: 45.8 * GB,
      fileCount: 3120,
      manifestPath:
        "C:\\Program Files (x86)\\Steam\\steamapps\\appmanifest_730.acf",
      anticheatName: null,
      recommendedStrategy: "NATIVE_MANIFEST_RELOCATE",
      advisories: [],
    },
  ],
};

const PREVIEW_LEFTOVERS: LeftoverScanReport = {
  scanId: "preview-leftover",
  installedSignatureCount: 164,
  totalReclaimableBytes: 1.42 * GB,
  durationMs: 210,
  candidates: [
    {
      id: "left-1",
      name: "OldVideoEditorPro",
      path: "C:\\Users\\Demo\\AppData\\Local\\OldVideoEditorPro",
      parentLabel: "AppData\\Local",
      sizeBytes: 980 * MB,
      fileCount: 412,
      staleDays: 68,
      confidence: "HIGH",
      reasonVi: "Không còn khớp ứng dụng nào trên máy · 68 ngày không thay đổi.",
      reasonEn: "No installed app match · untouched for 68 days.",
    },
    {
      id: "left-2",
      name: "LegacyAudioSuite",
      path: "C:\\Users\\Demo\\AppData\\Roaming\\LegacyAudioSuite",
      parentLabel: "AppData\\Roaming",
      sizeBytes: 440 * MB,
      fileCount: 138,
      staleDays: 42,
      confidence: "HIGH",
      reasonVi: "Không còn khớp ứng dụng nào trên máy · 42 ngày không thay đổi.",
      reasonEn: "No installed app match · untouched for 42 days.",
    },
  ],
};

const PREVIEW_PRESETS: DetectedPreset[] = [
  {
    id: "preset-ollama",
    name: "Ollama AI Models",
    category: "AI_MODELS",
    path: "C:\\Users\\Demo\\.ollama\\models",
    sizeBytes: 22.4 * GB,
    fileCount: 19,
    recommendedMode: "JUNCTION",
    safety: "RECOMMENDED",
    alreadyRelocated: false,
    junctionTarget: null,
    driveLetter: "C:",
    descriptionVi: "Các mô hình AI cục bộ nặng — chuyển sang ổ D: cực kỳ an toàn.",
    descriptionEn: "Heavy local AI models — safe to relocate to D:.",
    advisoryVi: null,
    advisoryEn: null,
  },
  {
    id: "preset-android",
    name: "Android SDK",
    category: "DEVELOPER",
    path: "C:\\Users\\Demo\\AppData\\Local\\Android\\Sdk",
    sizeBytes: 14.8 * GB,
    fileCount: 42310,
    recommendedMode: "JUNCTION",
    safety: "SAFE",
    alreadyRelocated: false,
    junctionTarget: null,
    driveLetter: "C:",
    descriptionVi: "Bộ công cụ lập trình Android — giữ nguyên đường dẫn sau khi chuyển.",
    descriptionEn: "Android development SDK — keeps original path intact.",
    advisoryVi: null,
    advisoryEn: null,
  },
];

const PREVIEW_CACHES: SafeCacheCandidate[] = [
  {
    id: "nvidia-shader",
    nameVi: "Bộ đệm đổ bóng GPU (NVIDIA / DirectX)",
    nameEn: "GPU Shader Cache (NVIDIA / DirectX)",
    category: "GPU_SHADER_CACHE",
    path: "C:\\Users\\Demo\\AppData\\Local\\NVIDIA\\DXCache",
    sizeBytes: 3.8 * GB,
    entryCount: 842,
    minAgeHours: null,
    descriptionVi: "Tự động tạo lại khi mở game hoặc ứng dụng đồ họa.",
    descriptionEn: "Automatically regenerated by Windows and GPU drivers.",
    recommendedDefault: true,
  },
];

/** Browser-only dev preview adapter (NEVER invoked when running inside real Tauri desktop app). */
export async function invokePreviewFallback<T>(
  cmd: string,
  args?: Record<string, unknown>
): Promise<T> {
  switch (cmd) {
    case "get_app_info":
      return { ...PREVIEW_BOOTSTRAP, settings: { ...previewSettings } } as T;
    case "get_drives":
      return PREVIEW_DRIVES as T;
    case "list_relocated":
      return PREVIEW_RELOCATED as T;
    case "list_jobs":
    case "get_interrupted_jobs":
    case "take_pending_shift_paths":
    case "scan_volume_relink":
    case "list_plan_sessions":
    case "verify_vault_db_integrity":
      return [] as T;
    case "get_context_menu_details":
      return {
        enabled: true,
        isEphemeralExe: false,
        exePath: "C:\\Program Files\\DriveShift\\DriveShift.exe",
      } satisfies ContextMenuDetails as T;
    case "get_windows_startup_details":
      return {
        enabled: true,
        isEphemeralExe: false,
        exePath: "C:\\Program Files\\DriveShift\\DriveShift.exe",
      } satisfies WindowsStartupDetails as T;
    case "set_context_menu_enabled":
    case "set_windows_startup_enabled":
      return Boolean(args?.enabled) as T;
    case "update_settings": {
      const next = (args?.settings ?? previewSettings) as typeof previewSettings;
      previewSettings = { ...next };
      return { ...previewSettings } as T;
    }
    case "list_autopilot_rules":
      return PREVIEW_RULES as T;
    case "update_autopilot_rule": {
      const id = String(args?.ruleId ?? "");
      const idx = PREVIEW_RULES.findIndex((r) => r.id === id);
      if (idx >= 0) {
        PREVIEW_RULES[idx] = {
          ...PREVIEW_RULES[idx],
          enabled: Boolean(args?.enabled),
          thresholdBytes: Number(args?.thresholdBytes ?? PREVIEW_RULES[idx].thresholdBytes),
          minAgeDays: Number(args?.minAgeDays ?? PREVIEW_RULES[idx].minAgeDays),
        };
      }
      return [...PREVIEW_RULES] as T;
    }
    case "evaluate_autopilot_rules":
      return {
        evaluatedAt: new Date().toISOString(),
        enabledRuleCount: PREVIEW_RULES.filter((r) => r.enabled).length,
        alerts: [],
        volumeRelinkCandidates: [],
      } satisfies RuleEvaluationReport as T;
    case "solve_storage_goal": {
      const req = (args?.request ?? {}) as SolveGoalRequest;
      const strategy = req.strategy || "BALANCED";
      const srcDrive = (req.sourceDrive || "C:").toUpperCase();
      const isDriveD = srcDrive.startsWith("D");

      const lightSteps = isDriveD
        ? []
        : [
            {
              id: "cache-nvidia",
              kind: {
                type: "CLEAN_SAFE_CACHE" as const,
                cacheId: "nvidia-shader",
                useRecycleBin: true,
              },
              titleVi: "Dọn bộ đệm đồ họa GPU & DirectX",
              titleEn: "Clean GPU & DirectX Shader Cache",
              reasonVi: "Đưa vào Thùng rác, Windows tự tạo lại khi cần.",
              reasonEn:
                "Sent to Recycle Bin; rebuilt automatically when needed.",
              path: "C:\\Users\\Demo\\AppData\\Local\\NVIDIA\\DXCache",
              reclaimableBytes: 3.8 * GB,
              safetyScore: 98,
              reversible: true,
              requiresAppClose: false,
              selected: true,
              estimatedSeconds: 2,
            },
            {
              id: "left-1",
              kind: {
                type: "CLEAN_LEFTOVER_FOLDER" as const,
                folderPath: "C:\\Users\\Demo\\AppData\\Local\\OldVideoEditorPro",
                useRecycleBin: true,
              },
              titleVi: "Dọn tàn dư ứng dụng đã gỡ (OldVideoEditorPro)",
              titleEn: "Clean uninstalled app leftover (OldVideoEditorPro)",
              reasonVi: "Không còn cài đặt trên máy · 68 ngày không sử dụng.",
              reasonEn: "No longer installed · untouched for 68 days.",
              path: "C:\\Users\\Demo\\AppData\\Local\\OldVideoEditorPro",
              reclaimableBytes: 980 * MB,
              safetyScore: 86,
              reversible: true,
              requiresAppClose: false,
              selected: true,
              estimatedSeconds: 2,
            },
          ];

      const balancedExtra = isDriveD
        ? [
            {
              id: "dev-rust-debug",
              kind: {
                type: "PURGE_DEV_ARTIFACT" as const,
                artifactPath: "D:\\Projects\\DemoApp\\target\\debug",
                markerFile: "Cargo.toml",
              },
              titleVi: "Rác biên dịch Rust target\\debug (DemoApp)",
              titleEn: "Dev build cache Rust target\\debug (DemoApp)",
              reasonVi:
                "Tệp biên dịch trung gian · Đã xác minh Cargo.toml (dựng lại dễ dàng).",
              reasonEn:
                "Intermediate build artifacts · Verified Cargo.toml (reconstructible anytime).",
              path: "D:\\Projects\\DemoApp\\target\\debug",
              reclaimableBytes: 8.6 * GB,
              safetyScore: 84,
              reversible: false,
              requiresAppClose: false,
              selected: true,
              estimatedSeconds: 4,
            },
          ]
        : [
            {
              id: "relocate-ollama",
              kind: {
                type: "RELOCATE_FOLDER" as const,
                sourcePath: "C:\\Users\\Demo\\.ollama\\models",
                targetPath: "D:\\DriveShift_Vault\\models",
                mode: "JUNCTION" as const,
                knownFolderGuid: null,
              },
              titleVi: "Chuyển Ollama AI Models sang ổ D:",
              titleEn: "Move Ollama AI Models to D:",
              reasonVi: "Giữ nguyên đường dẫn cũ, ứng dụng chạy bình thường.",
              reasonEn: "Keeps original path seamlessly via NTFS link.",
              path: "C:\\Users\\Demo\\.ollama\\models",
              reclaimableBytes: 22.4 * GB,
              safetyScore: 88,
              reversible: true,
              requiresAppClose: false,
              selected: true,
              estimatedSeconds: 35,
            },
          ];

      const maxExtra = isDriveD
        ? [
            {
              id: "recycle-bin-d",
              kind: {
                type: "EMPTY_RECYCLE_BIN" as const,
                driveRoot: "D:\\",
              },
              titleVi: "Dọn sạch Thùng rác ổ D: (42 mục)",
              titleEn: "Empty Drive D: Recycle Bin (42 item(s))",
              reasonVi: "Xóa vĩnh viễn 42 tệp đã bỏ sẵn trong Thùng rác ổ D:.",
              reasonEn: "Permanently clears 42 existing item(s) in Drive D: Recycle Bin.",
              path: "D:\\$RECYCLE.BIN",
              reclaimableBytes: 4.2 * GB,
              safetyScore: 74,
              reversible: false,
              requiresAppClose: false,
              selected: true,
              estimatedSeconds: 1,
            },
            {
              id: "wof-dir-devtools",
              kind: {
                type: "COMPRESS_FOLDER_LZX" as const,
                folderPath: "D:\\DevTools",
                algorithm: "XPRESS8K" as const,
              },
              titleVi: "Nén trong suốt tại chỗ (DevTools)",
              titleEn: "In-place NTFS compress (DevTools)",
              reasonVi:
                "Nén NTFS WOF XPRESS8K tại chỗ — không đổi đường dẫn, giải nén 1 chạm.",
              reasonEn:
                "Transparent NTFS WOF XPRESS8K compression — zero path changes, 1-click reversible.",
              path: "D:\\DevTools",
              reclaimableBytes: 6.4 * GB,
              safetyScore: 76,
              reversible: true,
              requiresAppClose: false,
              selected: true,
              estimatedSeconds: 14,
            },
          ]
        : [
            {
              id: "relocate-android-sdk",
              kind: {
                type: "RELOCATE_FOLDER" as const,
                sourcePath: "C:\\Users\\Demo\\AppData\\Local\\Android\\Sdk",
                targetPath: "D:\\DriveShift_Vault\\AndroidSdk",
                mode: "JUNCTION" as const,
                knownFolderGuid: null,
              },
              titleVi: "Chuyển Android SDK sang ổ D:",
              titleEn: "Move Android SDK to D:",
              reasonVi:
                "Giải phóng lớn — giữ nguyên liên kết công cụ lập trình.",
              reasonEn: "Major space savings while keeping dev paths intact.",
              path: "C:\\Users\\Demo\\AppData\\Local\\Android\\Sdk",
              reclaimableBytes: 14.8 * GB,
              safetyScore: 82,
              reversible: true,
              requiresAppClose: false,
              selected: true,
              estimatedSeconds: 28,
            },
            {
              id: "compress-adobe-cache",
              kind: {
                type: "COMPRESS_FOLDER_LZX" as const,
                folderPath: "C:\\Users\\Demo\\AppData\\Roaming\\Adobe\\Common",
                algorithm: "XPRESS16K" as const,
              },
              titleVi: "Nén gọn tại chỗ Adobe Media & Assets",
              titleEn: "Compress Adobe Media & Assets In-Place",
              reasonVi:
                "Nén minh bạch NTFS — giữ nguyên trên ổ C:, hoàn tác 1 chạm.",
              reasonEn:
                "Transparent NTFS compression — stays on C:, 1-tap reversible.",
              path: "C:\\Users\\Demo\\AppData\\Roaming\\Adobe\\Common",
              reclaimableBytes: 11.2 * GB,
              safetyScore: 79,
              reversible: true,
              requiresAppClose: false,
              selected: true,
              estimatedSeconds: 18,
            },
          ];

      const steps =
        strategy === "CONSERVATIVE"
          ? lightSteps
          : strategy === "MAXIMUM"
            ? [...lightSteps, ...balancedExtra, ...maxExtra]
            : [...lightSteps, ...balancedExtra];

      const total = steps.reduce((a, s) => a + s.reclaimableBytes, 0);
      const baseFree = isDriveD ? 642 * GB : 38 * GB;
      return {
        plan: {
          id: `preview-plan-${srcDrive.slice(0, 1).toLowerCase()}-${strategy.toLowerCase()}`,
          sourceDrive: srcDrive,
          targetVaultRoot: isDriveD ? "" : req.targetVaultRoot || "D:\\DriveShift_Vault",
          singleDriveMode: isDriveD,
          targetFreeBytes: req.targetFreeBytes || 25 * GB,
          currentFreeBytes: baseFree,
          projectedFreeBytes: baseFree + total,
          totalSelectedBytes: total,
          totalAvailableBytes: total,
          goalMet: true,
          strategy,
          steps,
          durationMs: 142,
        },
        executionToken: "preview.token",
        tokenExpiresInSecs: 600,
      } satisfies SignedAutopilotPlan as T;
    }
    case "execute_autopilot_plan": {
      const plan = (args?.plan ?? {}) as {
        steps?: { id: string; titleEn?: string; reclaimableBytes?: number; kind?: { type?: string } }[];
      };
      const selected = new Set((args?.selectedStepIds as string[]) ?? []);
      const steps = (plan.steps ?? []).filter((s) =>
        selected.size > 0 ? selected.has(s.id) : true
      );
      const totalReclaimedBytes = steps.reduce(
        (acc, s) => acc + (s.reclaimableBytes ?? 0),
        0
      );
      const relocatedIds = steps
        .filter((s) => s.kind?.type === "RELOCATE_FOLDER")
        .map((s) => `rel-${s.id}`);
      return {
        sessionId: `preview-session-${Date.now()}`,
        succeededCount: steps.length,
        failedCount: 0,
        cancelled: false,
        totalReclaimedBytes,
        relocatedIds,
        outcomes: steps.map((s) => ({
          stepId: s.id,
          title: s.titleEn ?? s.id,
          succeeded: true,
          reclaimedBytes: s.reclaimableBytes ?? 0,
          relocatedItemId:
            s.kind?.type === "RELOCATE_FOLDER" ? `rel-${s.id}` : null,
          error: null,
        })),
      } as T;
    }
    case "rollback_plan_session":
      return {
        sessionId: String(args?.sessionId ?? "preview-session"),
        restoredCount: 1,
        failedCount: 0,
        skippedNonRelocationCount: 0,
        errors: [],
      } as T;
    case "discover_installed_games":
      return {
        report: PREVIEW_GAMES,
        actionToken: "preview.games",
        tokenExpiresInSecs: 600,
      } satisfies SignedGameDiscoveryReport as T;
    case "discover_orphaned_leftovers":
      return {
        report: PREVIEW_LEFTOVERS,
        actionToken: "preview.leftovers",
        tokenExpiresInSecs: 600,
      } satisfies SignedLeftoverReport as T;
    case "discover_presets":
      return PREVIEW_PRESETS as T;
    case "discover_safe_caches":
      return PREVIEW_CACHES as T;
    case "scan_disk_xray":
      return {
        report: {
          scanId: "preview-xray",
          rootPath: "C:\\",
          totalFiles: 18420,
          totalDirs: 1920,
          totalBytes: 142 * GB,
          hiddenFileCount: 38,
          hiddenTotalBytes: 2.1 * GB,
          systemFileCount: 14,
          zeroByteFileCount: 19,
          emptyDirCount: 11,
          adsStreamCount: 7,
          adsTotalBytes: 42 * 1024,
          categories: [],
          topFiles: [],
          hiddenItems: [],
          adsStreams: [],
          emptyDirs: [],
          zeroByteFiles: [],
          durationMs: 420,
        },
        actionToken: "preview.xray",
        tokenExpiresInSecs: 600,
      } satisfies SignedXrayReport as T;
    case "scan_similar_photos":
      return {
        report: {
          scanId: "preview-photo",
          rootPath: "C:\\Users\\Demo\\Pictures",
          similarityLevel: "NEAR_DUPLICATE",
          scannedImages: 640,
          totalScannedBytes: 3.2 * GB,
          skippedCorruptOrBomb: 0,
          groups: [],
          totalReclaimableBytes: 0,
          blurryPhotos: [],
          screenshots: [],
          durationMs: 310,
        },
        actionToken: "preview.photo",
        tokenExpiresInSecs: 600,
      } satisfies SignedPhotoScanReport as T;
    case "parse_intent": {
      const q = String(args?.query ?? "").toLowerCase();
      if (q.includes("valorant") || q.includes("game")) {
        return {
          type: "OPEN_GAME_RELOCATOR",
          gameQuery: q.includes("valorant") ? "VALORANT" : null,
          targetDrive: q.includes("d") ? "D:" : null,
          summaryVi: "Mở chuyển Game gốc (giữ nguyên Anti-Cheat trên C:)",
          summaryEn: "Open Native Game Relocator (Anti-Cheat protected)",
        } satisfies ParsedIntent as T;
      }
      if (q.includes("ảnh") || q.includes("photo")) {
        return {
          type: "SCAN_SIMILAR_PHOTOS",
          rootPath: "Pictures",
          summaryVi: "Lọc ảnh trùng & ảnh mờ trong Pictures",
          summaryEn: "Scan similar & blurry photos in Pictures",
        } satisfies ParsedIntent as T;
      }
      return {
        type: "SOLVE_GOAL",
        targetBytes: 30 * GB,
        sourceDrive: "C:",
        strategy: "BALANCED",
        excludeTerms: [],
        summaryVi: "Lập phương án giải phóng 30 GB trên ổ C:",
        summaryEn: "Solve plan to free 30 GB on C:",
      } satisfies ParsedIntent as T;
    }
    case "get_growth_diff":
      return {
        driveRoot: "C:\\",
        scanRoot: "C:\\Users\\Demo",
        snapshotCount: 2,
        previousTakenAt: new Date(Date.now() - 86_400_000 * 7).toISOString(),
        latestTakenAt: new Date().toISOString(),
        driveDeltaUsedBytes: 4.2 * GB,
        topGrowers: [
          {
            folderPath: "C:\\Users\\Demo\\AppData\\Local\\Temp",
            name: "Temp",
            previousBytes: 1.2 * GB,
            currentBytes: 3.1 * GB,
            deltaBytes: 1.9 * GB,
            isNew: false,
          },
          {
            folderPath: "C:\\Users\\Demo\\Downloads",
            name: "Downloads",
            previousBytes: 8.4 * GB,
            currentBytes: 10.7 * GB,
            deltaBytes: 2.3 * GB,
            isNew: false,
          },
        ],
        topShrinkers: [],
      } as T;
    // Phase 5.1 preview adapters (never executed inside Tauri desktop runtime)
    case "diagnose_all_drives_fast":
      return PREVIEW_SPACE_DIAGNOSIS as T;
    case "cancel_space_audit":
    case "cancel_dev_artifact_scan":
    case "cancel_browser_scan":
      return true as T;
    case "scan_dev_build_artifacts":
      return {
        report: PREVIEW_DEV_ARTIFACTS,
        actionToken: "preview.devartifacts",
        tokenExpiresInSecs: 600,
      } satisfies SignedDevArtifactReport as T;
    case "purge_dev_artifacts_fast": {
      const paths = (args?.paths as string[] | undefined) ?? [];
      const matched = PREVIEW_DEV_ARTIFACTS.candidates.filter((c) =>
        paths.includes(c.artifactPath)
      );
      const freedBytes = matched.reduce((a, c) => a + c.sizeBytes, 0);
      const deletedFiles = matched.reduce((a, c) => a + c.fileCount, 0);
      return {
        purgedCount: matched.length,
        freedBytes,
        deletedFiles,
        blockedCount: 0,
        failures: [],
        durationMs: 380,
      } satisfies DevArtifactPurgeResult as T;
    }
    case "query_recycle_bins_all_drives":
      return {
        summary: previewRecycleSummary,
        actionToken: "preview.recycle",
        tokenExpiresInSecs: 600,
      } satisfies SignedRecycleBinSummary as T;
    case "empty_recycle_bin_drive": {
      const driveRoot = (args?.driveRoot as string | null | undefined) ?? null;
      const scope = driveRoot ?? "ALL";
      let freedBytes = 0;
      let clearedItems = 0;
      previewRecycleSummary = {
        ...previewRecycleSummary,
        drives: previewRecycleSummary.drives.map((d) => {
          if (!driveRoot || d.rootPath.toLowerCase() === driveRoot.toLowerCase()) {
            freedBytes += d.sizeBytes;
            clearedItems += d.itemCount;
            return { ...d, sizeBytes: 0, itemCount: 0 };
          }
          return d;
        }),
      };
      previewRecycleSummary.totalBytes = previewRecycleSummary.drives.reduce(
        (a, d) => a + d.sizeBytes,
        0
      );
      previewRecycleSummary.totalItems = previewRecycleSummary.drives.reduce(
        (a, d) => a + d.itemCount,
        0
      );
      return {
        scope,
        freedBytes,
        clearedItems,
      } satisfies RecyclePurgeResult as T;
    }
    case "inspect_file_locks_deep": {
      const targetPath =
        String(args?.targetPath ?? "").trim() ||
        "D:\\Projects\\RenderExport\\final_cut_4k.mp4";
      return {
        report: buildPreviewLockReport(targetPath),
        actionToken: "preview.unlock",
        tokenExpiresInSecs: 600,
      } satisfies SignedLockInspectionReport as T;
    }
    case "execute_file_unlock": {
      const req = args?.request as UnlockRequest | undefined;
      return {
        targetPath: req?.targetPath ?? "",
        closeResults: (req?.pids ?? []).map((pid) => ({
          pid,
          outcome: "CLOSED_GRACEFULLY" as const,
          message: "Closed cleanly",
        })),
        blockedCriticalPids: [],
        explorerRestarted: req?.mode === "RESTART_EXPLORER",
        remainingLocks: 0,
        followupApplied: true,
        followupMessageVi:
          req?.followup.type === "UNLOCK_AND_RECYCLE"
            ? "Đã mở khóa và đưa mục vào Thùng rác an toàn."
            : req?.followup.type === "UNLOCK_AND_RENAME"
              ? `Đã mở khóa và đổi tên thành ${req.followup.newName}.`
              : "Đã giải phóng toàn bộ tiến trình giữ khóa.",
        followupMessageEn:
          req?.followup.type === "UNLOCK_AND_RECYCLE"
            ? "Unlocked and moved safely to Recycle Bin."
            : req?.followup.type === "UNLOCK_AND_RENAME"
              ? `Unlocked and renamed to ${req.followup.newName}.`
              : "Released all locking processes.",
      } satisfies UnlockResult as T;
    }
    case "list_startup_entries":
      return {
        entries: previewStartupEntries.map((e) => ({ ...e })),
        enabledCount: previewStartupEntries.filter((e) => e.enabled).length,
        disabledCount: previewStartupEntries.filter((e) => !e.enabled).length,
        auditHistoryCount: previewStartupChanges,
      } satisfies StartupInventory as T;
    case "set_startup_entry_enabled": {
      const entryId = String(args?.entryId ?? "");
      const enabled = Boolean(args?.enabled);
      const idx = previewStartupEntries.findIndex((e) => e.id === entryId);
      if (idx >= 0 && previewStartupEntries[idx].editableAsInvoker) {
        previewStartupEntries[idx] = {
          ...previewStartupEntries[idx],
          enabled,
        };
        previewStartupChanges += 1;
        return { ...previewStartupEntries[idx] } as T;
      }
      throw new Error("Mục khởi động hệ thống HKLM chỉ hỗ trợ xem ở chế độ không cần Admin.");
    }
    case "restore_startup_defaults": {
      const count = previewStartupChanges;
      previewStartupEntries = INITIAL_PREVIEW_STARTUP.map((e) => ({ ...e }));
      previewStartupChanges = 0;
      return count as T;
    }
    case "scan_browser_profiles":
      return {
        report: PREVIEW_BROWSER_REPORT,
        actionToken: "preview.browser",
        tokenExpiresInSecs: 600,
      } satisfies SignedBrowserCleanReport as T;
    case "execute_browser_clean": {
      const req = args?.request as BrowserCleanRequest | undefined;
      const itemCount = req?.itemPaths.length ?? 0;
      const vacCount = req?.vacuumPaths.length ?? 0;
      return {
        cleanedItems: itemCount,
        vacuumedDbs: vacCount,
        freedBytes: itemCount * 420 * MB,
        vacuumSavedBytes: vacCount * 38 * MB,
        skippedRunning: 0,
        failures: [],
      } satisfies BrowserCleanResult as T;
    }
    case "audit_browser_extensions_and_homepage":
      return PREVIEW_BROWSER_AUDIT as T;
    // Phase 5.2 preview adapters (never executed inside Tauri desktop runtime)
    case "preview_boost_profile": {
      const mode = (args?.mode as BoostMode | undefined) ?? "GAME";
      return buildPreviewBoostPlan(mode) as T;
    }
    case "apply_boost_profile": {
      const req = args?.request as BoostApplyRequest | undefined;
      const mode = req?.mode ?? "GAME";
      const selected = PREVIEW_BOOST_CANDIDATES.filter((c) =>
        (req?.pids ?? []).includes(c.pid)
      );
      previewActiveBoost = {
        id: `boost-preview-${Date.now()}`,
        mode,
        prevPowerGuid: "381b4222-f694-41f0-9685-ff5bb260df2e",
        powerPlanChanged: true,
        throttledProcesses: selected.map((c) => ({
          pid: c.pid,
          name: c.name,
          originalPriority: c.originalPriority,
          ecoQosApplied: true,
        })),
        trimmedRamBytes: req?.trimRamOnce ? 480 * MB : 0,
        startedAt: new Date().toISOString(),
      };
      return { ...previewActiveBoost } as T;
    }
    case "restore_boost_session": {
      const sid = String(args?.sessionId ?? previewActiveBoost?.id ?? "boost-preview");
      const count = previewActiveBoost?.throttledProcesses.length ?? 0;
      previewActiveBoost = null;
      return {
        sessionId: sid,
        restoredProcessCount: count,
        skippedExitedCount: 0,
        powerPlanRestored: true,
      } satisfies BoostRestoreReport as T;
    }
    case "schedule_auto_shutdown": {
      const req = args?.request as AutoShutdownRequest | undefined;
      const action = req?.action ?? "SLEEP";
      const trigger = req?.trigger ?? { type: "COUNTDOWN", delaySeconds: 1800 };
      previewShutdownState = {
        active: true,
        action,
        trigger,
        remainingSeconds:
          trigger.type === "COUNTDOWN" ? trigger.delaySeconds : null,
        inFinalWarning:
          trigger.type === "COUNTDOWN" ? trigger.delaySeconds <= 60 : false,
        scheduledAt: new Date().toISOString(),
      };
      return { ...previewShutdownState } as T;
    }
    case "cancel_auto_shutdown": {
      const had = previewShutdownState.active;
      previewShutdownState = {
        active: false,
        action: null,
        trigger: null,
        remainingSeconds: null,
        inFinalWarning: false,
        scheduledAt: null,
      };
      return had as T;
    }
    case "get_auto_shutdown_status":
      return { ...previewShutdownState } as T;
    case "list_shell_context_menu_entries":
      return previewContextMenus.map((e) => ({ ...e })) as T;
    case "set_shell_context_menu_enabled": {
      const id = String(args?.entryId ?? "");
      const enabled = Boolean(args?.enabled);
      const idx = previewContextMenus.findIndex((e) => e.id === id);
      if (idx >= 0 && previewContextMenus[idx].editableAsInvoker) {
        previewContextMenus[idx] = { ...previewContextMenus[idx], enabled };
        return { ...previewContextMenus[idx] } as T;
      }
      throw new Error("Mục menu chuột phải toàn máy (HKLM) chỉ hỗ trợ xem.");
    }
    case "scan_surgical_repairs":
      return {
        report: {
          ...previewSurgicalReport,
          items: previewSurgicalReport.items.map((i) => ({ ...i })),
        },
        actionToken: "preview.surgical",
        tokenExpiresInSecs: 600,
      } satisfies SignedSurgicalRepairReport as T;
    case "apply_surgical_repairs": {
      const ids = (args?.selectedIds as string[] | undefined) ?? [];
      const matched = previewSurgicalReport.items.filter((i) =>
        ids.includes(i.id)
      );
      const regItems = matched.filter((i) => i.kind !== "BROKEN_SHORTCUT");
      const lnkItems = matched.filter((i) => i.kind === "BROKEN_SHORTCUT");
      previewSurgicalReport = {
        ...previewSurgicalReport,
        items: previewSurgicalReport.items.filter((i) => !ids.includes(i.id)),
      };
      let snap: RegistryUndoSnapshot | null = null;
      if (regItems.length > 0) {
        snap = {
          id: `reg-snap-${Date.now()}`,
          label: `Sao lưu ${regItems.length} khóa Registry HKCU`,
          regBackupPath:
            "C:\\Users\\Demo\\AppData\\Local\\DriveShift\\backups\\reg_backup.reg",
          affectedCount: regItems.length,
          createdAt: new Date().toISOString(),
          restoredAt: null,
        };
        previewRegSnapshots = [snap, ...previewRegSnapshots];
      }
      return {
        repairedShortcuts: lnkItems.length,
        repairedRegistryKeys: regItems.length,
        backupSnapshot: snap,
        errors: [],
      } satisfies SurgicalRepairResult as T;
    }
    case "list_registry_undo_snapshots":
      return previewRegSnapshots.map((s) => ({ ...s })) as T;
    case "restore_registry_snapshot": {
      const sid = String(args?.snapshotId ?? "");
      previewRegSnapshots = previewRegSnapshots.map((s) =>
        s.id === sid ? { ...s, restoredAt: new Date().toISOString() } : s
      );
      return 2 as T;
    }
    case "read_safe_system_tweaks":
      return previewSystemTweaks.map((t) => ({ ...t })) as T;
    case "apply_safe_system_tweak": {
      const id = String(args?.tweakId ?? "");
      const enabled = Boolean(args?.enabled);
      previewSystemTweaks = previewSystemTweaks.map((t) =>
        t.id === id ? { ...t, enabled } : t
      );
      return previewSystemTweaks.map((t) => ({ ...t })) as T;
    }
    case "open_windows_default_apps":
      return undefined as T;
    // Phase 5.3 preview adapters (never executed inside Tauri desktop runtime)
    case "list_installed_apps":
      return {
        apps: previewInstalledApps.map((a) => ({ ...a })),
        classicCount: previewInstalledApps.filter(
          (a) => a.source !== "STORE_UWP"
        ).length,
        storeCount: previewInstalledApps.filter((a) => a.source === "STORE_UWP")
          .length,
        monitoredCount: previewInstalledApps.filter(
          (a) => a.monitoredManifestId !== null
        ).length,
        durationMs: 145,
      } satisfies InstalledAppsReport as T;
    case "run_monitored_uninstall": {
      const app = args?.app as InstalledAppInfo | undefined;
      if (!app) throw new Error("Thiếu thông tin ứng dụng.");
      if (app.isProtectedSystem) {
        throw new Error(
          `Không được phép gỡ thành phần hệ thống được bảo vệ: ${app.name}`
        );
      }
      previewInstalledApps = previewInstalledApps.filter((a) => a.id !== app.id);
      const leftovers = [
        {
          path: `C:\\Users\\Demo\\AppData\\Local\\${app.name.replace(/\s+/g, "")}`,
          label: app.monitoredManifestId
            ? "Install Monitor (Thư mục)"
            : "AppData\\Local",
          sizeBytes: 184 * MB,
          fileCount: 312,
          fromInstallMonitor: Boolean(app.monitoredManifestId),
        },
        {
          path: `C:\\Users\\Demo\\AppData\\Roaming\\${app.name.replace(/\s+/g, "")}`,
          label: "AppData\\Roaming",
          sizeBytes: 42 * MB,
          fileCount: 48,
          fromInstallMonitor: false,
        },
      ];
      return {
        report: {
          appId: app.id,
          appName: app.name,
          uninstallerLaunched: true,
          exitCode: 0,
          leftovers,
          totalLeftoverBytes: 226 * MB,
          messageVi: `Trình gỡ ${app.name} đã kết thúc — phát hiện tàn dư sẵn sàng đưa vào Thùng rác.`,
          messageEn: `${app.name} uninstaller finished — leftover items ready for Recycle Bin review.`,
        },
        actionToken: "preview.uninstall.leftover",
        tokenExpiresInSecs: 600,
      } satisfies SignedUninstallFollowupReport as T;
    }
    case "recycle_uninstall_leftovers": {
      const paths = (args?.paths as string[] | undefined) ?? [];
      return {
        recycledCount: paths.length,
        freedBytes: paths.length * 113 * MB,
        blockedCount: 0,
        failures: [],
      } satisfies UninstallLeftoverCleanResult as T;
    }
    case "launch_monitored_installer": {
      const installerPath = String(args?.installerPath ?? "Setup.exe");
      const appName =
        String(args?.appNameHint ?? "").trim() || "Monitored Demo App";
      const rec: InstallManifestRecord = {
        id: `mon-${Date.now()}`,
        appName,
        installerPath,
        createdDirs: [
          `C:\\Users\\Demo\\AppData\\Local\\${appName.replace(/\s+/g, "")}`,
        ],
        createdShortcuts: [`C:\\Users\\Demo\\Desktop\\${appName}.lnk`],
        createdRegKeys: [
          `HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\${appName.replace(/\s+/g, "")}`,
        ],
        installedAt: new Date().toISOString(),
      };
      previewInstallManifests = [rec, ...previewInstallManifests];
      return { ...rec } as T;
    }
    case "list_install_manifests":
      return previewInstallManifests.map((m) => ({ ...m })) as T;
    case "delete_install_manifest": {
      const id = String(args?.manifestId ?? "");
      previewInstallManifests = previewInstallManifests.filter(
        (m) => m.id !== id
      );
      return undefined as T;
    }
    case "check_winget_updates":
      return {
        report: {
          ...previewWingetReport,
          packages: previewWingetReport.packages.map((p) => ({ ...p })),
        },
        actionToken: "preview.winget",
        tokenExpiresInSecs: 600,
      } satisfies SignedSoftwareUpdateReport as T;
    case "cancel_winget_operation":
      return true as T;
    case "run_winget_upgrades": {
      const ids = (args?.packageIds as string[] | undefined) ?? [];
      previewWingetReport = {
        ...previewWingetReport,
        packages: previewWingetReport.packages.filter(
          (p) => !ids.includes(p.id)
        ),
      };
      return {
        upgradedCount: ids.length,
        failedCount: 0,
        cancelled: false,
        outcomes: ids.map((packageId) => ({
          packageId,
          succeeded: true,
          exitCode: 0,
          message: `Đã cập nhật thành công ${packageId}`,
        })),
        durationMs: 420,
      } satisfies SoftwareUpdateExecution as T;
    }
    // Phase 5.4 preview adapters (never executed inside Tauri desktop runtime)
    case "get_safe_vault_status":
      return buildPreviewSafeVaultStatus() as T;
    case "assess_vault_password_strength": {
      const pw = String(args?.password ?? "");
      const len = pw.length;
      const classes = [
        /[a-z]/.test(pw),
        /[A-Z]/.test(pw),
        /\d/.test(pw),
        /[^a-zA-Z0-9]/.test(pw),
      ].filter(Boolean).length;
      const meetsMinimum = len >= 8 && classes >= 2;
      const score =
        len === 0
          ? 0
          : len < 8 || classes < 2
            ? 1
            : len >= 14 && classes >= 3
              ? 4
              : len >= 10 && classes >= 3
                ? 3
                : 2;
      const labels: [string, string][] = [
        ["Chưa nhập mật khẩu", "Empty"],
        ["Quá yếu", "Too weak"],
        ["Trung bình", "Fair"],
        ["Mạnh", "Strong"],
        ["Rất mạnh", "Very strong"],
      ];
      return {
        score,
        labelVi: labels[score][0],
        labelEn: labels[score][1],
        meetsMinimum,
        hintsVi: meetsMinimum
          ? []
          : ["Tối thiểu 8 ký tự và kết hợp ít nhất 2 nhóm chữ/số/ký tự."],
        hintsEn: meetsMinimum
          ? []
          : ["Minimum 8 characters with at least 2 character classes."],
      } satisfies PasswordStrengthReport as T;
    }
    case "init_safe_vault_password": {
      const pw = String(args?.password ?? "");
      if (pw.length < 8) {
        throw new Error("Mật khẩu phải dài ít nhất 8 ký tự.");
      }
      previewVaultInitialized = true;
      previewVaultPassword = pw;
      previewVaultRecoveryKey = "DRSH-7K4M-9X2P-W8QF-5N3V-H6CY";
      return {
        recoveryKey: previewVaultRecoveryKey,
        createdAt: new Date().toISOString(),
      } satisfies VaultInitResult as T;
    }
    case "reset_vault_password_with_recovery": {
      const rk = String(args?.recoveryKey ?? "")
        .replace(/[^a-zA-Z0-9]/g, "")
        .toUpperCase();
      const expected = previewVaultRecoveryKey
        .replace(/[^a-zA-Z0-9]/g, "")
        .toUpperCase();
      if (rk !== expected) {
        throw new Error(
          "Mã cứu hộ không đúng (xác thực Poly1305 thất bại — AEAD_AUTH_FAILED)."
        );
      }
      previewVaultPassword = String(args?.newPassword ?? "");
      previewVaultRecoveryKey = "NEWK-3P8R-6T9W-X4VM-2H7Q-Y5CD";
      return {
        recoveryKey: previewVaultRecoveryKey,
        createdAt: new Date().toISOString(),
      } satisfies VaultInitResult as T;
    }
    case "quick_lock_folder": {
      const pw = String(args?.password ?? "");
      if (!previewVaultInitialized || pw !== previewVaultPassword) {
        throw new Error("Mật khẩu Két bảo vệ không đúng (AEAD_AUTH_FAILED).");
      }
      const folderPath =
        String(args?.folderPath ?? "").trim() || "D:\\PrivateDocs\\HopDong2026";
      const entry: SafeVaultEntry = {
        id: `ql-${Date.now()}`,
        mode: "QUICK_LOCK",
        originalPath: folderPath,
        vaultPath: folderPath,
        displayName: folderPath.split(/[\\/]/).pop() || folderPath,
        sizeBytes: 312 * MB,
        blake3Original: null,
        status: "LOCKED",
        lockedAt: new Date().toISOString(),
        existsOnDisk: true,
      };
      previewVaultEntries = [entry, ...previewVaultEntries];
      return { ...entry } as T;
    }
    case "quick_unlock_folder": {
      const pw = String(args?.password ?? "");
      const id = String(args?.entryId ?? "");
      if (pw !== previewVaultPassword) {
        throw new Error("Mật khẩu Két bảo vệ không đúng (AEAD_AUTH_FAILED).");
      }
      let updated: SafeVaultEntry | null = null;
      previewVaultEntries = previewVaultEntries.map((e) => {
        if (e.id === id) {
          updated = { ...e, status: "UNLOCKED" };
          return updated;
        }
        return e;
      });
      if (!updated) throw new Error("Không tìm thấy mục Két bảo vệ.");
      return updated as T;
    }
    case "encrypt_file_to_vault": {
      const pw = String(args?.password ?? "");
      if (!previewVaultInitialized || pw !== previewVaultPassword) {
        throw new Error("Mật khẩu Két bảo vệ không đúng (AEAD_AUTH_FAILED).");
      }
      const filePath =
        String(args?.filePath ?? "").trim() ||
        "C:\\Users\\Demo\\Documents\\KeHoachTaiChinh2026.pdf";
      const id = `ev-${Date.now()}`;
      const blake3Hex =
        "9f84c2a1b7d3e056c18a2f4d9e0b1a7c3d5f8e2a4c6b9d1e0f2a3c4d5e6f7a8b";
      const entry: SafeVaultEntry = {
        id,
        mode: "ENCRYPTED_VAULT",
        originalPath: filePath,
        vaultPath: `D:\\DriveShift_Vault\\SafeVault\\${id}.dsvault`,
        displayName: filePath.split(/[\\/]/).pop() || filePath,
        sizeBytes: 18 * MB,
        blake3Original: blake3Hex,
        status: "LOCKED",
        lockedAt: new Date().toISOString(),
        existsOnDisk: true,
      };
      previewVaultEntries = [entry, ...previewVaultEntries];
      return {
        entry,
        chunksEncrypted: 288,
        blake3Hex,
        originalDeleted: Boolean(args?.deleteOriginal),
      } satisfies VaultEncryptResult as T;
    }
    case "cancel_vault_operation":
    case "cancel_shredder":
      return true as T;
    case "decrypt_file_from_vault": {
      const pw = String(args?.password ?? "");
      const id = String(args?.entryId ?? "");
      if (pw !== previewVaultPassword) {
        throw new Error("Mật khẩu Két bảo vệ không đúng (AEAD_AUTH_FAILED).");
      }
      const found = previewVaultEntries.find((e) => e.id === id);
      if (!found) throw new Error("Không tìm thấy tệp mã hóa.");
      previewVaultEntries = previewVaultEntries.map((e) =>
        e.id === id ? { ...e, status: "UNLOCKED" } : e
      );
      return {
        entryId: id,
        restoredPath: found.originalPath,
        bytesRestored: found.sizeBytes,
        blake3Hex: found.blake3Original ?? "0000",
        vaultFileRemoved: Boolean(args?.removeVaultFile),
      } satisfies VaultDecryptResult as T;
    }
    case "delete_vault_entry_record": {
      const id = String(args?.entryId ?? "");
      previewVaultEntries = previewVaultEntries.filter((e) => e.id !== id);
      return undefined as T;
    }
    case "inspect_shred_targets": {
      const paths = (args?.paths as string[] | undefined) ?? [];
      const targets = paths.map((p) => {
        const lower = p.toLowerCase();
        const blocked =
          lower.startsWith("c:\\windows") ||
          lower === "c:\\" ||
          lower.startsWith("\\\\");
        return {
          path: p,
          displayName: p.split(/[\\/]/).pop() || p,
          isDir: !p.includes("."),
          fileCount: blocked ? 0 : 1,
          sizeBytes: blocked ? 0 : 14 * MB,
          driveLetter: p.slice(0, 2).toUpperCase() || "C:",
          driveKind: "SSD" as const,
          isSsd: true,
          blocked,
          blockCode: blocked ? "SHRED_SYSTEM_BLOCKED" : null,
          blockReason: blocked
            ? "Đường dẫn hệ thống bị chặn cứng bởi Red-Block Shield."
            : null,
        };
      });
      const allowedPaths = targets.filter((t) => !t.blocked).map((t) => t.path);
      return {
        inspection: {
          targets,
          allowedPaths,
          totalFiles: targets.reduce((a, t) => a + t.fileCount, 0),
          totalBytes: targets.reduce((a, t) => a + t.sizeBytes, 0),
          anyOnSsd: allowedPaths.length > 0,
          recommendedPasses: 1,
          ssdWarningVi:
            allowedPaths.length > 0
              ? "Cảnh báo trung thực về SSD/NVMe: Ổ SSD dùng cơ chế Wear-Leveling nên bộ điều khiển có thể giữ khối flash cũ cho tới khi TRIM chạy. Nên dùng 1 lượt CSPRNG + đổi tên để bảo vệ tuổi thọ SSD."
              : null,
          ssdWarningEn:
            allowedPaths.length > 0
              ? "Honest SSD/NVMe notice: Due to SSD Wear-Leveling, old blocks may persist until TRIM runs. Use 1-pass CSPRNG + Rename to preserve SSD endurance."
              : null,
        },
        actionToken: "preview.shred",
        tokenExpiresInSecs: 600,
      } satisfies SignedShredInspection as T;
    }
    case "shred_files_secure": {
      const paths = (args?.paths as string[] | undefined) ?? [];
      const passes = Number(args?.passes ?? 1);
      return {
        shreddedFiles: paths.length,
        shreddedDirs: 0,
        shreddedBytes: paths.length * 14 * MB,
        passesUsed: passes,
        failedItems: [],
        cancelled: false,
      } satisfies ShredResult as T;
    }
    case "inspect_dns_status":
      return PREVIEW_DNS_REPORT as T;
    case "flush_dns_cache":
      return {
        flushed: true,
        durationMs: 4,
        messageVi:
          "Đã xóa sạch bộ đệm DNS Windows tức thì (4 ms) qua Win32 dnsapi.dll.",
        messageEn:
          "Flushed Windows DNS resolver cache instantly (4 ms) via Win32 dnsapi.dll.",
      } satisfies DnsFlushResult as T;
    case "apply_clean_dns_preset": {
      const adapterName = String(args?.adapterName ?? "Wi-Fi");
      const preset = (args?.preset as DnsPreset | undefined) ?? "CLOUDFLARE";
      return {
        adapterName,
        preset,
        applied: false,
        dohConfigured: false,
        needsAdmin: true,
        messageVi:
          "Windows yêu cầu quyền Quản trị viên (Administrator) để đổi DNS & bật DoH trên card mạng. Bạn có thể sao chép lệnh chuẩn bên dưới.",
        messageEn:
          "Windows requires Administrator elevation to update adapter DNS & DoH. Copy the exact command below.",
        manualCommand: `netsh interface ip set dns name="${adapterName}" static 1.1.1.1 && netsh dns add encryption server=1.1.1.1 dohtemplate=https://cloudflare-dns.com/dns-query autoupgrade=yes udpfallback=no`,
      } satisfies DnsApplyResult as T;
    }
    case "inspect_drive_dirty_and_health":
      return PREVIEW_DRIVE_HEALTH as T;
    case "optimize_drive_smart": {
      const letter = String(args?.driveLetter ?? "C:").toUpperCase();
      return {
        driveLetter: letter,
        driveKind: "SSD",
        action: "TRIM_SSD",
        succeeded: true,
        needsAdmin: false,
        messageVi: `Đã hoàn tất Chạy TRIM (SSD) cho ổ ${letter} thành công (không chạy Defrag lên SSD).`,
        messageEn: `Completed TRIM (SSD) on ${letter} successfully.`,
        manualCommand: null,
      } satisfies DriveOptimizeResult as T;
    }
    case "inspect_hardware_health":
      return PREVIEW_HARDWARE_REPORT as T;
    case "export_driver_backup": {
      const dest =
        String(args?.destDir ?? "").trim() ||
        "D:\\DriveShift_Vault\\DriverBackup_20261217";
      return {
        destDir: dest,
        exportedPackages: 24,
        totalBytes: 486 * MB,
        succeeded: true,
        needsAdmin: false,
        messageVi:
          "Đã sao lưu 24 gói driver bên thứ 3 an toàn (sẵn sàng khôi phục khi cài lại Windows).",
        messageEn: "Backed up 24 third-party driver packages safely.",
        manualCommand: null,
      } satisfies DriverBackupResult as T;
    }
    case "sample_live_system_metrics":
      return buildPreviewLiveMetrics() as T;
    case "throttle_process_ecoqos": {
      const pid = Number(args?.pid ?? 0);
      const enable = Boolean(args?.enable);
      return {
        pid,
        processName: "chrome.exe",
        ecoqosEnabled: enable,
        messageVi: enable
          ? `Đã bật EcoQoS tiết kiệm CPU/pin cho tiến trình PID ${pid}.`
          : `Đã khôi phục ưu tiên bình thường cho tiến trình PID ${pid}.`,
        messageEn: enable
          ? `Enabled EcoQoS efficiency mode for PID ${pid}.`
          : `Restored normal priority for PID ${pid}.`,
      } satisfies EcoQosToggleResult as T;
    }
    case "list_recycle_bin_recent":
      return previewRecycledItems.map((i) => ({ ...i })) as T;
    case "restore_recycled_item": {
      const iPath = String(args?.iFilePath ?? "");
      const item = previewRecycledItems.find((i) => i.iFilePath === iPath);
      previewRecycledItems = previewRecycledItems.filter(
        (i) => i.iFilePath !== iPath
      );
      return {
        originalPath: item?.originalPath ?? "",
        restored: true,
        messageVi: `Đã khôi phục thành công về '${item?.originalPath ?? ""}'.`,
        messageEn: `Restored successfully to '${item?.originalPath ?? ""}'.`,
      } satisfies RecycledRestoreResult as T;
    }
    default:
      return null as T;
  }
}

const PREVIEW_SPACE_DIAGNOSIS: MultiDriveDiagnosisReport = {
  lowSpaceDrives: ["C:"],
  totalRecycleBinBytes: 3.12 * GB,
  durationMs: 184,
  drives: [
    {
      driveLetter: "C:",
      rootPath: "C:\\",
      label: "Windows SSD",
      driveKind: "SSD",
      fileSystem: "NTFS",
      isSystemDrive: true,
      totalBytes: 512 * GB,
      usedBytes: 474 * GB,
      freeBytes: 38 * GB,
      isLowSpace: true,
      recycleBinBytes: 1.84 * GB,
      recycleBinItems: 146,
      systemSwapBytes: 24.5 * GB,
      topEntries: [
        {
          name: "Users",
          path: "C:\\Users",
          kind: "FOLDER",
          sizeBytes: 198.4 * GB,
          fileCount: 284120,
          percentOfUsed: 41.8,
        },
        {
          name: "Program Files",
          path: "C:\\Program Files",
          kind: "FOLDER",
          sizeBytes: 112.2 * GB,
          fileCount: 94210,
          percentOfUsed: 23.7,
        },
        {
          name: "Riot Games",
          path: "C:\\Riot Games",
          kind: "FOLDER",
          sizeBytes: 54.6 * GB,
          fileCount: 4120,
          percentOfUsed: 11.5,
        },
        {
          name: "Windows",
          path: "C:\\Windows",
          kind: "FOLDER",
          sizeBytes: 36.8 * GB,
          fileCount: 162000,
          percentOfUsed: 7.8,
        },
        {
          name: "pagefile.sys",
          path: "C:\\pagefile.sys",
          kind: "SYSTEM_FILE",
          sizeBytes: 16.0 * GB,
          fileCount: 1,
          percentOfUsed: 3.4,
        },
        {
          name: "hiberfil.sys",
          path: "C:\\hiberfil.sys",
          kind: "SYSTEM_FILE",
          sizeBytes: 8.5 * GB,
          fileCount: 1,
          percentOfUsed: 1.8,
        },
        {
          name: "$RECYCLE.BIN",
          path: "C:\\$RECYCLE.BIN",
          kind: "RECYCLE_BIN",
          sizeBytes: 1.84 * GB,
          fileCount: 146,
          percentOfUsed: 0.4,
        },
      ],
    },
    {
      driveLetter: "D:",
      rootPath: "D:\\",
      label: "Data NVMe",
      driveKind: "SSD",
      fileSystem: "NTFS",
      isSystemDrive: false,
      totalBytes: 1000 * GB,
      usedBytes: 358 * GB,
      freeBytes: 642 * GB,
      isLowSpace: false,
      recycleBinBytes: 1.28 * GB,
      recycleBinItems: 64,
      systemSwapBytes: 0,
      topEntries: [
        {
          name: "DriverShift",
          path: "D:\\DriverShift",
          kind: "FOLDER",
          sizeBytes: 38.4 * GB,
          fileCount: 54200,
          percentOfUsed: 10.7,
        },
        {
          name: "DriveShift_Vault",
          path: "D:\\DriveShift_Vault",
          kind: "FOLDER",
          sizeBytes: 32.8 * GB,
          fileCount: 18420,
          percentOfUsed: 9.2,
        },
        {
          name: "Games",
          path: "D:\\Games",
          kind: "FOLDER",
          sizeBytes: 184.5 * GB,
          fileCount: 64120,
          percentOfUsed: 51.5,
        },
        {
          name: "$RECYCLE.BIN",
          path: "D:\\$RECYCLE.BIN",
          kind: "RECYCLE_BIN",
          sizeBytes: 1.28 * GB,
          fileCount: 64,
          percentOfUsed: 0.4,
        },
      ],
    },
  ],
};

const PREVIEW_DEV_ARTIFACTS: DevArtifactScanReport = {
  scanId: "preview-dev-scan",
  scannedRoots: ["D:\\", "C:\\Users\\Demo"],
  totalReclaimableBytes: 39.2 * GB,
  recommendedBytes: 33.8 * GB,
  durationMs: 245,
  candidates: [
    {
      id: "dev-1",
      projectName: "DriverShift",
      projectRoot: "D:\\DriverShift",
      artifactPath: "D:\\DriverShift\\target\\debug",
      artifactLabel: "target\\debug (Rust Debug Build)",
      projectKind: "RUST_DEBUG",
      markerFile: "Cargo.toml",
      sizeBytes: 31.4 * GB,
      fileCount: 41280,
      staleDays: 2,
      recommendedDefault: true,
      noteVi: "Tệp trung gian biên dịch Debug — Cargo tự tạo lại khi build.",
      noteEn: "Debug build intermediates — safely regenerated by Cargo.",
    },
    {
      id: "dev-2",
      projectName: "DriverShift",
      projectRoot: "D:\\DriverShift",
      artifactPath: "D:\\DriverShift\\target\\release",
      artifactLabel: "target\\release (Rust Release Build)",
      projectKind: "RUST_RELEASE",
      markerFile: "Cargo.toml",
      sizeBytes: 5.4 * GB,
      fileCount: 8420,
      staleDays: 1,
      recommendedDefault: false,
      noteVi: "Chứa bản đóng gói .exe/.msi phát hành — mặc định giữ nguyên để bảo vệ.",
      noteEn: "Contains release .exe/.msi outputs — deselected by default.",
    },
    {
      id: "dev-3",
      projectName: "landing-archive",
      projectRoot: "D:\\Projects\\landing-archive",
      artifactPath: "D:\\Projects\\landing-archive\\node_modules",
      artifactLabel: "node_modules (26 ngày chưa mở)",
      projectKind: "NODE_MODULES",
      markerFile: "package.json",
      sizeBytes: 1.85 * GB,
      fileCount: 28940,
      staleDays: 26,
      recommendedDefault: true,
      noteVi: "Dự án cũ 26 ngày không sửa — có thể chạy npm install lại bất kỳ lúc nào.",
      noteEn: "Untouched for 26 days — reinstall anytime via npm install.",
    },
    {
      id: "dev-4",
      projectName: "portal-web",
      projectRoot: "D:\\Projects\\portal-web",
      artifactPath: "D:\\Projects\\portal-web\\.next",
      artifactLabel: ".next (Next.js Cache)",
      projectKind: "WEB_BUILD_CACHE",
      markerFile: "package.json",
      sizeBytes: 560 * MB,
      fileCount: 3180,
      staleDays: 12,
      recommendedDefault: true,
      noteVi: "Bộ đệm biên dịch web tạm thời.",
      noteEn: "Temporary web bundler cache.",
    },
  ],
};

let previewRecycleSummary: RecycleBinSummary = {
  totalItems: 210,
  totalBytes: 3.12 * GB,
  drives: [
    {
      driveLetter: "C:",
      rootPath: "C:\\",
      label: "Windows SSD",
      itemCount: 146,
      sizeBytes: 1.84 * GB,
    },
    {
      driveLetter: "D:",
      rootPath: "D:\\",
      label: "Data NVMe",
      itemCount: 64,
      sizeBytes: 1.28 * GB,
    },
  ],
};

function buildPreviewLockReport(targetPath: string): LockInspectionReport {
  return {
    targetPath,
    isDir: !targetPath.includes("."),
    isProtectedPath: false,
    protectionReason: null,
    hasExplorerLock: true,
    durationMs: 48,
    lockingProcesses: [
      {
        pid: 14280,
        name: "vlc.exe",
        executablePath: "C:\\Program Files\\VideoLAN\\VLC\\vlc.exe",
        lockedFile: targetPath,
        isCriticalSystem: false,
        isExplorer: false,
        canTerminate: true,
      },
      {
        pid: 6240,
        name: "explorer.exe",
        executablePath: "C:\\Windows\\explorer.exe",
        lockedFile: targetPath,
        isCriticalSystem: false,
        isExplorer: true,
        canTerminate: true,
      },
      {
        pid: 3120,
        name: "MsMpEng.exe",
        executablePath: "C:\\ProgramData\\Microsoft\\Windows Defender\\MsMpEng.exe",
        lockedFile: targetPath,
        isCriticalSystem: true,
        isExplorer: false,
        canTerminate: false,
      },
    ],
  };
}

const INITIAL_PREVIEW_STARTUP: StartupEntry[] = [
  {
    id: "HKCU_RUN::Steam",
    name: "Steam Client Bootstrapper",
    command: "\"C:\\Program Files (x86)\\Steam\\steam.exe\" -silent",
    scope: "HKCU_RUN",
    approvedSubkey: "Run",
    enabled: true,
    editableAsInvoker: true,
    recommendedKeep: false,
    impact: "HIGH",
    publisherHint: "Valve Corporation",
  },
  {
    id: "HKCU_RUN::Discord",
    name: "Discord",
    command: "\"C:\\Users\\Demo\\AppData\\Local\\Discord\\Update.exe\" --processStart Discord.exe",
    scope: "HKCU_RUN",
    approvedSubkey: "Run",
    enabled: true,
    editableAsInvoker: true,
    recommendedKeep: false,
    impact: "HIGH",
    publisherHint: "Discord Inc.",
  },
  {
    id: "HKCU_RUN::Spotify",
    name: "Spotify",
    command: "\"C:\\Users\\Demo\\AppData\\Roaming\\Spotify\\Spotify.exe\" --minimized",
    scope: "HKCU_RUN",
    approvedSubkey: "Run",
    enabled: false,
    editableAsInvoker: true,
    recommendedKeep: false,
    impact: "MEDIUM",
    publisherHint: "Spotify AB",
  },
  {
    id: "HKCU_RUN::DriveShiftGuardian",
    name: "DriveShift Guardian",
    command: "\"C:\\Program Files\\DriveShift\\DriveShift.exe\" --minimized",
    scope: "HKCU_RUN",
    approvedSubkey: "Run",
    enabled: true,
    editableAsInvoker: true,
    recommendedKeep: true,
    impact: "LOW",
    publisherHint: "DriveShift",
  },
  {
    id: "HKLM_RUN::SecurityHealth",
    name: "Windows Security Notification",
    command: "%windir%\\system32\\SecurityHealthSystray.exe",
    scope: "HKLM_RUN",
    approvedSubkey: "Run",
    enabled: true,
    editableAsInvoker: false,
    recommendedKeep: true,
    impact: "LOW",
    publisherHint: "Microsoft Windows",
  },
  {
    id: "HKLM_RUN::RtkAudUService",
    name: "Realtek HD Audio Universal Service",
    command: "\"C:\\Windows\\System32\\RtkAudUService64.exe\" -background",
    scope: "HKLM_RUN",
    approvedSubkey: "Run",
    enabled: true,
    editableAsInvoker: false,
    recommendedKeep: true,
    impact: "LOW",
    publisherHint: "Realtek Semiconductor",
  },
];

let previewStartupEntries: StartupEntry[] = INITIAL_PREVIEW_STARTUP.map((e) => ({
  ...e,
}));
let previewStartupChanges = 0;

const PREVIEW_BROWSER_REPORT: BrowserCleanReport = {
  scanId: "preview-browser-scan",
  totalSafeBytes: 2.68 * GB,
  totalVacuumDbs: 5,
  runningBrowsers: ["Vivaldi"],
  durationMs: 112,
  browsers: [
    {
      browserId: "vivaldi",
      browserName: "Vivaldi",
      family: "CHROMIUM",
      exeName: "vivaldi.exe",
      isRunning: true,
      profileCount: 1,
      safeReclaimableBytes: 1.14 * GB,
      vacuumDbCount: 2,
      items: [
        {
          id: "vivaldi-cache",
          browserId: "vivaldi",
          browserName: "Vivaldi",
          profileName: "Default",
          kind: "CACHE_DIR",
          labelVi: "Bộ nhớ đệm trang web & GPU (Vivaldi · Default)",
          labelEn: "Web & GPU Cache (Vivaldi · Default)",
          path: "C:\\Users\\Demo\\AppData\\Local\\Vivaldi\\User Data\\Default\\Cache",
          sizeBytes: 1.14 * GB,
          selectedDefault: true,
          requiresBrowserClosed: false,
        },
        {
          id: "vivaldi-vac-history",
          browserId: "vivaldi",
          browserName: "Vivaldi",
          profileName: "Default",
          kind: "SQLITE_VACUUM",
          labelVi: "Tối ưu CSDL SQLite (History · Vivaldi)",
          labelEn: "Optimize SQLite DB (History · Vivaldi)",
          path: "C:\\Users\\Demo\\AppData\\Local\\Vivaldi\\User Data\\Default\\History",
          sizeBytes: 86 * MB,
          selectedDefault: true,
          requiresBrowserClosed: true,
        },
        {
          id: "vivaldi-cookies",
          browserId: "vivaldi",
          browserName: "Vivaldi",
          profileName: "Default",
          kind: "COOKIES_DB",
          labelVi: "Cookies theo dõi (Có thể đăng xuất web)",
          labelEn: "Tracking Cookies (May sign out websites)",
          path: "C:\\Users\\Demo\\AppData\\Local\\Vivaldi\\User Data\\Default\\Network\\Cookies",
          sizeBytes: 12 * MB,
          selectedDefault: false,
          requiresBrowserClosed: true,
        },
      ],
    },
    {
      browserId: "chrome",
      browserName: "Google Chrome",
      family: "CHROMIUM",
      exeName: "chrome.exe",
      isRunning: false,
      profileCount: 1,
      safeReclaimableBytes: 1.54 * GB,
      vacuumDbCount: 3,
      items: [
        {
          id: "chrome-cache",
          browserId: "chrome",
          browserName: "Google Chrome",
          profileName: "Default",
          kind: "CACHE_DIR",
          labelVi: "Bộ nhớ đệm trang web & GPU (Chrome · Default)",
          labelEn: "Web & GPU Cache (Chrome · Default)",
          path: "C:\\Users\\Demo\\AppData\\Local\\Google\\Chrome\\User Data\\Default\\Cache",
          sizeBytes: 1.54 * GB,
          selectedDefault: true,
          requiresBrowserClosed: false,
        },
        {
          id: "chrome-vac-history",
          browserId: "chrome",
          browserName: "Google Chrome",
          profileName: "Default",
          kind: "SQLITE_VACUUM",
          labelVi: "Tối ưu CSDL SQLite (History · Chrome)",
          labelEn: "Optimize SQLite DB (History · Chrome)",
          path: "C:\\Users\\Demo\\AppData\\Local\\Google\\Chrome\\User Data\\Default\\History",
          sizeBytes: 124 * MB,
          selectedDefault: true,
          requiresBrowserClosed: true,
        },
        {
          id: "chrome-history",
          browserId: "chrome",
          browserName: "Google Chrome",
          profileName: "Default",
          kind: "HISTORY_DB",
          labelVi: "Lịch sử duyệt web (Chrome · Default)",
          labelEn: "Browsing History (Chrome · Default)",
          path: "C:\\Users\\Demo\\AppData\\Local\\Google\\Chrome\\User Data\\Default\\History#clear",
          sizeBytes: 124 * MB,
          selectedDefault: false,
          requiresBrowserClosed: true,
        },
      ],
    },
  ],
};

const PREVIEW_BROWSER_AUDIT: BrowserSecurityAudit = {
  highRiskExtensionCount: 1,
  suspiciousHomepageCount: 0,
  homepages: [
    {
      browserName: "Vivaldi",
      profileName: "Default",
      homepage: "https://duckduckgo.com",
      startupUrls: [],
      suspicious: false,
      noteVi: "Trang chủ an toàn, không phát hiện chiếm quyền tìm kiếm.",
      noteEn: "Safe homepage — no search hijacker detected.",
    },
    {
      browserName: "Google Chrome",
      profileName: "Default",
      homepage: "https://www.google.com",
      startupUrls: ["https://www.google.com"],
      suspicious: false,
      noteVi: "Trang chủ an toàn, không phát hiện chiếm quyền tìm kiếm.",
      noteEn: "Safe homepage — no search hijacker detected.",
    },
  ],
  extensions: [
    {
      browserName: "Google Chrome",
      profileName: "Default",
      extensionId: "cjpalhdlnbpafiamejdnhcphjbkeiagm",
      name: "uBlock Origin",
      version: "1.61.2",
      path: "C:\\Users\\Demo\\AppData\\Local\\Google\\Chrome\\User Data\\Default\\Extensions\\cjpalhdlnbpafiamejdnhcphjbkeiagm",
      sensitivePermissions: ["<all_urls>", "webRequest"],
      riskLevel: "HIGH",
    },
    {
      browserName: "Vivaldi",
      profileName: "Default",
      extensionId: "eimadpbcbfnmbkopoojfekhnkhdbieeh",
      name: "Dark Reader",
      version: "4.9.96",
      path: "C:\\Users\\Demo\\AppData\\Local\\Vivaldi\\User Data\\Default\\Extensions\\eimadpbcbfnmbkopoojfekhnkhdbieeh",
      sensitivePermissions: ["storage"],
      riskLevel: "LOW",
    },
  ],
};

const PREVIEW_BOOST_CANDIDATES = [
  {
    pid: 12040,
    name: "Discord.exe",
    workingSetBytes: 420 * MB,
    originalPriority: 32,
    recommendedDefault: true,
    categoryVi: "Ứng dụng nền — khuyến nghị EcoQoS",
    categoryEn: "Background app — EcoQoS recommended",
  },
  {
    pid: 14188,
    name: "OneDrive.exe",
    workingSetBytes: 215 * MB,
    originalPriority: 32,
    recommendedDefault: true,
    categoryVi: "Ứng dụng nền — khuyến nghị EcoQoS",
    categoryEn: "Background app — EcoQoS recommended",
  },
  {
    pid: 18520,
    name: "Spotify.exe",
    workingSetBytes: 312 * MB,
    originalPriority: 32,
    recommendedDefault: true,
    categoryVi: "Ứng dụng nền — khuyến nghị EcoQoS",
    categoryEn: "Background app — EcoQoS recommended",
  },
  {
    pid: 22190,
    name: "steamwebhelper.exe",
    workingSetBytes: 286 * MB,
    originalPriority: 32,
    recommendedDefault: true,
    categoryVi: "Ứng dụng nền — khuyến nghị EcoQoS",
    categoryEn: "Background app — EcoQoS recommended",
  },
  {
    pid: 9320,
    name: "Code.exe",
    workingSetBytes: 640 * MB,
    originalPriority: 32,
    recommendedDefault: false,
    categoryVi: "Công cụ làm việc (giữ nguyên)",
    categoryEn: "Work tool (keep)",
  },
];

let previewActiveBoost: BoostSessionRecord | null = null;
let previewShutdownState: AutoShutdownStatus = {
  active: false,
  action: null,
  trigger: null,
  remainingSeconds: null,
  inFinalWarning: false,
  scheduledAt: null,
};

function buildPreviewBoostPlan(mode: BoostMode): BoostPlan {
  const labels =
    mode === "GAME"
      ? {
          vi: "Hiệu năng cao (High Performance)",
          en: "High Performance",
        }
      : mode === "ECONOMY"
        ? {
            vi: "Tiết kiệm pin tối đa (Power Saver)",
            en: "Power Saver",
          }
        : {
            vi: "Cân bằng ổn định (Balanced)",
            en: "Balanced",
          };
  return {
    mode,
    currentPowerSchemeGuid: "381b4222-f694-41f0-9685-ff5bb260df2e",
    targetPowerSchemeLabelVi: labels.vi,
    targetPowerSchemeLabelEn: labels.en,
    candidates: PREVIEW_BOOST_CANDIDATES.map((c) => ({ ...c })),
    totalCandidateRamBytes: PREVIEW_BOOST_CANDIDATES.reduce(
      (a, c) => a + c.workingSetBytes,
      0
    ),
    activeSession: previewActiveBoost ? { ...previewActiveBoost } : null,
  };
}

let previewContextMenus: ShellContextMenuEntry[] = [
  {
    id: "HKCU::Software\\Classes\\Directory\\shell\\VSCode",
    keyName: "VSCode",
    displayName: "Open with Code",
    command: "\"C:\\Users\\Demo\\AppData\\Local\\Programs\\Microsoft VS Code\\Code.exe\" \"%V\"",
    location: "FOLDERS",
    registryPath: "HKCU\\Software\\Classes\\Directory\\shell\\VSCode",
    editableAsInvoker: true,
    enabled: true,
  },
  {
    id: "HKCU::Software\\Classes\\*\\shell\\DriveShiftMove",
    keyName: "DriveShiftMove",
    displayName: "Di chuyển với DriveShift",
    command: "\"C:\\Program Files\\DriveShift\\DriveShift.exe\" --shift \"%1\"",
    location: "FILES",
    registryPath: "HKCU\\Software\\Classes\\*\\shell\\DriveShiftMove",
    editableAsInvoker: true,
    enabled: true,
  },
  {
    id: "HKCU::Software\\Classes\\Directory\\Background\\shell\\OldQuickNote",
    keyName: "OldQuickNote",
    displayName: "QuickNote Legacy Menu",
    command: "\"C:\\Tools\\QuickNote.exe\"",
    location: "BACKGROUND",
    registryPath:
      "HKCU\\Software\\Classes\\Directory\\Background\\shell\\OldQuickNote",
    editableAsInvoker: true,
    enabled: false,
  },
  {
    id: "HKLM::SOFTWARE\\Classes\\*\\shell\\WinRAR",
    keyName: "WinRAR",
    displayName: "WinRAR Archive",
    command: "\"C:\\Program Files\\WinRAR\\WinRAR.exe\" \"%1\"",
    location: "FILES",
    registryPath: "HKLM\\SOFTWARE\\Classes\\*\\shell\\WinRAR",
    editableAsInvoker: false,
    enabled: true,
  },
];

let previewSurgicalReport: SurgicalRepairReport = {
  scanId: "preview-surgical-1",
  skippedOfflineDriveCount: 1,
  durationMs: 92,
  items: [
    {
      id: "LNK::C:\\Users\\Demo\\Desktop\\OldGameLauncher.lnk",
      kind: "BROKEN_SHORTCUT",
      title: "OldGameLauncher",
      targetPath: "C:\\Users\\Demo\\Desktop\\OldGameLauncher.lnk",
      brokenReference: "C:\\Games\\OldLauncher\\launcher.exe",
      reasonVi: "Lối tắt trỏ tới tệp không còn tồn tại (sẽ đưa vào Thùng rác).",
      reasonEn: "Shortcut target no longer exists (moves safely to Recycle Bin).",
    },
    {
      id: "REG_UNINSTALL::Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\LegacyEditor",
      kind: "GHOST_UNINSTALL",
      title: "Legacy Video Editor 2022",
      targetPath:
        "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\LegacyEditor",
      brokenReference: "C:\\Users\\Demo\\AppData\\Local\\LegacyEditor\\unins000.exe",
      reasonVi:
        "Mục Uninstall dư thừa trỏ tới thư mục & trình gỡ không còn tồn tại (tự sao lưu .reg).",
      reasonEn:
        "Orphaned HKCU uninstall entry pointing to deleted app (auto .reg backup).",
    },
    {
      id: "REG_APPPATH::Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\oldtool.exe",
      kind: "DEAD_APP_PATH",
      title: "oldtool.exe",
      targetPath:
        "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\oldtool.exe",
      brokenReference: "D:\\OldTools\\oldtool.exe",
      reasonVi:
        "Khóa App Paths trỏ tới tệp .exe đã bị xóa (tự sao lưu .reg trước khi dọn).",
      reasonEn:
        "HKCU App Paths entry pointing to missing .exe (auto .reg backup).",
    },
  ],
};

let previewRegSnapshots: RegistryUndoSnapshot[] = [];

let previewSystemTweaks: SafeSystemTweak[] = [
  {
    id: "show_file_extensions",
    titleVi: "Hiện đuôi tệp mở rộng (.exe, .zip, .mp4)",
    titleEn: "Show File Name Extensions",
    descriptionVi:
      "Giúp nhận diện nhanh định dạng thật và tránh nhấn nhầm tệp giả mạo.",
    descriptionEn:
      "Reveals real extensions in File Explorer to avoid disguised files.",
    enabled: true,
    requiresExplorerRestart: false,
  },
  {
    id: "show_hidden_files",
    titleVi: "Hiện tệp & thư mục ẩn trong File Explorer",
    titleEn: "Show Hidden Files & Folders",
    descriptionVi:
      "Cho phép xem thư mục AppData và tệp cấu hình ẩn (vẫn ẩn tệp lõi OS).",
    descriptionEn:
      "Reveals AppData and hidden folders while keeping protected OS files hidden.",
    enabled: false,
    requiresExplorerRestart: false,
  },
  {
    id: "classic_win11_context_menu",
    titleVi: "Dùng Menu chuột phải đầy đủ kiểu Windows 10 trên Win 11",
    titleEn: "Restore Classic Full Right-Click Menu (Win 11)",
    descriptionVi:
      "Hiện thẳng mọi lệnh khi chuột phải mà không cần bấm thêm 'Show more options'.",
    descriptionEn:
      "Shows the full right-click menu immediately without 'Show more options'.",
    enabled: false,
    requiresExplorerRestart: true,
  },
  {
    id: "disable_start_menu_suggestions",
    titleVi: "Tắt gợi ý quảng cáo & ứng dụng tài trợ trong Start Menu",
    titleEn: "Disable Start Menu Suggestions & Sponsored Tips",
    descriptionVi:
      "Giữ Start Menu gọn gàng, chỉ hiện ứng dụng thật bạn đã cài đặt.",
    descriptionEn: "Keeps Start Menu clean without sponsored app suggestions.",
    enabled: true,
    requiresExplorerRestart: false,
  },
];

let previewInstalledApps: InstalledAppInfo[] = [
  {
    id: "HKCU::Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\SampleAudio",
    name: "Sample Studio Audio Editor",
    publisher: "Sample Labs",
    version: "3.4.1",
    installDate: "20261014",
    estimatedBytes: 412 * MB,
    source: "CLASSIC_USER",
    installLocation: "C:\\Users\\Demo\\AppData\\Local\\SampleAudio",
    uninstallCommand: "\"C:\\Users\\Demo\\AppData\\Local\\SampleAudio\\unins000.exe\"",
    packageFullName: null,
    isProtectedSystem: false,
    protectionReason: null,
    monitoredManifestId: "mon-preview-1",
  },
  {
    id: "HKLM::SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\VLC",
    name: "VLC media player",
    publisher: "VideoLAN",
    version: "3.0.21",
    installDate: "20260822",
    estimatedBytes: 185 * MB,
    source: "CLASSIC_MACHINE",
    installLocation: "C:\\Program Files\\VideoLAN\\VLC",
    uninstallCommand: "\"C:\\Program Files\\VideoLAN\\VLC\\uninstall.exe\"",
    packageFullName: null,
    isProtectedSystem: false,
    protectionReason: null,
    monitoredManifestId: null,
  },
  {
    id: "APPX::SpotifyAB.SpotifyMusic_1.242",
    name: "Spotify Music",
    publisher: "Spotify AB",
    version: "1.242.290.0",
    installDate: "",
    estimatedBytes: 240 * MB,
    source: "STORE_UWP",
    installLocation: null,
    uninstallCommand: null,
    packageFullName: "SpotifyAB.SpotifyMusic_1.242.290.0_x64__zpdnekdrzrea0",
    isProtectedSystem: false,
    protectionReason: null,
    monitoredManifestId: null,
  },
  {
    id: "APPX::Microsoft.WindowsStore_22401",
    name: "Microsoft.WindowsStore",
    publisher: "Microsoft Corporation",
    version: "22401.1401.0.0",
    installDate: "",
    estimatedBytes: 0,
    source: "STORE_UWP",
    installLocation: null,
    uninstallCommand: null,
    packageFullName: "Microsoft.WindowsStore_22401.1401.0.0_x64__8wekyb3d8bbwe",
    isProtectedSystem: true,
    protectionReason: "Ứng dụng hệ thống Windows Store được bảo vệ cứng.",
    monitoredManifestId: null,
  },
];

let previewInstallManifests: InstallManifestRecord[] = [
  {
    id: "mon-preview-1",
    appName: "Sample Studio Audio Editor",
    installerPath: "C:\\Users\\Demo\\Downloads\\SampleAudioSetup.exe",
    createdDirs: [
      "C:\\Users\\Demo\\AppData\\Local\\SampleAudio",
      "C:\\Users\\Demo\\AppData\\Roaming\\SampleAudioPresets",
    ],
    createdShortcuts: ["C:\\Users\\Demo\\Desktop\\Sample Studio.lnk"],
    createdRegKeys: [
      "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\SampleAudio",
    ],
    installedAt: new Date(Date.now() - 86_400_000 * 5).toISOString(),
  },
];

let previewWingetReport: SoftwareUpdateReport = {
  wingetAvailable: true,
  wingetPath: "C:\\Users\\Demo\\AppData\\Local\\Microsoft\\WindowsApps\\winget.exe",
  noteVi: "Tìm thấy 3 ứng dụng có bản cập nhật chính hãng qua Microsoft winget.",
  noteEn: "Found 3 app update(s) available via official Microsoft winget.",
  durationMs: 620,
  packages: [
    {
      name: "Vivaldi",
      id: "Vivaldi.Vivaldi",
      currentVersion: "7.0.3495.20",
      availableVersion: "7.1.3570.42",
      source: "winget",
    },
    {
      name: "Visual Studio Code",
      id: "Microsoft.VisualStudioCode",
      currentVersion: "1.95.0",
      availableVersion: "1.96.2",
      source: "winget",
    },
    {
      name: "7-Zip",
      id: "7zip.7zip",
      currentVersion: "24.08",
      availableVersion: "24.09",
      source: "winget",
    },
  ],
};

// Phase 5.4 preview fixtures (never used inside Tauri desktop runtime)
let previewVaultInitialized = false;
let previewVaultPassword = "";
let previewVaultRecoveryKey = "";
let previewVaultEntries: SafeVaultEntry[] = [];

function buildPreviewSafeVaultStatus(): SafeVaultStatus {
  const lockedCount = previewVaultEntries.filter(
    (e) => e.mode === "QUICK_LOCK" && e.status === "LOCKED"
  ).length;
  const encryptedCount = previewVaultEntries.filter(
    (e) => e.mode === "ENCRYPTED_VAULT" && e.status === "LOCKED"
  ).length;
  const totalProtectedBytes = previewVaultEntries
    .filter((e) => e.status === "LOCKED")
    .reduce((a, e) => a + e.sizeBytes, 0);
  return {
    initialized: previewVaultInitialized,
    defaultVaultDir: "D:\\DriveShift_Vault\\SafeVault",
    entries: previewVaultEntries.map((e) => ({ ...e })),
    lockedCount,
    encryptedCount,
    totalProtectedBytes,
  };
}

const PREVIEW_DNS_REPORT: DnsStatusReport = {
  adapters: [
    {
      friendlyName: "Wi-Fi",
      description: "Intel(R) Wi-Fi 6E AX211 160MHz",
      isUp: true,
      dnsServers: [
        {
          address: "1.1.1.1",
          trustLevel: "TRUSTED_PUBLIC",
          providerLabel: "Cloudflare DNS",
        },
        {
          address: "192.168.1.1",
          trustLevel: "LOCAL_ROUTER",
          providerLabel: "Router LAN / ISP nội bộ",
        },
      ],
      hasSuspiciousDns: false,
    },
  ],
  providers: [
    {
      preset: "CLOUDFLARE",
      name: "Cloudflare 1.1.1.1",
      primaryIp: "1.1.1.1",
      secondaryIp: "1.0.0.1",
      dohTemplate: "https://cloudflare-dns.com/dns-query",
      latencyMs: 12,
      reachable: true,
      descriptionVi:
        "Tốc độ phân giải nhanh nhất toàn cầu, mã hóa DNS-over-HTTPS chống nghe lén.",
      descriptionEn:
        "Fastest global resolver with encrypted DNS-over-HTTPS privacy.",
    },
    {
      preset: "GOOGLE",
      name: "Google 8.8.8.8",
      primaryIp: "8.8.8.8",
      secondaryIp: "8.8.4.4",
      dohTemplate: "https://dns.google/dns-query",
      latencyMs: 18,
      reachable: true,
      descriptionVi:
        "Ổn định cao tại Việt Nam, tương thích tốt với mọi ISP và nền tảng game.",
      descriptionEn:
        "High uptime and broad ISP compatibility with native DoH support.",
    },
    {
      preset: "QUAD9",
      name: "Quad9 9.9.9.9",
      primaryIp: "9.9.9.9",
      secondaryIp: "149.112.112.112",
      dohTemplate: "https://dns.quad9.net/dns-query",
      latencyMs: 26,
      reachable: true,
      descriptionVi:
        "Tự động chặn tên miền mã độc, lừa đảo (phishing) ngay ở tầng phân giải DNS.",
      descriptionEn:
        "Blocks known malware and phishing domains directly at DNS resolution.",
    },
  ],
  anySuspiciousDns: false,
  fastestPreset: "CLOUDFLARE",
  checkedAt: new Date().toISOString(),
};

const PREVIEW_DRIVE_HEALTH: DriveAndSecurityHealthReport = {
  drives: [
    {
      letter: "C:",
      label: "Windows SSD",
      fileSystem: "NTFS",
      driveKind: "SSD",
      totalBytes: 512 * GB,
      freeBytes: 85 * GB,
      dirtyState: "CLEAN",
      recommendedAction: "TRIM_SSD",
      actionLabelVi: "Chạy TRIM (SSD)",
      actionLabelEn: "Run TRIM (SSD)",
    },
    {
      letter: "D:",
      label: "Data NVMe",
      fileSystem: "NTFS",
      driveKind: "SSD",
      totalBytes: 1000 * GB,
      freeBytes: 642 * GB,
      dirtyState: "CLEAN",
      recommendedAction: "TRIM_SSD",
      actionLabelVi: "Chạy TRIM (SSD)",
      actionLabelEn: "Run TRIM (SSD)",
    },
  ],
  securityAudit: {
    defenderRealtimeEnabled: true,
    firewallPrivateEnabled: true,
    firewallPublicEnabled: true,
    summaryVi: "Windows Defender và Tường lửa đều đang hoạt động ổn định.",
    summaryEn: "Windows Defender and Firewall are active and healthy.",
  },
  checkedAt: new Date().toISOString(),
};

const PREVIEW_HARDWARE_REPORT: HardwareDriverReport = {
  totalPresentDevices: 148,
  problemDevices: [],
  healthy: true,
  defaultBackupDir: "D:\\DriveShift_Vault\\DriverBackup_20261217",
  checkedAt: new Date().toISOString(),
};

let previewRecycledItems: RecycledItemSummary[] = [
  {
    id: "C:$I9K4A1.docx",
    driveLetter: "C:",
    iFilePath: "C:\\$Recycle.Bin\\S-1-5-21-Demo\\$I9K4A1.docx",
    rFilePath: "C:\\$Recycle.Bin\\S-1-5-21-Demo\\$R9K4A1.docx",
    originalPath: "C:\\Users\\Demo\\Documents\\BaoCaoQuy4.docx",
    displayName: "BaoCaoQuy4.docx",
    sizeBytes: 3.4 * MB,
    isDir: false,
    deletedAt: new Date(Date.now() - 3600_000 * 2).toISOString(),
    canRestore: true,
  },
  {
    id: "D:$I7M2B8.zip",
    driveLetter: "D:",
    iFilePath: "D:\\$Recycle.Bin\\S-1-5-21-Demo\\$I7M2B8.zip",
    rFilePath: "D:\\$Recycle.Bin\\S-1-5-21-Demo\\$R7M2B8.zip",
    originalPath: "D:\\Downloads\\Assets_Backup_2026.zip",
    displayName: "Assets_Backup_2026.zip",
    sizeBytes: 420 * MB,
    isDir: false,
    deletedAt: new Date(Date.now() - 86_400_000).toISOString(),
    canRestore: true,
  },
];

function buildPreviewLiveMetrics(): LiveSystemSnapshot {
  const jitter = Math.round(Math.random() * 6 - 3);
  return {
    cpuPercent: Math.max(4, Math.min(95, 18 + jitter)),
    ramUsedBytes: 9.8 * GB,
    ramTotalBytes: 16 * GB,
    ramPercent: 61.2,
    uptimeSecs: 14_820,
    processCount: 162,
    topProcesses: [
      {
        pid: 4820,
        name: "chrome.exe",
        exePath: "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
        memoryBytes: 840 * MB,
        isProtected: false,
        canEcoqos: true,
      },
      {
        pid: 6214,
        name: "Code.exe",
        exePath: "C:\\Users\\Demo\\AppData\\Local\\Programs\\Microsoft VS Code\\Code.exe",
        memoryBytes: 615 * MB,
        isProtected: false,
        canEcoqos: true,
      },
      {
        pid: 3110,
        name: "Discord.exe",
        exePath: "C:\\Users\\Demo\\AppData\\Local\\Discord\\Discord.exe",
        memoryBytes: 310 * MB,
        isProtected: false,
        canEcoqos: true,
      },
      {
        pid: 1024,
        name: "explorer.exe",
        exePath: "C:\\Windows\\explorer.exe",
        memoryBytes: 165 * MB,
        isProtected: true,
        canEcoqos: false,
      },
    ],
    drives: [
      {
        letter: "C:",
        label: "Windows SSD",
        driveKind: "SSD",
        totalBytes: 512 * GB,
        freeBytes: 85 * GB,
        usedBytes: 427 * GB,
        usedPercent: 83.4,
      },
      {
        letter: "D:",
        label: "Data NVMe",
        driveKind: "SSD",
        totalBytes: 1000 * GB,
        freeBytes: 642 * GB,
        usedBytes: 358 * GB,
        usedPercent: 35.8,
      },
    ],
    sampledAt: new Date().toISOString(),
  };
}

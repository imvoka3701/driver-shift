import type {
  AppBootstrapInfo,
  AutopilotRule,
  ContextMenuDetails,
  DetectedPreset,
  DriveInfo,
  GameDiscoveryReport,
  LeftoverScanReport,
  ParsedIntent,
  RelocatedItem,
  RuleEvaluationReport,
  SafeCacheCandidate,
  SignedAutopilotPlan,
  SignedGameDiscoveryReport,
  SignedLeftoverReport,
  SignedPhotoScanReport,
  SignedXrayReport,
  SolveGoalRequest,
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
  appVersion: "4.0.0",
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
      const lightSteps = [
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
          reasonEn: "Sent to Recycle Bin; rebuilt automatically when needed.",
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

      const balancedExtra = [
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

      const maxExtra = [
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
          reasonVi: "Giải phóng lớn — giữ nguyên liên kết công cụ lập trình.",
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
          reasonVi: "Nén minh bạch NTFS — giữ nguyên trên ổ C:, hoàn tác 1 chạm.",
          reasonEn: "Transparent NTFS compression — stays on C:, 1-tap reversible.",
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
      return {
        plan: {
          id: `preview-plan-${strategy.toLowerCase()}`,
          sourceDrive: req.sourceDrive || "C:",
          targetVaultRoot: req.targetVaultRoot || "D:\\DriveShift_Vault",
          singleDriveMode: false,
          targetFreeBytes: req.targetFreeBytes || 25 * GB,
          currentFreeBytes: 38 * GB,
          projectedFreeBytes: 38 * GB + total,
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
        scanRoot: "C:\\Users\\Demo",
        snapshotCount: 2,
        latestSnapshotAt: new Date().toISOString(),
        previousSnapshotAt: new Date(Date.now() - 86_400_000 * 7).toISOString(),
        totalDeltaBytes: 4.2 * GB,
        entries: [],
      } as T;
    default:
      return null as T;
  }
}

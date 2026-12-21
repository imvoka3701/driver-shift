export type DriveKind = "SSD" | "HDD" | "REMOVABLE" | "NETWORK" | "UNKNOWN";

export interface DriveInfo {
  letter: string;
  rootPath: string;
  label: string;
  fileSystem: string;
  totalBytes: number;
  freeBytes: number;
  driveKind: DriveKind;
  supportsJunction: boolean;
  isSystemDrive: boolean;
  volumeSerial: number;
}

export type MoveMode = "STANDARD" | "JUNCTION" | "KNOWN_FOLDER";
export type VerifyLevel = "FAST" | "BLAKE3";

export type JobStatus =
  | "QUEUED"
  | "PREFLIGHT"
  | "BLOCKED"
  | "COPYING"
  | "PAUSED"
  | "VERIFYING"
  | "SWAPPING"
  | "ROLLING_BACK"
  | "REVERTED"
  | "CLEANING"
  | "SAFETY_HOLD"
  | "COMPLETED"
  | "FAILED_COPY"
  | "FAILED_VERIFY"
  | "CANCELLED";

export type SafetySeverity = "OK" | "WARNING" | "BLOCKED";

export interface SafetyIssue {
  code: string;
  severity: SafetySeverity;
  message: string;
  suggestion: string | null;
}

export interface ReparseSummary {
  internalJunctions: number;
  internalSymlinks: number;
  cloudPlaceholders: number;
  appExecLinks: number;
}

export interface LockingProcess {
  pid: number;
  name: string;
  executablePath: string | null;
  appType: string;
  lockedFile: string | null;
}

export type CloseOutcome =
  | "CLOSED_GRACEFULLY"
  | "TERMINATED"
  | "STILL_RUNNING"
  | "NOT_FOUND"
  | "ACCESS_DENIED"
  | "FAILED";

export interface CloseResult {
  pid: number;
  outcome: CloseOutcome;
  message: string;
}

export interface DropInspection {
  sourcePath: string;
  suggestedTargetPath: string;
  isDir: boolean;
  suggestedMode: MoveMode;
  allowedModes: MoveMode[];
  knownFolderGuid: string | null;
  knownFolderName: string | null;
  sizeBytes: number | null;
  fileCount: number | null;
  safetyStatus: SafetySeverity;
  issues: SafetyIssue[];
  reparseSummary: ReparseSummary;
}

export interface DraftQueueItem {
  id: string;
  sourcePath: string;
  targetPath: string;
  isDir: boolean;
  mode: MoveMode;
  allowedModes: MoveMode[];
  knownFolderGuid: string | null;
  knownFolderName: string | null;
  sizeBytes: number | null;
  fileCount: number | null;
  sizeCalculating: boolean;
  safetyStatus: SafetySeverity;
  issues: SafetyIssue[];
  lockingProcesses: LockingProcess[];
  warningAcknowledged: boolean;
}

export interface JobRequest {
  sourcePath: string;
  targetPath: string;
  mode: MoveMode;
  verifyLevel: VerifyLevel;
  keepSafetyBackup: boolean;
  knownFolderGuid: string | null;
}

export interface TransferJob {
  id: string;
  sourcePath: string;
  targetPath: string;
  mode: MoveMode;
  verifyLevel: VerifyLevel;
  keepSafetyBackup: boolean;
  status: JobStatus;
  totalFiles: number;
  totalBytes: number;
  copiedFiles: number;
  copiedBytes: number;
  verifiedFiles: number;
  verifiedBytes: number;
  targetCreatedByJob: boolean;
  backupTempPath: string | null;
  knownFolderGuid: string | null;
  errorCode: string | null;
  errorMessage: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface TransferProgress {
  jobId: string;
  stage: JobStatus;
  copiedBytes: number;
  totalBytes: number;
  copiedFiles: number;
  totalFiles: number;
  verifiedBytes: number;
  verifiedFiles: number;
  speedBytesPerSec: number;
  etaSeconds: number | null;
  currentFile: string | null;
}

export type LinkType = "JUNCTION" | "KNOWN_FOLDER";
export type HealthStatus = "HEALTHY" | "DRIVE_OFFLINE" | "BROKEN";

export interface RelocatedItem {
  id: string;
  jobId: string;
  originalPath: string;
  currentTargetPath: string;
  linkType: LinkType;
  knownFolderGuid: string | null;
  sizeBytes: number;
  healthStatus: HealthStatus;
  movedAt: string;
}

export type RecoveryAction = "RESUME" | "ROLLBACK";
export type DetectedSwapFsState =
  | "SOURCE_INTACT"
  | "RENAMED_NO_JUNCTION"
  | "JUNCTION_AND_BACKUP_PRESENT"
  | "JUNCTION_ONLY"
  | "PARTIAL_TARGET_ONLY"
  | "INCONSISTENT";

export interface InterruptedJobInfo {
  job: TransferJob;
  detectedFsState: DetectedSwapFsState;
  recommendedAction: RecoveryAction;
  explanation: string;
}

export type ScanCategory =
  | "PERSONAL_KNOWN_FOLDER"
  | "SAFE_APP_DATA"
  | "DEV_PROJECT_OR_TOOL"
  | "LARGE_STANDALONE_FILE"
  | "OTHER_FOLDER";

export interface ScannedCandidate {
  path: string;
  name: string;
  category: ScanCategory;
  recommendedMode: MoveMode;
  sizeBytes: number;
  fileCount: number;
  isDir: boolean;
}

// ============================================================================
// DriveShift v2.0 Models
// ============================================================================

export type Language = "vi" | "en";

export interface AppSettings {
  defaultTargetRoot: string;
  defaultVerifyLevel: VerifyLevel;
  defaultKeepSafetyBackup: boolean;
  theme: "system" | "light" | "dark";
  language: Language;
  minimizeToTray: boolean;
}

export interface AppBootstrapInfo {
  appVersion: string;
  dbPath: string;
  userProfilePath: string;
  localAppDataPath: string;
  roamingAppDataPath: string;
  settings: AppSettings;
}

export interface CommandError {
  code: string;
  message: string;
  lockingProcesses?: LockingProcess[] | null;
}

export type PresetCategory =
  | "AI_MODELS"
  | "GAMES"
  | "WSL_DOCKER"
  | "MOBILE_BACKUP"
  | "CREATIVE"
  | "DEVELOPER"
  | "MESSAGING"
  | "KNOWN_FOLDER";

export type PresetSafety = "RECOMMENDED" | "SAFE" | "CAUTION";

export interface DetectedPreset {
  id: string;
  name: string;
  category: PresetCategory;
  path: string;
  sizeBytes: number;
  fileCount: number;
  recommendedMode: MoveMode;
  safety: PresetSafety;
  alreadyRelocated: boolean;
  junctionTarget: string | null;
  driveLetter: string;
  descriptionVi: string;
  descriptionEn: string;
  advisoryVi: string | null;
  advisoryEn: string | null;
}

export interface DuplicateFileEntry {
  path: string;
  sizeBytes: number;
  mtimeSecs: number;
  volumeSerial: number;
  fileIndex: number;
  driveLetter: string;
}

export interface DuplicateGroup {
  hashBlake3: string;
  fileSize: number;
  reclaimableBytes: number;
  files: DuplicateFileEntry[];
  canHardlinkAll: boolean;
}

export interface DuplicateScanReport {
  rootPath: string;
  scannedFiles: number;
  totalScannedBytes: number;
  groups: DuplicateGroup[];
  totalReclaimableBytes: number;
  durationMs: number;
}

export type DedupAction = "HARDLINK" | "RECYCLE_BIN";

export interface DedupResolutionRequest {
  keepPath: string;
  duplicatePaths: string[];
  action: DedupAction;
}

export interface DedupFailure {
  path: string;
  reason: string;
}

export interface DedupResolutionResult {
  processedCount: number;
  skippedAlreadyLinked: number;
  reclaimedBytes: number;
  failures: DedupFailure[];
}

export interface PortableVaultEntry {
  id: string;
  label: string;
  relativeVaultPath: string;
  originalSourcePath: string;
  linkType: LinkType;
  knownFolderGuid: string | null;
  sizeBytes: number;
  movedAt: string;
}

export type ReattachStatus =
  | "ALREADY_HEALTHY"
  | "READY_TO_REATTACH"
  | "CONFLICT_SOURCE_EXISTS"
  | "MISSING_VAULT_DATA"
  | "BLOCKED_BY_SAFETY";

export interface InspectedVaultEntry {
  entry: PortableVaultEntry;
  resolvedVaultPath: string;
  status: ReattachStatus;
  reason: string;
}

export interface PortableVaultInspection {
  vaultRoot: string;
  manifestPath: string;
  manifestFound: boolean;
  updatedAt: string | null;
  integrityStatus?: "VERIFIED" | "UNSIGNED_LEGACY" | "TAMPERED";
  items: InspectedVaultEntry[];
}

export interface ReattachFailure {
  entryId: string;
  originalPath: string;
  reason: string;
}

export interface ReattachSummary {
  reattachedCount: number;
  skippedCount: number;
  failures: ReattachFailure[];
}

export interface StorageSnapshotSummary {
  id: string;
  takenAt: string;
  driveRoot: string;
  scanRoot: string;
  totalBytes: number;
  freeBytes: number;
  usedBytes: number;
  folderCount: number;
}

export interface FolderGrowthDelta {
  folderPath: string;
  name: string;
  previousBytes: number;
  currentBytes: number;
  deltaBytes: number;
  isNew: boolean;
}

export interface StorageGrowthReport {
  driveRoot: string;
  scanRoot: string;
  snapshotCount: number;
  previousTakenAt: string | null;
  latestTakenAt: string | null;
  driveDeltaUsedBytes: number;
  topGrowers: FolderGrowthDelta[];
  topShrinkers: FolderGrowthDelta[];
}

export type SafeCacheCategory =
  | "WINDOWS_TEMP"
  | "CRASH_DUMPS"
  | "GPU_SHADER_CACHE"
  | "PACKAGE_CACHE"
  | "THUMBNAIL_CACHE";

export interface SafeCacheCandidate {
  id: string;
  category: SafeCacheCategory;
  nameVi: string;
  nameEn: string;
  descriptionVi: string;
  descriptionEn: string;
  path: string;
  sizeBytes: number;
  entryCount: number;
  minAgeHours: number | null;
  recommendedDefault: boolean;
}

export interface CacheCleanFailure {
  id: string;
  path: string;
  reason: string;
}

export interface CacheCleanResult {
  cleanedBytes: number;
  deletedEntries: number;
  skippedLocked: number;
  skippedReparse: number;
  usedRecycleBin: boolean;
  failures: CacheCleanFailure[];
}

export interface ContextMenuDetails {
  enabled: boolean;
  isEphemeralExe: boolean;
  exePath: string;
}

// ============================================================================
// DriveShift v3.0 Pure-Rust Autopilot & Guardian Models
// ============================================================================

export type SolveStrategy = "CONSERVATIVE" | "BALANCED" | "MAXIMUM";

export interface SolveGoalRequest {
  sourceDrive: string;
  targetVaultRoot: string;
  targetFreeBytes: number;
  strategy: SolveStrategy;
  includeDedupRoot: string | null;
  excludeTerms?: string[];
}

export type PlanStepKind =
  | {
      type: "CLEAN_SAFE_CACHE";
      cacheId: string;
      useRecycleBin: boolean;
    }
  | {
      type: "HARDLINK_DUPLICATES";
      keepPath: string;
      duplicatePaths: string[];
    }
  | {
      type: "RELOCATE_FOLDER";
      sourcePath: string;
      targetPath: string;
      mode: MoveMode;
      knownFolderGuid: string | null;
    }
  | {
      type: "CLEAN_LEFTOVER_FOLDER";
      folderPath: string;
      useRecycleBin: boolean;
    }
  | {
      type: "COMPRESS_FOLDER_LZX";
      folderPath: string;
      algorithm: CompressionAlgorithm;
    }
  | {
      type: "CLEAN_BROWSER_CACHE";
      browserName: string;
      itemPaths: string[];
      useRecycleBin: boolean;
    }
  | {
      type: "PURGE_DEV_ARTIFACT";
      artifactPath: string;
      markerFile: string;
    }
  | {
      type: "EMPTY_RECYCLE_BIN";
      driveRoot: string;
    };

export interface AutopilotPlanStep {
  id: string;
  kind: PlanStepKind;
  titleVi: string;
  titleEn: string;
  reasonVi: string;
  reasonEn: string;
  path: string;
  reclaimableBytes: number;
  safetyScore: number;
  reversible: boolean;
  requiresAppClose: boolean;
  selected: boolean;
  estimatedSeconds: number;
}

export interface AutopilotPlan {
  id: string;
  sourceDrive: string;
  targetVaultRoot: string;
  singleDriveMode?: boolean;
  targetFreeBytes: number;
  currentFreeBytes: number;
  projectedFreeBytes: number;
  totalSelectedBytes: number;
  totalAvailableBytes: number;
  goalMet: boolean;
  strategy: SolveStrategy;
  steps: AutopilotPlanStep[];
  durationMs: number;
}

export interface SignedAutopilotPlan {
  plan: AutopilotPlan;
  executionToken: string;
  tokenExpiresInSecs: number;
}

export interface AutopilotStepProgress {
  sessionId: string;
  stepIndex: number;
  totalSteps: number;
  stepId: string;
  stepTitleVi: string;
  stepTitleEn: string;
  stage: string;
  stepBytesDone: number;
  stepBytesTotal: number;
  overallBytesDone: number;
  overallBytesTotal: number;
  speedBytesPerSec: number;
  etaSeconds: number | null;
  paused: boolean;
}

export interface PlanRollbackReport {
  sessionId: string;
  restoredCount: number;
  failedCount: number;
  skippedNonRelocationCount: number;
  errors: string[];
}

export interface PlanStepOutcome {
  stepId: string;
  title: string;
  succeeded: boolean;
  reclaimedBytes: number;
  relocatedItemId: string | null;
  error: string | null;
  lockingProcesses?: LockingProcess[] | null;
}

export interface PlanExecutionReport {
  sessionId: string;
  succeededCount: number;
  failedCount: number;
  cancelled?: boolean;
  totalReclaimedBytes: number;
  relocatedIds: string[];
  outcomes: PlanStepOutcome[];
}

export interface PlanSessionRecord {
  id: string;
  goalLabel: string;
  requestedBytes: number;
  plannedBytes: number;
  reclaimedBytes: number;
  status: string;
  stepsJson: string;
  createdAt: string;
  completedAt: string | null;
}

export type ParsedIntent =
  | {
      type: "SOLVE_GOAL";
      targetBytes: number;
      sourceDrive: string;
      strategy: SolveStrategy;
      excludeTerms?: string[];
      summaryVi: string;
      summaryEn: string;
    }
  | {
      type: "CLEAN_CACHES";
      summaryVi: string;
      summaryEn: string;
    }
  | {
      type: "FILTER_PRESETS";
      category: PresetCategory | null;
      query: string | null;
      summaryVi: string;
      summaryEn: string;
    }
  | {
      type: "SCAN_DUPLICATES";
      minSizeMb: number;
      summaryVi: string;
      summaryEn: string;
    }
  | {
      type: "SCAN_XRAY";
      rootPath: string;
      focusHidden: boolean;
      summaryVi: string;
      summaryEn: string;
    }
  | {
      type: "SCAN_SIMILAR_PHOTOS";
      rootPath: string | null;
      summaryVi: string;
      summaryEn: string;
    }
  | {
      type: "SCAN_LEFTOVERS";
      summaryVi: string;
      summaryEn: string;
    }
  | {
      type: "COMPRESS_FOLDER";
      targetQuery: string | null;
      summaryVi: string;
      summaryEn: string;
    }
  | {
      type: "OPEN_GAME_RELOCATOR";
      gameQuery: string | null;
      targetDrive: string | null;
      summaryVi: string;
      summaryEn: string;
    }
  | {
      type: "INSPECT_VAULT";
      reattachMode: boolean;
      summaryVi: string;
      summaryEn: string;
    }
  | {
      type: "OPEN_RULES";
      summaryVi: string;
      summaryEn: string;
    }
  | {
      type: "UNKNOWN";
      raw: string;
      suggestionsVi: string[];
      suggestionsEn: string[];
    };

export type AutopilotRuleKind =
  | "LOW_DRIVE_SPACE"
  | "HEAVY_CACHE_THRESHOLD"
  | "COLD_DOWNLOADS"
  | "STALE_SAFETY_BACKUP";

export interface AutopilotRule {
  id: string;
  kind: AutopilotRuleKind;
  nameVi: string;
  nameEn: string;
  descriptionVi: string;
  descriptionEn: string;
  enabled: boolean;
  thresholdBytes: number;
  minAgeDays: number;
  targetRoot: string;
  lastTriggeredAt: string | null;
  updatedAt: string;
}

export interface TriggeredRuleAlert {
  ruleId: string;
  kind: AutopilotRuleKind;
  severity: "INFO" | "WARNING" | "CRITICAL" | string;
  titleVi: string;
  titleEn: string;
  detailVi: string;
  detailEn: string;
  reclaimableBytes: number;
  suggestedPaths: string[];
  notifyRecommended?: boolean;
}

export interface VolumeRelinkCandidate {
  relocatedId: string;
  originalPath: string;
  oldTargetPath: string;
  detectedNewTargetPath: string;
  oldDriveLetter: string;
  newDriveLetter: string;
  volumeSerial: number;
  matchedBySerial: boolean;
}

export interface RuleEvaluationReport {
  evaluatedAt: string;
  enabledRuleCount: number;
  alerts: TriggeredRuleAlert[];
  volumeRelinkCandidates: VolumeRelinkCandidate[];
}

export type WatchdogStatus = "HEALTHY" | "CRASH_DETECTED" | "NO_EXECUTABLE_FOUND";

export interface WatchdogReport {
  status: WatchdogStatus;
  exePath: string | null;
  exitCode: number | null;
  watchedMs: number;
  eventLogExcerpt: string | null;
  trackedProcessCount?: number;
  crashedProcessName?: string | null;
  messageVi: string;
  messageEn: string;
}

export type CockpitSubTab =
  | "space_diagnosis"
  | "ai_cleaner"
  | "net_boost"
  | "browsers"
  | "startup"
  | "unlocker"
  | "boost"
  | "system_repair"
  | "uninstaller"
  | "safe_vault"
  | "network_health"
  | "privacy_shield"
  | "antiads"
  | "manual"
  | "presets"
  | "games"
  | "xray"
  | "photos"
  | "optimize"
  | "scanner"
  | "dedup";
export type VaultSubTab = "links" | "history";

export type ActiveTab = "autopilot" | "cockpit" | "antiads" | "vault" | "guardian";

// ============================================================================
// DriveShift v4.0 Phase 1: Deep Disk X-Ray, Hidden Files & NTFS ADS Models
// ============================================================================

export type XrayCategory =
  | "IMAGES"
  | "VIDEOS"
  | "AUDIO"
  | "DOCUMENTS"
  | "INSTALLERS"
  | "ARCHIVES"
  | "DISK_IMAGES"
  | "LOGS_TEMP"
  | "OTHER";

export interface XrayScanRequest {
  rootPath: string;
  minFileBytes?: number;
  includeAds?: boolean;
  maxResultsPerBucket?: number;
}

export interface XrayFileItem {
  path: string;
  name: string;
  extension: string;
  category: XrayCategory;
  sizeBytes: number;
  modifiedEpochSecs: number;
  isDir: boolean;
  isHidden: boolean;
  isSystem: boolean;
  isProtectedReadonly: boolean;
  protectionReason: string | null;
}

export interface XrayCategorySummary {
  category: XrayCategory;
  fileCount: number;
  totalBytes: number;
  topFiles: XrayFileItem[];
}

export interface XrayAdsStreamItem {
  filePath: string;
  fileName: string;
  streamName: string;
  sizeBytes: number;
  isZoneIdentifier: boolean;
  isProtectedReadonly: boolean;
  protectionReason: string | null;
}

export interface XrayReport {
  scanId: string;
  rootPath: string;
  totalFiles: number;
  totalDirs: number;
  totalBytes: number;
  hiddenFileCount: number;
  hiddenTotalBytes: number;
  systemFileCount: number;
  zeroByteFileCount: number;
  emptyDirCount: number;
  adsStreamCount: number;
  adsTotalBytes: number;
  categories: XrayCategorySummary[];
  topFiles: XrayFileItem[];
  hiddenItems: XrayFileItem[];
  adsStreams: XrayAdsStreamItem[];
  emptyDirs: XrayFileItem[];
  zeroByteFiles: XrayFileItem[];
  durationMs: number;
}

export interface SignedXrayReport {
  report: XrayReport;
  actionToken: string;
  tokenExpiresInSecs: number;
}

export interface XrayCleanupFailure {
  path: string;
  code: string;
  reason: string;
}

export interface XrayCleanupResult {
  recycledCount: number;
  cleanedBytes: number;
  blockedCount: number;
  failures: XrayCleanupFailure[];
}

// ============================================================================
// DriveShift v4.0 Phase 2: Perceptual Photo & Visual Media Deduplicator Models
// ============================================================================

export type PhotoSimilarityLevel =
  | "EXACT_AND_RECOMPRESSED"
  | "NEAR_DUPLICATE"
  | "BURST_SHOTS";

export type PhotoMatchKind = "EXACT_BYTE" | "VISUALLY_SIMILAR";

export type PhotoDedupAction = "RECYCLE_BIN" | "HARDLINK";

export interface PhotoScanRequest {
  rootPath: string;
  similarityLevel?: PhotoSimilarityLevel;
  minFileBytes?: number;
  maxGroups?: number;
  includeThumbnails?: boolean;
}

export interface PhotoItem {
  path: string;
  name: string;
  format: string;
  sizeBytes: number;
  width: number;
  height: number;
  megapixels: number;
  sharpnessScore: number;
  qualityScore: number;
  similarityPct: number;
  hasExif: boolean;
  cameraModel: string | null;
  dateTaken: string | null;
  modifiedEpochSecs: number;
  recommendedKeep: boolean;
  keepReasonVi: string | null;
  keepReasonEn: string | null;
  isScreenshot: boolean;
  isBlurry: boolean;
  isProtectedReadonly: boolean;
  thumbnailDataUri: string | null;
}

export interface PhotoDuplicateGroup {
  id: string;
  matchKind: PhotoMatchKind;
  canHardlinkAll: boolean;
  reclaimableBytes: number;
  items: PhotoItem[];
}

export interface PhotoScanReport {
  scanId: string;
  rootPath: string;
  similarityLevel: PhotoSimilarityLevel;
  scannedImages: number;
  totalScannedBytes: number;
  skippedCorruptOrBomb: number;
  groups: PhotoDuplicateGroup[];
  totalReclaimableBytes: number;
  blurryPhotos: PhotoItem[];
  screenshots: PhotoItem[];
  durationMs: number;
}

export interface SignedPhotoScanReport {
  report: PhotoScanReport;
  actionToken: string;
  tokenExpiresInSecs: number;
}

export interface PhotoResolveRequest {
  keepPath: string;
  duplicatePaths: string[];
  action: PhotoDedupAction;
}

export interface PhotoResolveFailure {
  path: string;
  code: string;
  reason: string;
}

export interface PhotoResolveResult {
  processedCount: number;
  reclaimedBytes: number;
  blockedCount: number;
  failures: PhotoResolveFailure[];
}

// ============================================================================
// DriveShift v4.0 Phase 3: Orphaned App Leftovers & NTFS WOF LZX Compactor
// ============================================================================

export type CompressionAlgorithm = "XPRESS8K" | "XPRESS16K" | "LZX";

export interface CompressionInspection {
  folderPath: string;
  supportsWofNtfs: boolean;
  logicalBytes: number;
  onDiskBytes: number;
  alreadySavedBytes: number;
  totalFiles: number;
  eligibleFiles: number;
  eligibleBytes: number;
  estimatedAdditionalSavingsBytes: number;
  durationMs: number;
}

export interface SignedCompressionInspection {
  inspection: CompressionInspection;
  actionToken: string;
  tokenExpiresInSecs: number;
}

export interface CompressionResult {
  folderPath: string;
  algorithm: CompressionAlgorithm;
  compressedFiles: number;
  skippedIncompressible: number;
  skippedLocked: number;
  skippedProtected: number;
  failedFiles: number;
  logicalBytesBefore: number;
  onDiskBytesBefore: number;
  onDiskBytesAfter: number;
  bytesSaved: number;
  blake3VerifiedFiles: number;
  durationMs: number;
}

export interface DecompressionResult {
  folderPath: string;
  decompressedFiles: number;
  skippedLocked: number;
  onDiskBytesBefore: number;
  onDiskBytesAfter: number;
  durationMs: number;
}

export type LeftoverConfidence = "HIGH" | "MEDIUM";

export interface LeftoverCandidate {
  id: string;
  name: string;
  path: string;
  parentLabel: string;
  sizeBytes: number;
  fileCount: number;
  staleDays: number;
  confidence: LeftoverConfidence;
  reasonVi: string;
  reasonEn: string;
}

export interface LeftoverScanReport {
  scanId: string;
  installedSignatureCount: number;
  candidates: LeftoverCandidate[];
  totalReclaimableBytes: number;
  durationMs: number;
}

export interface SignedLeftoverReport {
  report: LeftoverScanReport;
  actionToken: string;
  tokenExpiresInSecs: number;
}

export interface LeftoverCleanupFailure {
  path: string;
  code: string;
  reason: string;
}

export interface LeftoverCleanupResult {
  recycledCount: number;
  cleanedBytes: number;
  blockedCount: number;
  failures: LeftoverCleanupFailure[];
}

// ============================================================================
// DriveShift v4.0 Phase 4: Game-Aware Native Relocator & Windows Startup
// ============================================================================

export type GamePlatform = "RIOT_GAMES" | "STEAM" | "EPIC_GAMES" | "HOYOVERSE";

export type GameRelocationStrategy =
  | "NATIVE_MANIFEST_RELOCATE"
  | "IN_PLACE_WOF_COMPRESS"
  | "BLOCKED_ANTICHEAT";

export type GameAdvisorySeverity = "INFO" | "WARNING" | "BLOCKED";

export interface GameCompatibilityAdvisory {
  code: string;
  severity: GameAdvisorySeverity;
  messageVi: string;
  messageEn: string;
}

export interface DetectedGame {
  id: string;
  platform: GamePlatform;
  title: string;
  appId: string;
  installPath: string;
  driveLetter: string;
  sizeBytes: number;
  fileCount: number;
  manifestPath: string | null;
  anticheatName: string | null;
  recommendedStrategy: GameRelocationStrategy;
  advisories: GameCompatibilityAdvisory[];
}

export interface GameDiscoveryReport {
  games: DetectedGame[];
  totalBytes: number;
  hasSecondaryNtfsDrive: boolean;
  durationMs: number;
}

export interface SignedGameDiscoveryReport {
  report: GameDiscoveryReport;
  actionToken: string;
  tokenExpiresInSecs: number;
}

export interface GameRelocateRequest {
  gameId: string;
  platform: GamePlatform;
  installPath: string;
  manifestPath: string | null;
  appId: string;
  targetRoot: string;
  launcherRegistryPath?: string | null;
  keepSourceBackup?: boolean;
}

export interface GameRelocateResult {
  gameId: string;
  platform: GamePlatform;
  oldPath: string;
  newPath: string;
  manifestUpdatedPath: string | null;
  manifestBackupPath: string | null;
  filesVerifiedBlake3: number;
  bytesMoved: number;
  keptBackupPath: string | null;
  durationMs: number;
}

export interface WindowsStartupDetails {
  enabled: boolean;
  isEphemeralExe: boolean;
  exePath: string;
}

// ============================================================================
// DriveShift v5.0 Phase 5.1: Multi-Drive Diagnosis, Dev Artifacts, Recycle Bin,
// File Unlocker, Startup Optimizer & Multi-Browser Cleaner
// ============================================================================

export type SpaceEntryKind =
  | "FOLDER"
  | "SYSTEM_FILE"
  | "RECYCLE_BIN"
  | "LARGE_ROOT_FILE";

export interface DriveSpaceEntry {
  name: string;
  path: string;
  kind: SpaceEntryKind;
  sizeBytes: number;
  fileCount: number;
  percentOfUsed: number;
}

export interface DriveDiagnosis {
  driveLetter: string;
  rootPath: string;
  label: string;
  driveKind: string;
  fileSystem: string;
  isSystemDrive: boolean;
  totalBytes: number;
  usedBytes: number;
  freeBytes: number;
  isLowSpace: boolean;
  recycleBinBytes: number;
  recycleBinItems: number;
  systemSwapBytes: number;
  topEntries: DriveSpaceEntry[];
}

export interface MultiDriveDiagnosisReport {
  drives: DriveDiagnosis[];
  lowSpaceDrives: string[];
  totalRecycleBinBytes: number;
  durationMs: number;
}

export type DevProjectKind =
  | "RUST_DEBUG"
  | "RUST_RELEASE"
  | "NODE_MODULES"
  | "WEB_BUILD_CACHE"
  | "PYTHON_CACHE"
  | "GRADLE_BUILD"
  | "DOT_NET_BUILD"
  | "UNREAL_INTERMEDIATE";

export interface DevArtifactCandidate {
  id: string;
  projectName: string;
  projectRoot: string;
  artifactPath: string;
  artifactLabel: string;
  projectKind: DevProjectKind;
  markerFile: string;
  sizeBytes: number;
  fileCount: number;
  staleDays: number;
  recommendedDefault: boolean;
  noteVi: string;
  noteEn: string;
}

export interface DevArtifactScanReport {
  scanId: string;
  scannedRoots: string[];
  candidates: DevArtifactCandidate[];
  totalReclaimableBytes: number;
  recommendedBytes: number;
  durationMs: number;
}

export interface SignedDevArtifactReport {
  report: DevArtifactScanReport;
  actionToken: string;
  tokenExpiresInSecs: number;
}

export interface DevArtifactFailure {
  path: string;
  code: string;
  reason: string;
}

export interface DevArtifactPurgeResult {
  purgedCount: number;
  freedBytes: number;
  deletedFiles: number;
  blockedCount: number;
  failures: DevArtifactFailure[];
  durationMs: number;
}

export interface DriveRecycleBinInfo {
  driveLetter: string;
  rootPath: string;
  label: string;
  itemCount: number;
  sizeBytes: number;
}

export interface RecycleBinSummary {
  drives: DriveRecycleBinInfo[];
  totalItems: number;
  totalBytes: number;
}

export interface SignedRecycleBinSummary {
  summary: RecycleBinSummary;
  actionToken: string;
  tokenExpiresInSecs: number;
}

export interface RecyclePurgeResult {
  scope: string;
  freedBytes: number;
  clearedItems: number;
}

export interface DeepLockProcess {
  pid: number;
  name: string;
  executablePath: string | null;
  lockedFile: string | null;
  isCriticalSystem: boolean;
  isExplorer: boolean;
  canTerminate: boolean;
}

export interface LockInspectionReport {
  targetPath: string;
  isDir: boolean;
  isProtectedPath: boolean;
  protectionReason: string | null;
  lockingProcesses: DeepLockProcess[];
  hasExplorerLock: boolean;
  durationMs: number;
}

export interface SignedLockInspectionReport {
  report: LockInspectionReport;
  actionToken: string;
  tokenExpiresInSecs: number;
}

export type UnlockActionMode =
  | "GRACEFUL_CLOSE"
  | "FORCE_TERMINATE"
  | "RESTART_EXPLORER";

export type UnlockFollowup =
  | { type: "UNLOCK_ONLY" }
  | { type: "UNLOCK_AND_RECYCLE" }
  | { type: "UNLOCK_AND_RENAME"; newName: string };

export interface UnlockRequest {
  targetPath: string;
  pids: number[];
  mode: UnlockActionMode;
  followup: UnlockFollowup;
}

export interface UnlockResult {
  targetPath: string;
  closeResults: CloseResult[];
  blockedCriticalPids: number[];
  explorerRestarted: boolean;
  remainingLocks: number;
  followupApplied: boolean;
  followupMessageVi: string;
  followupMessageEn: string;
}

export type StartupScope =
  | "HKCU_RUN"
  | "HKCU_FOLDER"
  | "HKLM_RUN"
  | "HKLM_RUN32";

export type StartupImpact = "HIGH" | "MEDIUM" | "LOW";

export interface StartupEntry {
  id: string;
  name: string;
  command: string;
  scope: StartupScope;
  approvedSubkey: string;
  enabled: boolean;
  editableAsInvoker: boolean;
  recommendedKeep: boolean;
  impact: StartupImpact;
  publisherHint: string;
}

export interface StartupInventory {
  entries: StartupEntry[];
  enabledCount: number;
  disabledCount: number;
  auditHistoryCount: number;
}

export type BrowserFamily = "CHROMIUM" | "GECKO";
export type BrowserTargetKind =
  | "CACHE_DIR"
  | "SQLITE_VACUUM"
  | "HISTORY_DB"
  | "COOKIES_DB";

export interface BrowserCleanItem {
  id: string;
  browserId: string;
  browserName: string;
  profileName: string;
  kind: BrowserTargetKind;
  labelVi: string;
  labelEn: string;
  path: string;
  sizeBytes: number;
  selectedDefault: boolean;
  requiresBrowserClosed: boolean;
}

export interface BrowserProfileSummary {
  browserId: string;
  browserName: string;
  family: BrowserFamily;
  exeName: string;
  isRunning: boolean;
  profileCount: number;
  safeReclaimableBytes: number;
  vacuumDbCount: number;
  items: BrowserCleanItem[];
}

export interface BrowserCleanReport {
  scanId: string;
  browsers: BrowserProfileSummary[];
  totalSafeBytes: number;
  totalVacuumDbs: number;
  runningBrowsers: string[];
  durationMs: number;
}

export interface SignedBrowserCleanReport {
  report: BrowserCleanReport;
  actionToken: string;
  tokenExpiresInSecs: number;
}

export interface BrowserCleanRequest {
  itemPaths: string[];
  vacuumPaths: string[];
  useRecycleBin: boolean;
}

export interface BrowserCleanFailure {
  path: string;
  code: string;
  reason: string;
}

export interface BrowserCleanResult {
  cleanedItems: number;
  vacuumedDbs: number;
  freedBytes: number;
  vacuumSavedBytes: number;
  skippedRunning: number;
  failures: BrowserCleanFailure[];
}

export interface BrowserExtensionInfo {
  browserName: string;
  profileName: string;
  extensionId: string;
  name: string;
  version: string;
  path: string;
  sensitivePermissions: string[];
  riskLevel: string;
}

export interface BrowserHomepageInfo {
  browserName: string;
  profileName: string;
  homepage: string | null;
  startupUrls: string[];
  suspicious: boolean;
  noteVi: string;
  noteEn: string;
}

export interface BrowserSecurityAudit {
  extensions: BrowserExtensionInfo[];
  homepages: BrowserHomepageInfo[];
  highRiskExtensionCount: number;
  suspiciousHomepageCount: number;
}

// ============================================================================
// DriveShift v5.0 Phase 5.2: Focus / Game Boost (EcoQoS), Auto Shutdown,
// Context Menu Manager (LegacyDisable), Surgical Repair & Win 11 Tweaks
// ============================================================================

export type BoostMode = "GAME" | "WORK" | "ECONOMY";

export interface BoostProcessCandidate {
  pid: number;
  name: string;
  workingSetBytes: number;
  originalPriority: number;
  recommendedDefault: boolean;
  categoryVi: string;
  categoryEn: string;
}

export interface ThrottledProcessEntry {
  pid: number;
  name: string;
  originalPriority: number;
  ecoQosApplied: boolean;
}

export interface BoostSessionRecord {
  id: string;
  mode: BoostMode;
  prevPowerGuid: string | null;
  powerPlanChanged: boolean;
  throttledProcesses: ThrottledProcessEntry[];
  trimmedRamBytes: number;
  startedAt: string;
}

export interface BoostPlan {
  mode: BoostMode;
  currentPowerSchemeGuid: string | null;
  targetPowerSchemeLabelVi: string;
  targetPowerSchemeLabelEn: string;
  candidates: BoostProcessCandidate[];
  totalCandidateRamBytes: number;
  activeSession: BoostSessionRecord | null;
}

export interface BoostApplyRequest {
  mode: BoostMode;
  pids: number[];
  trimRamOnce: boolean;
}

export interface BoostRestoreReport {
  sessionId: string;
  restoredProcessCount: number;
  skippedExitedCount: number;
  powerPlanRestored: boolean;
}

export type AutoShutdownAction = "SHUTDOWN" | "SLEEP" | "RESTART";

export type AutoShutdownTrigger =
  | { type: "COUNTDOWN"; delaySeconds: number }
  | { type: "AFTER_TRANSFER_QUEUE" };

export interface AutoShutdownRequest {
  action: AutoShutdownAction;
  trigger: AutoShutdownTrigger;
}

export interface AutoShutdownStatus {
  active: boolean;
  action: AutoShutdownAction | null;
  trigger: AutoShutdownTrigger | null;
  remainingSeconds: number | null;
  inFinalWarning: boolean;
  scheduledAt: string | null;
}

export type ContextMenuLocation = "FILES" | "FOLDERS" | "BACKGROUND";

export interface ShellContextMenuEntry {
  id: string;
  keyName: string;
  displayName: string;
  command: string;
  location: ContextMenuLocation;
  registryPath: string;
  editableAsInvoker: boolean;
  enabled: boolean;
}

export type SurgicalRepairKind =
  | "BROKEN_SHORTCUT"
  | "GHOST_UNINSTALL"
  | "DEAD_APP_PATH";

export interface SurgicalRepairItem {
  id: string;
  kind: SurgicalRepairKind;
  title: string;
  targetPath: string;
  brokenReference: string;
  reasonVi: string;
  reasonEn: string;
}

export interface SurgicalRepairReport {
  scanId: string;
  items: SurgicalRepairItem[];
  skippedOfflineDriveCount: number;
  durationMs: number;
}

export interface SignedSurgicalRepairReport {
  report: SurgicalRepairReport;
  actionToken: string;
  tokenExpiresInSecs: number;
}

export interface RegistryUndoSnapshot {
  id: string;
  label: string;
  regBackupPath: string;
  affectedCount: number;
  createdAt: string;
  restoredAt: string | null;
}

export interface SurgicalRepairResult {
  repairedShortcuts: number;
  repairedRegistryKeys: number;
  backupSnapshot: RegistryUndoSnapshot | null;
  errors: string[];
}

export interface SafeSystemTweak {
  id: string;
  titleVi: string;
  titleEn: string;
  descriptionVi: string;
  descriptionEn: string;
  enabled: boolean;
  requiresExplorerRestart: boolean;
}

// ============================================================================
// DriveShift v5.0 Phase 5.3: Clean App Uninstaller, Install Monitor
// (`Pre/Post Snapshot Diff`) & Microsoft `winget` Updater
// ============================================================================

export type InstalledAppSource =
  | "CLASSIC_USER"
  | "CLASSIC_MACHINE"
  | "STORE_UWP";

export interface InstalledAppInfo {
  id: string;
  name: string;
  publisher: string;
  version: string;
  installDate: string;
  estimatedBytes: number;
  source: InstalledAppSource;
  installLocation: string | null;
  uninstallCommand: string | null;
  packageFullName: string | null;
  isProtectedSystem: boolean;
  protectionReason: string | null;
  monitoredManifestId: string | null;
}

export interface InstalledAppsReport {
  apps: InstalledAppInfo[];
  classicCount: number;
  storeCount: number;
  monitoredCount: number;
  durationMs: number;
}

export interface UninstallLeftoverItem {
  path: string;
  label: string;
  sizeBytes: number;
  fileCount: number;
  fromInstallMonitor: boolean;
}

export interface UninstallFollowupReport {
  appId: string;
  appName: string;
  uninstallerLaunched: boolean;
  exitCode: number | null;
  leftovers: UninstallLeftoverItem[];
  totalLeftoverBytes: number;
  messageVi: string;
  messageEn: string;
}

export interface SignedUninstallFollowupReport {
  report: UninstallFollowupReport;
  actionToken: string;
  tokenExpiresInSecs: number;
}

export interface UninstallLeftoverCleanResult {
  recycledCount: number;
  freedBytes: number;
  blockedCount: number;
  failures: string[];
}

export interface InstallManifestRecord {
  id: string;
  appName: string;
  installerPath: string;
  createdDirs: string[];
  createdShortcuts: string[];
  createdRegKeys: string[];
  installedAt: string;
}

export interface WingetPackageUpdate {
  name: string;
  id: string;
  currentVersion: string;
  availableVersion: string;
  source: string;
}

export interface SoftwareUpdateReport {
  wingetAvailable: boolean;
  wingetPath: string | null;
  packages: WingetPackageUpdate[];
  noteVi: string;
  noteEn: string;
  durationMs: number;
}

export interface SignedSoftwareUpdateReport {
  report: SoftwareUpdateReport;
  actionToken: string;
  tokenExpiresInSecs: number;
}

export interface WingetUpgradeOutcome {
  packageId: string;
  succeeded: boolean;
  exitCode: number | null;
  message: string;
}

export interface SoftwareUpdateExecution {
  upgradedCount: number;
  failedCount: number;
  cancelled: boolean;
  outcomes: WingetUpgradeOutcome[];
  durationMs: number;
}

// ============================================================================
// DriveShift v5.0 Phase 5.4: Safe Vault, File Shredder, DNS Guard,
// Smart Drive Optimize, Hardware/Driver Health & Live System Monitor
// ============================================================================

export type SafeVaultMode = "QUICK_LOCK" | "ENCRYPTED_VAULT";

export interface SafeVaultEntry {
  id: string;
  mode: SafeVaultMode;
  originalPath: string;
  vaultPath: string;
  displayName: string;
  sizeBytes: number;
  blake3Original: string | null;
  status: string;
  lockedAt: string;
  existsOnDisk: boolean;
}

export interface SafeVaultStatus {
  initialized: boolean;
  defaultVaultDir: string;
  entries: SafeVaultEntry[];
  lockedCount: number;
  encryptedCount: number;
  totalProtectedBytes: number;
}

export interface PasswordStrengthReport {
  score: number;
  labelVi: string;
  labelEn: string;
  meetsMinimum: boolean;
  hintsVi: string[];
  hintsEn: string[];
}

export interface VaultInitResult {
  recoveryKey: string;
  createdAt: string;
}

export interface VaultEncryptResult {
  entry: SafeVaultEntry;
  chunksEncrypted: number;
  blake3Hex: string;
  originalDeleted: boolean;
}

export interface VaultDecryptResult {
  entryId: string;
  restoredPath: string;
  bytesRestored: number;
  blake3Hex: string;
  vaultFileRemoved: boolean;
}

export interface ShredTargetInfo {
  path: string;
  displayName: string;
  isDir: boolean;
  fileCount: number;
  sizeBytes: number;
  driveLetter: string;
  driveKind: DriveKind;
  isSsd: boolean;
  blocked: boolean;
  blockCode: string | null;
  blockReason: string | null;
}

export interface ShredInspection {
  targets: ShredTargetInfo[];
  allowedPaths: string[];
  totalFiles: number;
  totalBytes: number;
  anyOnSsd: boolean;
  recommendedPasses: number;
  ssdWarningVi: string | null;
  ssdWarningEn: string | null;
}

export interface SignedShredInspection {
  inspection: ShredInspection;
  actionToken: string;
  tokenExpiresInSecs: number;
}

export interface ShredResult {
  shreddedFiles: number;
  shreddedDirs: number;
  shreddedBytes: number;
  passesUsed: number;
  failedItems: string[];
  cancelled: boolean;
}

export type DnsPreset = "CLOUDFLARE" | "GOOGLE" | "QUAD9" | "AUTOMATIC_DHCP";
export type DnsTrustLevel =
  | "TRUSTED_PUBLIC"
  | "LOCAL_ROUTER"
  | "UNKNOWN_EXTERNAL";

export interface DnsServerInfo {
  address: string;
  trustLevel: DnsTrustLevel;
  providerLabel: string;
}

export interface NetworkAdapterDns {
  friendlyName: string;
  description: string;
  isUp: boolean;
  dnsServers: DnsServerInfo[];
  hasSuspiciousDns: boolean;
}

export interface DnsProviderLatency {
  preset: DnsPreset;
  name: string;
  primaryIp: string;
  secondaryIp: string;
  dohTemplate: string;
  latencyMs: number | null;
  reachable: boolean;
  descriptionVi: string;
  descriptionEn: string;
}

export interface DnsStatusReport {
  adapters: NetworkAdapterDns[];
  providers: DnsProviderLatency[];
  anySuspiciousDns: boolean;
  fastestPreset: DnsPreset | null;
  checkedAt: string;
}

export interface DnsFlushResult {
  flushed: boolean;
  durationMs: number;
  messageVi: string;
  messageEn: string;
}

export interface DnsApplyResult {
  adapterName: string;
  preset: DnsPreset;
  applied: boolean;
  dohConfigured: boolean;
  needsAdmin: boolean;
  messageVi: string;
  messageEn: string;
  manualCommand: string | null;
}

export type DriveOptimizeAction =
  | "TRIM_SSD"
  | "DEFRAG_HDD"
  | "SKIP_UNSUPPORTED";
export type VolumeDirtyState = "CLEAN" | "DIRTY" | "REQUIRES_ADMIN_CHECK";

export interface DriveHealthEntry {
  letter: string;
  label: string;
  fileSystem: string;
  driveKind: DriveKind;
  totalBytes: number;
  freeBytes: number;
  dirtyState: VolumeDirtyState;
  recommendedAction: DriveOptimizeAction;
  actionLabelVi: string;
  actionLabelEn: string;
}

export interface SecurityShieldAudit {
  defenderRealtimeEnabled: boolean | null;
  firewallPrivateEnabled: boolean | null;
  firewallPublicEnabled: boolean | null;
  summaryVi: string;
  summaryEn: string;
}

export interface DriveAndSecurityHealthReport {
  drives: DriveHealthEntry[];
  securityAudit: SecurityShieldAudit;
  checkedAt: string;
}

export interface DriveOptimizeResult {
  driveLetter: string;
  driveKind: DriveKind;
  action: DriveOptimizeAction;
  succeeded: boolean;
  needsAdmin: boolean;
  messageVi: string;
  messageEn: string;
  manualCommand: string | null;
}

export interface HardwareProblemDevice {
  instanceId: string;
  name: string;
  deviceClass: string;
  problemCode: number;
  problemMessageVi: string;
  problemMessageEn: string;
}

export interface HardwareDriverReport {
  totalPresentDevices: number;
  problemDevices: HardwareProblemDevice[];
  healthy: boolean;
  defaultBackupDir: string;
  checkedAt: string;
}

export interface DriverBackupResult {
  destDir: string;
  exportedPackages: number;
  totalBytes: number;
  succeeded: boolean;
  needsAdmin: boolean;
  messageVi: string;
  messageEn: string;
  manualCommand: string | null;
}

export interface LiveProcessInfo {
  pid: number;
  name: string;
  exePath: string | null;
  memoryBytes: number;
  isProtected: boolean;
  canEcoqos: boolean;
}

export interface LiveDriveUsage {
  letter: string;
  label: string;
  driveKind: DriveKind;
  totalBytes: number;
  freeBytes: number;
  usedBytes: number;
  usedPercent: number;
}

export interface LiveSystemSnapshot {
  cpuPercent: number;
  ramUsedBytes: number;
  ramTotalBytes: number;
  ramPercent: number;
  uptimeSecs: number;
  processCount: number;
  topProcesses: LiveProcessInfo[];
  drives: LiveDriveUsage[];
  sampledAt: string;
}

export interface EcoQosToggleResult {
  pid: number;
  processName: string;
  ecoqosEnabled: boolean;
  messageVi: string;
  messageEn: string;
}

export interface RecycledItemSummary {
  id: string;
  driveLetter: string;
  iFilePath: string;
  rFilePath: string;
  originalPath: string;
  displayName: string;
  sizeBytes: number;
  isDir: boolean;
  deletedAt: string;
  canRestore: boolean;
}

export interface RecycledRestoreResult {
  originalPath: string;
  restored: boolean;
  messageVi: string;
  messageEn: string;
}

// ============================================================================
// DriveShift v4.1.0 Anti-Ads Backend & Extension IPC Contract (Phase G / P1-P3)
// Wire field names match Rust serde JSON output 1:1 (do not rename without updating Rust).
// ============================================================================

export type AntiAdsLayerState =
  | "OFF"
  | "STARTING"
  | "ON"
  | "DEGRADED"
  | "OVERRIDDEN"
  | "BLOCKED_UAC"
  | "NOT_INSTALLED"
  | "ERROR";

export type AntiAdsDnsOwner =
  | "System"
  | "NetworkDnsModule"
  | "AntiAds"
  | "ExternalOverride";

export type AntiAdsPort53ProbeVerdict =
  | "NOT_RUN"
  | "PORT53_DETECTED_OK"
  | "PORT53_HIJACKED";

export type AntiAdsElevationAction = "apply" | "restore" | "recover";

export type AntiAdsElevationResultStatus =
  | "OK"
  | "ELEVATION_CANCELLED"
  | "TIMEOUT"
  | "ERROR";

export interface AntiAdsPort53ListenerInfo {
  protocol: string;
  local_addr: string;
  pid: number;
  process_name: string | null;
  services: string[];
  is_self: boolean;
  overlaps_loopback: boolean;
}

export interface AntiAdsPort53LiveProbeResult {
  target_v4: string;
  target_v6: string | null;
  b1_domain: string;
  b1_v4_answers: string[];
  b1_v4_ok: boolean;
  b1_v6_answers: string[];
  b1_v6_ok: boolean;
  b2_domain: string;
  b2_answers: string[];
  b2_ok: boolean;
  b3_domain: string;
  b3_rcode: number | null;
  b3_answers: string[];
  b3_ok: boolean;
  verdict: AntiAdsPort53ProbeVerdict;
  detail: string;
  elapsed_ms: number;
}

export interface AntiAdsSkippedAdapterLog {
  adapter_name: string;
  interface_index: number;
  state: string;
  has_v4_gateway: boolean;
  has_v6_gateway: boolean;
  reason_code: string;
  detail: string;
}

export interface AntiAdsDnsAdapterSnapshot {
  adapter_name: string;
  ipv4_is_dhcp: boolean;
  ipv4_servers: string[];
  ipv6_is_dhcp: boolean;
  ipv6_servers: string[];
  captured_at: string;
}

export interface AntiAdsAdapterBeforeAfter {
  adapter_name: string;
  before: AntiAdsDnsAdapterSnapshot | null;
  after: AntiAdsDnsAdapterSnapshot | null;
  netsh_calls: number;
  ok: boolean;
  needs_admin: boolean;
  error: string | null;
}

export interface AntiAdsStartupRecoveryInfo {
  wal_found: boolean;
  wal_path: string;
  wal_pid: number;
  recovered: boolean;
  wal_deleted: boolean;
  needs_uac: boolean;
  auto_uac_attempted: boolean;
  blocking_modal: boolean;
  reason_code: string | null;
  adapters: AntiAdsAdapterBeforeAfter[];
  detail: string;
  pid: number;
  exe_path: string;
  timestamp: string;
}

export interface AntiAdsExtensionHeartbeatInfo {
  connected: boolean;
  extension_id: string;
  origin: string;
  extension_version: string;
  enabled: boolean;
  rules_loaded: number;
  rules_planned: number;
  enabled_rulesets_count: number;
  total_rulesets_count: number;
  quota_available: number;
  quota_shortfall: number;
  cosmetic_domains_count: number;
  cosmetic_selectors_total: number;
  yt_hook_loaded: boolean;
  registered_scripts_count: number;
  host_pid: number;
  browser_hint: string;
  last_seen_at: string;
}

export interface AntiAdsLocalProxyStats {
  requests_total: number;
  blocked_total: number;
  tunneled_total: number;
  bypassed_total: number;
  youtube_mitm_connections: number;
  youtube_ads_pruned: number;
  spotify_ads_blocked?: number;
  soundcloud_ads_blocked?: number;
  errors_total: number;
}

export interface AntiAdsFeedFetchReport {
  id: string;
  name: string;
  url: string;
  ok: boolean;
  bytes: number;
  lines: number;
  error: string | null;
}

export interface AntiAdsFilterListsMeta {
  schema_version: number;
  updated_at: string;
  sha256: string;
  valid_rules: number;
  unique_domains: number;
  merged_bytes: number;
  source: string;
  feeds: AntiAdsFeedFetchReport[];
}

export interface AntiAdsFilterListsUpdateResult {
  ok: boolean;
  changed: boolean;
  meta: AntiAdsFilterListsMeta;
  duration_ms: number;
  detail: string;
}

export type CleanMediaPlatform = "youtube" | "spotify" | "soundcloud";

export interface CleanMediaLaunchResult {
  platform: CleanMediaPlatform;
  url: string;
  browser_name: string;
  browser_exe: string;
  launched: boolean;
  shortcut_path: string | null;
  detail: string;
}

export interface RamTrimReport {
  ramUsedBeforeBytes: number;
  ramUsedAfterBytes: number;
  ramTotalBytes: number;
  reclaimedBytes: number;
  trimmedProcesses: number;
  skippedProtected: number;
  durationMs: number;
  messageVi: string;
  messageEn: string;
}

export interface AntiAdsLocalProxySelfTest {
  proxy_addr: string;
  ad_connect_blocked: boolean;
  ad_connect_status: string;
  ad_http_blocked: boolean;
  ad_http_status: string;
  bank_bypass_verified: boolean;
  youtube_mitm_eligible: boolean;
  passed: boolean;
  detail: string;
}

export interface AntiAdsDetectedBrowser {
  id: string;
  display_name: string;
  installed: boolean;
  extension_installed: boolean;
  matched_extension_id: string | null;
  store_registry_registered: boolean;
}

export interface AntiAdsStoreRegistrySync {
  store_ids_configured: boolean;
  chrome_store_id: string | null;
  edge_store_id: string | null;
  registered_browsers: string[];
  native_hosts_synced: string[];
  detail: string;
}

export interface AntiAdsPipelineStep {
  id: string;
  label: string;
  status: string;
  detail: string;
}

export interface AntiAdsStatus {
  master: AntiAdsLayerState;
  layer_a: AntiAdsLayerState;
  layer_b: AntiAdsLayerState;
  layer_c: AntiAdsLayerState;
  layer_d: AntiAdsLayerState;
  dns_owner: AntiAdsDnsOwner;
  reason_code: string | null;
  detail: string;
  pid: number;
  exe_path: string;
  timestamp: string;
  is_elevated: boolean;
  blocking_modal: boolean;
  warnings: string[];
  port_53_shared_with: AntiAdsPort53ListenerInfo[];
  port_53_probe: AntiAdsPort53LiveProbeResult | null;
  layer_b_bind_v4: string | null;
  layer_b_bind_v6: string | null;
  warp_detected: boolean;
  doh_bypass_detected: boolean;
  doh_warning_vi: string | null;
  extension_status: AntiAdsExtensionHeartbeatInfo | null;
  active_adapters: string[];
  skipped_adapters: AntiAdsSkippedAdapterLog[];
  recovered_on_startup: AntiAdsStartupRecoveryInfo | null;
  proxy_state?: AntiAdsLayerState;
  proxy_addr?: string | null;
  proxy_system_applied?: boolean;
  proxy_stats?: AntiAdsLocalProxyStats;
  proxy_self_test?: AntiAdsLocalProxySelfTest | null;
  youtube_mitm_active?: boolean;
  ca_trusted?: boolean;
  ca_thumbprint?: string | null;
  ca_declined?: boolean;
  browsers_detected?: AntiAdsDetectedBrowser[];
  store_registry_sync?: AntiAdsStoreRegistrySync;
  pipeline_steps?: AntiAdsPipelineStep[];
  watchdog_active?: boolean;
  watchdog_pid?: number | null;
  tier1_enforceable_rules?: number;
}

export interface AntiAdsEnableOptions {
  enableLayerA?: boolean;
  enableLayerB?: boolean;
  applySystemDns?: boolean;
  allowUac?: boolean;
  layerAListPath?: string;
  layerBListPath?: string;
  enableLocalProxy?: boolean;
  applySystemProxy?: boolean;
  enableYoutubeMitm?: boolean;
  installYoutubeCa?: boolean;
}

export interface AntiAdsDisableOptions {
  allowUac?: boolean;
}

export interface AntiAdsElevationResultFile {
  status: AntiAdsElevationResultStatus;
  ok: boolean;
  win32_error: number | null;
  action: AntiAdsElevationAction;
  elevated_pid: number | null;
  requested_pid: number;
  exe_path: string;
  wal_path: string;
  adapters: AntiAdsAdapterBeforeAfter[];
  skipped_adapters: AntiAdsSkippedAdapterLog[];
  cache_flushed: boolean;
  error: string | null;
  timestamp: string;
}

export interface AntiAdsProcessMemoryInfo {
  pid: number;
  working_set_bytes: number;
  peak_working_set_bytes: number;
  private_bytes: number;
  working_set_mb: number;
  peak_working_set_mb: number;
  private_mb: number;
}

export interface AntiAdsFootprintBreakdown {
  startup_before_ipc_and_ui: AntiAdsProcessMemoryInfo;
  app_base_and_ipc_before_enable: AntiAdsProcessMemoryInfo;
  after_layer_a: AntiAdsProcessMemoryInfo;
  after_layer_b: AntiAdsProcessMemoryInfo;
  ipc_and_app_runtime_ws_delta_mb: number;
  ipc_and_app_runtime_private_delta_mb: number;
  layer_a_ws_delta_mb: number;
  layer_a_private_delta_mb: number;
  layer_a_peak_delta_mb: number;
  layer_a_from_cache: boolean;
  layer_a_cache_bytes: number;
  layer_b_ws_delta_mb: number;
  layer_b_private_delta_mb: number;
  layer_b_peak_delta_mb: number;
  layer_b_unique_domains: number;
  layer_b_hickory_entries: number;
  total_enable_ws_delta_mb: number;
  total_enable_private_delta_mb: number;
  total_enable_peak_delta_mb: number;
  layer_b_exceeds_15mb_budget: boolean;
  layer_b_reduction_proposals: string[];
}

export interface AntiAdsMalformedRuleSample {
  line_no: number;
  raw_line: string;
  reason: string;
}

export interface AntiAdsFilterListAudit {
  total_lines: number;
  blank_lines: number;
  comment_and_header_lines: number;
  duplicate_lines: number;
  valid_unique_rules: number;
  valid_network_rules: number;
  valid_cosmetic_rules: number;
  malformed_unique_lines: number;
  accounting_exact: boolean;
  malformed_by_reason: Record<string, number>;
  malformed_samples: AntiAdsMalformedRuleSample[];
}

export interface AntiAdsCoreEngineStats {
  cache_key_sha256: string;
  from_cache: boolean;
  valid_rule_count: number;
  skipped_malformed_count: number;
  cache_bytes: number;
  compile_ms: number;
  audit: AntiAdsFilterListAudit;
}

export interface AntiAdsInventory {
  pid: number;
  exe_path: string;
  timestamp: string;
  canonical_lists_dir: string;
  bench_list_path_flag: string | null;
  lists_missing: boolean;
  rules_formula: string;
  layer_a_loaded: boolean;
  layer_a_source_kind: string;
  layer_a_list_path: string;
  layer_a_stats: AntiAdsCoreEngineStats | null;
  layer_a_file_valid_rules: number;
  layer_a_file_non_comment_lines: number;
  layer_b_loaded: boolean;
  layer_b_source_kind: string;
  layer_b_list_path: string;
  layer_b_file_planned_unique_hosts: number;
  layer_b_file_planned_entries: number;
  layer_b_unique_domains: number;
  layer_b_hickory_entries: number;
  layer_b_silent_drops: number;
  rules_match_inventory: boolean;
  rules_loaded_total: number;
  rules_planned_total: number;
}

export interface AntiAdsEnableResult {
  status: AntiAdsStatus;
  elevation: AntiAdsElevationResultFile | null;
  inventory: AntiAdsInventory;
  footprint_breakdown: AntiAdsFootprintBreakdown | null;
}

export interface AntiAdsDisableResult {
  status: AntiAdsStatus;
  elevation: AntiAdsElevationResultFile | null;
}

export interface AntiAdsAdapterInspection {
  adapter_name: string;
  interface_index: number;
  state: string;
  has_v4_gateway: boolean;
  has_v6_gateway: boolean;
  ipv4_gateways: string[];
  ipv6_gateways: string[];
  ipv4_is_dhcp: boolean;
  ipv4_servers: string[];
  ipv6_is_dhcp: boolean;
  ipv6_servers: string[];
  is_warp_dns: boolean;
  is_loopback_dns: boolean;
  eligible: boolean;
  skip_reason: string | null;
}

export interface AntiAdsNetworkInventorySnapshot {
  all_adapters: AntiAdsAdapterInspection[];
  eligible_adapters: AntiAdsAdapterInspection[];
  skipped_adapters: AntiAdsSkippedAdapterLog[];
  warp_service_running: boolean;
  warp_dns_active: boolean;
}

export interface AntiAdsMultiAdapterWal {
  schema_version: number;
  pid: number;
  created_at: string;
  adapters: AntiAdsDnsAdapterSnapshot[];
  skipped_adapters: AntiAdsSkippedAdapterLog[];
  target_ipv4: string;
  target_ipv6: string;
}

export interface AntiAdsDohProbeEntry {
  source: string;
  path: string;
  detected_value: string;
  bypasses_layer_b: boolean;
}

export interface AntiAdsDohBypassReport {
  bypass_detected: boolean;
  warning_vi: string | null;
  probes: AntiAdsDohProbeEntry[];
}

export interface AntiAdsDomainStatsSnapshot {
  day: string;
  total_blocked: number;
  by_layer: Record<string, number>;
  by_category: Record<string, number>;
  by_domain: Record<string, number>;
}

export interface AntiAdsDiag {
  status: AntiAdsStatus;
  inventory: AntiAdsInventory;
  memory: AntiAdsProcessMemoryInfo;
  footprint_breakdown: AntiAdsFootprintBreakdown | null;
  port_53_all_listeners: AntiAdsPort53ListenerInfo[];
  network: AntiAdsNetworkInventorySnapshot;
  wal_path: string;
  wal_exists: boolean;
  wal_snapshot: AntiAdsMultiAdapterWal | null;
  last_elevation: AntiAdsElevationResultFile | null;
  doh_bypass: AntiAdsDohBypassReport;
  dns_stats: AntiAdsDomainStatsSnapshot;
  startup_recovery: AntiAdsStartupRecoveryInfo | null;
}

// ============================================================================
// DriveShift v4.1.0 Phase 3–5: Privacy Shield, WHQL Driver Center & App Updater
// ============================================================================

export type PrivacyTier = "recommended" | "deep";

export interface PrivacyRuleStatus {
  id: string;
  tier: PrivacyTier;
  titleVi: string;
  titleEn: string;
  descVi: string;
  descEn: string;
  regSubkey: string;
  regValueName: string;
  protected: boolean;
  currentValue: number | null;
  targetValue: number;
}

export interface BloatwareAppItem {
  packageName: string;
  packageFullName: string;
  displayName: string;
  descVi: string;
  descEn: string;
}

export interface PrivacyShieldAudit {
  rules: PrivacyRuleStatus[];
  protectedCount: number;
  totalCount: number;
  scorePercent: number;
  hasUndoBackup: boolean;
  undoRegPath: string | null;
  bloatwareApps: BloatwareAppItem[];
  auditedAt: string;
}

export interface PrivacyApplyResult {
  appliedCount: number;
  undoRegPath: string | null;
  audit: PrivacyShieldAudit;
  messageVi: string;
  messageEn: string;
}

export interface BloatwareRemoveResult {
  removed: string[];
  failed: string[];
  messageVi: string;
  messageEn: string;
}

export interface WhqlDriverUpdateItem {
  updateId: string;
  title: string;
  driverClass: string;
  driverModel: string;
  driverManufacturer: string;
  driverVerDate: string;
  maxDownloadSizeBytes: number;
  isDownloaded: boolean;
  isMandatory: boolean;
}

export interface WhqlDriverScanReport {
  updates: WhqlDriverUpdateItem[];
  totalAvailable: number;
  scannedAt: string;
  source: string;
  messageVi: string;
  messageEn: string;
}

export interface AppUpdateCheckResult {
  currentVersion: string;
  latestVersion: string;
  hasUpdate: boolean;
  releaseUrl: string;
  releaseName: string;
  publishedAt: string;
  notesPreview: string;
}

// ============================================================================
// DriveShift v4.2 Sprint 1: AI Vibe-Coding & Project Deep Cleaner
// ============================================================================

export type AiSafetyTier = "GREEN_SAFE" | "AMBER_REVIEW" | "RED_PROTECTED";

export type AiEcosystem =
  | "ANTIGRAVITY_GEMINI"
  | "CURSOR_IDE"
  | "WINDSURF_IDE"
  | "VS_CODE_AI"
  | "CLAUDE_CODE"
  | "PLAYWRIGHT_MCP"
  | "PACKAGE_CACHE"
  | "PROJECT_BUILD";

export type AiCleanMode = "RECYCLE" | "PURGE_BUILD" | "COMPRESS_WOF";

export interface AiFootprintItem {
  id: string;
  ecosystem: AiEcosystem;
  tier: AiSafetyTier;
  title: string;
  projectName: string | null;
  projectRoot: string | null;
  path: string;
  sizeBytes: number;
  fileCount: number;
  lastActiveDays: number;
  isActiveLocked: boolean;
  recommendedDefault: boolean;
  canCompressWof: boolean;
  allowFastPurge: boolean;
  reasonVi: string;
  reasonEn: string;
}

export interface AiProtectedGuardSummary {
  protectedItemsSkipped: number;
  activeSessionsProtected: number;
  redBlockExamples: string[];
}

export interface AiFootprintReport {
  scanId: string;
  scannedRoots: string[];
  items: AiFootprintItem[];
  totalReclaimableBytes: number;
  greenSafeBytes: number;
  amberReviewBytes: number;
  protectedSummary: AiProtectedGuardSummary;
  durationMs: number;
  scannedAt: string;
}

export interface SignedAiFootprintReport {
  report: AiFootprintReport;
  actionToken: string;
  tokenExpiresInSecs: number;
}

export interface AiCleanItemOutcome {
  path: string;
  succeeded: boolean;
  freedBytes: number;
  deletedFiles: number;
  code: string;
  message: string;
}

export interface AiCleanExecutionReport {
  mode: AiCleanMode;
  cleanedCount: number;
  blockedCount: number;
  freedBytes: number;
  deletedFiles: number;
  outcomes: AiCleanItemOutcome[];
  durationMs: number;
  messageVi: string;
  messageEn: string;
}

// ============================================================================
// DriveShift v4.3 Sprint 2: Game Net-Boost & Per-App Network X-Ray
// ============================================================================

export type GameTitle = "VALORANT" | "LEAGUE_OF_LEGENDS" | "CS2";

export type PingGrade = "EXCELLENT" | "GOOD" | "SPIKY" | "POOR" | "UNREACHABLE";

export interface GameServerProbeResult {
  id: string;
  game: GameTitle;
  regionLabel: string;
  host: string;
  resolvedIp: string | null;
  protocol: string;
  samplesSent: number;
  samplesReceived: number;
  packetLossPercent: number;
  minMs: number | null;
  avgMs: number | null;
  p95Ms: number | null;
  maxMs: number | null;
  jitterMs: number | null;
  rttHistoryMs: (number | null)[];
  grade: PingGrade;
}

export interface GameServerProbeReport {
  results: GameServerProbeResult[];
  bestRegionId: string | null;
  durationMs: number;
  probedAt: string;
}

export type AppNetCategory =
  | "ACTIVE_GAME"
  | "ANTI_CHEAT_PROTECTED"
  | "BACKGROUND_BANDWIDTH_HOG"
  | "VOICE_CHAT"
  | "BROWSER"
  | "SYSTEM_PROTECTED"
  | "OTHER";

export interface AppNetworkEntry {
  pid: number;
  processName: string;
  exePath: string | null;
  category: AppNetCategory;
  tcpEstablishedCount: number;
  tcpTotalCount: number;
  udpSocketCount: number;
  ioTotalBytes: number;
  remoteEndpoints: string[];
  canThrottleEcoqos: boolean;
  noteVi: string;
  noteEn: string;
}

export interface DetectedGameProcess {
  pid: number;
  processName: string;
  gameLabel: string;
  tcpConnections: number;
  udpSockets: number;
}

export interface AppNetworkXrayReport {
  apps: AppNetworkEntry[];
  detectedGames: DetectedGameProcess[];
  backgroundHogCount: number;
  totalTcpEstablished: number;
  totalUdpSockets: number;
  sampledAt: string;
}

export interface WifiAdapterGuardInfo {
  interfaceGuid: string;
  description: string;
  connectedSsid: string | null;
  signalQualityPercent: number | null;
  backgroundScanEnabled: boolean | null;
}

export interface GameQosPolicyStatus {
  valorantDscp46: boolean;
  lolDscp46: boolean;
  cs2Dscp46: boolean;
  allApplied: boolean;
}

export interface RelayTier2Status {
  available: boolean;
  modeLabel: string;
  noteVi: string;
  noteEn: string;
}

export interface NetBoostStatus {
  active: boolean;
  wifiAntiSpikeActive: boolean;
  wifiNeedsUac: boolean;
  wifiAdapters: WifiAdapterGuardInfo[];
  throttledPids: number[];
  throttledNames: string[];
  qosPolicy: GameQosPolicyStatus;
  relayTier2: RelayTier2Status;
  walPresent: boolean;
  detailVi: string;
  detailEn: string;
  updatedAt: string;
}

export interface NetBoostEnableOptions {
  disableWifiBgScan?: boolean;
  throttleBackgroundHogs?: boolean;
  includeBrowsers?: boolean;
}

export interface QosApplyResult {
  requestedEnable: boolean;
  status: GameQosPolicyStatus;
  uacPrompted: boolean;
  messageVi: string;
  messageEn: string;
}

// ============================================================================
// DriveShift v4.4 Sprint 3: Watchdog-Protected App Deep-Freeze
// ============================================================================

export interface FreezableAppGroup {
  appKey: string;
  displayName: string;
  pids: number[];
  processCount: number;
  totalWorkingSetBytes: number;
  isFrozen: boolean;
  reclaimedBytesWhenFrozen: number;
  isProtected: boolean;
  protectionReason: string | null;
}

export interface DeepFreezeSnapshot {
  groups: FreezableAppGroup[];
  frozenGroupCount: number;
  frozenPidCount: number;
  totalReclaimedBytes: number;
  walPath: string;
  sampledAt: string;
}

export interface DeepFreezeActionResult {
  appKey: string;
  frozen: boolean;
  affectedPids: number;
  ramBeforeBytes: number;
  ramAfterBytes: number;
  reclaimedBytes: number;
  snapshot: DeepFreezeSnapshot;
  messageVi: string;
  messageEn: string;
}

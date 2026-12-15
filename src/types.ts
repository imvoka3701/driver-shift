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

export type ActiveTab =
  | "move"
  | "presets"
  | "scanner"
  | "dedup"
  | "vault"
  | "history"
  | "settings";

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

export interface AppSettings {
  defaultTargetRoot: string;
  defaultVerifyLevel: VerifyLevel;
  defaultKeepSafetyBackup: boolean;
  theme: "system" | "light" | "dark";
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

export type ActiveTab = "move" | "scanner" | "vault" | "history" | "settings";

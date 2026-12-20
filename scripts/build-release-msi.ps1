<#
.SYNOPSIS
  DriveShift v4.1.0 — Production Release MSI Builder with Bundled Anti-Ads Lists (Phase 3).

.DESCRIPTION
  Produces a completely self-contained `DriveShift_4.1.0_x64_en-US.msi` so end-users on a fresh
  Windows PC install once and have BOTH Layer A (`merged_real_lists.txt`) and Layer B
  (`antiads-domain-blocklist.txt`) ready out-of-the-box — while keeping ZERO raw filter `.txt`
  files in git (RULED OUT #1) and ZERO edits to `src-tauri/tauri.conf.json` CSP/version (L5/D6.3).

  Steps:
   1. Verifies canonical lists exist in `%LOCALAPPDATA%\DriveShift\antiads\lists\` (provisions if absent).
   2. Temporarily stages both lists into `src-tauri/resources/antiads/lists/` (removed in finally{}).
   3. Backs up `dist/` benchmark/store/extension artefacts before `vite build` clears `dist/`.
   4. Invokes `npx tauri build --config <temp-resources-override.json>` so WiX packs both lists into
      `<INSTALLDIR>\resources\antiads\lists\` inside the MSI.
   5. Restores `dist/` artefacts and cleans temporary staging directory.
#>
[CmdletBinding()]
param(
    [string]$ListsSourceDir = (Join-Path $env:LOCALAPPDATA "DriveShift\antiads\lists")
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$env:PATH = "D:\DevTools\rust\bin;$env:PATH"
$repoRoot = "D:\DriverShift"
$stageRoot = Join-Path $repoRoot "src-tauri\resources"
$stageLists = Join-Path $stageRoot "antiads\lists"
$overrideCfg = Join-Path $env:TEMP ("ds-tauri-resources-" + [Guid]::NewGuid().ToString("N").Substring(0, 8) + ".json")

$listA = Join-Path $ListsSourceDir "merged_real_lists.txt"
$listB = Join-Path $ListsSourceDir "antiads-domain-blocklist.txt"
if (-not (Test-Path $listA) -or -not (Test-Path $listB)) {
    Write-Output "Canonical lists missing under $ListsSourceDir — provisioning via scripts/provision-antiads-lists.ps1..."
    & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $repoRoot "scripts\provision-antiads-lists.ps1")
    if ($LASTEXITCODE -ne 0) { throw "provision-antiads-lists.ps1 failed (exit=$LASTEXITCODE)" }
}

$bak = Join-Path $env:TEMP ("ds-dist-backup-rel-" + (Get-Date -Format "yyyyMMdd-HHmmss"))
$keepItems = @("b3p2","b4-p0","b4-p1","b4-p2","b4-p3","b4-p4","phase-g","phase-g-admin","phase-p06","phase-p07","phase-p1","phase-p2","yt-deep-stress","yt-canary","store","antiads-chromium-0.1.0.zip")

try {
    # 1. Build independent P0.10 watchdog binary (`driveshift-watchdog.exe`) & stage lists + watchdog + rescue.bat
    Write-Output "Building independent driveshift-watchdog.exe (release)..."
    cargo build --release -p driveshift-app --bin driveshift-watchdog
    if ($LASTEXITCODE -ne 0) { throw "cargo build driveshift-watchdog failed (exit=$LASTEXITCODE)" }
    $watchdogBin = Join-Path $repoRoot "target\release\driveshift-watchdog.exe"
    $rescueBat = Join-Path $repoRoot "scripts\rescue.bat"
    if (-not (Test-Path $watchdogBin)) { throw "Expected driveshift-watchdog.exe at $watchdogBin" }
    if (-not (Test-Path $rescueBat)) { throw "Expected rescue.bat at $rescueBat" }

    New-Item -ItemType Directory -Path $stageLists -Force | Out-Null
    Copy-Item -Path $listA -Destination (Join-Path $stageLists "merged_real_lists.txt") -Force
    Copy-Item -Path $listB -Destination (Join-Path $stageLists "antiads-domain-blocklist.txt") -Force
    Copy-Item -Path $rescueBat -Destination (Join-Path $stageRoot "rescue.bat") -Force

    # 2. Write minimal Tauri v2 --config override (ONLY adds bundle.resources; NEVER touches CSP/version!)
    # Note: Tauri v2 WiX bundler automatically packs the sibling [[bin]] `driveshift-watchdog.exe` into INSTALLDIR!
    $cfgJson = @'
{
  "bundle": {
    "resources": {
      "resources/antiads/lists/merged_real_lists.txt": "resources/antiads/lists/merged_real_lists.txt",
      "resources/antiads/lists/antiads-domain-blocklist.txt": "resources/antiads/lists/antiads-domain-blocklist.txt",
      "resources/rescue.bat": "rescue.bat"
    }
  }
}
'@
    $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($overrideCfg, $cfgJson, $utf8NoBom)

    # 3. Backup dist/ artefacts before vite build clears dist/
    New-Item -ItemType Directory -Path $bak -Force | Out-Null
    foreach ($item in $keepItems) {
        $src = Join-Path (Join-Path $repoRoot "dist") $item
        if (Test-Path $src) {
            Copy-Item -Path $src -Destination (Join-Path $bak $item) -Recurse -Force
        }
    }

    # 4. Run Tauri release build with bundled resources override
    Set-Location $repoRoot
    npx tauri build --config $overrideCfg
    $buildExit = $LASTEXITCODE
    Write-Output "RELEASE_MSI_BUILD_EXIT=$buildExit"
    if ($buildExit -ne 0) { exit $buildExit }

    $msi = Join-Path $repoRoot "target\release\bundle\msi\DriveShift_4.1.0_x64_en-US.msi"
    if (-not (Test-Path $msi)) { throw "Expected MSI not found at $msi" }
    Write-Output ("MSI_PATH=" + $msi)
    Write-Output ("MSI_SIZE=" + (Get-Item $msi).Length)
    Write-Output ("MSI_SHA256=" + (Get-FileHash -Algorithm SHA256 $msi).Hash)
} finally {
    # 5. Always restore dist/ artefacts & clean temporary staged lists so git stays 100% clean!
    foreach ($item in $keepItems) {
        $src = Join-Path $bak $item
        if (Test-Path $src) {
            Copy-Item -Path $src -Destination (Join-Path (Join-Path $repoRoot "dist") $item) -Recurse -Force
        }
    }
    if (Test-Path $stageRoot) { Remove-Item -Path $stageRoot -Recurse -Force -ErrorAction SilentlyContinue }
    if (Test-Path $overrideCfg) { Remove-Item -Path $overrideCfg -Force -ErrorAction SilentlyContinue }
    if (Test-Path $bak) { Remove-Item -Path $bak -Recurse -Force -ErrorAction SilentlyContinue }
    Write-Output "STAGING_CLEANED_AND_DIST_RESTORED=True"
}

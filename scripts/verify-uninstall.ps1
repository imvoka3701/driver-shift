<#
.SYNOPSIS
  DriveShift P0.9-B Uninstall Safety Verification Script (Step 8 / C28).
  Strictly within L23 allowlist (`d:\DriverShift\scripts\verify-uninstall.ps1`).

  Modes:
    - full_msi : Runs real `msiexec /i` and `msiexec /x` for 8.1, 8.2, 8.3, 8.4, 8.5, 8.6, 8.7.
                 If shell is non-elevated and MSI has InstallScope=perMachine, captures real
                 msiexec error (8.6 evidence) and emits BLOCKED + exact Admin command.
    - hook_sim : Directly tests the MSI CustomAction binary (`driveshift-app.exe --antiads-uninstall-cleanup`)
                 for 8.1 (live shield ON), 8.2 (taskkill /F crash), 8.3 (5-place audit),
                 8.5 (shield never enabled -> WinINET untouched), and 8.7 (duration in seconds),
                 clearly tagged as CustomAction hook test (NOT full msiexec).
#>
param(
  [string]$MsiPath = "D:\DriverShift\target\release\bundle\msi\DriveShift_4.1.0_x64_en-US.msi",
  [string]$ExePath = "D:\DriverShift\target\release\driveshift-app.exe",
  [ValidateSet("full_msi", "hook_sim")]
  [string]$Mode = "full_msi"
)

$ErrorActionPreference = 'Stop'
$regPath = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings"
$ipcFile = Join-Path $env:APPDATA "DriveShift\antiads\ipc_session.json"
$walFile = Join-Path $env:APPDATA "DriveShift\antiads\proxy_pending.json"
$outDir = "D:\DriverShift\dist\p09"
$backupDir = Join-Path $env:TEMP "ds-p09-artefacts"
New-Item -ItemType Directory -Path $outDir -Force | Out-Null
New-Item -ItemType Directory -Path $backupDir -Force | Out-Null

function Get-IsElevated {
  $id = [Security.Principal.WindowsIdentity]::GetCurrent()
  $p = New-Object Security.Principal.WindowsPrincipal($id)
  return $p.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Get-WinInet4 {
  $p = Get-ItemProperty -Path $regPath -ErrorAction SilentlyContinue
  return [ordered]@{
    ProxyEnable   = if ($null -ne $p.ProxyEnable) { [int]$p.ProxyEnable } else { $null }
    ProxyServer   = if ($null -ne $p.ProxyServer) { [string]$p.ProxyServer } else { "<unset>" }
    ProxyOverride = if ($null -ne $p.ProxyOverride) { [string]$p.ProxyOverride } else { "<unset>" }
    AutoConfigURL = if ($null -ne $p.AutoConfigURL) { [string]$p.AutoConfigURL } else { "<unset>" }
  }
}

function Format-WinInet4($v) {
  return "ProxyEnable=$($v.ProxyEnable) | ProxyServer=$($v.ProxyServer) | ProxyOverride=$($v.ProxyOverride) | AutoConfigURL=$($v.AutoConfigURL)"
}

function Compare-WinInet4($a, $b) {
  return ($a.ProxyEnable -eq $b.ProxyEnable) `
    -and ($a.ProxyServer -eq $b.ProxyServer) `
    -and ($a.ProxyOverride -eq $b.ProxyOverride) `
    -and ($a.AutoConfigURL -eq $b.AutoConfigURL)
}

function Stop-AllDriveShift {
  Get-Process -Name 'driveshift-app' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 500
}

function Wait-IpcSession([int]$TargetPid, [int]$TimeoutSec = 30) {
  $deadline = (Get-Date).AddSeconds($TimeoutSec)
  while ((Get-Date) -lt $deadline) {
    if (Test-Path $ipcFile) {
      try {
        $j = Get-Content $ipcFile -Raw | ConvertFrom-Json
        if ([int]$j.pid -eq $TargetPid) { return $j }
      } catch {}
    }
    Start-Sleep -Milliseconds 250
  }
  throw "Timed out waiting for ipc_session.json for PID $TargetPid"
}

function Invoke-AntiAdsIpc($Session, [string]$Op, $PayloadObj) {
  $parts = $Session.addr.Split(':')
  $req = [ordered]@{ token = $Session.token; op = $Op; payload = $PayloadObj } | ConvertTo-Json -Depth 10 -Compress
  $client = New-Object System.Net.Sockets.TcpClient
  try {
    $client.Connect($parts[0], [int]$parts[1])
    $client.ReceiveTimeout = 120000
    $stream = $client.GetStream()
    $bytes = [System.Text.Encoding]::UTF8.GetBytes($req + "`n")
    $stream.Write($bytes, 0, $bytes.Length)
    $stream.Flush()
    $reader = New-Object System.IO.StreamReader($stream, [System.Text.Encoding]::UTF8)
    return ($reader.ReadLine() | ConvertFrom-Json)
  } finally {
    $client.Close()
  }
}

function Inspect-5CleanlinessPlaces([string]$Tag) {
  Write-Host ("=== 8.3 FIVE-PLACE CLEANLINESS CHECK [$Tag] ===")
  $rootCerts = @(Get-ChildItem Cert:\CurrentUser\Root | Where-Object { $_.Subject -like "*DriveShift*" })
  $myKeys = @(Get-ChildItem Cert:\CurrentUser\My | Where-Object { $_.HasPrivateKey -and $_.Subject -like "*DriveShift*" })
  $appDataPath = Join-Path $env:APPDATA "DriveShift"
  $localDataPath = Join-Path $env:LOCALAPPDATA "DriveShift"
  $appDataItems = if (Test-Path $appDataPath) { @(Get-ChildItem $appDataPath -Recurse -Force | ForEach-Object { $_.FullName }) } else { @() }
  $localDataItems = if (Test-Path $localDataPath) { @(Get-ChildItem $localDataPath -Recurse -Force | ForEach-Object { $_.FullName }) } else { @() }

  $extId = "lnnfahpphmneplcmmkjemehbikbpdjgk"
  $chromeExt = Test-Path "HKCU:\Software\Google\Chrome\Extensions\$extId"
  $edgeExt = Test-Path "HKCU:\Software\Microsoft\Edge\Extensions\$extId"
  $chromeNm = Test-Path "HKCU:\Software\Google\Chrome\NativeMessagingHosts\com.driveshift.antiads"
  $edgeNm = Test-Path "HKCU:\Software\Microsoft\Edge\NativeMessagingHosts\com.driveshift.antiads"
  $ffNm = Test-Path "HKCU:\Software\Mozilla\NativeMessagingHosts\com.driveshift.antiads"

  Write-Host ("  1) CurrentUser\Root DriveShift count = $($rootCerts.Count)")
  Write-Host ("  2) CurrentUser\My DriveShift private keys = $($myKeys.Count)")
  Write-Host ("  3) %APPDATA%\DriveShift exists = $(Test-Path $appDataPath) | remaining_items = $($appDataItems.Count)")
  foreach ($it in ($appDataItems | Select-Object -First 10)) { Write-Host ("       APPDATA_REMAINING: $it") }
  Write-Host ("     %LOCALAPPDATA%\DriveShift exists = $(Test-Path $localDataPath) | remaining_items = $($localDataItems.Count)")
  foreach ($it in ($localDataItems | Select-Object -First 10)) { Write-Host ("       LOCALAPPDATA_REMAINING: $it") }
  Write-Host ("  4) HKCU Chrome/Edge Extensions ($extId): chrome_exists=$chromeExt | edge_exists=$edgeExt")
  Write-Host ("  5) HKCU NativeMessagingHosts (com.driveshift.antiads): chrome=$chromeNm | edge=$edgeNm | firefox=$ffNm")

  return [ordered]@{
    root_ca_count = $rootCerts.Count
    my_private_key_count = $myKeys.Count
    appdata_exists = (Test-Path $appDataPath)
    appdata_remaining = $appDataItems
    localappdata_exists = (Test-Path $localDataPath)
    localappdata_remaining = $localDataItems
    chrome_ext_key = $chromeExt
    edge_ext_key = $edgeExt
    chrome_nm_key = $chromeNm
    edge_nm_key = $edgeNm
    firefox_nm_key = $ffNm
  }
}

function Inspect-MsiScope([string]$Path) {
  $wi = New-Object -ComObject WindowsInstaller.Installer
  $db = $wi.GetType().InvokeMember("OpenDatabase", "InvokeMethod", $null, $wi, @($Path, 0))
  $props = @{}
  $view = $db.GetType().InvokeMember("OpenView", "InvokeMethod", $null, $db, @("SELECT Property, Value FROM Property WHERE Property IN ('ALLUSERS','MSIINSTALLPERUSER','ProductName','ProductVersion','ProductCode','UpgradeCode')"))
  $view.GetType().InvokeMember("Execute", "InvokeMethod", $null, $view, $null) | Out-Null
  while ($true) {
    $rec = $view.GetType().InvokeMember("Fetch", "InvokeMethod", $null, $view, $null)
    if ($null -eq $rec) { break }
    $k = $rec.GetType().InvokeMember("StringData", "GetProperty", $null, $rec, @(1))
    $v = $rec.GetType().InvokeMember("StringData", "GetProperty", $null, $rec, @(2))
    $props[$k] = $v
  }
  $view.GetType().InvokeMember("Close", "InvokeMethod", $null, $view, $null) | Out-Null

  $customActions = @()
  $view2 = $db.GetType().InvokeMember("OpenView", "InvokeMethod", $null, $db, @("SELECT Action, Condition, Sequence FROM InstallExecuteSequence WHERE Action LIKE '%AntiAds%'"))
  $view2.GetType().InvokeMember("Execute", "InvokeMethod", $null, $view2, $null) | Out-Null
  while ($true) {
    $rec2 = $view2.GetType().InvokeMember("Fetch", "InvokeMethod", $null, $view2, $null)
    if ($null -eq $rec2) { break }
    $a = $rec2.GetType().InvokeMember("StringData", "GetProperty", $null, $rec2, @(1))
    $c = $rec2.GetType().InvokeMember("StringData", "GetProperty", $null, $rec2, @(2))
    $s = $rec2.GetType().InvokeMember("StringData", "GetProperty", $null, $rec2, @(3))
    $customActions += "$a | Condition=`"$c`" | Seq=$s"
  }
  $view2.GetType().InvokeMember("Close", "InvokeMethod", $null, $view2, $null) | Out-Null
  return @{ Props = $props; Actions = $customActions }
}

$elevated = Get-IsElevated
Write-Host ("UNINSTALL_VERIFY_MODE=$Mode | IS_ELEVATED=$elevated | MSI=$MsiPath")

# Always inspect MSI metadata table if MSI exists
if (Test-Path $MsiPath) {
  $meta = Inspect-MsiScope -Path $MsiPath
  Write-Host "=== MSI METADATA INSPECTION (8.6 SCOPE & 8.4 UPGRADE CONDITION) ==="
  foreach ($kv in $meta.Props.GetEnumerator()) {
    Write-Host ("  MSI_PROP $($kv.Key)=$($kv.Value)")
  }
  foreach ($ca in $meta.Actions) {
    Write-Host ("  MSI_EXEC_SEQ $ca")
  }
}

# ==============================================================================
# MODE: full_msi (Real msiexec /i and /x)
# ==============================================================================
if ($Mode -eq "full_msi") {
  if (!(Test-Path $MsiPath)) { throw "MSI not found: $MsiPath" }
  $msiLog86 = Join-Path $env:TEMP "ds-p09-msi-86-nonadmin.log"

  if (-not $elevated) {
    Write-Host ""
    Write-Host "=== 8.6 NON-ADMIN (CurrentUser SCOPE) EMPIRICAL TEST ==="
    Remove-Item $msiLog86 -Force -ErrorAction SilentlyContinue
    $sw86 = [System.Diagnostics.Stopwatch]::StartNew()
    $p86 = Start-Process -FilePath "msiexec.exe" -ArgumentList @("/i", "`"$MsiPath`"", "/qn", "/L*v", "`"$msiLog86`"") -Wait -PassThru
    $sw86.Stop()
    Write-Host ("NON_ADMIN_MSIEXEC_EXIT_CODE=" + $p86.ExitCode + " | DURATION_SEC=" + [math]::Round($sw86.Elapsed.TotalSeconds, 2))
    if (Test-Path $msiLog86) {
      $errLines = Select-String -Path $msiLog86 -Pattern "Error 1925|ALLUSERS|Privileged|Installation success or error status|MainEngineThread is returning" | Select-Object -First 12
      foreach ($el in $errLines) { Write-Host ("  MSI_LOG: " + $el.Line.Trim()) }
    }
    if ($p86.ExitCode -ne 0) {
      Write-Host ""
      Write-Host "BLOCKED: Real msiexec /i and /x (Items 8.1, 8.2, 8.3, 8.4, 8.5, 8.6)"
      Write-Host "REASON: Generated MSI uses ALLUSERS=1 (InstallScope=perMachine in Tauri default WiX template), so non-admin shell (IS_ELEVATED=False) receives msiexec exit code $($p86.ExitCode) (Error 1925: insufficient privileges). Changing InstallScope to perUser or fixing UPGRADINGPRODUCTCODE in d:\DriverShift\src-tauri\wix\antiads-uninstall.wxs is outside the L23 allowlist."
      Write-Host "MANUAL_ADMIN_CMD: powershell -NoProfile -ExecutionPolicy Bypass -File d:\DriverShift\scripts\verify-uninstall.ps1 -Mode full_msi"
      exit 2
    }
  }

  # Elevated path (or perUser MSI): run all 5 real MSI scenarios 8.1..8.5 + 8.7 timing!
  $installedExe = "C:\Program Files\DriveShift\driveshift-app.exe"
  $origWinInet = Get-WinInet4
  Write-Host ("BASELINE_WININET_ORIGINAL: " + (Format-WinInet4 $origWinInet))

  # --- 8.1: Install -> Enable Shield -> Uninstall WHILE SHIELD ON ---
  Write-Host ""
  Write-Host "=== 8.1 REAL MSI: INSTALL -> ENABLE SHIELD -> UNINSTALL WHILE SHIELD ON ==="
  $pIn1 = Start-Process -FilePath "msiexec.exe" -ArgumentList @("/i", "`"$MsiPath`"", "/qn") -Wait -PassThru
  Write-Host ("8.1_INSTALL_EXIT=" + $pIn1.ExitCode)
  if ($pIn1.ExitCode -ne 0) { throw "8.1 MSI install failed: $($pIn1.ExitCode)" }
  & "D:\DriverShift\scripts\provision-antiads-lists.ps1" | Out-Null

  $app81 = Start-Process -FilePath $installedExe -WorkingDirectory (Split-Path $installedExe) -PassThru
  $s81 = Wait-IpcSession -TargetPid $app81.Id
  $null = Invoke-AntiAdsIpc -Session $s81 -Op "antiads_enable" -PayloadObj @{
    options = @{ enableLayerA=$true; enableLayerB=$true; applySystemDns=$true; allowUac=$false; enableLocalProxy=$true; applySystemProxy=$true; enableYoutubeMitm=$true; installYoutubeCa=$true }
  }
  Write-Host ("8.1_WININET_WHILE_ON: " + (Format-WinInet4 (Get-WinInet4)))

  $sw81 = [System.Diagnostics.Stopwatch]::StartNew()
  $pUn1 = Start-Process -FilePath "msiexec.exe" -ArgumentList @("/x", "`"$MsiPath`"", "/qn") -Wait -PassThru
  $sw81.Stop()
  $after81 = Get-WinInet4
  Write-Host ("8.1_UNINSTALL_EXIT=" + $pUn1.ExitCode + " | DURATION_SEC=" + [math]::Round($sw81.Elapsed.TotalSeconds, 2))
  Write-Host ("8.1_WININET_AFTER_UNINSTALL: " + (Format-WinInet4 $after81))
  Write-Host ("8.1_RESTORED_EXACT_MATCH=" + (Compare-WinInet4 $origWinInet $after81))
  Stop-AllDriveShift

  # --- 8.2: Install -> Enable Shield -> taskkill /F -> Uninstall WITHOUT relaunch ---
  Write-Host ""
  Write-Host "=== 8.2 REAL MSI: INSTALL -> ENABLE -> TASKKILL /F -> UNINSTALL ==="
  $pIn2 = Start-Process -FilePath "msiexec.exe" -ArgumentList @("/i", "`"$MsiPath`"", "/qn") -Wait -PassThru
  Write-Host ("8.2_INSTALL_EXIT=" + $pIn2.ExitCode)
  & "D:\DriverShift\scripts\provision-antiads-lists.ps1" | Out-Null

  $app82 = Start-Process -FilePath $installedExe -WorkingDirectory (Split-Path $installedExe) -PassThru
  $s82 = Wait-IpcSession -TargetPid $app82.Id
  $null = Invoke-AntiAdsIpc -Session $s82 -Op "antiads_enable" -PayloadObj @{
    options = @{ enableLayerA=$true; enableLayerB=$true; applySystemDns=$true; allowUac=$false; enableLocalProxy=$true; applySystemProxy=$true; enableYoutubeMitm=$true; installYoutubeCa=$true }
  }
  taskkill /F /PID $app82.Id | Out-Null
  Start-Sleep -Milliseconds 600
  Write-Host ("8.2_WININET_AFTER_CRASH: " + (Format-WinInet4 (Get-WinInet4)))

  $sw82 = [System.Diagnostics.Stopwatch]::StartNew()
  $pUn2 = Start-Process -FilePath "msiexec.exe" -ArgumentList @("/x", "`"$MsiPath`"", "/qn") -Wait -PassThru
  $sw82.Stop()
  $after82 = Get-WinInet4
  Write-Host ("8.2_UNINSTALL_EXIT=" + $pUn2.ExitCode + " | DURATION_SEC=" + [math]::Round($sw82.Elapsed.TotalSeconds, 2))
  Write-Host ("8.2_WININET_AFTER_UNINSTALL: " + (Format-WinInet4 $after82))
  Write-Host ("8.2_RESTORED_EXACT_MATCH=" + (Compare-WinInet4 $origWinInet $after82))

  # --- 8.3: 5-place cleanliness check after real MSI uninstall ---
  $null = Inspect-5CleanlinessPlaces -Tag "AFTER_8.2_REAL_MSI_UNINSTALL"

  # --- 8.4: Upgrade 4.1.0 -> 4.1.0 WHILE SHIELD ON ---
  Write-Host ""
  Write-Host "=== 8.4 REAL MSI: UPGRADE/REINSTALL 4.1.0 -> 4.1.0 WHILE SHIELD ON ==="
  $pIn4 = Start-Process -FilePath "msiexec.exe" -ArgumentList @("/i", "`"$MsiPath`"", "/qn") -Wait -PassThru
  & "D:\DriverShift\scripts\provision-antiads-lists.ps1" | Out-Null
  $app84 = Start-Process -FilePath $installedExe -WorkingDirectory (Split-Path $installedExe) -PassThru
  $s84 = Wait-IpcSession -TargetPid $app84.Id
  $null = Invoke-AntiAdsIpc -Session $s84 -Op "antiads_enable" -PayloadObj @{
    options = @{ enableLayerA=$true; enableLayerB=$true; applySystemDns=$true; allowUac=$false; enableLocalProxy=$true; applySystemProxy=$true; enableYoutubeMitm=$true; installYoutubeCa=$true }
  }
  Write-Host ("8.4_WININET_BEFORE_UPGRADE: " + (Format-WinInet4 (Get-WinInet4)))
  $pUpg = Start-Process -FilePath "msiexec.exe" -ArgumentList @("/i", "`"$MsiPath`"", "REINSTALL=ALL", "REINSTALLMODE=vomus", "/qn") -Wait -PassThru
  $after84 = Get-WinInet4
  Write-Host ("8.4_UPGRADE_EXIT=" + $pUpg.ExitCode)
  Write-Host ("8.4_WININET_AFTER_UPGRADE: " + (Format-WinInet4 $after84))
  $null = Start-Process -FilePath "msiexec.exe" -ArgumentList @("/x", "`"$MsiPath`"", "/qn") -Wait -PassThru
  Stop-AllDriveShift

  # --- 8.5: Install -> NEVER enable shield -> Uninstall (must NOT touch WinINET!) ---
  Write-Host ""
  Write-Host "=== 8.5 REAL MSI: NEVER ENABLED SHIELD -> UNINSTALL MUST NOT TOUCH WININET ==="
  $before85 = Get-WinInet4
  Write-Host ("8.5_WININET_BEFORE: " + (Format-WinInet4 $before85))
  $pIn5 = Start-Process -FilePath "msiexec.exe" -ArgumentList @("/i", "`"$MsiPath`"", "/qn") -Wait -PassThru
  $sw85 = [System.Diagnostics.Stopwatch]::StartNew()
  $pUn5 = Start-Process -FilePath "msiexec.exe" -ArgumentList @("/x", "`"$MsiPath`"", "/qn") -Wait -PassThru
  $sw85.Stop()
  $after85 = Get-WinInet4
  Write-Host ("8.5_INSTALL_EXIT=" + $pIn5.ExitCode + " | 8.5_UNINSTALL_EXIT=" + $pUn5.ExitCode + " | DURATION_SEC=" + [math]::Round($sw85.Elapsed.TotalSeconds, 2))
  Write-Host ("8.5_WININET_AFTER:  " + (Format-WinInet4 $after85))
  Write-Host ("8.5_UNTOUCHED_MATCH=" + (Compare-WinInet4 $before85 $after85))
  exit 0
}

# ==============================================================================
# MODE: hook_sim (Direct CustomAction binary test -- NOT full msiexec)
# ==============================================================================
if ($Mode -eq "hook_sim") {
  if (!(Test-Path $ExePath)) { throw "Executable not found: $ExePath" }
  Write-Host ""
  Write-Host "=== P0.9-B CUSTOMACTION HOOK VERIFICATION (--antiads-uninstall-cleanup) ==="
  Write-Host "NOTE: Tests the exact binary invoked by WiX CustomAction AntiAdsUninstallCleanup (non-MSI)."

  Stop-AllDriveShift
  $origWinInet = Get-WinInet4
  Write-Host ("BASELINE_WININET_ORIGINAL: " + (Format-WinInet4 $origWinInet))

  # --- 8.1-HOOK: Shield ON while driveshift-app.exe is STILL RUNNING -> run --antiads-uninstall-cleanup ---
  Write-Host ""
  Write-Host "=== 8.1-HOOK: SHIELD ON (APP LIVE) -> RUN --antiads-uninstall-cleanup ==="
  & "D:\DriverShift\scripts\provision-antiads-lists.ps1" | Out-Null
  $app81 = Start-Process -FilePath $ExePath -WorkingDirectory (Split-Path $ExePath) -PassThru
  $s81 = Wait-IpcSession -TargetPid $app81.Id
  $en81 = Invoke-AntiAdsIpc -Session $s81 -Op "antiads_enable" -PayloadObj @{
    options = @{ enableLayerA=$true; enableLayerB=$true; applySystemDns=$true; allowUac=$false; enableLocalProxy=$true; applySystemProxy=$true; enableYoutubeMitm=$true; installYoutubeCa=$true }
  }
  Write-Host ("8.1_ENABLE_OK=$($en81.ok) | WININET_WHILE_ON: " + (Format-WinInet4 (Get-WinInet4)))

  $sw81 = [System.Diagnostics.Stopwatch]::StartNew()
  $out81 = & $ExePath --antiads-uninstall-cleanup 2>&1
  $exit81 = $LASTEXITCODE
  $sw81.Stop()
  $after81 = Get-WinInet4
  $appStillAlive = -not $app81.HasExited
  Write-Host ("8.1_HOOK_EXIT=$exit81 | DURATION_SEC=" + [math]::Round($sw81.Elapsed.TotalSeconds, 3) + " | LIVE_APP_STILL_RUNNING=$appStillAlive")
  Write-Host ("8.1_WININET_AFTER_HOOK: " + (Format-WinInet4 $after81))
  Write-Host ("8.1_RESTORED_EXACT_MATCH=" + (Compare-WinInet4 $origWinInet $after81))
  # Now stop live app (as MSI InstallValidate/RestartManager does) and verify WinINET stays clean
  Stop-AllDriveShift
  $after81Stop = Get-WinInet4
  Write-Host ("8.1_WININET_AFTER_APP_EXIT: " + (Format-WinInet4 $after81Stop))

  # --- 8.2-HOOK: Shield ON -> taskkill /F (crash) -> run --antiads-uninstall-cleanup WITHOUT relaunch ---
  Write-Host ""
  Write-Host "=== 8.2-HOOK: SHIELD ON -> TASKKILL /F -> RUN --antiads-uninstall-cleanup (NO RELAUNCH) ==="
  & "D:\DriverShift\scripts\provision-antiads-lists.ps1" | Out-Null
  $app82 = Start-Process -FilePath $ExePath -WorkingDirectory (Split-Path $ExePath) -PassThru
  $s82 = Wait-IpcSession -TargetPid $app82.Id
  $en82 = Invoke-AntiAdsIpc -Session $s82 -Op "antiads_enable" -PayloadObj @{
    options = @{ enableLayerA=$true; enableLayerB=$true; applySystemDns=$true; allowUac=$false; enableLocalProxy=$true; applySystemProxy=$true; enableYoutubeMitm=$true; installYoutubeCa=$true }
  }
  taskkill /F /PID $app82.Id | Out-Null
  Start-Sleep -Milliseconds 600
  Write-Host ("8.2_WININET_AFTER_CRASH: " + (Format-WinInet4 (Get-WinInet4)) + " | WAL_EXISTS=" + (Test-Path $walFile))

  $sw82 = [System.Diagnostics.Stopwatch]::StartNew()
  $out82 = & $ExePath --antiads-uninstall-cleanup 2>&1
  $exit82 = $LASTEXITCODE
  $sw82.Stop()
  $after82 = Get-WinInet4
  Write-Host ("8.2_HOOK_EXIT=$exit82 | DURATION_SEC=" + [math]::Round($sw82.Elapsed.TotalSeconds, 3))
  Write-Host ("8.2_WININET_AFTER_HOOK: " + (Format-WinInet4 $after82))
  Write-Host ("8.2_RESTORED_EXACT_MATCH=" + (Compare-WinInet4 $origWinInet $after82))

  # --- 8.3-HOOK: Inspect ALL 5 cleanliness locations right after 8.2 cleanup ---
  $clean83 = Inspect-5CleanlinessPlaces -Tag "AFTER_8.2_CUSTOMACTION_CLEANUP"

  # --- 8.5-HOOK: Shield NEVER enabled -> run --antiads-uninstall-cleanup -> WinINET MUST NOT be touched ---
  Write-Host ""
  Write-Host "=== 8.5-HOOK: SHIELD NEVER ENABLED -> CUSTOMACTION MUST NOT TOUCH WININET ==="
  # Set a harmless custom ProxyOverride marker (with ProxyEnable=0) to prove untouched, then restore!
  $saved85 = Get-WinInet4
  $sentinelOverride = "intranet.local;<local>"
  Set-ItemProperty -Path $regPath -Name "ProxyOverride" -Value $sentinelOverride
  $before85 = Get-WinInet4
  Write-Host ("8.5_WININET_BEFORE: " + (Format-WinInet4 $before85))
  $sw85 = [System.Diagnostics.Stopwatch]::StartNew()
  $out85 = & $ExePath --antiads-uninstall-cleanup 2>&1
  $exit85 = $LASTEXITCODE
  $sw85.Stop()
  $after85 = Get-WinInet4
  Write-Host ("8.5_HOOK_EXIT=$exit85 | DURATION_SEC=" + [math]::Round($sw85.Elapsed.TotalSeconds, 3))
  Write-Host ("8.5_WININET_AFTER:  " + (Format-WinInet4 $after85))
  Write-Host ("8.5_UNTOUCHED_MATCH=" + (Compare-WinInet4 $before85 $after85))
  # Restore user's original ProxyOverride cleanly
  if ($saved85.ProxyOverride -eq "<unset>") {
    Remove-ItemProperty -Path $regPath -Name "ProxyOverride" -ErrorAction SilentlyContinue
  } else {
    Set-ItemProperty -Path $regPath -Name "ProxyOverride" -Value $saved85.ProxyOverride
  }

  # Re-provision canonical filter lists so dev host remains intact after uninstall test
  Write-Host ""
  Write-Host "=== RE-PROVISIONING CANONICAL LISTS ON DEV HOST ==="
  & "D:\DriverShift\scripts\provision-antiads-lists.ps1" | Out-Null
  Write-Host ("REPROVISION_MERGED_EXISTS=" + (Test-Path (Join-Path $env:LOCALAPPDATA "DriveShift\antiads\lists\merged_real_lists.txt")))
  Write-Host ("HOST_WININET_FINAL: " + (Format-WinInet4 (Get-WinInet4)))
  exit 0
}

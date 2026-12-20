<#
.SYNOPSIS
  DriveShift P0.10 Net-Safety Gate Suite (G5 -> G1 -> G2 -> G3 -> G4 -> G6).
  STRICT L41 GUARD: Refuses to run proxy-enable gates (G1..G4, G6) on a real host machine;
  MUST execute inside Windows Sandbox (WDAGUtilityAccount) or an explicit VM snapshot (-AllowVm).
#>
param(
  [string]$MsiPath = "C:\DriveShiftTest\bin\bundle\msi\DriveShift_4.1.0_x64_en-US.msi",
  [string]$ExePath = "C:\Program Files\DriveShift\driveshift-app.exe",
  [string]$LogOut = "C:\DriveShiftTest\logs\p010_sandbox_report.txt",
  [switch]$G5Only,
  [switch]$AllowVm
)

$ErrorActionPreference = 'Stop'
$regPath = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings"
$ipcFile = Join-Path $env:APPDATA "DriveShift\antiads\ipc_session.json"
$auditLog = Join-Path $env:APPDATA "DriveShift\antiads\proxy_audit.log"

$isSandbox = ($env:USERNAME -eq "WDAGUtilityAccount")
if (-not $G5Only -and -not $isSandbox -and -not $AllowVm) {
  Write-Host "BLOCKED (L41): Refusing to enable WinINET proxy on real host ($env:COMPUTERNAME\$env:USERNAME)!"
  Write-Host "Run inside Windows Sandbox via scripts\DriveShift-P010.wsb, or pass -AllowVm ONLY inside an isolated VM snapshot."
  exit 2
}

function Get-WinInet4 {
  $p = Get-ItemProperty -Path $regPath -ErrorAction SilentlyContinue
  return "ProxyEnable=$($p.ProxyEnable) | ProxyServer=$($p.ProxyServer) | ProxyOverride=$($p.ProxyOverride) | AutoConfigURL=$($p.AutoConfigURL)"
}

function Wait-IpcSession([int]$TargetPid, [int]$TimeoutSec = 30) {
  $deadline = (Get-Date).AddSeconds($TimeoutSec)
  while ((Get-Date) -lt $deadline) {
    if (Test-Path $ipcFile) {
      try { $j = Get-Content $ipcFile -Raw | ConvertFrom-Json; if ([int]$j.pid -eq $TargetPid) { return $j } } catch {}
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
    $stream.Write($bytes, 0, $bytes.Length); $stream.Flush()
    $reader = New-Object System.IO.StreamReader($stream, [System.Text.Encoding]::UTF8)
    return ($reader.ReadLine() | ConvertFrom-Json)
  } finally { $client.Close() }
}

if ($LogOut) {
  $logDir = Split-Path $LogOut -Parent
  if ($logDir -and !(Test-Path $logDir)) { New-Item -ItemType Directory -Path $logDir -Force | Out-Null }
  Start-Transcript -Path $LogOut -Force | Out-Null
}

try {
  if (-not $G5Only -and (Test-Path $MsiPath)) {
    Write-Host "=== INSTALLING MSI IN SANDBOX/VM ==="
    $pIn = Start-Process msiexec.exe -ArgumentList @("/i", "`"$MsiPath`"", "/qn") -Wait -PassThru
    Write-Host "MSI_INSTALL_EXIT=$($pIn.ExitCode)"
    if ($pIn.ExitCode -ne 0) { throw "MSI install failed: $($pIn.ExitCode)" }
  }

  # ==================== G5: REFUSE WITHOUT WATCHDOG ====================
  Write-Host ""
  Write-Host "=== GATE G5: WATCHDOG NOT RUNNING -> REFUSED: no watchdog ==="
  Get-Process -Name 'driveshift-app','driveshift-watchdog' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 400
  $origG5 = Get-WinInet4
  Write-Host "G5_BEFORE: $origG5"
  $env:DRIVESHIFT_DISABLE_WATCHDOG_LAUNCH = "1"
  $app5 = Start-Process -FilePath $ExePath -WorkingDirectory (Split-Path $ExePath) -PassThru
  try {
    $s5 = Wait-IpcSession -TargetPid $app5.Id
    $en5 = Invoke-AntiAdsIpc -Session $s5 -Op "antiads_enable" -PayloadObj @{
      options = @{ enableLayerA=$true; enableLayerB=$true; applySystemDns=$false; allowUac=$false; enableLocalProxy=$true; applySystemProxy=$true; enableYoutubeMitm=$false; installYoutubeCa=$false }
    }
    $st5 = $en5.value.status
    Write-Host "G5_PROXY_APPLIED=$($st5.proxy_system_applied) | REASON=$($st5.reason_code) | DETAIL=$($st5.detail)"
    Write-Host "G5_AFTER:  $(Get-WinInet4)"
    if (Test-Path $auditLog) {
      Write-Host "G5_AUDIT_LOG_TAIL:"
      Get-Content $auditLog -Tail 3 | ForEach-Object { Write-Host "  $_" }
    }
    if ($st5.proxy_system_applied -or ($st5.detail -notlike "*REFUSED: no watchdog*")) {
      throw "G5 FAILED: app did not refuse without watchdog!"
    }
    Write-Host "G5_VERDICT=PASS"
  } finally {
    Remove-Item Env:DRIVESHIFT_DISABLE_WATCHDOG_LAUNCH -ErrorAction SilentlyContinue
    Get-Process -Name 'driveshift-app','driveshift-watchdog' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  }

  if ($G5Only) { exit 0 }

  # ==================== G1: taskkill /F -> <= 10s ProxyEnable=0 ====================
  Write-Host ""
  Write-Host "=== GATE G1: taskkill /F -> <=10s ProxyEnable=0 + google.com HTTP 200 ==="
  $app1 = Start-Process -FilePath $ExePath -WorkingDirectory (Split-Path $ExePath) -PassThru
  $s1 = Wait-IpcSession -TargetPid $app1.Id
  $en1 = Invoke-AntiAdsIpc -Session $s1 -Op "antiads_enable" -PayloadObj @{
    options = @{ enableLayerA=$true; enableLayerB=$true; applySystemDns=$false; allowUac=$false; enableLocalProxy=$true; applySystemProxy=$true; enableYoutubeMitm=$false; installYoutubeCa=$false }
  }
  Write-Host "G1_ENABLE: proxy_applied=$($en1.value.status.proxy_system_applied)"
  Write-Host "G1_WATCHDOG_PROCS: $((Get-Process -Name 'driveshift-watchdog' -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Id) -join ',')"
  taskkill /F /PID $app1.Id | Out-Null
  Write-Host "G1_REG[t=0s]:  $(Get-WinInet4)"
  Start-Sleep -Seconds 5
  Write-Host "G1_REG[t=5s]:  $(Get-WinInet4)"
  Start-Sleep -Seconds 5
  Write-Host "G1_REG[t=10s]: $(Get-WinInet4)"
  $r1 = Invoke-WebRequest -Uri "https://www.google.com" -Method Head -TimeoutSec 10 -UseBasicParsing
  Write-Host "G1_GOOGLE_HTTP=$($r1.StatusCode)"

  # ==================== G2: APP HUNG (SUSPENDED 60s) -> <= 30s RESTORE ====================
  Write-Host ""
  Write-Host "=== GATE G2: APP FROZEN (NOT KILLED) -> WATCHDOG RESTORES <= 30s ==="
  Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public class NtProc { [DllImport("ntdll.dll")] public static extern int NtSuspendProcess(IntPtr h); [DllImport("ntdll.dll")] public static extern int NtResumeProcess(IntPtr h); }'
  $app2 = Start-Process -FilePath $ExePath -WorkingDirectory (Split-Path $ExePath) -PassThru
  $s2 = Wait-IpcSession -TargetPid $app2.Id
  $null = Invoke-AntiAdsIpc -Session $s2 -Op "antiads_enable" -PayloadObj @{
    options = @{ enableLayerA=$true; enableLayerB=$true; applySystemDns=$false; allowUac=$false; enableLocalProxy=$true; applySystemProxy=$true; enableYoutubeMitm=$false; installYoutubeCa=$false }
  }
  Write-Host "G2_BEFORE_SUSPEND: $(Get-WinInet4)"
  [void][NtProc]::NtSuspendProcess($app2.Handle)
  for ($t = 5; $t -le 30; $t += 5) {
    Start-Sleep -Seconds 5
    Write-Host ("G2_REG[t=${t}s]: " + (Get-WinInet4))
  }
  [void][NtProc]::NtResumeProcess($app2.Handle)
  taskkill /F /PID $app2.Id | Out-Null

  # ==================== G3: BOOT CHECK (SIMULATED LOGIN AFTER CRASH/REBOOT) ====================
  Write-Host ""
  Write-Host "=== GATE G3: REBOOT/LOGIN BOOT-CHECK AUTO-RESTORE ==="
  $runVal = (Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "DriveShiftProxyWatchdog" -ErrorAction SilentlyContinue).DriveShiftProxyWatchdog
  Write-Host "G3_HKCU_RUN_ENTRY=$runVal"
  $wdExe = Join-Path (Split-Path $ExePath) "driveshift-watchdog.exe"
  & $wdExe --boot-check
  Write-Host "G3_AFTER_BOOT_CHECK: $(Get-WinInet4)"

  # ==================== G4: UNINSTALL WHILE PROXY ON ====================
  Write-Host ""
  Write-Host "=== GATE G4: MSI UNINSTALL WHILE PROXY ON ==="
  $app4 = Start-Process -FilePath $ExePath -WorkingDirectory (Split-Path $ExePath) -PassThru
  $s4 = Wait-IpcSession -TargetPid $app4.Id
  $null = Invoke-AntiAdsIpc -Session $s4 -Op "antiads_enable" -PayloadObj @{
    options = @{ enableLayerA=$true; enableLayerB=$true; applySystemDns=$false; allowUac=$false; enableLocalProxy=$true; applySystemProxy=$true; enableYoutubeMitm=$false; installYoutubeCa=$false }
  }
  Write-Host "G4_WHILE_ON: $(Get-WinInet4)"
  $pUn = Start-Process msiexec.exe -ArgumentList @("/x", "`"$MsiPath`"", "/qn") -Wait -PassThru
  Write-Host "G4_UNINSTALL_EXIT=$($pUn.ExitCode) | AFTER: $(Get-WinInet4)"

  # ==================== G6: rescue.bat ZERO-ADMIN ====================
  Write-Host ""
  Write-Host "=== GATE G6: rescue.bat ZERO-ADMIN ==="
  Set-ItemProperty -Path $regPath -Name ProxyEnable -Type DWord -Value 1
  Set-ItemProperty -Path $regPath -Name ProxyServer -Value "127.0.0.1:49217"
  $rescuePath = Join-Path $env:USERPROFILE "Desktop\rescue.bat"
  if (!(Test-Path $rescuePath)) { $rescuePath = "C:\DriveShiftTest\scripts\rescue.bat" }
  & cmd.exe /c "`"$rescuePath`" --no-pause"
  Write-Host "G6_AFTER: $(Get-WinInet4)"
} finally {
  if ($LogOut) { Stop-Transcript | Out-Null }
}

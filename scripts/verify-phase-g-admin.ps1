<#
.SYNOPSIS
  DriveShift Phase G (P0.5) — Leader Admin & Interactive UAC Verification Script (G2/G3/G4/G5/G6).
  Run in an Elevated PowerShell ("Run as Administrator") to verify the real-OS gates that cannot
  execute in an unattended non-admin shell:
    - Temporarily pauses CloudflareWARP (if running) and restores it cleanly inside finally{}.
    - G3 UAC NO branch: launches driveshift-app.exe asInvoker (via Explorer token) -> user clicks NO -> captures dns_apply_result.json (ELEVATION_CANCELLED, 1223) + DEGRADED status.
    - G3 UAC YES branch + G2 + A6: user clicks YES -> captures dns_apply_result.json (OK, 127.0.0.1 + ::1) + ON status + DNS_OWNED_BY_ANTIADS + live DNS queries.
    - G5 CRASH RECOVERY: kills driveshift-app.exe via `taskkill /PID <pid> /F` (recorded PID only, L12), captures broken DNS (still loopback), relaunches app -> captures restored original DNS + WAL deleted + live internet check.
    - G6 (optional -RunSoak5m): 5-minute footprint with 20 Edge tabs open (OFF vs ON).
#>
param(
    [string]$AppExe = 'D:\DriverShift\target\release\driveshift-app.exe',
    [string]$Adapter = 'Wi-Fi',
    [switch]$RunSoak5m
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Write-Error 'BLOCKED: Run this script in an elevated PowerShell ("Run as Administrator").'
    exit 1
}

if (-not (Test-Path $AppExe)) {
    throw "Missing standalone app binary: $AppExe. Build first: cargo build -p driveshift-app --features custom-protocol"
}

$antiadsDir = Join-Path $env:APPDATA 'DriveShift\antiads'
$walPath = Join-Path $antiadsDir 'dns_pending.json'
$resultPath = Join-Path $antiadsDir 'dns_apply_result.json'
$ipcPath = Join-Path $antiadsDir 'ipc_session.json'
$outDir = 'D:\DriverShift\dist\phase-g-admin'
New-Item -ItemType Directory -Force -Path $outDir | Out-Null
$transcriptPath = Join-Path $outDir 'admin_console_transcript.txt'
Start-Transcript -Path $transcriptPath -Force | Out-Null

function Wait-AppIpcSession([int]$ExpectedPid, [int]$TimeoutSec = 25) {
    $deadline = (Get-Date).AddSeconds($TimeoutSec)
    while ((Get-Date) -lt $deadline) {
        if (Test-Path $ipcPath) {
            try {
                $sess = Get-Content -Path $ipcPath -Raw | ConvertFrom-Json
                if ([int]$sess.pid -eq $ExpectedPid -and $sess.addr -and $sess.token) {
                    return $sess
                }
            } catch {}
        }
        Start-Sleep -Milliseconds 200
    }
    throw "Timed out waiting for driveshift-app.exe (PID=$ExpectedPid) IPC session at $ipcPath"
}

function Invoke-AppIpc($Session, [string]$Op, [hashtable]$Payload = @{}) {
    $parts = $Session.addr.Split(':')
    $reqJson = (@{ token = $Session.token; op = $Op; payload = $Payload } | ConvertTo-Json -Depth 10 -Compress) + "`n"
    $client = New-Object System.Net.Sockets.TcpClient
    $client.ReceiveTimeout = 60000
    $client.SendTimeout = 10000
    try {
        $client.Connect($parts[0], [int]$parts[1])
        $stream = $client.GetStream()
        $utf8 = New-Object System.Text.UTF8Encoding($false)
        $bytes = $utf8.GetBytes($reqJson)
        $stream.Write($bytes, 0, $bytes.Length)
        $stream.Flush()
        $reader = New-Object System.IO.StreamReader($stream, $utf8)
        return $reader.ReadLine()
    } finally {
        $client.Close()
    }
}

# Launches a genuine unelevated (Medium-IL asInvoker) process from an elevated PowerShell
# via the existing Medium-IL Windows Explorer shell (`explorer.exe <exe>`).
function Start-MediumIntegrityApp([string]$ExePath) {
    $beforePids = @(Get-Process -Name 'driveshift-app' -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Id)
    Start-Process -FilePath 'explorer.exe' -ArgumentList "`"$ExePath`""
    $deadline = (Get-Date).AddSeconds(15)
    while ((Get-Date) -lt $deadline) {
        $now = @(Get-Process -Name 'driveshift-app' -ErrorAction SilentlyContinue | Where-Object { $beforePids -notcontains $_.Id })
        if ($now.Count -gt 0) { return $now[0] }
        Start-Sleep -Milliseconds 300
    }
    throw "Timed out waiting for medium-IL driveshift-app.exe to start via explorer.exe"
}

$warpSvc = Get-Service -Name 'CloudflareWARP' -ErrorAction SilentlyContinue
$warpBefore = if ($warpSvc) { $warpSvc.Status.ToString() } else { 'NotInstalled' }
$appPid = $null
$app2Pid = $null

try {
    Write-Host "=== BEFORE (ADAPTER + WARP) ==="
    Write-Host "WARP=$warpBefore"
    Get-DnsClientServerAddress -InterfaceAlias $Adapter | Format-Table InterfaceAlias, AddressFamily, ServerAddresses -AutoSize

    if ($warpBefore -eq 'Running') {
        Write-Host "`n=== STEP 0: Pause CloudflareWARP temporarily ==="
        Stop-Service -Name 'CloudflareWARP' -Force
        Start-Sleep -Seconds 2
        & netsh interface ip set dns name="$Adapter" source=dhcp | Out-Null
        & netsh interface ipv6 set dnsservers name="$Adapter" source=dhcp | Out-Null
        Clear-DnsClientCache
        Start-Sleep -Seconds 1
        Get-DnsClientServerAddress -InterfaceAlias $Adapter | Format-Table InterfaceAlias, AddressFamily, ServerAddresses -AutoSize
    }

    Remove-Item -Force -ErrorAction SilentlyContinue $walPath, $resultPath, $ipcPath

    Write-Host "`n=== STEP 1 (G3 - UAC NO BRANCH): Launching asInvoker driveshift-app.exe ==="
    $p = Start-MediumIntegrityApp -ExePath $AppExe
    $appPid = $p.Id
    $sess = Wait-AppIpcSession -ExpectedPid $appPid -TimeoutSec 25
    $preStatus = (Invoke-AppIpc $sess 'antiads_status') | ConvertFrom-Json
    Write-Host "APP_PID=$appPid | APP_EXE=$($p.Path) | IS_ELEVATED=$($preStatus.value.is_elevated) | UTC=$((Get-Date).ToUniversalTime().ToString('o'))"
    if ($preStatus.value.is_elevated) {
        Write-Warning "driveshift-app.exe launched elevated (UAC disabled or Explorer elevated); UAC prompt may auto-approve!"
    }

    Write-Host "`n>>> ACTION REQUIRED: A UAC prompt will appear. CLICK [NO] to test ELEVATION_CANCELLED (1223) <<<" -ForegroundColor Yellow
    $uacNoObj = (Invoke-AppIpc $sess 'antiads_enable' @{
        options = @{ enableLayerA = $true; enableLayerB = $true; applySystemDns = $true; allowUac = $true }
    }) | ConvertFrom-Json
    $uacNoJson = $uacNoObj.value.status | ConvertTo-Json -Depth 6
    Set-Content -Path (Join-Path $outDir 'uac_no_status.json') -Value $uacNoJson -Encoding UTF8
    Write-Host $uacNoJson
    if (Test-Path $resultPath) {
        Copy-Item $resultPath (Join-Path $outDir 'uac_no_result.json') -Force
        Write-Host "--- uac_no_result.json ---"
        Get-Content $resultPath
    }

    Write-Host "`n=== STEP 2 (G3 - UAC YES BRANCH + G2 + A6) ==="
    Write-Host ">>> ACTION REQUIRED: A UAC prompt will appear. CLICK [YES] to apply 127.0.0.1 + ::1 <<<" -ForegroundColor Green
    $uacYesObj = (Invoke-AppIpc $sess 'antiads_enable' @{
        options = @{ enableLayerA = $true; enableLayerB = $true; applySystemDns = $true; allowUac = $true }
    }) | ConvertFrom-Json
    $uacYesJson = $uacYesObj.value.status | ConvertTo-Json -Depth 6
    Set-Content -Path (Join-Path $outDir 'uac_yes_status.json') -Value $uacYesJson -Encoding UTF8
    Write-Host $uacYesJson
    if (Test-Path $resultPath) {
        Copy-Item $resultPath (Join-Path $outDir 'uac_yes_result.json') -Force
        Write-Host "--- uac_yes_result.json ---"
        Get-Content $resultPath
    }

    Write-Host "`n=== STEP 2b (A6): Verify network_dns refusal (DNS_OWNED_BY_ANTIADS) ==="
    $a6Obj = (Invoke-AppIpc $sess 'apply_clean_dns_preset' @{ adapterName = $Adapter; preset = 'CLOUDFLARE' }) | ConvertFrom-Json
    $a6Json = $a6Obj | ConvertTo-Json -Depth 6
    Set-Content -Path (Join-Path $outDir 'a6_network_dns_refusal.json') -Value $a6Json -Encoding UTF8
    Write-Host $a6Json
    $diagObj = (Invoke-AppIpc $sess 'antiads_diag' @{}) | ConvertFrom-Json
    Set-Content -Path (Join-Path $outDir 'step2_antiads_diag.json') -Value ($diagObj | ConvertTo-Json -Depth 8) -Encoding UTF8

    Write-Host "`n=== STEP 2c (A3/A3b/A4/A5 — D8.2 Option 2 + D8.4): Live DNS checks against driveshift-app.exe PID $appPid ==="
    Resolve-DnsName ad.doubleclick.net -Type A -Server 127.0.0.1 -DnsOnly | Format-Table Name, Type, TTL, IPAddress -AutoSize
    Resolve-DnsName x.ad.doubleclick.net -Type A -Server 127.0.0.1 -DnsOnly | Format-Table Name, Type, TTL, IPAddress -AutoSize
    Resolve-DnsName doubleclick.net -Type A -Server 127.0.0.1 -DnsOnly | Format-Table Name, Type, TTL, IPAddress -AutoSize
    Resolve-DnsName dantri.com.vn -Type A -Server 127.0.0.1 -DnsOnly | Format-Table Name, Type, TTL, IPAddress -AutoSize
    Resolve-DnsName logsbin.dantri.com.vn -Type A -Server 127.0.0.1 -DnsOnly | Format-Table Name, Type, TTL, IPAddress -AutoSize
    Resolve-DnsName googlevideo.com -Type A -Server 127.0.0.1 -DnsOnly | Format-Table Name, Type, TTL, IPAddress -AutoSize
    # A5: RFC 9460 Type 65 (HTTPS) raw UDP query for ad.doubleclick.net -> NODATA (PS 5.1 lacks -Type HTTPS)
    $txId = [uint16]0x4265
    $ms = New-Object System.IO.MemoryStream; $bw = New-Object System.IO.BinaryWriter($ms)
    $bw.Write([byte]0x42); $bw.Write([byte]0x65); $bw.Write([byte]0x01); $bw.Write([byte]0x00)
    $bw.Write([byte]0x00); $bw.Write([byte]0x01); $bw.Write([byte]0x00); $bw.Write([byte]0x00)
    $bw.Write([byte]0x00); $bw.Write([byte]0x00); $bw.Write([byte]0x00); $bw.Write([byte]0x00)
    foreach ($lbl in 'ad.doubleclick.net'.Split('.')) { $b = [Text.Encoding]::ASCII.GetBytes($lbl); $bw.Write([byte]$b.Length); $bw.Write($b) }
    $bw.Write([byte]0); $bw.Write([byte]0); $bw.Write([byte]65); $bw.Write([byte]0); $bw.Write([byte]1)
    $u = New-Object System.Net.Sockets.UdpClient; $u.Client.ReceiveTimeout = 3000
    try {
        [void]$u.Send($ms.ToArray(), [int]$ms.Length, '127.0.0.1', 53)
        $ep = New-Object System.Net.IPEndPoint([System.Net.IPAddress]::Any, 0)
        $r = $u.Receive([ref]$ep)
        $rcode = (([uint16]$r[2] -shl 8) -bor $r[3]) -band 0x0F
        $an = ([uint16]$r[6] -shl 8) -bor $r[7]
        Write-Host "A5_TYPE65_HTTPS: RCODE=$rcode (0=NOERROR) ANCOUNT=$an -> $(if ($rcode -eq 0 -and $an -eq 0) {'NODATA'} else {'UNEXPECTED'})"
    } finally { $u.Close() }

    if ($RunSoak5m) {
        Write-Host "`n=== STEP 2d (G6): 5-MINUTE 20-TAB EDGE FOOTPRINT SOAK (A+B ON) ==="
        $edgeExe = 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'
        $edgeProfile = Join-Path $env:TEMP ("ds-g6-edge-" + [Guid]::NewGuid().ToString('N').Substring(0,8))
        $urls = @(
            'https://example.com','https://github.com','https://en.wikipedia.org/wiki/DNS',
            'https://vnexpress.net','https://dantri.com.vn','https://tuoitre.vn',
            'https://tinhte.vn','https://kenh14.vn','https://cloudflare.com',
            'https://www.rust-lang.org','https://developer.mozilla.org','https://stackoverflow.com',
            'https://news.ycombinator.com','https://www.npmjs.com','https://crates.io',
            'https://www.bing.com','https://www.google.com','https://www.youtube.com',
            'https://shopee.vn','https://tiki.vn'
        )
        $edgeProc = Start-Process -FilePath $edgeExe -ArgumentList (@("--user-data-dir=$edgeProfile","--no-first-run","--no-default-browser-check") + $urls) -PassThru
        try {
            $maxWs = 0.0; $maxPeak = 0.0
            for ($m = 1; $m -le 5; $m++) {
                Start-Sleep -Seconds 60
                $pm = Get-Process -Id $appPid
                $wsMb = [Math]::Round($pm.WorkingSet64 / 1MB, 2)
                $pkMb = [Math]::Round($pm.PeakWorkingSet64 / 1MB, 2)
                if ($wsMb -gt $maxWs) { $maxWs = $wsMb }
                if ($pkMb -gt $maxPeak) { $maxPeak = $pkMb }
                Write-Host "  [G6 ON min $m/5] PID=$appPid WS=${wsMb}MB Peak=${pkMb}MB"
            }
            Write-Host "G6_5MIN_20TABS_ON_SUMMARY: maxWS=${maxWs}MB maxPeak=${maxPeak}MB"
        } finally {
            if ($edgeProc -and -not $edgeProc.HasExited) { Stop-Process -Id $edgeProc.Id -Force -ErrorAction SilentlyContinue }
            Start-Sleep -Seconds 1
            Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $edgeProfile
        }
    }

    Write-Host "`n=== STEP 3 (G5 CRASH SCENARIO): 4 MANDATORY OUTPUTS ==="
    Write-Host "--- [G5 OUTPUT 1: BEFORE KILL] ---"
    Write-Host "PID=$appPid EXE=$($p.Path) WAL_EXISTS=$(Test-Path $walPath)"
    Get-DnsClientServerAddress -InterfaceAlias $Adapter | Format-Table InterfaceAlias, AddressFamily, ServerAddresses -AutoSize

    Write-Host "--- [G5 KILL BY RECORDED PID ONLY (L12): taskkill /PID $appPid /F] ---"
    & taskkill.exe /PID $appPid /F
    $appPid = $null
    Start-Sleep -Seconds 2
    Remove-Item -Force -ErrorAction SilentlyContinue $ipcPath

    Write-Host "--- [G5 OUTPUT 2: AFTER KILL (BROKEN LOOPBACK STATE CONFIRMED)] ---"
    Write-Host "WAL_EXISTS=$(Test-Path $walPath)"
    Get-DnsClientServerAddress -InterfaceAlias $Adapter | Format-Table InterfaceAlias, AddressFamily, ServerAddresses -AutoSize

    Write-Host "--- [G5 RELAUNCH APP (ELEVATED FOR IMMEDIATE AppState::init STARTUP RECOVERY)] ---"
    $p2 = Start-Process -FilePath $AppExe -PassThru
    $app2Pid = $p2.Id
    $sess2 = Wait-AppIpcSession -ExpectedPid $app2Pid -TimeoutSec 25

    Write-Host "--- [G5 OUTPUT 3: AFTER RELAUNCH (WAL RECOVERED & DELETED BEFORE UI)] ---"
    Write-Host "RELAUNCH_PID=$app2Pid EXE=$((Get-Process -Id $app2Pid).Path) WAL_EXISTS=$(Test-Path $walPath)"
    $stAfter = (Invoke-AppIpc $sess2 'antiads_status') | ConvertFrom-Json
    $stAfterJson = $stAfter.value | ConvertTo-Json -Depth 8
    Set-Content -Path (Join-Path $outDir 'g5_after_relaunch_status.json') -Value $stAfterJson -Encoding UTF8
    Write-Host $stAfterJson

    Write-Host "--- [G5 OUTPUT 4: FINAL Get-DnsClientServerAddress + INTERNET CHECK] ---"
    Get-DnsClientServerAddress -InterfaceAlias $Adapter | Format-Table InterfaceAlias, AddressFamily, ServerAddresses -AutoSize
    Resolve-DnsName github.com -Type A | Format-Table Name, Type, IPAddress -AutoSize

    Stop-Process -Id $app2Pid -Force
    $app2Pid = $null
    Write-Host "`nPHASE_G_ADMIN_VERIFY_EXIT=0"
} finally {
    Write-Host "`n=== FINALLY: Cleanly restoring DNS & CloudflareWARP ==="
    if ($appPid) { Stop-Process -Id $appPid -Force -ErrorAction SilentlyContinue }
    if ($app2Pid) { Stop-Process -Id $app2Pid -Force -ErrorAction SilentlyContinue }
    & netsh interface ip set dns name="$Adapter" source=dhcp | Out-Null
    & netsh interface ipv6 set dnsservers name="$Adapter" source=dhcp | Out-Null
    Remove-Item -Force -ErrorAction SilentlyContinue $walPath, $ipcPath
    if ($warpBefore -eq 'Running') {
        Start-Service -Name 'CloudflareWARP' -ErrorAction SilentlyContinue
        Start-Sleep -Seconds 2
    }
    Clear-DnsClientCache
    Get-DnsClientServerAddress -InterfaceAlias $Adapter | Format-Table InterfaceAlias, AddressFamily, ServerAddresses -AutoSize
    try { Stop-Transcript | Out-Null } catch {}
}

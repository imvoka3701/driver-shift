<#
.SYNOPSIS
  DriveShift Phase G (P0.5) Live Real-App Verification (Non-Admin Scope).
  Strictly obeys L11 (every proof comes from REAL driveshift-app.exe PID + .exe path + timestamp)
  and L12 (kills ONLY the recorded PID via Stop-Process -Id $pid, never global taskkill /IM).

  Communicates with the LIVE running driveshift-app.exe Tauri process over its per-process
  authenticated loopback IPC bridge (`%APPDATA%\DriveShift\antiads\ipc_session.json`), preserving
  `harden_process_startup()` WebView2 security and locked-down CSP 100%.
#>
param(
    [string]$AppExe = 'D:\DriverShift\target\debug\driveshift-app.exe'
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if (-not (Test-Path $AppExe)) {
    throw "Missing standalone app binary: $AppExe. Build first: cargo build -p driveshift-app --features custom-protocol"
}

$antiadsDir = Join-Path $env:APPDATA 'DriveShift\antiads'
$walPath = Join-Path $antiadsDir 'dns_pending.json'
$ipcPath = Join-Path $antiadsDir 'ipc_session.json'

function Wait-AppIpcSession([int]$ExpectedPid, [int]$TimeoutSec = 20) {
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
    $hostIp = $parts[0]
    $port = [int]$parts[1]

    $reqObj = @{
        token   = $Session.token
        op      = $Op
        payload = $Payload
    }
    $reqJson = ($reqObj | ConvertTo-Json -Depth 10 -Compress) + "`n"

    $client = New-Object System.Net.Sockets.TcpClient
    $client.ReceiveTimeout = 45000
    $client.SendTimeout = 10000
    try {
        $client.Connect($hostIp, $port)
        $stream = $client.GetStream()
        $utf8 = New-Object System.Text.UTF8Encoding($false)
        $bytes = $utf8.GetBytes($reqJson)
        $stream.Write($bytes, 0, $bytes.Length)
        $stream.Flush()
        $reader = New-Object System.IO.StreamReader($stream, $utf8)
        $line = $reader.ReadLine()
        if ([string]::IsNullOrWhiteSpace($line)) {
            throw "Empty response from driveshift-app.exe IPC for op=$Op"
        }
        return $line
    } finally {
        $client.Close()
    }
}

function Send-DnsType65Query([string]$Domain, [string]$ServerIp = '127.0.0.1', [int]$Port = 53) {
    $txId = [uint16]0x4265
    $ms = New-Object System.IO.MemoryStream
    $bw = New-Object System.IO.BinaryWriter($ms)
    $bw.Write([byte](($txId -shr 8) -band 0xFF)); $bw.Write([byte]($txId -band 0xFF))
    $bw.Write([byte]0x01); $bw.Write([byte]0x00) # RD=1
    $bw.Write([byte]0x00); $bw.Write([byte]0x01) # QDCOUNT=1
    $bw.Write([byte]0x00); $bw.Write([byte]0x00) # ANCOUNT=0
    $bw.Write([byte]0x00); $bw.Write([byte]0x00) # NSCOUNT=0
    $bw.Write([byte]0x00); $bw.Write([byte]0x00) # ARCOUNT=0
    foreach ($label in $Domain.TrimEnd('.').Split('.')) {
        $bytes = [System.Text.Encoding]::ASCII.GetBytes($label)
        $bw.Write([byte]$bytes.Length)
        $bw.Write($bytes)
    }
    $bw.Write([byte]0x00)
    $bw.Write([byte]0x00); $bw.Write([byte]65) # QTYPE=65 (HTTPS)
    $bw.Write([byte]0x00); $bw.Write([byte]1)  # QCLASS=1 (IN)
    $queryBytes = $ms.ToArray()

    $udp = New-Object System.Net.Sockets.UdpClient
    $udp.Client.ReceiveTimeout = 3000
    try {
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        [void]$udp.Send($queryBytes, $queryBytes.Length, $ServerIp, $Port)
        $remote = New-Object System.Net.IPEndPoint([System.Net.IPAddress]::Any, 0)
        $resp = $udp.Receive([ref]$remote)
        $sw.Stop()

        $respId = ([uint16]$resp[0] -shl 8) -bor $resp[1]
        $flags = ([uint16]$resp[2] -shl 8) -bor $resp[3]
        $qr = ($flags -shr 15) -band 1
        $rcode = $flags -band 0x0F
        $qd = ([uint16]$resp[4] -shl 8) -bor $resp[5]
        $an = ([uint16]$resp[6] -shl 8) -bor $resp[7]
        $ns = ([uint16]$resp[8] -shl 8) -bor $resp[9]
        $ar = ([uint16]$resp[10] -shl 8) -bor $resp[11]
        $rcodeName = switch ($rcode) { 0 {'NOERROR'} 2 {'SERVFAIL'} 3 {'NXDOMAIN'} 5 {'REFUSED'} default {"RCODE_$rcode"} }
        $isNodata = ($qr -eq 1 -and $rcode -eq 0 -and $an -eq 0)
        return [PSCustomObject]@{
            Domain    = $Domain
            Server    = "$ServerIp`:$Port"
            QueryType = 'HTTPS(65)'
            TxIdMatch = ($respId -eq $txId)
            QR        = $qr
            RCode     = "$rcodeName($rcode)"
            QDCount   = $qd
            ANCount   = $an
            NSCount   = $ns
            ARCount   = $ar
            Bytes     = $resp.Length
            ElapsedMs = $sw.ElapsedMilliseconds
            Verdict   = if ($isNodata) { 'NODATA' } else { 'UNEXPECTED_RECORDS' }
        }
    } finally {
        $udp.Close()
    }
}

$app = $null
$app2 = $null
$walExistedBefore = Test-Path $walPath
$walBackup = if ($walExistedBefore) { Get-Content -Path $walPath -Raw } else { $null }

try {
    if ($walExistedBefore) { Remove-Item -Force $walPath }
    Remove-Item -Force -ErrorAction SilentlyContinue $ipcPath

    Write-Output "=== [1] LAUNCH REAL APP PROCESS (asInvoker, L11) ==="
    $app = Start-Process -FilePath $AppExe -PassThru
    $sess = Wait-AppIpcSession -ExpectedPid $app.Id -TimeoutSec 20
    Start-Sleep -Seconds 1
    $proc = Get-Process -Id $app.Id
    Write-Output "APP_PID=$($proc.Id)"
    Write-Output "APP_EXE=$($proc.Path)"
    Write-Output "IPC_ADDR=$($sess.addr) STARTED_AT=$($sess.started_at)"
    Write-Output "TIMESTAMP_UTC=$((Get-Date).ToUniversalTime().ToString('o'))"
    Write-Output ("OFF_WS_MB={0:N2} OFF_PEAK_MB={1:N2}" -f ($proc.WorkingSet64 / 1MB), ($proc.PeakWorkingSet64 / 1MB))

    Write-Output "`n=== [2] G1 + L13: STARTUP antiads_status (MUST BE OFF) ==="
    $stOffRaw = Invoke-AppIpc $sess 'antiads_status'
    $stOff = $stOffRaw | ConvertFrom-Json
    Write-Output ($stOff | ConvertTo-Json -Depth 8)
    if (-not $stOff.ok) { throw "antiads_status failed" }
    if ([int]$stOff.value.pid -ne $app.Id) { throw "PID mismatch!" }
    if ($stOff.value.master -ne 'OFF' -or $stOff.value.layer_b -ne 'OFF') {
        throw "L13 VIOLATION: Layer B or master was NOT OFF on startup!"
    }

    Write-Output "`n=== [3] G1 + G6: ENABLE LAYER A + B (SOCKET ONLY, NON-ADMIN HONEST DEGRADED) ==="
    $enRaw = Invoke-AppIpc $sess 'antiads_enable' @{
        options = @{
            enableLayerA   = $true
            enableLayerB   = $true
            applySystemDns = $false
            allowUac       = $false
        }
    }
    $enObj = $enRaw | ConvertFrom-Json
    Write-Output ($enObj | ConvertTo-Json -Depth 8)
    if (-not $enObj.ok) { throw "antiads_enable failed" }
    if ($enObj.value.status.layer_a -ne 'ON') { throw "Layer A did not reach ON!" }
    if ($enObj.value.status.layer_b -eq 'ON') { throw "HONESTY VIOLATION: Layer B reported ON without adapter DNS applied!" }
    if (-not $enObj.value.inventory.rules_match_inventory) { throw "G6 FAIL: rules_match_inventory=false!" }

    Write-Output "`n=== [4] VERIFY PORT 53 SOCKET OWNED BY REAL driveshift-app.exe PID ($($app.Id)) ==="
    $udpOwn = Get-NetUDPEndpoint -LocalPort 53 | Where-Object { $_.OwningProcess -eq $app.Id }
    $udpOwn | Select-Object LocalAddress, LocalPort, OwningProcess | Format-Table -AutoSize
    if (-not $udpOwn) { throw "Port 53 UDP socket NOT owned by driveshift-app.exe PID $($app.Id)!" }

    Write-Output "`n=== [5] A3: Resolve-DnsName doubleclick.net -Server 127.0.0.1 (EXPECT 0.0.0.0) ==="
    $a3 = Resolve-DnsName doubleclick.net -Type A -Server 127.0.0.1
    $a3 | Format-Table Name, Type, TTL, IPAddress -AutoSize
    if ((@($a3 | Where-Object { $_.IPAddress -eq '0.0.0.0' })).Count -eq 0) {
        throw "A3 FAIL: doubleclick.net did not resolve to 0.0.0.0!"
    }

    Write-Output "`n=== [6] A4: Resolve-DnsName googlevideo.com -Server 127.0.0.1 (EXPECT REAL IP) ==="
    $a4 = Resolve-DnsName googlevideo.com -Type A -Server 127.0.0.1
    $a4 | Format-Table Name, Type, TTL, IPAddress -AutoSize
    if ((@($a4 | Where-Object { $_.QueryType -eq 'A' -and $_.IPAddress -ne '0.0.0.0' })).Count -eq 0) {
        throw "A4 FAIL: googlevideo.com did not resolve to a real IP!"
    }

    Write-Output "`n=== [7] A5: Type 65 (HTTPS) doubleclick.net -> NODATA (PS 5.1 check + Raw UDP Wire Query) ==="
    try {
        Resolve-DnsName doubleclick.net -Type HTTPS -Server 127.0.0.1 -ErrorAction Stop | Format-Table -AutoSize
    } catch {
        Write-Output "PS51_RESOLVE_DNSNAME_HTTPS_NOTE: $($_.Exception.Message)"
    }
    $a5 = Send-DnsType65Query -Domain 'doubleclick.net' -ServerIp '127.0.0.1' -Port 53
    $a5 | Format-List
    if ($a5.Verdict -ne 'NODATA') { throw "A5 FAIL: HTTPS(65) did not return NODATA!" }

    Write-Output "`n=== [8] G6: INVENTORY & MEMORY FOOTPRINT INSIDE REAL APP (ON) ==="
    $invObj = (Invoke-AppIpc $sess 'antiads_inventory') | ConvertFrom-Json
    Write-Output ($invObj | ConvertTo-Json -Depth 8)
    $diagObj = (Invoke-AppIpc $sess 'antiads_diag') | ConvertFrom-Json
    $procOn = Get-Process -Id $app.Id
    Write-Output ("ON_WS_MB={0:N2} ON_PEAK_MB={1:N2} | IN_APP_WS_MB={2} IN_APP_PEAK_MB={3}" -f `
        ($procOn.WorkingSet64 / 1MB), ($procOn.PeakWorkingSet64 / 1MB), `
        $diagObj.value.memory.working_set_mb, $diagObj.value.memory.peak_working_set_mb)
    Write-Output ("DNS_STATS_BLOCKED={0}" -f ($diagObj.value.dns_stats | ConvertTo-Json -Compress))
    Write-Output "ADAPTER_TABLE_AND_SKIP_LOG:"
    $diagObj.value.network.all_adapters | Select-Object adapter_name, interface_index, state, has_v4_gateway, has_v6_gateway, eligible, is_warp_dns, skip_reason | Format-Table -AutoSize

    Write-Output "`n=== [9] G2 / A6: DNS OWNERSHIP ARBITRATION (network_dns REFUSED WITH DNS_OWNED_BY_ANTIADS) ==="
    New-Item -ItemType Directory -Force -Path $antiadsDir | Out-Null
    @{
        schema_version = 2
        pid = $app.Id
        created_at = (Get-Date).ToUniversalTime().ToString('o')
        adapters = @(@{
            adapter_name = 'Wi-Fi'
            ipv4_is_dhcp = $true
            ipv4_servers = @('192.168.1.1')
            ipv6_is_dhcp = $true
            ipv6_servers = @()
            captured_at = (Get-Date).ToUniversalTime().ToString('o')
        })
        skipped_adapters = @()
        target_ipv4 = '127.0.0.1'
        target_ipv6 = '::1'
    } | ConvertTo-Json -Depth 5 | Set-Content -Path $walPath -Encoding UTF8

    $a6Raw = Invoke-AppIpc $sess 'apply_clean_dns_preset' @{ adapterName = 'Wi-Fi'; preset = 'CLOUDFLARE' }
    $a6Obj = $a6Raw | ConvertFrom-Json
    Write-Output ($a6Obj | ConvertTo-Json -Depth 6)
    Remove-Item -Force -ErrorAction SilentlyContinue $walPath
    if ($a6Obj.ok -or $a6Obj.error.code -ne 'DNS_OWNED_BY_ANTIADS') {
        throw "A6 FAIL: apply_clean_dns_preset was not rejected with DNS_OWNED_BY_ANTIADS!"
    }

    Write-Output "`n=== [10] G1: antiads_disable & SOCKET CLEANUP ==="
    $disObj = (Invoke-AppIpc $sess 'antiads_disable' @{ options = @{ allowUac = $false } }) | ConvertFrom-Json
    Write-Output ($disObj.value.status | ConvertTo-Json -Depth 6)
    Start-Sleep -Milliseconds 500
    $udpAfter = Get-NetUDPEndpoint -LocalPort 53 -ErrorAction SilentlyContinue | Where-Object { $_.OwningProcess -eq $app.Id }
    Write-Output "PORT_53_AFTER_DISABLE_COUNT=$(@($udpAfter).Count)"
    if (@($udpAfter).Count -ne 0) { throw "Port 53 socket still open after disable!" }

    # Kill ONLY recorded PID (L12)
    Stop-Process -Id $app.Id -Force
    $app = $null
    Start-Sleep -Seconds 1
    Remove-Item -Force -ErrorAction SilentlyContinue $ipcPath

    Write-Output "`n=== [11] G4 (NON-ADMIN): STARTUP WAL DETECTION HOOK BEFORE UI RENDERS (ZERO STARTUP UAC PER D3) ==="
    @{
        schema_version = 2
        pid = 999999
        created_at = (Get-Date).ToUniversalTime().ToString('o')
        adapters = @(@{
            adapter_name = 'Wi-Fi'
            ipv4_is_dhcp = $true
            ipv4_servers = @('192.168.1.1')
            ipv6_is_dhcp = $true
            ipv6_servers = @()
            captured_at = (Get-Date).ToUniversalTime().ToString('o')
        })
        skipped_adapters = @()
        target_ipv4 = '127.0.0.1'
        target_ipv6 = '::1'
    } | ConvertTo-Json -Depth 5 | Set-Content -Path $walPath -Encoding UTF8

    $app2 = Start-Process -FilePath $AppExe -PassThru
    $sess2 = Wait-AppIpcSession -ExpectedPid $app2.Id -TimeoutSec 20
    $stRecObj = (Invoke-AppIpc $sess2 'antiads_status') | ConvertFrom-Json
    Write-Output "RELAUNCH_APP_PID=$($app2.Id) EXE=$((Get-Process -Id $app2.Id).Path)"
    Write-Output ($stRecObj.value | ConvertTo-Json -Depth 8)
    if (-not $stRecObj.value.recovered_on_startup.wal_found) {
        throw "G4 FAIL: Startup hook did not detect orphaned WAL!"
    }
    if ($stRecObj.value.layer_b -eq 'ON') {
        throw "G4 FAIL: Layer B falsely reported ON while WAL unrecovered!"
    }
    Write-Output "WAL_PRESERVED_ON_NONADMIN_FAILURE=$(Test-Path $walPath)"
    Remove-Item -Force -ErrorAction SilentlyContinue $walPath

    Stop-Process -Id $app2.Id -Force
    $app2 = $null

    Write-Output "`nPHASE_G_NONADMIN_VERIFY_EXIT=0"
} finally {
    if ($app -and -not $app.HasExited) { Stop-Process -Id $app.Id -Force -ErrorAction SilentlyContinue }
    if ($app2 -and -not $app2.HasExited) { Stop-Process -Id $app2.Id -Force -ErrorAction SilentlyContinue }
    if ($walExistedBefore -and $null -ne $walBackup) {
        Set-Content -Path $walPath -Value $walBackup -Encoding UTF8
    } else {
        Remove-Item -Force -ErrorAction SilentlyContinue $walPath
    }
    Remove-Item -Force -ErrorAction SilentlyContinue $ipcPath
}

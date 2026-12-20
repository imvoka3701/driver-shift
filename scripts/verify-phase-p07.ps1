<#
.SYNOPSIS
  DriveShift Anti-Ads P0.7-CONT — Release RAM 4x3 Benchmark + Live Verification Suite (B1, B3, B4, B5, 2.6, 2.8).
  Strict compliance with L1-L19:
  - L11: Real driveshift-app.exe (PID + exe path + UTC).
  - L12: Kills ONLY recorded PIDs.
  - 2.5 (B5): 4 separate launches x 3 reps (median WS/Peak/Private via Get-Process) on RELEASE build!
  - B3/B4: Live Resolve-DnsName -Server 127.0.0.1 + wire Type 65 HTTPS for ad.doubleclick.net.
  - 2.6: PORT_53 live probe (case a: SharedAccess present -> PORT_53_DETECTED_OK; case c: wrong-port -> PORT_53_HIJACKED).
  - 2.8: Non-tautology rules_loaded_total formula & disk-vs-runtime inventory check.
#>
param(
    [string]$AppExe = 'D:\DriverShift\target\release\driveshift-app.exe',
    [string]$OutDir = 'D:\DriverShift\dist\phase-p07',
    [switch]$SkipRamBench,
    [int]$IdleSeconds = 60
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if (-not (Test-Path $AppExe)) {
    throw "Missing app binary: $AppExe. Run: cargo build --release -p driveshift-app --features custom-protocol"
}

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$antiadsDir = Join-Path $env:APPDATA 'DriveShift\antiads'
$ipcPath = Join-Path $antiadsDir 'ipc_session.json'
$trackedPids = New-Object System.Collections.Generic.List[int]

function Start-AppAndConnect([string[]]$ExtraArgs = @()) {
    Remove-Item -Force -ErrorAction SilentlyContinue $ipcPath
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $AppExe
    if ($ExtraArgs.Count -gt 0) {
        $psi.Arguments = ($ExtraArgs | ForEach-Object {
            if ($_ -match '\s') { "`"$_`"" } else { $_ }
        }) -join ' '
    }
    $psi.UseShellExecute = $false
    $proc = [System.Diagnostics.Process]::Start($psi)
    $trackedPids.Add($proc.Id) | Out-Null

    $deadline = (Get-Date).AddSeconds(30)
    while ((Get-Date) -lt $deadline) {
        if ($proc.HasExited) {
            throw "driveshift-app.exe exited prematurely with code $($proc.ExitCode)"
        }
        if (Test-Path $ipcPath) {
            try {
                $sess = Get-Content -Path $ipcPath -Raw | ConvertFrom-Json
                if ([int]$sess.pid -eq $proc.Id -and $sess.addr -and $sess.token) {
                    return @{ Process = $proc; Session = $sess }
                }
            } catch {}
        }
        Start-Sleep -Milliseconds 150
    }
    throw "Timed out waiting for driveshift-app.exe PID=$($proc.Id) IPC session"
}

function Stop-TrackedApp($Proc) {
    if ($null -ne $Proc -and -not $Proc.HasExited) {
        Stop-Process -Id $Proc.Id -Force -ErrorAction SilentlyContinue
        $Proc.WaitForExit(5000) | Out-Null
    }
    Start-Sleep -Milliseconds 350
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
        return ($reader.ReadLine() | ConvertFrom-Json)
    } finally {
        $client.Close()
    }
}

function Sample-ProcessMemMb([int]$PidVal) {
    $p = Get-Process -Id $PidVal | Select-Object WorkingSet64, PeakWorkingSet64, PrivateMemorySize64
    return @{
        ws_mb   = [math]::Round($p.WorkingSet64 / 1MB, 2)
        peak_mb = [math]::Round($p.PeakWorkingSet64 / 1MB, 2)
        priv_mb = [math]::Round($p.PrivateMemorySize64 / 1MB, 2)
        ws_b    = [int64]$p.WorkingSet64
        peak_b  = [int64]$p.PeakWorkingSet64
        priv_b  = [int64]$p.PrivateMemorySize64
    }
}

function Get-Median([double[]]$Vals) {
    $sorted = $Vals | Sort-Object
    $n = $sorted.Count
    if ($n -eq 0) { return 0.0 }
    if ($n % 2 -eq 1) { return [double]$sorted[[math]::Floor($n / 2)] }
    return [math]::Round(([double]$sorted[($n / 2) - 1] + [double]$sorted[$n / 2]) / 2.0, 2)
}

function Query-HttpsType65Wire([string]$Domain) {
    $udp = New-Object System.Net.Sockets.UdpClient
    $udp.Client.ReceiveTimeout = 3000
    try {
        $pkt = New-Object System.Collections.Generic.List[byte]
        [byte[]](0xAB,0xCE, 0x01,0x00, 0x00,0x01, 0x00,0x00, 0x00,0x00, 0x00,0x00) | ForEach-Object { $pkt.Add($_) }
        foreach ($lbl in $Domain.Split('.')) {
            $b = [Text.Encoding]::ASCII.GetBytes($lbl)
            $pkt.Add([byte]$b.Length)
            $b | ForEach-Object { $pkt.Add($_) }
        }
        [byte[]](0x00, 0x00,0x41, 0x00,0x01) | ForEach-Object { $pkt.Add($_) }
        $bytes = $pkt.ToArray()
        [void]$udp.Send($bytes, $bytes.Length, '127.0.0.1', 53)
        $ep = New-Object System.Net.IPEndPoint([System.Net.IPAddress]::Any, 0)
        $resp = $udp.Receive([ref]$ep)
        $rcode = $resp[3] -band 0x0F
        $ancount = ($resp[6] -shl 8) -bor $resp[7]
        return @{ rcode = $rcode; ancount = $ancount }
    } finally {
        $udp.Close()
    }
}

try {
    # =========================================================================
    # PART 1: B1 + B3 + B4 + 2.6(a/c) + 2.8 on REAL RELEASE driveshift-app.exe
    # =========================================================================
    Write-Host "============================================================"
    Write-Host "PART 1: LIVE REAL-LIST DNS (B1, B3, B4), PORT_53 PROBE (2.6a), INVENTORY (2.8)"
    Write-Host "============================================================"
    $runMain = Start-AppAndConnect
    $pMain = $runMain.Process
    $sMain = $runMain.Session
    Write-Host "MAIN_APP_PID=$($pMain.Id) | EXE=$($sMain.exe_path) | UTC=$((Get-Date).ToUniversalTime().ToString('o'))"

    $enMain = (Invoke-AppIpc $sMain 'antiads_enable' @{
        options = @{ enableLayerA = $true; enableLayerB = $true; applySystemDns = $false; allowUac = $false }
    }).value
    $invMain = $enMain.inventory
    $stMain = $enMain.status

    $invMain | ConvertTo-Json -Depth 8 | Set-Content -Encoding UTF8 (Join-Path $OutDir 'b1_b8_inventory.json')
    $stMain  | ConvertTo-Json -Depth 8 | Set-Content -Encoding UTF8 (Join-Path $OutDir 'port53_case_a_status.json')

    Write-Host ("B1_LIVE_APP: unique_domains_final={0} | file_planned_entries={1} | entry_count(.len())={2} | silent_drops={3}" -f `
        $invMain.layer_b_unique_domains, $invMain.layer_b_file_planned_entries, $invMain.layer_b_hickory_entries, $invMain.layer_b_silent_drops)
    Write-Host ("INVENTORY_2_8: formula='{0}' | layer_a_valid={1} | layer_b_unique={2} | rules_loaded_total={3} | rules_planned_total={4} | rules_match_inventory={5}" -f `
        $invMain.rules_formula, $invMain.layer_a_stats.valid_rule_count, $invMain.layer_b_unique_domains, $invMain.rules_loaded_total, $invMain.rules_planned_total, $invMain.rules_match_inventory)

    Write-Host "`n--- B3 & B4: LIVE Resolve-DnsName -Server 127.0.0.1 ---"
    foreach ($dom in @('dantri.com.vn', 'logsbin.dantri.com.vn', 'sub.logsbin.dantri.com.vn', 'photo2.tinhte.vn', 'ad.doubleclick.net', 'x.ad.doubleclick.net', 'doubleclick.net', 'kenh14.vn', 'googlevideo.com')) {
        $res = Resolve-DnsName -Name $dom -Type A -Server 127.0.0.1 -DnsOnly
        Write-Host ("Resolve-DnsName {0} -Type A -Server 127.0.0.1:" -f $dom)
        ($res | Format-Table Name, Type, TTL, Section, IPAddress -AutoSize | Out-String).Trim() | Write-Host
    }
    $httpsRes = Query-HttpsType65Wire -Domain 'ad.doubleclick.net'
    Write-Host ("ad.doubleclick.net QTYPE=65 (HTTPS) wire -> RCODE={0} ANCOUNT={1} (0+0 = NODATA)" -f $httpsRes.rcode, $httpsRes.ancount)
    $httpsSubRes = Query-HttpsType65Wire -Domain 'x.ad.doubleclick.net'
    Write-Host ("x.ad.doubleclick.net QTYPE=65 (HTTPS) wire -> RCODE={0} ANCOUNT={1} (0+0 = NODATA)" -f $httpsSubRes.rcode, $httpsSubRes.ancount)
    $diagMain = (Invoke-AppIpc $sMain 'antiads_diag').value
    if ($null -ne $diagMain -and $diagMain.PSObject.Properties['footprint'] -and $null -ne $diagMain.footprint) {
        $diagMain.footprint | ConvertTo-Json -Depth 6 | Set-Content -Encoding UTF8 (Join-Path $OutDir 'internal_footprint_split.json')
        Write-Host ("INTERNAL_IPC_SPLIT: startup_before_ipc={0} MB -> app_base_and_ipc={1} MB (ipc_delta_ws={2} MB) | internal_dA={3} MB | internal_dB={4} MB" -f `
            $diagMain.footprint.startup_before_ipc_and_ui.working_set_mb, `
            $diagMain.footprint.app_base_and_ipc_before_enable.working_set_mb, `
            $diagMain.footprint.ipc_and_app_runtime_ws_delta_mb, `
            $diagMain.footprint.layer_a_ws_delta_mb, `
            $diagMain.footprint.layer_b_ws_delta_mb)
    }

    Write-Host "`n--- 2.6 CASE (a): SharedAccess present + live probe -> PORT_53_DETECTED_OK ---"
    (@{
        pid = $stMain.pid
        exe_path = $stMain.exe_path
        master = $stMain.master
        layer_b = $stMain.layer_b
        reason_code = $stMain.reason_code
        warnings = $stMain.warnings
        port_53_shared_with = $stMain.port_53_shared_with
        port_53_probe = $stMain.port_53_probe
    } | ConvertTo-Json -Depth 6) | Write-Host

    Stop-TrackedApp $pMain

    # =========================================================================
    # PART 2: 2.6 CASE (c) — Simulated wrong port (53535) -> PORT_53_HIJACKED
    # =========================================================================
    Write-Host "`n============================================================"
    Write-Host "PART 2: 2.6 CASE (c) — WRONG PORT BIND (53535) -> PORT_53_HIJACKED"
    Write-Host "============================================================"
    $runHij = Start-AppAndConnect
    $pHij = $runHij.Process
    $sHij = $runHij.Session
    Write-Host "HIJACK_TEST_APP_PID=$($pHij.Id) | EXE=$($sHij.exe_path) | UTC=$((Get-Date).ToUniversalTime().ToString('o'))"
    $enHij = (Invoke-AppIpc $sHij 'antiads_enable' @{
        options = @{
            enableLayerA = $false
            enableLayerB = $true
            applySystemDns = $false
            allowUac = $false
            bindPortOverride = 53535
        }
    }).value
    $stHij = $enHij.status
    $stHij | ConvertTo-Json -Depth 8 | Set-Content -Encoding UTF8 (Join-Path $OutDir 'port53_case_c_hijacked.json')
    (@{
        pid = $stHij.pid
        master = $stHij.master
        layer_b = $stHij.layer_b
        layer_b_bind_v4 = $stHij.layer_b_bind_v4
        reason_code = $stHij.reason_code
        warnings = $stHij.warnings
        port_53_probe = $stHij.port_53_probe
        detail = $stHij.detail
    } | ConvertTo-Json -Depth 6) | Write-Host
    if ($stHij.reason_code -ne 'PORT_53_HIJACKED' -or $stHij.layer_b -ne 'DEGRADED') {
        throw "FAIL 2.6(c): Expected PORT_53_HIJACKED + DEGRADED, got layer_b=$($stHij.layer_b) reason=$($stHij.reason_code)"
    }
    Stop-TrackedApp $pHij

    # =========================================================================
    # PART 3: 2.5 (B5) — RELEASE RAM 4 STAGES x 3 REPS (INDEPENDENT LAUNCHES!)
    # =========================================================================
    if (-not $SkipRamBench) {
        Write-Host "`n============================================================"
        Write-Host "PART 3: 2.5 (B5) — RELEASE RAM 4 STAGES x 3 REPS (12 LAUNCHES)"
        Write-Host "============================================================"
        $stageData = @{
            a_before_a = New-Object System.Collections.Generic.List[object]
            b_after_a  = New-Object System.Collections.Generic.List[object]
            c_after_b  = New-Object System.Collections.Generic.List[object]
            d_idle_60s = New-Object System.Collections.Generic.List[object]
        }

        for ($rep = 1; $rep -le 3; $rep++) {
            Write-Host "--- REP $rep / 3 ---"

            # (a) Before Layer A (app + Tauri + IPC ready)
            $rA = Start-AppAndConnect
            Start-Sleep -Seconds 1
            $mA = Sample-ProcessMemMb $rA.Process.Id
            $stageData.a_before_a.Add($mA) | Out-Null
            Write-Host ("  [rep {0}] (a) before_A  PID={1} | WS={2} MB | Peak={3} MB | Priv={4} MB" -f $rep, $rA.Process.Id, $mA.ws_mb, $mA.peak_mb, $mA.priv_mb)
            Stop-TrackedApp $rA.Process

            # (b) After Layer A (A=true, B=false)
            $rB = Start-AppAndConnect
            $null = Invoke-AppIpc $rB.Session 'antiads_enable' @{
                options = @{ enableLayerA = $true; enableLayerB = $false; applySystemDns = $false; allowUac = $false }
            }
            Start-Sleep -Milliseconds 500
            $mB = Sample-ProcessMemMb $rB.Process.Id
            $stageData.b_after_a.Add($mB) | Out-Null
            Write-Host ("  [rep {0}] (b) after_A   PID={1} | WS={2} MB | Peak={3} MB | Priv={4} MB" -f $rep, $rB.Process.Id, $mB.ws_mb, $mB.peak_mb, $mB.priv_mb)
            Stop-TrackedApp $rB.Process

            # (c) After Layer B ready (A=true, B=true)
            $rC = Start-AppAndConnect
            $enC = (Invoke-AppIpc $rC.Session 'antiads_enable' @{
                options = @{ enableLayerA = $true; enableLayerB = $true; applySystemDns = $false; allowUac = $false }
            }).value
            Start-Sleep -Milliseconds 500
            $mC = Sample-ProcessMemMb $rC.Process.Id
            $stageData.c_after_b.Add($mC) | Out-Null
            Write-Host ("  [rep {0}] (c) after_B   PID={1} | WS={2} MB | Peak={3} MB | Priv={4} MB | entries={5}" -f `
                $rep, $rC.Process.Id, $mC.ws_mb, $mC.peak_mb, $mC.priv_mb, $enC.inventory.layer_b_hickory_entries)
            Stop-TrackedApp $rC.Process

            # (d) Idle 60s after 1st DNS query
            $rD = Start-AppAndConnect
            $null = Invoke-AppIpc $rD.Session 'antiads_enable' @{
                options = @{ enableLayerA = $true; enableLayerB = $true; applySystemDns = $false; allowUac = $false }
            }
            $null = Resolve-DnsName -Name 'ad.doubleclick.net' -Type A -Server 127.0.0.1 -DnsOnly
            Start-Sleep -Seconds $IdleSeconds
            $mD = Sample-ProcessMemMb $rD.Process.Id
            $stageData.d_idle_60s.Add($mD) | Out-Null
            Write-Host ("  [rep {0}] (d) idle_{1}s PID={2} | WS={3} MB | Peak={4} MB | Priv={5} MB" -f $rep, $IdleSeconds, $rD.Process.Id, $mD.ws_mb, $mD.peak_mb, $mD.priv_mb)
            Stop-TrackedApp $rD.Process
        }

        $medA_ws = Get-Median ($stageData.a_before_a | ForEach-Object { $_.ws_mb })
        $medA_pk = Get-Median ($stageData.a_before_a | ForEach-Object { $_.peak_mb })
        $medA_pr = Get-Median ($stageData.a_before_a | ForEach-Object { $_.priv_mb })

        $medB_ws = Get-Median ($stageData.b_after_a  | ForEach-Object { $_.ws_mb })
        $medB_pk = Get-Median ($stageData.b_after_a  | ForEach-Object { $_.peak_mb })
        $medB_pr = Get-Median ($stageData.b_after_a  | ForEach-Object { $_.priv_mb })

        $medC_ws = Get-Median ($stageData.c_after_b  | ForEach-Object { $_.ws_mb })
        $medC_pk = Get-Median ($stageData.c_after_b  | ForEach-Object { $_.peak_mb })
        $medC_pr = Get-Median ($stageData.c_after_b  | ForEach-Object { $_.priv_mb })

        $medD_ws = Get-Median ($stageData.d_idle_60s | ForEach-Object { $_.ws_mb })
        $medD_pk = Get-Median ($stageData.d_idle_60s | ForEach-Object { $_.peak_mb })
        $medD_pr = Get-Median ($stageData.d_idle_60s | ForEach-Object { $_.priv_mb })

        $dA_ws = [math]::Round($medB_ws - $medA_ws, 2)
        $dA_pk = [math]::Round($medB_pk - $medA_pk, 2)
        $dA_pr = [math]::Round($medB_pr - $medA_pr, 2)

        $dB_ws = [math]::Round($medC_ws - $medB_ws, 2)
        $dB_pk = [math]::Round($medC_pk - $medB_pk, 2)
        $dB_pr = [math]::Round($medC_pr - $medB_pr, 2)

        $dD_ws = [math]::Round($medD_ws - $medC_ws, 2)
        $dD_pk = [math]::Round($medD_pk - $medC_pk, 2)
        $dD_pr = [math]::Round($medD_pr - $medC_pr, 2)

        $d82Verdict = if ($dB_ws -le 16.0) { 'PASS_UNDER_16MB' } elseif ($dB_ws -le 20.0) { 'PASS_16_TO_20MB_EXPLAIN' } else { 'TRIGGER_D8_2_SWITCH_TO_OPTION_2' }

        $ramSummary = @{
            exe_path = $AppExe
            idle_seconds = $IdleSeconds
            raw_reps = $stageData
            medians = @{
                a_before_a = @{ ws_mb = $medA_ws; peak_mb = $medA_pk; priv_mb = $medA_pr }
                b_after_a  = @{ ws_mb = $medB_ws; peak_mb = $medB_pk; priv_mb = $medB_pr }
                c_after_b  = @{ ws_mb = $medC_ws; peak_mb = $medC_pk; priv_mb = $medC_pr }
                d_idle_60s = @{ ws_mb = $medD_ws; peak_mb = $medD_pk; priv_mb = $medD_pr }
            }
            deltas = @{
                layer_a_mb = @{ d_ws = $dA_ws; d_peak = $dA_pk; d_priv = $dA_pr }
                layer_b_mb = @{ d_ws = $dB_ws; d_peak = $dB_pk; d_priv = $dB_pr }
                idle_60s_mb = @{ d_ws = $dD_ws; d_peak = $dD_pk; d_priv = $dD_pr }
            }
            d8_2_verdict = $d82Verdict
        }
        $ramSummary | ConvertTo-Json -Depth 8 | Set-Content -Encoding UTF8 (Join-Path $OutDir 'b5_release_ram_4x3.json')

        Write-Host "`n=== B5 RELEASE RAM MEDIANS (4 STAGES x 3 REPS) ==="
        Write-Host ("  (a) before_A  : WS={0,6:N2} MB | Peak={1,6:N2} MB | Priv={2,6:N2} MB" -f $medA_ws, $medA_pk, $medA_pr)
        Write-Host ("  (b) after_A   : WS={0,6:N2} MB | Peak={1,6:N2} MB | Priv={2,6:N2} MB  (dA: WS={3:+0.00;-0.00} Peak={4:+0.00;-0.00} Priv={5:+0.00;-0.00})" -f $medB_ws, $medB_pk, $medB_pr, $dA_ws, $dA_pk, $dA_pr)
        Write-Host ("  (c) after_B   : WS={0,6:N2} MB | Peak={1,6:N2} MB | Priv={2,6:N2} MB  (dB: WS={3:+0.00;-0.00} Peak={4:+0.00;-0.00} Priv={5:+0.00;-0.00})" -f $medC_ws, $medC_pk, $medC_pr, $dB_ws, $dB_pk, $dB_pr)
        Write-Host ("  (d) idle_{0}s : WS={1,6:N2} MB | Peak={2,6:N2} MB | Priv={3,6:N2} MB  (dIdle: WS={4:+0.00;-0.00} Peak={5:+0.00;-0.00} Priv={6:+0.00;-0.00})" -f $IdleSeconds, $medD_ws, $medD_pk, $medD_pr, $dD_ws, $dD_pk, $dD_pr)
        Write-Host "D8_2_VERDICT=$d82Verdict (Layer B dWS=$dB_ws MB)"
    }

    Write-Host "`nVERIFY_P07_ALL_DONE"
} finally {
    foreach ($pidToKill in $trackedPids) {
        Stop-Process -Id $pidToKill -Force -ErrorAction SilentlyContinue
    }
    Remove-Item -Force -ErrorAction SilentlyContinue $ipcPath
}

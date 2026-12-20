<#
.SYNOPSIS
  DriveShift Anti-Ads P0.6 — Comprehensive Non-Admin Live Verification Suite (B1–B6).
  Strict compliance with L1–L15:
  - L11: Every app check runs against REAL D:\DriverShift\target\debug\driveshift-app.exe (PID + path + UTC).
  - L12: Kills ONLY recorded PIDs (never global taskkill /IM).
  - B1 (Lỗ 1): Canonical %LOCALAPPDATA% lists + rename %TEMP%\driveshift-b1-bench -> _renamed + LISTS_MISSING check.
  - B2 (Lỗ 2): Synthetic ad.foo.com -> foo.com / bar.foo.com = 0.0.0.0, example.com = real IP, entry_count = 2x unique.
  - B3 (Lỗ 3): Exact 5-bucket 150,954 accounting + first 20 malformed lines with reasons.
  - B4 (Lỗ 4): --antiads-dns-apply --dry-run + non-admin write on Ethernet 2 returning real Windows elevation error.
  - B5 (Lỗ 5): 3-part footprint breakdown (App+IPC / Layer A / Layer B) + >15 MB proposals.
  - B6 (Lỗ 6): Service behind PID 3368 + live PORT_53_SHARED warning & degradation.
#>
param(
    [string]$AppExe = 'D:\DriverShift\target\debug\driveshift-app.exe',
    [string]$OutDir = 'D:\DriverShift\dist\phase-p06'
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if (-not (Test-Path $AppExe)) {
    throw "Missing standalone binary: $AppExe. Run: cargo build -p driveshift-app --features custom-protocol"
}

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$antiadsDir = Join-Path $env:APPDATA 'DriveShift\antiads'
$ipcPath = Join-Path $antiadsDir 'ipc_session.json'
$canonicalListsDir = Join-Path $env:LOCALAPPDATA 'DriveShift\antiads\lists'
$benchTempDir = Join-Path $env:TEMP 'driveshift-b1-bench'
$benchRenamedDir = Join-Path $env:TEMP 'driveshift-b1-bench_renamed'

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

    $deadline = (Get-Date).AddSeconds(25)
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

$listsBakDir = "${canonicalListsDir}_p06_missing_test_bak"

try {
    # =========================================================================
    # B1 (Lỗ 1) + B3 (Lỗ 3) + B5 (Lỗ 5) + B6 (Lỗ 6) — Live app BEFORE/AFTER rename
    # =========================================================================
    Write-Host "============================================================"
    Write-Host "SECTION B1: CANONICAL LISTS (NO %TEMP%) + BENCH DIR RENAME"
    Write-Host "============================================================"

    # Ensure driveshift-b1-bench exists before rename if it was previously renamed
    if (-not (Test-Path $benchTempDir) -and (Test-Path $benchRenamedDir)) {
        Rename-Item -Path $benchRenamedDir -NewName 'driveshift-b1-bench'
    }
    Write-Host "BENCH_TEMP_EXISTS_BEFORE=$(Test-Path $benchTempDir) ($benchTempDir)"

    $run1 = Start-AppAndConnect
    $p1 = $run1.Process
    $s1 = $run1.Session
    Write-Host "RUN1_APP_PID=$($p1.Id) | EXE=$($s1.exe_path) | UTC=$((Get-Date).ToUniversalTime().ToString('o'))"

    $en1 = Invoke-AppIpc $s1 'antiads_enable' @{
        options = @{ enableLayerA = $true; enableLayerB = $true; applySystemDns = $false; allowUac = $false }
    }
    $inv1 = (Invoke-AppIpc $s1 'antiads_inventory').value
    $inv1 | ConvertTo-Json -Depth 8 | Set-Content -Encoding UTF8 (Join-Path $OutDir 'b1_inventory_before_rename.json')
    Write-Host "--- B1 INVENTORY BEFORE RENAME ---"
    Write-Host ("pid={0} exe={1} ts={2}" -f $inv1.pid, $inv1.exe_path, $inv1.timestamp)
    Write-Host ("layer_a_source_kind={0} | path={1}" -f $inv1.layer_a_source_kind, $inv1.layer_a_list_path)
    Write-Host ("layer_b_source_kind={0} | path={1}" -f $inv1.layer_b_source_kind, $inv1.layer_b_list_path)
    Write-Host ("layer_a_valid={0} | layer_b_unique={1} | layer_b_entries={2} | silent_drops={3}" -f `
        $inv1.layer_a_file_valid_rules, $inv1.layer_b_unique_domains, $inv1.layer_b_hickory_entries, $inv1.layer_b_silent_drops)
    Write-Host ("rules_loaded_total={0} | rules_planned_total={1} | rules_match_inventory={2}" -f `
        $inv1.rules_loaded_total, $inv1.rules_planned_total, $inv1.rules_match_inventory)

    if ($inv1.layer_a_list_path -match '\\Temp\\' -or $inv1.layer_b_list_path -match '\\Temp\\') {
        throw "FAIL B1: Inventory path still points to %TEMP%!"
    }
    Stop-TrackedApp $p1

    # Rename %TEMP%\driveshift-b1-bench -> %TEMP%\driveshift-b1-bench_renamed
    if (Test-Path $benchTempDir) {
        if (Test-Path $benchRenamedDir) {
            Remove-Item -Recurse -Force $benchRenamedDir
        }
        Rename-Item -Path $benchTempDir -NewName 'driveshift-b1-bench_renamed'
    }
    Write-Host "BENCH_TEMP_EXISTS_AFTER=$(Test-Path $benchTempDir) | RENAMED_EXISTS=$(Test-Path $benchRenamedDir)"

    $run2 = Start-AppAndConnect
    $p2 = $run2.Process
    $s2 = $run2.Session
    Write-Host "RUN2_APP_PID=$($p2.Id) | EXE=$($s2.exe_path) | UTC=$((Get-Date).ToUniversalTime().ToString('o'))"

    $en2 = (Invoke-AppIpc $s2 'antiads_enable' @{
        options = @{ enableLayerA = $true; enableLayerB = $true; applySystemDns = $false; allowUac = $false }
    }).value
    $inv2 = (Invoke-AppIpc $s2 'antiads_inventory').value
    $diag2 = (Invoke-AppIpc $s2 'antiads_diag').value
    $inv2 | ConvertTo-Json -Depth 8 | Set-Content -Encoding UTF8 (Join-Path $OutDir 'b1_inventory_after_rename.json')
    $diag2 | ConvertTo-Json -Depth 10 | Set-Content -Encoding UTF8 (Join-Path $OutDir 'b5_b6_diag_after_rename.json')

    Write-Host "--- B1 INVENTORY AFTER RENAME (driveshift-b1-bench -> driveshift-b1-bench_renamed) ---"
    Write-Host ("pid={0} exe={1} ts={2}" -f $inv2.pid, $inv2.exe_path, $inv2.timestamp)
    Write-Host ("layer_a_source_kind={0} | path={1}" -f $inv2.layer_a_source_kind, $inv2.layer_a_list_path)
    Write-Host ("layer_b_source_kind={0} | path={1}" -f $inv2.layer_b_source_kind, $inv2.layer_b_list_path)
    Write-Host ("layer_a_valid={0} | layer_b_unique={1} | layer_b_entries={2} | silent_drops={3}" -f `
        $inv2.layer_a_file_valid_rules, $inv2.layer_b_unique_domains, $inv2.layer_b_hickory_entries, $inv2.layer_b_silent_drops)
    Write-Host ("rules_loaded_total={0} | rules_planned_total={1} | rules_match_inventory={2}" -f `
        $inv2.rules_loaded_total, $inv2.rules_planned_total, $inv2.rules_match_inventory)

    if ($inv2.rules_loaded_total -ne $inv1.rules_loaded_total -or $inv2.rules_loaded_total -le 0) {
        throw "FAIL B1 (2.2): rules_loaded_total changed after rename ($($inv1.rules_loaded_total) -> $($inv2.rules_loaded_total))!"
    }
    if ($inv2.layer_b_hickory_entries -ne ($inv2.layer_b_unique_domains * 2)) {
        throw "FAIL B2 (3.3): entry_count ($($inv2.layer_b_hickory_entries)) != 2 * unique ($($inv2.layer_b_unique_domains))!"
    }

    # Verify real-list DNS apex queries (NO 23-domain default patch!)
    Write-Host "--- REAL LIST LIVE DNS CHECK (NO 23-DOMAIN PATCH) ---"
    $qDc = Resolve-DnsName -Name 'doubleclick.net' -Type A -Server 127.0.0.1 -DnsOnly
    $qGv = Resolve-DnsName -Name 'googlevideo.com' -Type A -Server 127.0.0.1 -DnsOnly
    Write-Host ("doubleclick.net A -> " + (($qDc | ForEach-Object { $_.IPAddress }) -join ','))
    Write-Host ("googlevideo.com A -> " + (($qGv | Where-Object { $_.IPAddress } | ForEach-Object { $_.IPAddress }) -join ','))
    # Raw UDP wire DNS query for Type 65 (HTTPS) because PowerShell 5.1 Resolve-DnsName rejects -Type HTTPS (RULED OUT #17)
    $udp = New-Object System.Net.Sockets.UdpClient
    $udp.Client.ReceiveTimeout = 3000
    try {
        $pkt = New-Object System.Collections.Generic.List[byte]
        [byte[]](0xAB,0xCD, 0x01,0x00, 0x00,0x01, 0x00,0x00, 0x00,0x00, 0x00,0x00) | ForEach-Object { $pkt.Add($_) }
        foreach ($lbl in 'doubleclick.net'.Split('.')) {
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
        Write-Host ("doubleclick.net HTTPS(Type 65) wire -> RCODE={0} ANCOUNT={1} (0+0 = NODATA)" -f $rcode, $ancount)
    } finally {
        $udp.Close()
    }

    # =========================================================================
    # B3 (Lỗ 3) — Exact 5-bucket 150,954 accounting + first 20 malformed lines
    # =========================================================================
    Write-Host "`n============================================================"
    Write-Host "SECTION B3: EXACT 150,954-LINE ACCOUNTING & 20 MALFORMED SAMPLES"
    Write-Host "============================================================"
    $audit = $inv2.layer_a_stats.audit
    $sum5 = [int]$audit.blank_lines + [int]$audit.comment_and_header_lines + [int]$audit.duplicate_lines + [int]$audit.valid_unique_rules + [int]$audit.malformed_unique_lines
    Write-Host ("total_lines              = {0}" -f $audit.total_lines)
    Write-Host ("1. blank_lines           = {0}" -f $audit.blank_lines)
    Write-Host ("2. comment_and_header    = {0}" -f $audit.comment_and_header_lines)
    Write-Host ("3. duplicate_lines       = {0}" -f $audit.duplicate_lines)
    Write-Host ("4. valid_unique_rules    = {0} (network={1}, cosmetic={2})" -f $audit.valid_unique_rules, $audit.valid_network_rules, $audit.valid_cosmetic_rules)
    Write-Host ("5. malformed_unique      = {0}" -f $audit.malformed_unique_lines)
    Write-Host ("SUM(1..5)                = {0} | accounting_exact={1}" -f $sum5, $audit.accounting_exact)
    Write-Host "--- malformed_by_reason ---"
    $audit.malformed_by_reason | ConvertTo-Json -Depth 4
    Write-Host "--- first 20 malformed lines ---"
    $idx = 0
    foreach ($m in $audit.malformed_samples) {
        $idx++
        Write-Host ("[{0:D2}] L{1}: {2}  |  reason: {3}" -f $idx, $m.line_no, $m.raw_line, $m.reason)
    }
    if ($sum5 -ne 150954 -or -not $audit.accounting_exact) {
        throw "FAIL B3: 5-bucket sum ($sum5) != 150954!"
    }

    # =========================================================================
    # B5 (Lỗ 5) — 3-Part Footprint Breakdown inside live driveshift-app.exe
    # =========================================================================
    Write-Host "`n============================================================"
    Write-Host "SECTION B5: FOOTPRINT 3-PART BREAKDOWN (LIVE driveshift-app.exe)"
    Write-Host "============================================================"
    $fp = $diag2.footprint_breakdown
    $fp | ConvertTo-Json -Depth 6 | Write-Host

    # =========================================================================
    # B6 (Lỗ 6) — PID 3368 Service & PORT_53_SHARED Warning/Degrade
    # =========================================================================
    Write-Host "`n============================================================"
    Write-Host "SECTION B6: PID 3368 SERVICE & PORT_53_SHARED STATUS"
    Write-Host "============================================================"
    Get-CimInstance Win32_Service | Where-Object { $_.ProcessId -eq 3368 } |
        Select-Object Name, DisplayName, State, StartMode, ProcessId, PathName |
        Format-List | Out-String | Write-Host
    Write-Host "--- Live antiads_status warnings & port_53_shared_with ---"
    (@{
        pid = $diag2.status.pid
        exe_path = $diag2.status.exe_path
        master = $diag2.status.master
        layer_a = $diag2.status.layer_a
        layer_b = $diag2.status.layer_b
        dns_owner = $diag2.status.dns_owner
        reason_code = $diag2.status.reason_code
        warnings = $diag2.status.warnings
        port_53_shared_with = $diag2.status.port_53_shared_with
        port_53_all_listeners = $diag2.port_53_all_listeners
        detail = $diag2.status.detail
    } | ConvertTo-Json -Depth 6) | Write-Host

    Stop-TrackedApp $p2

    # =========================================================================
    # B1 (2.3) — Missing lists -> master MUST NOT be ON -> DEGRADED + LISTS_MISSING
    # =========================================================================
    Write-Host "`n============================================================"
    Write-Host "SECTION B1.2.3: LISTS_MISSING -> DEGRADED (PRODUCTION PATH, NO --bench-list-path)"
    Write-Host "============================================================"
    if (Test-Path $listsBakDir) { Remove-Item -Recurse -Force $listsBakDir }
    Rename-Item -Path $canonicalListsDir -NewName (Split-Path -Leaf $listsBakDir)
    try {
        $runMiss = Start-AppAndConnect
        $pMiss = $runMiss.Process
        $sMiss = $runMiss.Session
        Write-Host "MISSING_APP_PID=$($pMiss.Id) | EXE=$($sMiss.exe_path) | UTC=$((Get-Date).ToUniversalTime().ToString('o'))"
        $enMiss = (Invoke-AppIpc $sMiss 'antiads_enable' @{
            options = @{ enableLayerA = $true; enableLayerB = $true; applySystemDns = $false; allowUac = $false }
        }).value
        $enMiss.status | ConvertTo-Json -Depth 6 | Set-Content -Encoding UTF8 (Join-Path $OutDir 'b1_lists_missing_status.json')
        Write-Host ("master={0} | layer_a={1} | layer_b={2} | reason_code={3} | lists_missing={4} | rules_loaded_total={5}" -f `
            $enMiss.status.master, $enMiss.status.layer_a, $enMiss.status.layer_b, $enMiss.status.reason_code, `
            $enMiss.inventory.lists_missing, $enMiss.inventory.rules_loaded_total)
        Write-Host ("detail={0}" -f $enMiss.status.detail)
        if ($enMiss.status.master -ne 'DEGRADED' -or $enMiss.status.reason_code -ne 'LISTS_MISSING') {
            throw "FAIL B1 (2.3): Expected DEGRADED + LISTS_MISSING, got master=$($enMiss.status.master) reason=$($enMiss.status.reason_code)"
        }
        Stop-TrackedApp $pMiss
    } finally {
        if ((Test-Path $listsBakDir) -and -not (Test-Path $canonicalListsDir)) {
            Rename-Item -Path $listsBakDir -NewName (Split-Path -Leaf $canonicalListsDir)
        }
    }

    # =========================================================================
    # B2 (Lỗ 2 — Test 3.2 LIVE in driveshift-app.exe with synthetic ad.foo.com list)
    # =========================================================================
    Write-Host "`n============================================================"
    Write-Host "SECTION B2: SYNTHETIC APEX TEST 3.2 (LIVE driveshift-app.exe, NO 23-DOMAIN PATCH)"
    Write-Host "============================================================"
    $synthDir = Join-Path $env:TEMP 'ds_p06_synth_apex'
    if (Test-Path $synthDir) { Remove-Item -Recurse -Force $synthDir }
    New-Item -ItemType Directory -Force -Path $synthDir | Out-Null
    # Exact output of convert_adblock_to_domain_blocklist("||ad.foo.com^") verified by antiads_p06_listgen_02:
    Set-Content -Encoding UTF8 -Path (Join-Path $synthDir 'merged_real_lists.txt') -Value "||ad.foo.com^`n"
    Set-Content -Encoding UTF8 -Path (Join-Path $synthDir 'antiads-domain-blocklist.txt') -Value "foo.com`n*.foo.com`n"

    $runSynth = Start-AppAndConnect -ExtraArgs @('--bench-list-path', $synthDir)
    $pSynth = $runSynth.Process
    $sSynth = $runSynth.Session
    Write-Host "SYNTH_APP_PID=$($pSynth.Id) | EXE=$($sSynth.exe_path) | UTC=$((Get-Date).ToUniversalTime().ToString('o'))"
    $enSynth = (Invoke-AppIpc $sSynth 'antiads_enable' @{
        options = @{ enableLayerA = $true; enableLayerB = $true; applySystemDns = $false; allowUac = $false }
    }).value
    $invSynth = $enSynth.inventory
    $invSynth | ConvertTo-Json -Depth 6 | Set-Content -Encoding UTF8 (Join-Path $OutDir 'b2_synthetic_inventory.json')
    Write-Host ("layer_b_source_kind={0} | path={1}" -f $invSynth.layer_b_source_kind, $invSynth.layer_b_list_path)
    Write-Host ("layer_b_unique_domains={0} | layer_b_hickory_entries={1} (2x={2}) | silent_drops={3}" -f `
        $invSynth.layer_b_unique_domains, $invSynth.layer_b_hickory_entries, ($invSynth.layer_b_unique_domains * 2), $invSynth.layer_b_silent_drops)

    $rFoo = Resolve-DnsName -Name 'foo.com' -Type A -Server 127.0.0.1 -DnsOnly
    $rBar = Resolve-DnsName -Name 'bar.foo.com' -Type A -Server 127.0.0.1 -DnsOnly
    $rEx  = Resolve-DnsName -Name 'example.com' -Type A -Server 127.0.0.1 -DnsOnly
    $rDcControl = Resolve-DnsName -Name 'doubleclick.net' -Type A -Server 127.0.0.1 -DnsOnly

    Write-Host "--- Resolve-DnsName foo.com -Server 127.0.0.1 ---"
    ($rFoo | Format-Table Name, Type, TTL, Section, IPAddress -AutoSize | Out-String).Trim() | Write-Host
    Write-Host "--- Resolve-DnsName bar.foo.com -Server 127.0.0.1 ---"
    ($rBar | Format-Table Name, Type, TTL, Section, IPAddress -AutoSize | Out-String).Trim() | Write-Host
    Write-Host "--- Resolve-DnsName example.com -Server 127.0.0.1 ---"
    ($rEx | Format-Table Name, Type, TTL, Section, IPAddress -AutoSize | Out-String).Trim() | Write-Host
    Write-Host "--- Control (proves 23-domain patch NOT injected): doubleclick.net -Server 127.0.0.1 ---"
    ($rDcControl | Format-Table Name, Type, TTL, Section, IPAddress -AutoSize | Out-String).Trim() | Write-Host

    $fooIp = ($rFoo | Where-Object { $_.IPAddress } | Select-Object -First 1).IPAddress
    $barIp = ($rBar | Where-Object { $_.IPAddress } | Select-Object -First 1).IPAddress
    $exIps = @($rEx | Where-Object { $_.IPAddress } | ForEach-Object { $_.IPAddress })
    $dcIps = @($rDcControl | Where-Object { $_.IPAddress } | ForEach-Object { $_.IPAddress })
    if ($invSynth.layer_b_unique_domains -ne 1 -or $invSynth.layer_b_hickory_entries -ne 2) {
        throw "FAIL B2: Expected unique=1 entries=2, got unique=$($invSynth.layer_b_unique_domains) entries=$($invSynth.layer_b_hickory_entries)"
    }
    if ($fooIp -ne '0.0.0.0' -or $barIp -ne '0.0.0.0') {
        throw "FAIL B2 (3.2): Expected 0.0.0.0 for foo.com ($fooIp) and bar.foo.com ($barIp)"
    }
    if ($exIps.Count -eq 0 -or ($exIps -contains '0.0.0.0')) {
        throw "FAIL B2 (3.2): Expected real IP for example.com, got: $($exIps -join ',')"
    }
    if ($dcIps.Count -eq 0 -or ($dcIps -contains '0.0.0.0')) {
        throw "FAIL B2 (3.1): Control doubleclick.net was unexpectedly blocked — 23-domain patch still active!"
    }
    Stop-TrackedApp $pSynth
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $synthDir

    # =========================================================================
    # B4 (Lỗ 4) — --dry-run netsh + Non-admin write on Ethernet 2 (real error)
    # =========================================================================
    Write-Host "`n============================================================"
    Write-Host "SECTION B4: --antiads-dns-apply --dry-run & NON-ADMIN ETHERNET 2 TEST"
    Write-Host "============================================================"
    $dryOutPath = Join-Path $OutDir 'b4_dry_run_default.json'
    $dryOut = & $AppExe --antiads-dns-apply --dry-run --result $dryOutPath
    $dryExit = $LASTEXITCODE
    Write-Host "DRY_RUN_EXIT=$dryExit"
    ($dryOut -join "`n") | Write-Host
    if ($dryExit -ne 0) { throw "FAIL B4 (5.1): --dry-run exited $dryExit" }

    Write-Host "`n--- B4 (5.2): Non-admin write test on VirtualBox Ethernet 2 ---"
    $eth2PayloadPath = Join-Path $env:TEMP 'ds_p06_eth2_payload.json'
    $eth2WalPath = Join-Path $env:TEMP 'ds_p06_eth2_wal.json'
    $eth2ResPath = Join-Path $OutDir 'b4_eth2_nonadmin_result.json'
    Remove-Item -Force -ErrorAction SilentlyContinue $eth2PayloadPath, $eth2WalPath, $eth2ResPath

    $eth2Payload = @{
        schema_version = 1
        action = 'apply'
        wal_path = $eth2WalPath
        result_path = $eth2ResPath
        adapters = @(
            @{
                adapter_name = 'Ethernet 2'
                ipv4_is_dhcp = $true
                ipv4_servers = @()
                ipv6_is_dhcp = $true
                ipv6_servers = @()
                captured_at = (Get-Date).ToUniversalTime().ToString('o')
            }
        )
        skipped_adapters = @()
        requested_pid = $PID
        force = $false
        created_at = (Get-Date).ToUniversalTime().ToString('o')
    }
    $eth2Payload | ConvertTo-Json -Depth 6 | Set-Content -Encoding UTF8 -Path $eth2PayloadPath

    & $AppExe --antiads-dns-apply --payload $eth2PayloadPath --result $eth2ResPath
    $eth2Exit = $LASTEXITCODE
    Write-Host "ETH2_NONADMIN_EXIT=$eth2Exit"
    $eth2ResText = Get-Content -Raw -Path $eth2ResPath
    Write-Host $eth2ResText
    $eth2Res = $eth2ResText | ConvertFrom-Json
    if ($eth2Exit -eq 0 -or $eth2Res.ok -eq $true -or $eth2Res.win32_error -ne 5 -or -not $eth2Res.adapters[0].needs_admin) {
        throw "FAIL B4 (5.2): Non-admin Ethernet 2 write did NOT return real permission denied error!"
    }
    Write-Host "ETH2_WAL_CLEANED=$(-not (Test-Path $eth2WalPath))"
    Remove-Item -Force -ErrorAction SilentlyContinue $eth2PayloadPath, $eth2WalPath

    Write-Host "`nALL_P06_LIVE_CHECKS_PASSED"
} finally {
    foreach ($pidToKill in $trackedPids) {
        Stop-Process -Id $pidToKill -Force -ErrorAction SilentlyContinue
    }
    if ((Test-Path $listsBakDir) -and -not (Test-Path $canonicalListsDir)) {
        Rename-Item -Path $listsBakDir -NewName (Split-Path -Leaf $canonicalListsDir)
    }
    Remove-Item -Force -ErrorAction SilentlyContinue $ipcPath
}

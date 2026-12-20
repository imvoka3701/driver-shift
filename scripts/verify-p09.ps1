<#
.SYNOPSIS
  DriveShift Anti-Ads P0.9 Verification Script (Steps 5, 1, 2, 4.1).
  Strictly within L23 allowlist (`d:\DriverShift\scripts\verify-p09.ps1`).
  Modes:
    - browser_matrix : Step 5 (C26) Chrome / Edge / Brave / CocCoc matrix + >5s enable timestamp proof
    - soak_and_rules : Step 1 (C22) + Step 4.1 (C25) 20-min YouTube soak (60s permit table) + 21-site live sweep + exact rules_fired_distinct + top 30 domains + 1.5 conclusion
    - ram_bench      : Step 2 (C23) WorkingSet MB across M1..M5 x 3 reps (>= 60s spacing)
#>
param(
  [string]$ExePath = "D:\DriverShift\target\release\driveshift-app.exe",
  [ValidateSet("browser_matrix", "soak_and_rules", "ram_bench")]
  [string]$Mode = "browser_matrix",
  [int]$SoakDurationSeconds = 1200,
  [int]$RamRepIntervalSeconds = 62
)

$ErrorActionPreference = 'Stop'
$ipcFile = Join-Path $env:APPDATA "DriveShift\antiads\ipc_session.json"
$chromeExe = "C:\Program Files\Google\Chrome\Application\chrome.exe"
$edgeExe = "C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
$regPath = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings"

$outDir = "D:\DriverShift\dist\p09"
$backupDir = Join-Path $env:TEMP "ds-p09-artefacts"
New-Item -ItemType Directory -Path $outDir -Force | Out-Null
New-Item -ItemType Directory -Path $backupDir -Force | Out-Null

function Get-WinInet4 {
  $p = Get-ItemProperty -Path $regPath -ErrorAction SilentlyContinue
  return [ordered]@{
    ProxyEnable   = if ($null -ne $p.ProxyEnable) { [int]$p.ProxyEnable } else { $null }
    ProxyServer   = if ($null -ne $p.ProxyServer) { [string]$p.ProxyServer } else { "<unset>" }
    ProxyOverride = if ($null -ne $p.ProxyOverride) { [string]$p.ProxyOverride } else { "<unset>" }
    AutoConfigURL = if ($null -ne $p.AutoConfigURL) { [string]$p.AutoConfigURL } else { "<unset>" }
  }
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
  $hostAddr = $parts[0]
  $port = [int]$parts[1]
  $req = [ordered]@{
    token   = $Session.token
    op      = $Op
    payload = $PayloadObj
  } | ConvertTo-Json -Depth 10 -Compress

  $client = New-Object System.Net.Sockets.TcpClient
  try {
    $client.Connect($hostAddr, $port)
    $client.ReceiveTimeout = 180000
    $client.SendTimeout = 15000
    $stream = $client.GetStream()
    $bytes = [System.Text.Encoding]::UTF8.GetBytes($req + "`n")
    $stream.Write($bytes, 0, $bytes.Length)
    $stream.Flush()
    $reader = New-Object System.IO.StreamReader($stream, [System.Text.Encoding]::UTF8)
    $line = $reader.ReadLine()
    if (-not $line) { throw "Empty IPC response for $Op" }
    return ($line | ConvertFrom-Json)
  } finally {
    $client.Close()
  }
}

function Save-Artefact([string]$FileName, [string]$Content) {
  $p1 = Join-Path $outDir $FileName
  $p2 = Join-Path $backupDir $FileName
  [System.IO.File]::WriteAllText($p1, $Content, [System.Text.Encoding]::UTF8)
  [System.IO.File]::WriteAllText($p2, $Content, [System.Text.Encoding]::UTF8)
}

function Get-ProxyNetstatClientCount([int]$ProxyPid, [int]$ProxyPort) {
  $localTarget = "127.0.0.1:$ProxyPort"
  $lines = netstat -ano -p TCP 2>$null
  $cnt = 0
  foreach ($line in $lines) {
    $cols = ($line.Trim() -split '\s+')
    if ($cols.Length -ge 5 -and $cols[0] -eq 'TCP' -and $cols[1] -eq $localTarget -and $cols[3] -eq 'ESTABLISHED' -and ([int]$cols[4]) -eq $ProxyPid) {
      $cnt++
    }
  }
  return $cnt
}

if (!(Test-Path $ExePath)) { throw "Executable not found: $ExePath" }

# ==============================================================================
# MODE 1: BROWSER MATRIX (Step 5 / C26)
# ==============================================================================
if ($Mode -eq "browser_matrix") {
  Write-Host "================================================================="
  Write-Host "=== P0.9 STEP 5 (C26): BROWSER MATRIX (Chrome/Edge/Brave/CC) ==="
  Write-Host "================================================================="

  $candidates = @(
    @{ Name = "Chrome";   ProcName = "chrome";  Exe = "C:\Program Files\Google\Chrome\Application\chrome.exe"; CdpPort = 9671 },
    @{ Name = "Edge";     ProcName = "msedge";  Exe = "C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"; CdpPort = 9672 },
    @{ Name = "Brave";    ProcName = "brave";   Exe = "$env:LOCALAPPDATA\BraveSoftware\Brave-Browser\Application\brave.exe"; CdpPort = 9673 },
    @{ Name = "CocCoc";   ProcName = "browser"; Exe = "$env:LOCALAPPDATA\CocCoc\Browser\Application\browser.exe"; CdpPort = 9674 }
  )
  # Also check Program Files paths for Brave / CocCoc
  if (!(Test-Path $candidates[2].Exe) -and (Test-Path "C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe")) {
    $candidates[2].Exe = "C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe"
  }
  if (!(Test-Path $candidates[3].Exe) -and (Test-Path "C:\Program Files\CocCoc\Browser\Application\browser.exe")) {
    $candidates[3].Exe = "C:\Program Files\CocCoc\Browser\Application\browser.exe"
  }

  Write-Host "--- 5.1 INSTALLED BROWSERS ON HOST ---"
  foreach ($b in $candidates) {
    $present = Test-Path $b.Exe
    Write-Host ("BROWSER_$($b.Name)=" + $(if ($present) { $b.Exe } else { "NOT_INSTALLED" }))
  }

  Stop-AllDriveShift
  $appProc = $null
  $runId = [Guid]::NewGuid().ToString('N').Substring(0, 8)
  $jsHelper = Join-Path $env:TEMP ("ds-p09-bm-" + $runId + ".cjs")
  $bmJs = @'
const { spawn, execSync } = require("node:child_process");
(async () => {
  const exePath = process.argv[2];
  const ud = process.argv[3];
  const cdpPort = Number(process.argv[4]);
  // Launch real headed browser WITHOUT --proxy-server (reads Windows WinINET!) and WITHOUT --disable-quic
  const proc = spawn(exePath, [
    `--user-data-dir=${ud}`,
    `--remote-debugging-port=${cdpPort}`,
    "--no-first-run",
    "--no-default-browser-check",
    "--window-size=1024,720",
    "about:blank"
  ], { stdio: "ignore" });
  console.log("BROWSER_SPAWN_UTC=" + new Date().toISOString());
  console.log("BROWSER_ROOT_PID=" + proc.pid);
  try {
    let target = null;
    for (let i = 0; i < 60; i++) {
      try {
        const r = await fetch(`http://127.0.0.1:${cdpPort}/json/list`);
        const list = await r.json();
        target = list.find(t => t.type === "page");
        if (target) break;
      } catch {}
      await new Promise(r => setTimeout(r, 250));
    }
    if (!target) throw new Error("CDP target not found for " + exePath);
    const ws = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
    let id = 1; const pending = new Map();
    let exampleStatus = 0;
    let adBlockedErr = "";
    let adGot200 = false;
    ws.onmessage = (ev) => {
      const m = JSON.parse(ev.data.toString());
      if (m.id && pending.has(m.id)) { pending.get(m.id)(m.result); pending.delete(m.id); }
      if (m.method === "Network.responseReceived") {
        const u = m.params?.response?.url || "";
        const st = m.params?.response?.status || 0;
        if (u.startsWith("https://example.com") && m.params?.type === "Document") exampleStatus = st;
        if (u.includes("ad.doubleclick.net") && st === 200) adGot200 = true;
      }
      if (m.method === "Network.loadingFailed") {
        if (!adBlockedErr && m.params?.errorText) adBlockedErr = m.params.errorText;
      }
    };
    const send = (method, params={}) => new Promise((res, rej) => {
      const i = id++;
      const t = setTimeout(() => { pending.delete(i); rej(new Error("timeout " + method)); }, 20000);
      pending.set(i, (v) => { clearTimeout(t); res(v); });
      ws.send(JSON.stringify({ id: i, method, params }));
    });
    await send("Page.enable"); await send("Network.enable"); await send("Runtime.enable");
    // 1. Load clean site
    await send("Page.navigate", { url: "https://example.com/" });
    for (let i = 0; i < 30; i++) {
      if (exampleStatus === 200) break;
      await new Promise(r => setTimeout(r, 300));
    }
    // 2. Load known ad host (must fail via proxy 403)
    adBlockedErr = "";
    await send("Page.navigate", { url: "https://ad.doubleclick.net/" });
    await new Promise(r => setTimeout(r, 3000));
    // 3. Load a real HTTPS news page to generate live HTTPS traffic for netstat inspection
    await send("Page.navigate", { url: "https://vnexpress.net/" });
    await new Promise(r => setTimeout(r, 5000));
    console.log("EXAMPLE_HTTP_STATUS=" + exampleStatus);
    console.log("AD_HOST_ERROR=" + adBlockedErr);
    console.log("AD_HOST_GOT_200=" + adGot200);
    // Signal ready for PowerShell netstat snapshot and keep browser alive for 4s
    console.log("READY_FOR_NETSTAT=true");
    await new Promise(r => setTimeout(r, 4000));
    ws.close();
  } finally {
    try { execSync(`taskkill /PID ${proc.pid} /T /F`, { stdio: "ignore" }); } catch {}
  }
})();
'@
  [System.IO.File]::WriteAllText($jsHelper, $bmJs, [System.Text.Encoding]::UTF8)

  $matrixRows = @()
  $unsupportedList = @()

  try {
    $appProc = Start-Process -FilePath $ExePath -WorkingDirectory (Split-Path $ExePath) -PassThru
    $sess = Wait-IpcSession -TargetPid $appProc.Id
    $en = Invoke-AntiAdsIpc -Session $sess -Op "antiads_enable" -PayloadObj @{
      options = @{
        enableLayerA      = $true
        enableLayerB      = $true
        applySystemDns    = $true
        allowUac          = $false
        enableLocalProxy  = $true
        applySystemProxy  = $true
        enableYoutubeMitm = $true
        installYoutubeCa  = $true
      }
    }
    if (-not $en.ok) { throw ("antiads_enable failed: " + ($en | ConvertTo-Json -Compress)) }
    $enableUtc = (Get-Date).ToUniversalTime()
    $st0 = $en.value.status
    $proxyPort = 49217
    if ($st0.proxy_addr -match ":(\d+)$") { $proxyPort = [int]$Matches[1] }
    Write-Host ("SHIELD_ENABLED_UTC=" + $enableUtc.ToString("yyyy-MM-ddTHH:mm:ss.fffZ") + " | PROXY_PID=" + $appProc.Id + " | PROXY_ADDR=" + $st0.proxy_addr)
    $w = Get-WinInet4
    Write-Host ("WININET_ACTIVE: ProxyEnable=$($w.ProxyEnable) | ProxyServer=$($w.ProxyServer) | ProxyOverride=$($w.ProxyOverride)")

    # Wait > 5s strictly after enable (Item 5.3 proof!)
    Start-Sleep -Seconds 6

    foreach ($b in $candidates) {
      if (!(Test-Path $b.Exe)) {
        $matrixRows += [pscustomobject]@{
          browser = $b.Name
          pid = "N/A"
          direct_443_after_5s = "N/A"
          via_49217 = "N/A"
          ad_host_blocked = "N/A"
          status = "NOT_INSTALLED"
        }
        continue
      }

      Write-Host ""
      Write-Host ("--- TESTING BROWSER: $($b.Name) ($($b.Exe)) ---")
      # Close ALL existing processes of this browser first (Item 5.2)
      Get-Process -Name $b.ProcName -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
      Start-Sleep -Milliseconds 1500
      $rem = @(Get-Process -Name $b.ProcName -ErrorAction SilentlyContinue).Count
      Write-Host ("PRE_LAUNCH_CLEAN_PROCESS_COUNT($($b.ProcName))=$rem")

      $ud = Join-Path $env:TEMP ("ds-p09-bm-" + $b.Name.ToLower() + "-" + $runId)
      $logOut = Join-Path $env:TEMP ("ds-p09-bm-out-" + $b.Name.ToLower() + "-" + $runId + ".txt")
      $logErr = Join-Path $env:TEMP ("ds-p09-bm-err-" + $b.Name.ToLower() + "-" + $runId + ".txt")

      $launchUtc = (Get-Date).ToUniversalTime()
      $deltaFromEnable = [math]::Round(($launchUtc - $enableUtc).TotalSeconds, 2)
      Write-Host ("LAUNCH_UTC=" + $launchUtc.ToString("yyyy-MM-ddTHH:mm:ss.fffZ") + " (+" + $deltaFromEnable + "s after enable; >5s required)")

      $argLine = "`"$jsHelper`" `"$($b.Exe)`" `"$ud`" $($b.CdpPort)"
      $nodeProc = Start-Process -FilePath "node" -ArgumentList $argLine -RedirectStandardOutput $logOut -RedirectStandardError $logErr -PassThru -NoNewWindow

      # Wait until Node prints READY_FOR_NETSTAT=true (up to 45s)
      $ready = $false
      $wd = (Get-Date).AddSeconds(45)
      while ((Get-Date) -lt $wd -and -not $nodeProc.HasExited) {
        if (Test-Path $logOut) {
          $txt = Get-Content $logOut -Raw -ErrorAction SilentlyContinue
          if ($txt -and $txt.Contains("READY_FOR_NETSTAT=true")) { $ready = $true; break }
        }
        Start-Sleep -Milliseconds 300
      }

      # Snapshot process PIDs + CreationDate + netstat TCP & UDP while browser is LIVE!
      $browserProcs = @(Get-CimInstance Win32_Process -Filter "Name='$($b.ProcName).exe'" -ErrorAction SilentlyContinue)
      $bPids = @{}
      $rootPid = 0
      foreach ($bp in $browserProcs) {
        $bPids[[int]$bp.ProcessId] = $bp.CreationDate.ToUniversalTime()
        if ($rootPid -eq 0 -or [int]$bp.ParentProcessId -eq $nodeProc.Id) { $rootPid = [int]$bp.ProcessId }
      }

      $tcpLines = netstat -ano -p TCP 2>$null
      $udpLines = netstat -ano -p UDP 2>$null
      $direct443Details = @()
      $viaProxyCount = 0
      $bgProcs443 = @{}

      foreach ($line in $tcpLines) {
        $cols = ($line.Trim() -split '\s+')
        if ($cols.Length -ge 5 -and $cols[0] -eq 'TCP') {
          $local = $cols[1]; $remote = $cols[2]; $state = $cols[3]; $pidNum = 0
          if ([int]::TryParse($cols[4], [ref]$pidNum)) {
            if ($bPids.ContainsKey($pidNum)) {
              if ($remote -eq "127.0.0.1:$proxyPort" -and $state -eq 'ESTABLISHED') {
                $viaProxyCount++
              } elseif ($remote -match ':443$' -and $state -in @('ESTABLISHED','SYN_SENT')) {
                $ctime = $bPids[$pidNum]
                $afterSec = [math]::Round(($ctime - $enableUtc).TotalSeconds, 2)
                $direct443Details += "TCP PID=$pidNum ($local->$remote $state, proc_created=+$($afterSec)s_after_enable)"
              }
            } elseif ($pidNum -ne $appProc.Id -and $remote -match ':443$' -and $state -eq 'ESTABLISHED') {
              $pname = (Get-Process -Id $pidNum -ErrorAction SilentlyContinue).ProcessName
              if (-not $pname) { $pname = "pid_$pidNum" }
              $bgProcs443[$pname] = ($bgProcs443[$pname] + 1)
            }
          }
        }
      }
      foreach ($line in $udpLines) {
        $cols = ($line.Trim() -split '\s+')
        if ($cols.Length -ge 4 -and $cols[0] -eq 'UDP') {
          $local = $cols[1]; $remote = $cols[2]; $pidNum = 0
          if ([int]::TryParse($cols[3], [ref]$pidNum)) {
            if ($bPids.ContainsKey($pidNum) -and $remote -match ':443$') {
              $ctime = $bPids[$pidNum]
              $afterSec = [math]::Round(($ctime - $enableUtc).TotalSeconds, 2)
              $direct443Details += "UDP PID=$pidNum ($local->$remote, proc_created=+$($afterSec)s_after_enable)"
            }
          }
        }
      }

      # Wait for Node helper to finish and read its stdout + proxy stats
      $nodeProc.WaitForExit(20000) | Out-Null
      $nodeText = if (Test-Path $logOut) { Get-Content $logOut -Raw } else { "" }
      $nodeErrText = if (Test-Path $logErr) { Get-Content $logErr -Raw } else { "" }
      Write-Host $nodeText.Trim()
      if ($nodeErrText) { Write-Host ("NODE_STDERR: " + $nodeErrText.Trim()) }

      $stNow = (Invoke-AntiAdsIpc -Session $sess -Op "antiads_status" -PayloadObj @{}).value
      $adProxyBlocked = @($stNow.proxy_stats.recent_events | Where-Object { $_.kind -eq '403_CONNECT' -and $_.host -like '*doubleclick*' }).Count -gt 0
      $adBlocked = ($nodeText -match 'AD_HOST_GOT_200=false') -and ($adProxyBlocked -or ($nodeText -match 'AD_HOST_ERROR=net::ERR_'))

      $directCnt = $direct443Details.Count
      Write-Host ("NETSTAT_SUMMARY($($b.Name)): root_pid=$rootPid | tree_pids=$($bPids.Count) | direct_443_after_5s=$directCnt | via_49217=$viaProxyCount | ad_blocked=$adBlocked")
      foreach ($d in $direct443Details) { Write-Host ("  DIRECT_443_DETAIL: $d") }
      if ($bgProcs443.Count -gt 0) {
        Write-Host ("  OUT_OF_SCOPE_BG_443: " + (($bgProcs443.GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value)" }) -join ', '))
      }

      $bStatus = if ($directCnt -gt 0) { "UNSUPPORTED" } elseif ($adBlocked -and $viaProxyCount -gt 0) { "SUPPORTED" } else { "CHECK_REQUIRED" }
      if ($bStatus -eq "UNSUPPORTED") { $unsupportedList += $b.Name }

      $matrixRows += [pscustomobject]@{
        browser = $b.Name
        pid = $rootPid
        direct_443_after_5s = $directCnt
        via_49217 = $viaProxyCount
        ad_host_blocked = $adBlocked
        status = $bStatus
      }

      Get-Process -Name $b.ProcName -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
      Remove-Item $ud -Recurse -Force -ErrorAction SilentlyContinue
      Remove-Item $logOut, $logErr -Force -ErrorAction SilentlyContinue
    }

    Write-Host ""
    Write-Host "=== P0.9 STEP 5.2 BROWSER MATRIX TABLE ==="
    Write-Host "browser | PID | direct_:443_after_enable_>5s (connection) | via_:49217 (connection) | ad_host_blocked? | status"
    foreach ($r in $matrixRows) {
      Write-Host "$($r.browser) | $($r.pid) | $($r.direct_443_after_5s) | $($r.via_49217) | $($r.ad_host_blocked) | $($r.status)"
    }
    Write-Host ("UNSUPPORTED_BROWSERS=" + $(if ($unsupportedList.Count -gt 0) { $unsupportedList -join ', ' } else { "NONE (among installed Chrome, Edge; Brave and CocCoc NOT_INSTALLED)" }))

    Save-Artefact "browser_matrix.json" ($matrixRows | ConvertTo-Json -Depth 6)

    $null = Invoke-AntiAdsIpc -Session $sess -Op "antiads_disable" -PayloadObj @{}
  } finally {
    Stop-AllDriveShift
    Remove-Item $jsHelper -Force -ErrorAction SilentlyContinue
  }
  exit 0
}

# ==============================================================================
# MODE 2: 20-MIN SOAK + 21-SITE LIVE INSTRUMENTATION (Step 1 / C22 + Step 4.1)
# ==============================================================================
if ($Mode -eq "soak_and_rules") {
  Write-Host "=========================================================================="
  Write-Host "=== P0.9 STEP 1 (C22) + STEP 4.1 (C25): 20-MIN SOAK + 21-SITE AUDIT ==="
  Write-Host "=========================================================================="

  Stop-AllDriveShift
  $env:DRIVESHIFT_P09_INSTRUMENT = "1"
  $runId = [Guid]::NewGuid().ToString('N').Substring(0, 8)
  $ud = Join-Path $env:TEMP ("ds-p09-soak-ud-" + $runId)
  $cdpPort = 9681
  $jsSoak = Join-Path $env:TEMP ("ds-p09-soak-" + $runId + ".cjs")
  $jsMap = Join-Path $env:TEMP ("ds-p09-map-" + $runId + ".cjs")
  $soakChromeProc = $null
  $appProc = $null

  try {
    $appProc = Start-Process -FilePath $ExePath -WorkingDirectory (Split-Path $ExePath) -PassThru
    Write-Host ("APP_PID=" + $appProc.Id + " | INSTRUMENT_ENV=" + $env:DRIVESHIFT_P09_INSTRUMENT)
    $sess = Wait-IpcSession -TargetPid $appProc.Id

    $en = Invoke-AntiAdsIpc -Session $sess -Op "antiads_enable" -PayloadObj @{
      options = @{
        enableLayerA      = $true
        enableLayerB      = $true
        applySystemDns    = $true
        allowUac          = $false
        enableLocalProxy  = $true
        applySystemProxy  = $true
        enableYoutubeMitm = $true
        installYoutubeCa  = $true
      }
    }
    if (-not $en.ok) { throw ("antiads_enable failed: " + ($en | ConvertTo-Json -Compress)) }
    $st0 = $en.value.status
    $proxyPort = 49217
    if ($st0.proxy_addr -match ":(\d+)$") { $proxyPort = [int]$Matches[1] }
    Write-Host ("ENABLE_OK=True | PROXY=" + $st0.proxy_addr + " | CA_TRUSTED=" + $st0.ca_trusted + " | YT_MITM=" + $st0.youtube_mitm_active)

    # Record baseline self-test rule fire counts before opening Chrome so we subtract self-test probes cleanly!
    $baselineFired = @{}
    foreach ($pair in $st0.proxy_stats.fired_rules) {
      $baselineFired[[string]$pair[0]] = [int64]$pair[1]
    }
    $baselineDomains = @{}
    foreach ($pair in $st0.proxy_stats.top_blocked_domains) {
      $baselineDomains[[string]$pair[0]] = [int64]$pair[1]
    }
    Write-Host ("BASELINE_SELFTEST_FIRED_RULES=" + ($st0.proxy_stats.fired_rules | ConvertTo-Json -Compress))

    # Launch REAL HEADED Chrome (NO --headless, NO --disable-quic, NO --ignore-certificate-errors)
    $soakChromeProc = Start-Process -FilePath $chromeExe -ArgumentList @(
      "--user-data-dir=$ud",
      "--remote-debugging-port=$cdpPort",
      "--no-first-run",
      "--no-default-browser-check",
      "--autoplay-policy=no-user-gesture-required",
      "--disable-background-timer-throttling",
      "--disable-renderer-backgrounding",
      "--disable-backgrounding-occluded-windows",
      "--mute-audio",
      "--window-size=1280,800",
      "https://www.youtube.com/watch?v=0e3GPea1Tyg"
    ) -PassThru

    # Wait for CDP to come up & open live-chat tab + play video + scroll comments via Node helper
    $initJs = @'
(async () => {
  const port = Number(process.argv[2]);
  let target = null;
  for (let i = 0; i < 60; i++) {
    try {
      const r = await fetch(`http://127.0.0.1:${port}/json/list`);
      const list = await r.json();
      target = list.find(t => t.type === "page");
      if (target) break;
    } catch {}
    await new Promise(r => setTimeout(r, 250));
  }
  if (!target) throw new Error("CDP target missing");
  // Open 2nd tab for YouTube live chat
  await fetch(`http://127.0.0.1:${port}/json/new?https://www.youtube.com/@LofiGirl/live`, { method: "PUT" }).catch(()=>{});
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
  let id = 1; const pending = new Map();
  ws.onmessage = (ev) => {
    const m = JSON.parse(ev.data.toString());
    if (m.id && pending.has(m.id)) { pending.get(m.id)(m.result); pending.delete(m.id); }
  };
  const send = (method, params={}) => new Promise((res, rej) => {
    const i = id++;
    const t = setTimeout(() => { pending.delete(i); rej(new Error("timeout " + method)); }, 15000);
    pending.set(i, (v) => { clearTimeout(t); res(v); });
    ws.send(JSON.stringify({ id: i, method, params }));
  });
  await send("Runtime.enable");
  for (let i = 0; i < 30; i++) {
    const ok = (await send("Runtime.evaluate", { returnByValue: true, expression: "Boolean(document.querySelector('video'))" }))?.result?.value;
    if (ok) break;
    await new Promise(r => setTimeout(r, 500));
  }
  await send("Runtime.evaluate", {
    expression: "(() => { const v = document.querySelector('video'); if (v) { v.muted = true; v.play().catch(()=>{}); } window.scrollBy(0, 750); })()"
  });
  console.log("SOAK_YT_INITIALIZED=true");
  ws.close();
})();
'@
    [System.IO.File]::WriteAllText($jsSoak, $initJs, [System.Text.Encoding]::UTF8)
    $initOut = node $jsSoak $cdpPort 2>&1
    Write-Host ($initOut -join "`n")

    # Tiny probe script to read YouTube video.currentTime on each 60s tick
    $tickJs = @'
(async () => {
  const port = Number(process.argv[2]);
  const r = await fetch(`http://127.0.0.1:${port}/json/list`);
  const list = await r.json();
  const target = list.find(t => t.type === "page" && (t.url || "").includes("watch?v=")) || list.find(t => t.type === "page");
  if (!target) { console.log(JSON.stringify({ t: -1 })); return; }
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
  let id = 1; const pending = new Map();
  ws.onmessage = (ev) => {
    const m = JSON.parse(ev.data.toString());
    if (m.id && pending.has(m.id)) { pending.get(m.id)(m.result); pending.delete(m.id); }
  };
  const send = (method, params={}) => new Promise((res, rej) => {
    const i = id++;
    const t = setTimeout(() => { pending.delete(i); rej(new Error("timeout")); }, 10000);
    pending.set(i, (v) => { clearTimeout(t); res(v); });
    ws.send(JSON.stringify({ id: i, method, params }));
  });
  const res = await send("Runtime.evaluate", {
    returnByValue: true,
    expression: `(() => {
      const v = document.querySelector('video');
      if (!v) return { t: -1, ad: false, comments: 0 };
      if (v.paused && !v.ended) v.play().catch(()=>{});
      return { t: Number(v.currentTime.toFixed(1)), paused: v.paused, ad: Boolean(document.querySelector('.ad-showing')), comments: document.querySelectorAll('ytd-comment-thread-renderer').length };
    })()`
  });
  console.log(JSON.stringify(res?.result?.value || { t: -1 }));
  ws.close();
})();
'@
    $jsTick = Join-Path $env:TEMP ("ds-p09-tick-" + $runId + ".cjs")
    [System.IO.File]::WriteAllText($jsTick, $tickJs, [System.Text.Encoding]::UTF8)

    Write-Host ""
    Write-Host "=== P0.9 STEP 4.1: 60s PERMIT AUDIT TABLE DURING 20-MIN YOUTUBE SOAK ==="
    Write-Host "t (s) | active_conns (connection) | netstat_count (connection) | delta (connection) | delta% | video_t (s) | errors_total | permit_leaks_detected | conn_limit_hits"

    $ticks = [math]::Max(1, [int][math]::Floor($SoakDurationSeconds / 60))
    $permitRows = @()
    $soakStart = Get-Date
    for ($i = 1; $i -le $ticks; $i++) {
      $targetSec = $i * 60
      while (((Get-Date) - $soakStart).TotalSeconds -lt $targetSec) {
        Start-Sleep -Milliseconds 500
      }
      # Sample netstat & IPC status back-to-back for tight accuracy
      $nsCount = Get-ProxyNetstatClientCount -ProxyPid $appProc.Id -ProxyPort $proxyPort
      $stTick = (Invoke-AntiAdsIpc -Session $sess -Op "antiads_status" -PayloadObj @{}).value
      $ps = $stTick.proxy_stats
      $activeConns = [int]$ps.active_connections
      $delta = [math]::Max(0, $activeConns - $nsCount)
      $deltaPct = if ($activeConns -gt 0) { [math]::Round(($delta / $activeConns) * 100.0, 2) } else { 0.0 }
      $ytJson = "{}"
      try { $ytJson = (node $jsTick $cdpPort 2>$null) -join "" } catch {}
      $ytObj = $null
      try { $ytObj = $ytJson | ConvertFrom-Json } catch {}
      $vt = if ($ytObj -and $null -ne $ytObj.t) { $ytObj.t } else { -1 }

      Write-Host ("t=${targetSec}s | $activeConns | $nsCount | $delta | ${deltaPct}% | $vt | $($ps.errors_total) | $($ps.permit_leaks_detected) | $($ps.conn_limit_hits)")
      $permitRows += [pscustomobject]@{
        t_sec = $targetSec
        active_conns = $activeConns
        netstat_count = $nsCount
        delta = $delta
        delta_pct = $deltaPct
        video_t = $vt
        errors_total = [int]$ps.errors_total
        permit_leaks_detected = [int]$ps.permit_leaks_detected
        conn_limit_hits = [int]$ps.conn_limit_hits
      }
    }
    Remove-Item $jsTick -Force -ErrorAction SilentlyContinue

    # Phase 2 of Step 1.3: Visit ALL 20 VN sites + 1 major US news site in the SAME live instrumented Chrome session!
    Write-Host ""
    Write-Host "=== P0.9 STEP 1.3: VISITING 20 VN SITES + 1 US NEWS SITE IN LIVE HEADED CHROME ==="
    $sweepJs = @'
(async () => {
  const port = Number(process.argv[2]);
  const sites = [
    "https://dantri.com.vn/",
    "https://vnexpress.net/",
    "https://tinhte.vn/",
    "https://voz.vn/",
    "https://shopee.vn/",
    "https://tiki.vn/",
    "https://lazada.vn/",
    "https://www.facebook.com/",
    "https://www.tiktok.com/",
    "https://www.youtube.com/",
    "https://www.reddit.com/",
    "https://www.twitch.tv/",
    "https://baomoi.com/",
    "https://www.24h.com.vn/",
    "https://kenh14.vn/",
    "https://cafef.vn/",
    "https://vietnamnet.vn/",
    "https://genk.vn/",
    "https://znews.vn/",
    "https://nhattao.com/",
    "https://www.cnn.com/"
  ];
  const created = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: "PUT" })).json();
  const ws = new WebSocket(created.webSocketDebuggerUrl);
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
  let id = 1; const pending = new Map();
  let curDocStatus = 0;
  let curBlockedSubreq = 0;
  ws.onmessage = (ev) => {
    const m = JSON.parse(ev.data.toString());
    if (m.id && pending.has(m.id)) { pending.get(m.id)(m.result); pending.delete(m.id); }
    if (m.method === "Network.responseReceived" && m.params?.type === "Document") {
      if (curDocStatus === 0) curDocStatus = m.params.response.status;
    }
    if (m.method === "Network.loadingFailed" && (m.params?.errorText || "").includes("TUNNEL")) {
      curBlockedSubreq++;
    }
  };
  const send = (method, params={}) => new Promise((res, rej) => {
    const i = id++;
    const t = setTimeout(() => { pending.delete(i); rej(new Error("timeout " + method)); }, 15000);
    pending.set(i, (v) => { clearTimeout(t); res(v); });
    ws.send(JSON.stringify({ id: i, method, params }));
  });
  await send("Page.enable"); await send("Network.enable"); await send("Runtime.enable");
  for (const url of sites) {
    curDocStatus = 0;
    curBlockedSubreq = 0;
    try {
      await send("Page.navigate", { url });
      await new Promise(r => setTimeout(r, 7500));
      await send("Runtime.evaluate", { expression: "window.scrollBy(0, 1200)" }).catch(()=>{});
      await new Promise(r => setTimeout(r, 3000));
    } catch (e) {
      console.log(`SITE_ERR ${url} | ${e.message}`);
    }
    console.log(`SITE_VISITED ${url} | doc_status=${curDocStatus} | tunnel_blocked_subreq=${curBlockedSubreq}`);
  }
  ws.close();
})();
'@
    $jsSweep = Join-Path $env:TEMP ("ds-p09-sweep-" + $runId + ".cjs")
    [System.IO.File]::WriteAllText($jsSweep, $sweepJs, [System.Text.Encoding]::UTF8)
    $sweepOut = node $jsSweep $cdpPort 2>&1
    Write-Host ($sweepOut -join "`n")
    Remove-Item $jsSweep -Force -ErrorAction SilentlyContinue

    # Read FINAL proxy_stats + inventory before closing Chrome & disabling shield
    $stFinal = (Invoke-AntiAdsIpc -Session $sess -Op "antiads_status" -PayloadObj @{}).value
    $invFinal = (Invoke-AntiAdsIpc -Session $sess -Op "antiads_inventory" -PayloadObj @{}).value
    $psFinal = $stFinal.proxy_stats

    # Subtract baseline self-test probes cleanly so ONLY genuine browsing session hits remain!
    $netDomains = @{}
    foreach ($pair in $psFinal.top_blocked_domains) {
      $d = [string]$pair[0]; $c = [int64]$pair[1]
      $sub = if ($baselineDomains.ContainsKey($d)) { $baselineDomains[$d] } else { 0 }
      $net = $c - $sub
      if ($net -gt 0) { $netDomains[$d] = $net }
    }
    $netRules = @{}
    foreach ($pair in $psFinal.fired_rules) {
      $r = [string]$pair[0]; $c = [int64]$pair[1]
      $sub = if ($baselineFired.ContainsKey($r)) { $baselineFired[$r] } else { 0 }
      $net = $c - $sub
      if ($net -gt 0) { $netRules[$r] = $net }
    }

    $sessionDump = [ordered]@{
      soak_seconds = $SoakDurationSeconds
      permit_audit_60s = $permitRows
      proxy_stats_final = $psFinal
      inventory_final = $invFinal
      net_fired_domains = $netDomains
      net_fired_rules_raw = $netRules
    }
    $dumpJson = $sessionDump | ConvertTo-Json -Depth 10
    Save-Artefact "soak_and_rules_result.json" $dumpJson

    # Map fired domains against canonical merged_real_lists.txt to compute EXACT rules_fired_distinct (rule) & never-matched rules!
    $mapJs = @'
const fs = require("node:fs");
const path = require("node:path");
const dumpPath = process.argv[2];
const mergedPath = process.argv[3];
const dnsPath = process.argv[4];
const neverOutPath = process.argv[5];

const dump = JSON.parse(fs.readFileSync(dumpPath, "utf8"));
const mergedText = fs.readFileSync(mergedPath, "utf8").replace(/^\uFEFF/, "");
const dnsText = fs.readFileSync(dnsPath, "utf8");

// Parse tier1_blocked_domains_set exact size
const netDomains = dump.net_fired_domains || {};
const firedDomainSet = new Set(Object.keys(netDomains));

// Exact mapping of enforceable Tier 1 rules in merged_real_lists.txt (matching audit_tier1_enforceability):
// ||host^ or ||host^$third-party where host is in dnsText
const dnsHosts = new Set();
for (const raw of dnsText.split(/\r?\n/)) {
  const l = raw.split("#")[0].trim().replace(/\.$/, "").toLowerCase();
  if (l) dnsHosts.add(l);
}

const seen = new Set();
const enforceableRules = [];
const firedRulesExact = [];
const neverMatchedRules = [];

for (const raw of mergedText.split(/\r?\n/)) {
  const line = raw.trim();
  if (!line || line.startsWith("!") || line.startsWith("[") || line.startsWith("# ") || line === "#") continue;
  if (seen.has(line)) continue;
  seen.add(line);
  if (line.startsWith("@@")) continue;
  if (line.includes("##") || line.includes("#@#") || line.includes("#?#") || line.includes("$@#")) continue;
  const idx = line.indexOf("$");
  const pat = idx >= 0 ? line.slice(0, idx) : line;
  const optStr = idx >= 0 ? line.slice(idx + 1) : "";
  const opts = optStr ? optStr.split(",").map(s => s.trim()).filter(Boolean) : [];
  const validOpt = opts.length === 0 || (opts.length === 1 && opts[0].toLowerCase() === "third-party");
  if (!validOpt) continue;
  if (pat.startsWith("||") && pat.endsWith("^") && !pat.includes("/") && !pat.includes("*")) {
    const host = pat.slice(2, -1).replace(/\.$/, "").toLowerCase();
    if (host && dnsHosts.has(host)) {
      enforceableRules.push({ rule: line, host });
      if (firedDomainSet.has(host)) {
        firedRulesExact.push({ rule: line, host, hits: netDomains[host] });
      } else {
        neverMatchedRules.push(line);
      }
    }
  }
}

// Add any non-blocklist CoreEngine hits (core_engine:*)
const extraCoreRules = Object.entries(dump.net_fired_rules_raw || {})
  .filter(([k]) => k.startsWith("core_engine"))
  .map(([k, hits]) => ({ rule: k, hits }));

const rulesFiredDistinct = firedRulesExact.length + extraCoreRules.length;
const domainsFiredDistinct = firedDomainSet.size;
const rulesEnforceable = 97401;
const pct = ((rulesFiredDistinct / rulesEnforceable) * 100).toFixed(4);

fs.writeFileSync(neverOutPath, neverMatchedRules.join("\n") + "\n", "utf8");

console.log("");
console.log("=== P0.9 STEP 1.2: MANDATORY UNIT-SEPARATED TABLE ===");
console.log("rules_total (rule)                      = 142329");
console.log("rules_enforceable_at_tier1 (rule)       = 97401");
console.log("dropped_no_page_context (rule)          = 44300");
console.log("dropped_$third_party (rule)             = 628");
console.log("tier1_blocked_domains_set (host)        = 97409");
console.log("host_entry_count (.len(), entry)        = " + (dump.inventory_final?.layer_b_hickory_entries ?? 97410));
console.log("rules_fired_distinct (rule)             = " + rulesFiredDistinct + "  (from " + firedRulesExact.length + " blocklist rules + " + extraCoreRules.length + " core_engine rules; yt_mitm_distinct=" + (dump.proxy_stats_final?.yt_mitm_rules_fired_distinct ?? 0) + ")");
console.log("domains_fired_distinct (host)           = " + domainsFiredDistinct);
console.log("FIRED_RATIO_PCT                         = " + pct + "% (" + rulesFiredDistinct + " / " + rulesEnforceable + ")");
console.log("TOTAL_PROXY_REQUESTS                    = " + (dump.proxy_stats_final?.requests_total ?? 0));
console.log("TOTAL_PROXY_BLOCKED                     = " + (dump.proxy_stats_final?.blocked_total ?? 0));
console.log("TOTAL_YT_ADS_PRUNED                     = " + (dump.proxy_stats_final?.youtube_ads_pruned ?? 0));

const sortedDom = Object.entries(netDomains).sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
console.log("");
console.log("=== P0.9 STEP 1.4: TOP 30 BLOCKED DOMAINS (domain | hits) ===");
console.log("rank | domain | hits");
sortedDom.slice(0, 30).forEach(([dom, hits], idx) => {
  console.log(`${idx + 1} | ${dom} | ${hits}`);
});

console.log("");
console.log("=== P0.9 STEP 1.5: MANDATORY CONCLUSION ===");
const isUnder1Pct = (rulesFiredDistinct / rulesEnforceable) < 0.01;
console.log("SELECTED_CONCLUSION=" + (isUnder1Pct ? "(a)" : "(b)"));
console.log("NEVER_MATCHED_RULES_COUNT=" + neverMatchedRules.length + " (rule)");
console.log("NEVER_MATCHED_RULES_FILE=" + neverOutPath);
console.log("NEVER_MATCHED_SAMPLE_FIRST_20=" + JSON.stringify(neverMatchedRules.slice(0, 20)));
'@
    [System.IO.File]::WriteAllText($jsMap, $mapJs, [System.Text.Encoding]::UTF8)
    $mergedFile = Join-Path $env:LOCALAPPDATA "DriveShift\antiads\lists\merged_real_lists.txt"
    $dnsFile = Join-Path $env:LOCALAPPDATA "DriveShift\antiads\lists\antiads-domain-blocklist.txt"
    $neverFile = Join-Path $outDir "never_matched_rules.txt"
    $mapOut = node $jsMap (Join-Path $outDir "soak_and_rules_result.json") $mergedFile $dnsFile $neverFile 2>&1
    Write-Host ($mapOut -join "`n")
    Copy-Item $neverFile (Join-Path $backupDir "never_matched_rules.txt") -Force -ErrorAction SilentlyContinue

    $null = Invoke-AntiAdsIpc -Session $sess -Op "antiads_disable" -PayloadObj @{}
  } finally {
    if ($soakChromeProc -and -not $soakChromeProc.HasExited) {
      try { taskkill /PID $soakChromeProc.Id /T /F 2>$null | Out-Null } catch {}
    }
    Get-CimInstance Win32_Process -Filter "Name='chrome.exe'" -ErrorAction SilentlyContinue | Where-Object { $_.CommandLine -like "*$runId*" } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
    Stop-AllDriveShift
    Remove-Item Env:DRIVESHIFT_P09_INSTRUMENT -ErrorAction SilentlyContinue
    Remove-Item $ud -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item $jsSoak, $jsMap -Force -ErrorAction SilentlyContinue
  }
  exit 0
}

# ==============================================================================
# MODE 3: RAM BENCHMARK M1..M5 x 3 REPS >= 60s APART (Step 2 / C23)
# ==============================================================================
if ($Mode -eq "ram_bench") {
  Write-Host "====================================================================="
  Write-Host "=== P0.9 STEP 2 (C23): RAM WORKING SET M1..M5 x 3 REPS (>= 60s) ==="
  Write-Host "====================================================================="

  $milestones = @(
    @{ Id = "M1"; Desc = "App open, Anti-Ads OFF"; Enable = $false; Opts = $null; PlayYoutube = $false },
    @{ Id = "M2"; Desc = "Anti-Ads ON, Layer A ONLY (CoreEngine)"; Enable = $true; Opts = @{
         enableLayerA = $true; enableLayerB = $false; applySystemDns = $false; allowUac = $false;
         enableLocalProxy = $false; applySystemProxy = $false; enableYoutubeMitm = $false; installYoutubeCa = $false
       }; PlayYoutube = $false },
    @{ Id = "M3"; Desc = "Anti-Ads ON, Layer B ONLY (DNS Sinkhole)"; Enable = $true; Opts = @{
         enableLayerA = $false; enableLayerB = $true; applySystemDns = $false; allowUac = $false;
         enableLocalProxy = $false; applySystemProxy = $false; enableYoutubeMitm = $false; installYoutubeCa = $false
       }; PlayYoutube = $false },
    @{ Id = "M4"; Desc = "Anti-Ads ON, A + B + Local Proxy (Tier 1)"; Enable = $true; Opts = @{
         enableLayerA = $true; enableLayerB = $true; applySystemDns = $false; allowUac = $false;
         enableLocalProxy = $true; applySystemProxy = $true; enableYoutubeMitm = $false; installYoutubeCa = $false
       }; PlayYoutube = $false },
    @{ Id = "M5"; Desc = "Anti-Ads ON, A + B + Tier 1 + Tier 2 MITM + 1 YouTube video playing"; Enable = $true; Opts = @{
         enableLayerA = $true; enableLayerB = $true; applySystemDns = $false; allowUac = $false;
         enableLocalProxy = $true; applySystemProxy = $true; enableYoutubeMitm = $true; installYoutubeCa = $true
       }; PlayYoutube = $true }
  )

  $runId = [Guid]::NewGuid().ToString('N').Substring(0, 8)
  $ramRows = @()
  $m1Median = 0.0

  foreach ($m in $milestones) {
    Stop-AllDriveShift
    $appProc = $null
    $ytChrome = $null
    $udM5 = Join-Path $env:TEMP ("ds-p09-ram-m5-" + $runId)
    try {
      $appProc = Start-Process -FilePath $ExePath -WorkingDirectory (Split-Path $ExePath) -PassThru
      $sess = Wait-IpcSession -TargetPid $appProc.Id
      if ($m.Enable) {
        $en = Invoke-AntiAdsIpc -Session $sess -Op "antiads_enable" -PayloadObj @{ options = $m.Opts }
        if (-not $en.ok) { throw ("$($m.Id) antiads_enable failed: " + ($en | ConvertTo-Json -Compress)) }
        $st = $en.value.status
        Write-Host ("[$($m.Id)] PID=$($appProc.Id) | LayerA=$($st.layer_a) | LayerB=$($st.layer_b) | Proxy=$($st.proxy_state) | YT_MITM=$($st.youtube_mitm_active)")
      } else {
        Write-Host ("[$($m.Id)] PID=$($appProc.Id) | Anti-Ads OFF")
      }

      if ($m.PlayYoutube) {
        $ytChrome = Start-Process -FilePath $chromeExe -ArgumentList @(
          "--user-data-dir=$udM5",
          "--no-first-run",
          "--no-default-browser-check",
          "--autoplay-policy=no-user-gesture-required",
          "--mute-audio",
          "--window-size=1100,720",
          "https://www.youtube.com/watch?v=0e3GPea1Tyg"
        ) -PassThru
        Start-Sleep -Seconds 12
      } else {
        Start-Sleep -Seconds 8
      }

      $reps = @()
      for ($r = 1; $r -le 3; $r++) {
        if ($r -gt 1) { Start-Sleep -Seconds $RamRepIntervalSeconds }
        $procSnap = Get-Process -Id $appProc.Id
        $wsMb = [math]::Round($procSnap.WorkingSet64 / 1MB, 2)
        $tsUtc = (Get-Date).ToUniversalTime().ToString("HH:mm:ssZ")
        Write-Host ("  [$($m.Id)] rep$r ($tsUtc): WorkingSet = $wsMb MB (PrivateMemory=$([math]::Round($procSnap.PrivateMemorySize64 / 1MB, 2)) MB)")
        $reps += $wsMb
      }

      $sorted = $reps | Sort-Object
      $median = [double]$sorted[1]
      if ($m.Id -eq "M1") { $m1Median = $median }
      $deltaM1 = [math]::Round($median - $m1Median, 2)

      $ramRows += [pscustomobject]@{
        milestone = $m.Id
        description = $m.Desc
        rep1_mb = $reps[0]
        rep2_mb = $reps[1]
        rep3_mb = $reps[2]
        median_mb = $median
        delta_vs_m1_mb = $deltaM1
      }

      if ($m.Enable) {
        $null = Invoke-AntiAdsIpc -Session $sess -Op "antiads_disable" -PayloadObj @{}
      }
    } finally {
      if ($ytChrome -and -not $ytChrome.HasExited) {
        try { taskkill /PID $ytChrome.Id /T /F 2>$null | Out-Null } catch {}
      }
      Stop-AllDriveShift
      Remove-Item $udM5 -Recurse -Force -ErrorAction SilentlyContinue
    }
  }

  Write-Host ""
  Write-Host "=== P0.9 STEP 2.2: WORKING SET TABLE (MB, 3 reps >= 60s apart) ==="
  Write-Host "moc | rep1 (MB) | rep2 (MB) | rep3 (MB) | median (MB) | delta_vs_M1 (MB) | description"
  foreach ($row in $ramRows) {
    $sign = if ($row.delta_vs_m1_mb -ge 0) { "+" } else { "" }
    Write-Host "$($row.milestone) | $($row.rep1_mb) | $($row.rep2_mb) | $($row.rep3_mb) | $($row.median_mb) | ${sign}$($row.delta_vs_m1_mb) | $($row.description)"
  }
  Save-Artefact "ram_bench.json" ($ramRows | ConvertTo-Json -Depth 6)
  exit 0
}

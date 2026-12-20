<#
.SYNOPSIS
  DriveShift Anti-Ads P0.8 Live Verification Script (C2, C4, C6.2-4.3, C7).
  Runs real `driveshift-app.exe`, tests `taskkill /F` crash recovery on WinINET proxy,
  tests WARP disconnect/connect co-ownership, and runs a 5-minute Chrome YouTube video
  playback test monitoring TCP:443 and UDP:443 / QUIC (H3) without disabling QUIC in Chrome!
#>
param(
  [string]$ExePath = "D:\DriverShift\target\debug\driveshift-app.exe",
  [int]$VideoDurationSeconds = 300,
  [ValidateSet("legacy", "c11", "q2", "q3c", "c9_41s", "c9")]
  [string]$Mode = "legacy"
)

$ErrorActionPreference = 'Stop'
$ipcFile = Join-Path $env:APPDATA "DriveShift\antiads\ipc_session.json"
$walFile = Join-Path $env:APPDATA "DriveShift\antiads\proxy_pending.json"
$chromeExe = "C:\Program Files\Google\Chrome\Application\chrome.exe"
$regPath = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings"

function Get-WinInet4 {
  $p = Get-ItemProperty -Path $regPath -ErrorAction SilentlyContinue
  return [ordered]@{
    ProxyEnable   = if ($null -ne $p.ProxyEnable) { [int]$p.ProxyEnable } else { $null }
    ProxyServer   = if ($null -ne $p.ProxyServer) { [string]$p.ProxyServer } else { "<unset>" }
    ProxyOverride = if ($null -ne $p.ProxyOverride) { [string]$p.ProxyOverride } else { "<unset>" }
    AutoConfigURL = if ($null -ne $p.AutoConfigURL) { [string]$p.AutoConfigURL } else { "<unset>" }
  }
}

function Print-WinInet4([string]$Tag) {
  $v = Get-WinInet4
  Write-Host ("WININET[$Tag]: ProxyEnable=$($v.ProxyEnable) | ProxyServer=$($v.ProxyServer) | ProxyOverride=$($v.ProxyOverride) | AutoConfigURL=$($v.AutoConfigURL)")
  return $v
}

function Wait-IpcSession([int]$TargetPid, [int]$TimeoutSec = 25) {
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
    $client.ReceiveTimeout = 120000
    $client.SendTimeout = 10000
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

function Stop-AllDriveShift {
  Get-Process -Name 'driveshift-app' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 400
}

if (!(Test-Path $ExePath)) { throw "Executable not found: $ExePath" }
if (!(Test-Path $chromeExe)) { throw "Chrome not found: $chromeExe" }

Stop-AllDriveShift

$appProc = $null
$runId = [Guid]::NewGuid().ToString('N').Substring(0, 8)
$tempUd = Join-Path $env:TEMP ("ds-p08-chrome-" + $runId)
$jsC2 = Join-Path $env:TEMP ("ds-p08-c2-" + $runId + ".cjs")
$jsC4 = Join-Path $env:TEMP ("ds-p08-c4-" + $runId + ".cjs")
$jsMode = Join-Path $env:TEMP ("ds-p08-mode-" + $runId + ".cjs")
$p08OutDir = "D:\DriverShift\dist\p08"
New-Item -ItemType Directory -Path $p08OutDir -Force | Out-Null

if ($Mode -ne "legacy") {
  try {
    $appProc = Start-Process -FilePath $ExePath -WorkingDirectory (Split-Path $ExePath) -PassThru
    Write-Host ("APP_LAUNCHED MODE=$Mode PID=" + $appProc.Id)
    $sess = Wait-IpcSession -TargetPid $appProc.Id

    $useMitm = ($Mode -in @("c11", "q2", "q3c", "c9"))
    $en = Invoke-AntiAdsIpc -Session $sess -Op "antiads_enable" -PayloadObj @{
      options = @{
        enableLayerA      = $true
        enableLayerB      = $true
        applySystemDns    = $true
        allowUac          = $false
        enableLocalProxy  = $true
        applySystemProxy  = $true
        enableYoutubeMitm = $useMitm
        installYoutubeCa  = $useMitm
      }
    }
    if (-not $en.ok) {
      throw ("antiads_enable failed: " + ($en | ConvertTo-Json -Compress))
    }
    $st0 = $en.value.status
    Write-Host ("ENABLE_OK=True MASTER=$($st0.master) PROXY=$($st0.proxy_addr) CA_TRUSTED=$($st0.ca_trusted) YT_MITM=$($st0.youtube_mitm_active) CA_DECLINED=$($st0.ca_declined) WARP=$($st0.warp_detected)")
    if ($useMitm -and (-not $st0.ca_trusted -or -not $st0.youtube_mitm_active)) {
      Write-Host "BLOCKED: DriveShift CA not trusted in CurrentUser\Root or youtube_mitm_active=False (ca_trusted=$($st0.ca_trusted), ca_declined=$($st0.ca_declined))"
      exit 2
    }

    $proxyPort = 49217
    if ($st0.proxy_addr -match ":(\d+)$") { $proxyPort = [int]$Matches[1] }

    if ($Mode -eq "c11") {
      Write-Host "============================================================"
      Write-Host "=== C11(a)(b): REAL HEADED CHROME TIER 2 YOUTUBE CHECK ==="
      Write-Host "============================================================"
      $netlogFile = Join-Path $p08OutDir "c11_netlog.json"
      $c11Js = @'
const fs = require("node:fs");
const { spawn, execSync } = require("node:child_process");
(async () => {
  const ud = process.argv[2];
  const netlog = process.argv[3];
  const port = 9646;
  // REAL HEADED CHROME (NO --headless, NO --disable-quic, NO --ignore-certificate-errors)
  const proc = spawn("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe", [
    `--user-data-dir=${ud}`,
    `--remote-debugging-port=${port}`,
    `--log-net-log=${netlog}`,
    "--net-log-capture-mode=IncludeSensitive",
    "--no-first-run",
    "--no-default-browser-check",
    "--autoplay-policy=no-user-gesture-required",
    "--disable-background-timer-throttling",
    "--disable-renderer-backgrounding",
    "--disable-backgrounding-occluded-windows",
    "--mute-audio",
    "--window-size=1280,780",
    "about:blank"
  ], { stdio: "ignore" });
  let ws = null;
  try {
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
    ws = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
    let id = 1; const pending = new Map();
    const ytSecuritySamples = [];
    const certErrors = [];
    const consoleErrors = [];
    ws.onmessage = (ev) => {
      const m = JSON.parse(ev.data.toString());
      if (m.id && pending.has(m.id)) { pending.get(m.id)(m.result); pending.delete(m.id); }
      if (m.method === "Network.responseReceived") {
        const r = m.params.response;
        if (r.url && r.url.startsWith("https://www.youtube.com") && r.securityDetails && ytSecuritySamples.length < 6) {
          ytSecuritySamples.push({
            url: r.url.slice(0, 80),
            status: r.status,
            protocol: r.protocol,
            securityState: r.securityState,
            subjectName: r.securityDetails.subjectName,
            issuer: r.securityDetails.issuer,
            tlsProtocol: r.securityDetails.protocol,
            validFrom: new Date(r.securityDetails.validFrom * 1000).toISOString(),
            validTo: new Date(r.securityDetails.validTo * 1000).toISOString(),
            validityDays: Math.round(((r.securityDetails.validTo - r.securityDetails.validFrom) / 86400) * 100) / 100,
            sanList: r.securityDetails.sanList
          });
        }
      } else if (m.method === "Network.loadingFailed") {
        const et = m.params.errorText || "";
        if (et.includes("CERT") || et.includes("SSL") || et.includes("TLS")) {
          certErrors.push({ errorText: et, type: m.params.type });
        }
      } else if (m.method === "Runtime.exceptionThrown") {
        consoleErrors.push(m.params.exceptionDetails?.text || "exception");
      }
    };
    const send = (method, params={}) => new Promise((res, rej) => {
      const i = id++;
      const t = setTimeout(() => { pending.delete(i); rej(new Error("timeout " + method)); }, 15000);
      pending.set(i, (v) => { clearTimeout(t); res(v); });
      ws.send(JSON.stringify({ id: i, method, params }));
    });
    await send("Page.enable"); await send("Network.enable"); await send("Runtime.enable");
    await send("Page.navigate", { url: "https://www.youtube.com/watch?v=aqz-KE-bpKQ" });
    for (let i = 0; i < 40; i++) {
      const hasVid = (await send("Runtime.evaluate", { returnByValue: true, expression: "Boolean(document.querySelector('video'))" }))?.result?.value;
      if (hasVid) break;
      await new Promise(r => setTimeout(r, 500));
    }
    await send("Runtime.evaluate", { expression: "(() => { const v = document.querySelector('video'); if (v) { v.muted = true; v.play().catch(()=>{}); } })()" });

    const checkpoints = [15, 30, 45, 60, 68];
    const startTs = Date.now();
    for (const cp of checkpoints) {
      while ((Date.now() - startTs) < cp * 1000) await new Promise(r => setTimeout(r, 500));
      const st = (await send("Runtime.evaluate", {
        returnByValue: true,
        expression: `(() => {
          const v = document.querySelector('video');
          if (!v) return { exists: false };
          if (v.paused) v.play().catch(()=>{});
          return { exists: true, t: Number(v.currentTime.toFixed(2)), dur: Number((v.duration||0).toFixed(1)), paused: v.paused, rs: v.readyState, ad: Boolean(document.querySelector('.ad-showing')), title: document.title };
        })()`
      }))?.result?.value;
      console.log(`C11_CHECKPOINT[t=${cp}s]=` + JSON.stringify(st));
    }
    console.log("C11_YT_SECURITY_DETAILS=" + JSON.stringify(ytSecuritySamples));
    console.log("C11_CERT_ERRORS=" + JSON.stringify(certErrors));
    console.log("C11_CONSOLE_EXCEPTIONS=" + consoleErrors.length);
    ws.close();
  } finally {
    try { execSync(`taskkill /PID ${proc.pid} /T /F`, { stdio: "ignore" }); } catch {}
    await new Promise(r => setTimeout(r, 700));
    try {
      const raw = fs.readFileSync(netlog, "utf8");
      const nl = JSON.parse(raw.endsWith("]}") ? raw : raw.replace(/,\s*$/, "") + "]}");
      const revType = {};
      for (const [k, v] of Object.entries(nl.constants?.logEventTypes || {})) revType[v] = k;
      const ytJobs = [];
      for (const e of (nl.events || [])) {
        const name = revType[e.type] || "";
        if (name === "CERT_VERIFIER_JOB" || name === "SSL_CERTIFICATES_RECEIVED" || name === "CERT_VERIFIER_REQUEST") {
          const ps = JSON.stringify(e.params || {});
          if (ps.includes("youtube") || ps.includes("DriveShift") || (e.params && e.params.net_error !== undefined)) {
            ytJobs.push({ type: name, phase: e.phase, params: e.params });
          }
        }
      }
      console.log("C11_NETLOG_PATH=" + netlog);
      console.log("C11_NETLOG_CERT_EVENTS_COUNT=" + ytJobs.length);
      console.log("C11_NETLOG_CERT_SAMPLE=" + JSON.stringify(ytJobs.slice(0, 10)));
    } catch (e) {
      console.log("C11_NETLOG_PARSE_ERR=" + e.message);
    }
  }
})();
'@
      [System.IO.File]::WriteAllText($jsMode, $c11Js, (New-Object System.Text.UTF8Encoding($false)))
      & node $jsMode "$tempUd-c11" $netlogFile
      $stEnd = Invoke-AntiAdsIpc -Session $sess -Op "antiads_status" -PayloadObj @{}
      Write-Host ("C11_PROXY_STATS=" + ($stEnd.value.proxy_stats | ConvertTo-Json -Depth 6 -Compress))
    }
    elseif ($Mode -eq "q2") {
      Write-Host "============================================================"
      Write-Host "=== Q2: FULL NETSTAT :443 GROUPED BY PID -> PROCESS ==="
      Write-Host "============================================================"
      $q2Js = @'
const { spawn, execSync } = require("node:child_process");
(async () => {
  const ud = process.argv[2];
  const proxyPid = parseInt(process.argv[3], 10);
  const proxyPort = parseInt(process.argv[4], 10);
  const cdpPort = 9647;
  const proc = spawn("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe", [
    `--user-data-dir=${ud}`,
    `--remote-debugging-port=${cdpPort}`,
    "--no-first-run", "--no-default-browser-check",
    "--autoplay-policy=no-user-gesture-required", "--mute-audio",
    "--window-size=1280,720", "about:blank"
  ], { stdio: "ignore" });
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
    const ws = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
    let id = 1; const pending = new Map();
    ws.onmessage = (ev) => { const m = JSON.parse(ev.data.toString()); if (m.id && pending.has(m.id)) { pending.get(m.id)(m.result); pending.delete(m.id); } };
    const send = (method, params={}) => new Promise(res => { const i = id++; pending.set(i, res); ws.send(JSON.stringify({id:i,method,params})); });
    await send("Page.enable"); await send("Runtime.enable");
    await send("Page.navigate", { url: "https://www.youtube.com/watch?v=aqz-KE-bpKQ" });
    await new Promise(r => setTimeout(r, 22000));
    const vidT = (await send("Runtime.evaluate", { returnByValue: true, expression: "document.querySelector('video') ? Number(document.querySelector('video').currentTime.toFixed(1)) : -1" }))?.result?.value;
    console.log("Q2_VIDEO_TIME_AT_CAPTURE=" + vidT);

    // Collect full Chrome test PID tree
    const chromeTree = new Set([proc.pid]);
    const procMap = new Map();
    const rawProcs = execSync('powershell -NoProfile -Command "Get-CimInstance Win32_Process | ForEach-Object { \'{0}|{1}|{2}\' -f $_.ProcessId, $_.ParentProcessId, $_.Name }"', { encoding: "utf8" });
    const edges = [];
    for (const ln of rawProcs.split(/\r?\n/)) {
      const parts = ln.trim().split("|");
      if (parts.length >= 3) {
        const p = parseInt(parts[0], 10);
        const pp = parseInt(parts[1], 10);
        if (!Number.isNaN(p)) {
          procMap.set(p, parts[2]);
          if (!Number.isNaN(pp)) edges.push([p, pp]);
        }
      }
    }
    let added = true;
    while (added) {
      added = false;
      for (const [c, p] of edges) {
        if (chromeTree.has(p) && !chromeTree.has(c)) { chromeTree.add(c); added = true; }
      }
    }

    const nsRaw = execSync("cmd /c \"netstat -ano | findstr :443\"", { encoding: "utf8" });
    console.log("=== RAW_NETSTAT_FINDSTR_443 ===");
    console.log(nsRaw.trim());
    console.log("=== Q2_PID_TABLE (PID | process name | local->remote | thuoc proxy? | nam trong bypass list?) ===");
    const summaryByPid = {};
    let chromeDirect443 = 0;
    let nonProxy443 = 0;
    for (const raw of nsRaw.split(/\r?\n/)) {
      const line = raw.trim();
      if (!line) continue;
      const cols = line.split(/\s+/);
      const proto = cols[0];
      const local = cols[1] || "";
      const remote = cols[2] || "";
      const state = proto === "TCP" ? (cols[3] || "") : "-";
      const pid = parseInt(cols[cols.length - 1], 10);
      if (!remote.endsWith(":443") && !local.endsWith(":443")) continue;
      const pname = procMap.get(pid) || "<exited/unknown>";
      const isProxy = (pid === proxyPid);
      const isTestChrome = chromeTree.has(pid);
      if (isTestChrome && !remote.startsWith("127.0.0.1:")) chromeDirect443++;
      if (!isProxy) nonProxy443++;
      const key = `${pid}:${pname}`;
      summaryByPid[key] = (summaryByPid[key] || 0) + 1;
      const bypassNote = isProxy ? "N/A (proxy outbound tunnel)" : (isTestChrome ? "NO (CHROME_BYPASS_LEAK!)" : "NO (host background non-WinINET process)");
      console.log(`${pid} | ${pname} | ${proto} ${local}->${remote} (${state}) | ${isProxy} | ${bypassNote}`);
    }
    console.log("Q2_SUMMARY_BY_PID=" + JSON.stringify(summaryByPid));
    console.log("Q2_PROXY_PID=" + proxyPid + " Q2_TEST_CHROME_PIDS=" + JSON.stringify([...chromeTree]));
    console.log("Q2_TEST_CHROME_DIRECT_443=" + chromeDirect443);
    console.log("Q2_OTHER_HOST_PROCESSES_443=" + nonProxy443);
    // Also prove Chrome->Proxy loopback connections exist concurrently:
    const nsProxy = execSync(`cmd /c "netstat -ano | findstr :${proxyPort}"`, { encoding: "utf8" });
    console.log("=== Q2_CHROME_TO_PROXY_CONNECTIONS ===");
    console.log(nsProxy.trim());
    ws.close();
  } finally {
    try { execSync(`taskkill /PID ${proc.pid} /T /F`, { stdio: "ignore" }); } catch {}
  }
})();
'@
      [System.IO.File]::WriteAllText($jsMode, $q2Js, (New-Object System.Text.UTF8Encoding($false)))
      & node $jsMode "$tempUd-q2" "$($appProc.Id)" "$proxyPort"
    }
    elseif ($Mode -eq "q3c") {
      Write-Host "============================================================"
      Write-Host "=== Q3(c): 3 SIMULTANEOUS YOUTUBE TABS PEAK CONNS ==="
      Write-Host "============================================================"
      $q3cJs = @'
const { spawn, execSync } = require("node:child_process");
(async () => {
  const ud = process.argv[2];
  const proxyPort = parseInt(process.argv[3], 10);
  const cdpPort = 9648;
  const proc = spawn("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe", [
    `--user-data-dir=${ud}`,
    `--remote-debugging-port=${cdpPort}`,
    "--no-first-run", "--no-default-browser-check",
    "--autoplay-policy=no-user-gesture-required", "--mute-audio",
    "--disable-background-timer-throttling",
    "--disable-renderer-backgrounding",
    "--disable-backgrounding-occluded-windows",
    "--window-size=1280,780",
    "https://www.youtube.com/watch?v=aqz-KE-bpKQ",
    "https://www.youtube.com/watch?v=0e3GPea1Tyg",
    "https://www.youtube.com/@LofiGirl/live"
  ], { stdio: "ignore" });
  try {
    await new Promise(r => setTimeout(r, 8000));
    let maxEstablishedToProxy = 0;
    for (let i = 1; i <= 15; i++) {
      await new Promise(r => setTimeout(r, 2000));
      let est = 0;
      try {
        const ns = execSync(`cmd /c "netstat -ano | findstr :${proxyPort}"`, { encoding: "utf8" });
        for (const ln of ns.split(/\r?\n/)) {
          if (ln.includes(`127.0.0.1:${proxyPort}`) && ln.includes("ESTABLISHED")) est++;
        }
      } catch {}
      // Divide by 2 because netstat shows both client->proxy and proxy->client sides
      const clientConns = Math.floor(est / 2);
      if (clientConns > maxEstablishedToProxy) maxEstablishedToProxy = clientConns;
      console.log(`[3TABS sample=${i}/15] netstat_client_conns_to_proxy=${clientConns}`);
    }
    console.log("Q3C_MAX_NETSTAT_3TABS_CONNS=" + maxEstablishedToProxy);
  } finally {
    try { execSync(`taskkill /PID ${proc.pid} /T /F`, { stdio: "ignore" }); } catch {}
  }
})();
'@
      [System.IO.File]::WriteAllText($jsMode, $q3cJs, (New-Object System.Text.UTF8Encoding($false)))
      & node $jsMode "$tempUd-q3c" "$proxyPort"
      $stQ3 = Invoke-AntiAdsIpc -Session $sess -Op "antiads_status" -PayloadObj @{}
      $ps = $stQ3.value.proxy_stats
      Write-Host ("Q3C_PROXY_PEAK_ACTIVE_CONNECTIONS=" + $ps.peak_active_connections + " CURRENT_ACTIVE=" + $ps.active_connections + " CONN_LIMIT_HITS=" + $ps.conn_limit_hits + " REJECTED_503=" + $ps.conn_limit_rejected_503 + " REQUESTS=" + $ps.requests_total + " TUNNELED=" + $ps.tunneled_total + " YT_MITM=" + $ps.youtube_mitm_connections)
    }
    elseif ($Mode -eq "c9_41s") {
      Write-Host "============================================================"
      Write-Host "=== C9 PRE-CHECK: INVESTIGATE 41.7s HEADLESS DROP (TIER 1) ==="
      Write-Host "============================================================"
      $invJs = @'
const { spawn, execSync } = require("node:child_process");
(async () => {
  const ud = process.argv[2];
  const port = 9649;
  const proc = spawn("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe", [
    `--user-data-dir=${ud}`, `--remote-debugging-port=${port}`,
    "--no-first-run", "--no-default-browser-check",
    "--autoplay-policy=no-user-gesture-required", "--mute-audio",
    "--disable-background-timer-throttling", "--disable-renderer-backgrounding", "--disable-backgrounding-occluded-windows",
    "--headless=new", "--window-size=1280,720", "about:blank"
  ], { stdio: "ignore" });
  try {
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
    const ws = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
    let id = 1; const pending = new Map();
    const failedReqs = [];
    const reqUrls = new Map();
    ws.onmessage = (ev) => {
      const m = JSON.parse(ev.data.toString());
      if (m.id && pending.has(m.id)) { pending.get(m.id)(m.result); pending.delete(m.id); }
      if (m.method === "Network.requestWillBeSent") {
        reqUrls.set(m.params.requestId, m.params.request.url);
      } else if (m.method === "Network.loadingFailed") {
        const url = reqUrls.get(m.params.requestId) || "";
        failedReqs.push({ ts: Math.round(Date.now()/1000), err: m.params.errorText, url: url.slice(0, 120) });
      }
    };
    const send = (method, params={}) => new Promise((res, rej) => {
      const i = id++; const t = setTimeout(() => { pending.delete(i); rej(new Error("timeout " + method)); }, 15000);
      pending.set(i, (v) => { clearTimeout(t); res(v); }); ws.send(JSON.stringify({id:i,method,params}));
    });
    await send("Page.enable"); await send("Network.enable"); await send("Runtime.enable");
    await send("Page.navigate", { url: "https://www.youtube.com/watch?v=aqz-KE-bpKQ" });
    for (let i = 1; i <= 7; i++) {
      await new Promise(r => setTimeout(r, 10000));
      const st = (await send("Runtime.evaluate", {
        returnByValue: true,
        expression: `(() => {
          const v = document.querySelector('video');
          const errEl = document.querySelector('.ytp-error-content-wrap-reason, ytd-player-error-message-renderer');
          return {
            t: v ? Number(v.currentTime.toFixed(1)) : -1,
            dur: v ? Number((v.duration||0).toFixed(1)) : -1,
            paused: v ? v.paused : null,
            rs: v ? v.readyState : -1,
            netState: v ? v.networkState : -1,
            errText: errEl ? errEl.innerText.trim().slice(0, 140) : ""
          };
        })()`
      }))?.result?.value;
      console.log(`[HEADLESS t=${i*10}s] ` + JSON.stringify(st));
    }
    console.log("HEADLESS_FAILED_REQS=" + JSON.stringify(failedReqs.slice(-25)));
    ws.close();
  } finally {
    try { execSync(`taskkill /PID ${proc.pid} /T /F`, { stdio: "ignore" }); } catch {}
  }
})();
'@
      [System.IO.File]::WriteAllText($jsMode, $invJs, (New-Object System.Text.UTF8Encoding($false)))
      & node $jsMode "$tempUd-c941"
      $st41 = Invoke-AntiAdsIpc -Session $sess -Op "antiads_status" -PayloadObj @{}
      Write-Host ("HEADLESS_PROXY_EVENTS=" + ($st41.value.proxy_stats.recent_events | ConvertTo-Json -Depth 4 -Compress))
    }
    elseif ($Mode -eq "c9") {
      Write-Host "============================================================"
      Write-Host "=== C9: ${VideoDurationSeconds}s HEADED SOAK (TIER 1 + TIER 2 + COMMENTS + LIVE CHAT) ==="
      Write-Host "============================================================"
      $c9Js = @'
const net = require("node:net");
const fs = require("node:fs");
const { spawn, execSync } = require("node:child_process");

function ipcStatus(ipcFile) {
  return new Promise((resolve, reject) => {
    try {
      const sess = JSON.parse(fs.readFileSync(ipcFile, "utf8"));
      const [host, portStr] = sess.addr.split(":");
      const sock = net.createConnection({ host, port: parseInt(portStr, 10) }, () => {
        sock.write(JSON.stringify({ token: sess.token, op: "antiads_status", payload: {} }) + "\n");
      });
      let buf = "";
      sock.setTimeout(15000);
      sock.on("data", (d) => {
        buf += d.toString("utf8");
        const nl = buf.indexOf("\n");
        if (nl >= 0) {
          sock.end();
          resolve(JSON.parse(buf.slice(0, nl)));
        }
      });
      sock.on("error", reject);
      sock.on("timeout", () => { sock.destroy(); reject(new Error("ipc timeout")); });
    } catch (e) { reject(e); }
  });
}

(async () => {
  const ud = process.argv[2];
  const durationSec = parseInt(process.argv[3] || "1200", 10);
  const ipcFile = process.argv[4];
  const cdpPort = 9650;

  // REAL HEADED CHROME with BOTH a >=25m VOD (comments) AND a live stream (live chat)
  const proc = spawn("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe", [
    `--user-data-dir=${ud}`,
    `--remote-debugging-port=${cdpPort}`,
    "--no-first-run", "--no-default-browser-check",
    "--autoplay-policy=no-user-gesture-required", "--mute-audio",
    "--disable-background-timer-throttling",
    "--disable-renderer-backgrounding",
    "--disable-backgrounding-occluded-windows",
    "--disable-features=CalculateNativeWinOcclusion",
    "--window-size=1366,860",
    "https://www.youtube.com/watch?v=0e3GPea1Tyg",
    "https://www.youtube.com/@LofiGirl/live"
  ], { stdio: "ignore" });

  let wsVod = null;
  let wsLive = null;
  try {
    let vodTarget = null;
    let liveTarget = null;
    for (let i = 0; i < 80; i++) {
      try {
        const r = await fetch(`http://127.0.0.1:${cdpPort}/json/list`);
        const list = await r.json();
        const pages = list.filter(t => t.type === "page");
        vodTarget = pages.find(t => (t.url || "").includes("0e3GPea1Tyg"));
        liveTarget = pages.find(t => (t.url || "").includes("LofiGirl") || (t.url || "").includes("watch?v=") && t !== vodTarget);
        if (vodTarget && liveTarget) break;
      } catch {}
      await new Promise(r => setTimeout(r, 500));
    }
    if (!vodTarget) throw new Error("VOD target not ready");

    function connectCdp(wsUrl, label) {
      return new Promise((resolve, reject) => {
        const ws = new WebSocket(wsUrl);
        let id = 1; const pending = new Map();
        const stats = { consoleErrors: 0, exceptions: 0, certErrors: 0, errSamples: [] };
        ws.onopen = () => resolve({
          ws, stats,
          send: (method, params={}) => new Promise((res, rej) => {
            const i = id++;
            const t = setTimeout(() => { pending.delete(i); rej(new Error(`${label} timeout ${method}`)); }, 20000);
            pending.set(i, (v) => { clearTimeout(t); res(v); });
            ws.send(JSON.stringify({ id: i, method, params }));
          })
        });
        ws.onerror = reject;
        ws.onmessage = (ev) => {
          const m = JSON.parse(ev.data.toString());
          if (m.id && pending.has(m.id)) { pending.get(m.id)(m.result); pending.delete(m.id); }
          if (m.method === "Runtime.consoleAPICalled" && m.params.type === "error") {
            stats.consoleErrors++;
            if (stats.errSamples.length < 10) {
              const txt = (m.params.args || []).map(a => a.value || a.description || "").join(" ").slice(0, 120);
              stats.errSamples.push(`${label}:console.error:${txt}`);
            }
          } else if (m.method === "Runtime.exceptionThrown") {
            stats.exceptions++;
            if (stats.errSamples.length < 10) {
              stats.errSamples.push(`${label}:exception:${(m.params.exceptionDetails?.text || "").slice(0, 120)}`);
            }
          } else if (m.method === "Network.loadingFailed") {
            const et = m.params.errorText || "";
            if (et.includes("CERT") || et.includes("SSL")) stats.certErrors++;
          }
        };
      });
    }

    const vod = await connectCdp(vodTarget.webSocketDebuggerUrl, "VOD");
    wsVod = vod.ws;
    await vod.send("Runtime.enable"); await vod.send("Network.enable");

    let live = null;
    if (liveTarget) {
      live = await connectCdp(liveTarget.webSocketDebuggerUrl, "LIVE");
      wsLive = live.ws;
      await live.send("Runtime.enable"); await live.send("Network.enable");
    }

    // Ensure VOD plays and scroll down once to load Comments!
    await new Promise(r => setTimeout(r, 8000));
    await vod.send("Runtime.evaluate", {
      expression: "(() => { const v = document.querySelector('video'); if (v) { v.muted = true; v.play().catch(()=>{}); } window.scrollBy(0, 680); })()"
    });
    if (live) {
      await live.send("Runtime.evaluate", {
        expression: "(() => { const v = document.querySelector('video'); if (v) { v.muted = true; v.play().catch(()=>{}); } })()"
      });
    }

    let lastSeq = 0;
    const initResp = await ipcStatus(ipcFile);
    for (const ev of (initResp.value?.proxy_stats?.recent_events || [])) {
      if (ev.seq > lastSeq) lastSeq = ev.seq;
    }

    const totalMinutes = Math.max(1, Math.round(durationSec / 60));
    const startTs = Date.now();
    let maxVideoTime = 0;
    let lastMinute = 0;

    for (let m = 1; m <= totalMinutes; m++) {
      const targetMs = m * 60 * 1000;
      while ((Date.now() - startTs) < targetMs) {
        await new Promise(r => setTimeout(r, 2000));
      }
      lastMinute = m;
      const vState = (await vod.send("Runtime.evaluate", {
        returnByValue: true,
        expression: `(() => {
          const v = document.querySelector('video');
          if (v && v.paused) v.play().catch(()=>{});
          const comments = document.querySelectorAll('ytd-comment-thread-renderer').length;
          return {
            t: v ? Number(v.currentTime.toFixed(1)) : -1,
            dur: v ? Number((v.duration||0).toFixed(1)) : -1,
            paused: v ? v.paused : null,
            ad: Boolean(document.querySelector('.ad-showing')),
            comments
          };
        })()`
      }))?.result?.value || {};
      if (vState.t > maxVideoTime) maxVideoTime = vState.t;

      let liveInfo = { hasChatFrame: false, chatMsgs: 0 };
      if (live) {
        try {
          liveInfo = (await live.send("Runtime.evaluate", {
            returnByValue: true,
            expression: `(() => {
              const f = document.querySelector('iframe#chatframe');
              let msgs = 0;
              try { msgs = f && f.contentDocument ? f.contentDocument.querySelectorAll('yt-live-chat-text-message-renderer').length : -1; } catch { msgs = -2; }
              return { hasChatFrame: Boolean(f), chatMsgs: msgs };
            })()`
          }))?.result?.value || liveInfo;
        } catch {}
      }

      const stResp = await ipcStatus(ipcFile);
      const ps = stResp.value?.proxy_stats || {};
      const newEvents = (ps.recent_events || []).filter(e => e.seq > lastSeq);
      for (const e of newEvents) if (e.seq > lastSeq) lastSeq = e.seq;

      const byKindHost = {};
      for (const e of newEvents) {
        const k = `${e.kind}:${e.host}`;
        byKindHost[k] = (byKindHost[k] || 0) + 1;
      }
      const errEvents = newEvents.filter(e => e.kind === "ERROR").map(e => `${e.host}(${e.detail})`).slice(0, 5);
      console.log(`[min=${m}/${totalMinutes}] video_t=${vState.t}/${vState.dur}s paused=${vState.paused} ad=${vState.ad} comments=${vState.comments} liveChatFrame=${liveInfo.hasChatFrame}(msgs=${liveInfo.chatMsgs}) | errors_total=${ps.errors_total} conn_limit_hits=${ps.conn_limit_hits} active=${ps.active_connections} peak=${ps.peak_active_connections} yt_pruned=${ps.youtube_ads_pruned} | vod_console_err=${vod.stats.consoleErrors} vod_exc=${vod.stats.exceptions} cert_err=${vod.stats.certErrors + (live ? live.stats.certErrors : 0)} | 60s_events=${JSON.stringify(byKindHost)}` + (errEvents.length ? ` | 60s_err_details=${JSON.stringify(errEvents)}` : ""));
    }

    const finalResp = await ipcStatus(ipcFile);
    const fps = finalResp.value?.proxy_stats || {};
    console.log("=== C9 FINAL SOAK SUMMARY ===");
    console.log("C9_MINUTES_COMPLETED=" + lastMinute);
    console.log("C9_MAX_VIDEO_TIME_SEC=" + maxVideoTime);
    console.log("C9_FINAL_ERRORS_TOTAL=" + fps.errors_total);
    console.log("C9_FINAL_CONN_LIMIT_HITS=" + fps.conn_limit_hits);
    console.log("C9_FINAL_PEAK_ACTIVE_CONNS=" + fps.peak_active_connections);
    console.log("C9_FINAL_YT_MITM_CONNS=" + fps.youtube_mitm_connections);
    console.log("C9_FINAL_YT_ADS_PRUNED=" + fps.youtube_ads_pruned);
    console.log("C9_FINAL_BLOCKED_TOTAL=" + fps.blocked_total);
    console.log("C9_VOD_CONSOLE_ERRORS=" + vod.stats.consoleErrors + " VOD_EXCEPTIONS=" + vod.stats.exceptions + " CERT_ERRORS=" + (vod.stats.certErrors + (live ? live.stats.certErrors : 0)));
    console.log("C9_CONSOLE_ERR_SAMPLES=" + JSON.stringify(vod.stats.errSamples.concat(live ? live.stats.errSamples : [])));
  } finally {
    try { wsVod?.close(); } catch {}
    try { wsLive?.close(); } catch {}
    try { execSync(`taskkill /PID ${proc.pid} /T /F`, { stdio: "ignore" }); } catch {}
  }
})();
'@
      [System.IO.File]::WriteAllText($jsMode, $c9Js, (New-Object System.Text.UTF8Encoding($false)))
      & node $jsMode "$tempUd-c9" "$VideoDurationSeconds" "$ipcFile"
    }

    $dis = Invoke-AntiAdsIpc -Session $sess -Op "antiads_disable" -PayloadObj @{ options = @{ allowUac = $false } }
    Write-Host ("CLEAN_DISABLE_OK=" + $dis.ok + " MASTER=" + $dis.value.status.master)
    Print-WinInet4 "AFTER_MODE_$Mode"
  } finally {
    Stop-AllDriveShift
    Remove-Item -Path "$tempUd*",$jsMode -Recurse -Force -ErrorAction SilentlyContinue
  }
  exit 0
}

try {
  Write-Host "============================================================"
  Write-Host "=== C2: WININET PROXY CRASH RECOVERY TEST (taskkill /F) ==="
  Write-Host "============================================================"

  # 2.1 Snapshot BEFORE enabling
  $orig4 = Print-WinInet4 "BEFORE_ENABLE"

  # Launch real driveshift-app.exe
  $appProc = Start-Process -FilePath $ExePath -WorkingDirectory (Split-Path $ExePath) -PassThru
  Write-Host ("APP_LAUNCHED_1 PID=" + $appProc.Id)
  $sess1 = Wait-IpcSession -TargetPid $appProc.Id

  # Enable Local Filtering Proxy + WinINET System Proxy (non-interactive CA for crash test)
  $enResp = Invoke-AntiAdsIpc -Session $sess1 -Op "antiads_enable" -PayloadObj @{
    options = @{
      enableLayerA      = $true
      enableLayerB      = $true
      applySystemDns    = $true
      allowUac          = $false
      enableLocalProxy  = $true
      applySystemProxy  = $true
      enableYoutubeMitm = $false
      installYoutubeCa  = $false
    }
  }
  if (-not $enResp.ok) {
    throw ("antiads_enable failed: " + ($enResp | ConvertTo-Json -Compress))
  }
  Write-Host ("ENABLE_OK=" + $enResp.ok + " MASTER=" + $enResp.value.status.master + " PROXY_ADDR=" + $enResp.value.status.proxy_addr + " SELF_TEST=" + $enResp.value.status.proxy_self_test.passed)
  if ($enResp.value.inventory.tier1_enforceability) {
    Write-Host ("RUNTIME_TIER1_ENFORCEABLE=" + $enResp.value.inventory.tier1_enforceability.rules_enforceable_at_tier1 + " / TOTAL=" + $enResp.value.inventory.tier1_enforceability.rules_total)
  }

  # 2.2 Verify WAL exists BEFORE kill + 2.4 ProxyOverride contains ;<local>
  $walExistsBefore = Test-Path $walFile
  Write-Host ("WAL_EXISTS_WHILE_ON=" + $walExistsBefore)
  if ($walExistsBefore) {
    Write-Host ("WAL_CONTENT=" + (Get-Content $walFile -Raw).Trim())
  }
  $on4 = Print-WinInet4 "WHILE_ON"
  $hasSemicolonLocal = $on4.ProxyOverride -like "*;<local>*"
  Write-Host ("PROXY_OVERRIDE_HAS_SEMICOLON_LOCAL=" + $hasSemicolonLocal)

  # 2.3 Hard-kill with taskkill /F /PID
  Write-Host ("RUNNING: taskkill /F /PID " + $appProc.Id)
  & taskkill.exe /F /PID $appProc.Id
  Write-Host ("TASKKILL_EXIT=" + $LASTEXITCODE)
  Start-Sleep -Milliseconds 600

  $afterCrash4 = Print-WinInet4 "AFTER_TASKKILL_CRASH"
  Write-Host ("WAL_EXISTS_AFTER_CRASH=" + (Test-Path $walFile))
  $stuckDuringCrash = ($afterCrash4.ProxyEnable -eq 1) -and ($afterCrash4.ProxyServer -eq $on4.ProxyServer)
  Write-Host ("CONFIRMED_PROXY_STILL_SET_AFTER_TASKKILL=" + $stuckDuringCrash)

  # Relaunch app -> must auto-recover all 4 WinINET values from WAL!
  $appProc = Start-Process -FilePath $ExePath -WorkingDirectory (Split-Path $ExePath) -PassThru
  Write-Host ("APP_RELAUNCHED_2 PID=" + $appProc.Id)
  $sess2 = Wait-IpcSession -TargetPid $appProc.Id
  Start-Sleep -Milliseconds 500

  $afterRelaunch4 = Print-WinInet4 "AFTER_RELAUNCH_RECOVERY"
  Write-Host ("WAL_EXISTS_AFTER_RELAUNCH=" + (Test-Path $walFile))

  $c2ExactMatch = (
    ($afterRelaunch4.ProxyEnable -eq $orig4.ProxyEnable) -and
    ($afterRelaunch4.ProxyServer -eq $orig4.ProxyServer) -and
    ($afterRelaunch4.ProxyOverride -eq $orig4.ProxyOverride) -and
    ($afterRelaunch4.AutoConfigURL -eq $orig4.AutoConfigURL)
  )
  Write-Host ("C2_4_VALUES_EXACT_RESTORE=" + $c2ExactMatch)

  # Verify real Chrome can load https://example.com/ with HTTP 200 after recovery!
  $chromeCheckCode = @'
const { spawn, execSync } = require("node:child_process");
(async () => {
  const port = 9610;
  const ud = process.argv[2];
  const proc = spawn("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe", [
    `--user-data-dir=${ud}`, `--remote-debugging-port=${port}`,
    "--no-first-run", "--no-default-browser-check", "--headless=new", "about:blank"
  ], { stdio: "ignore" });
  try {
    let target = null;
    for (let i = 0; i < 40; i++) {
      try {
        const r = await fetch(`http://127.0.0.1:${port}/json/list`);
        const list = await r.json();
        target = list.find(t => t.type === "page");
        if (target) break;
      } catch {}
      await new Promise(r => setTimeout(r, 250));
    }
    const ws = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
    let id = 1; const pending = new Map(); let docStatus = 0;
    ws.onmessage = (ev) => {
      const m = JSON.parse(ev.data.toString());
      if (m.id && pending.has(m.id)) { pending.get(m.id)(m.result); pending.delete(m.id); }
      if (m.method === "Network.responseReceived" && m.params.type === "Document" && !docStatus) {
        docStatus = m.params.response.status;
      }
    };
    const send = (method, params={}) => new Promise(res => { const i = id++; pending.set(i, res); ws.send(JSON.stringify({id:i,method,params})); });
    await send("Page.enable"); await send("Network.enable");
    await send("Page.navigate", { url: "https://example.com/" });
    for (let i = 0; i < 40 && !docStatus; i++) await new Promise(r => setTimeout(r, 250));
    console.log("CHROME_POST_RECOVERY_EXAMPLE_COM_STATUS=" + docStatus);
    ws.close();
  } finally {
    try { execSync(`taskkill /PID ${proc.pid} /T /F`, { stdio: "ignore" }); } catch {}
  }
})();
'@
  [System.IO.File]::WriteAllText($jsC2, $chromeCheckCode, (New-Object System.Text.UTF8Encoding($false)))
  & node $jsC2 "$tempUd-c2"

  Write-Host ""
  Write-Host "============================================================"
  Write-Host "=== C7: WARP CO-OWNERSHIP WITH WININET PROXY ==="
  Write-Host "============================================================"
  # Re-enable proxy cleanly on PID 2
  $en2 = Invoke-AntiAdsIpc -Session $sess2 -Op "antiads_enable" -PayloadObj @{
    options = @{
      enableLayerA      = $true
      enableLayerB      = $true
      applySystemDns    = $true
      allowUac          = $false
      enableLocalProxy  = $true
      applySystemProxy  = $true
      enableYoutubeMitm = $false
      installYoutubeCa  = $false
    }
  }
  if (-not $en2.ok) {
    throw ("antiads_enable #2 failed: " + ($en2 | ConvertTo-Json -Compress))
  }
  Write-Host ("RE_ENABLED PROXY=" + $en2.value.status.proxy_addr + " WARP_DETECTED_INITIAL=" + $en2.value.status.warp_detected)
  $wBefore = Print-WinInet4 "WARP_BEFORE_DISCONNECT"

  Write-Host "RUNNING: warp-cli disconnect"
  & warp-cli disconnect | Out-Null
  Start-Sleep -Seconds 4
  Write-Host ("WARP_STATUS_AFTER_DISCONNECT=" + ((& warp-cli status) -join " | "))
  $wDisc = Print-WinInet4 "WARP_AFTER_DISCONNECT"
  $stDisc = Invoke-AntiAdsIpc -Session $sess2 -Op "antiads_status" -PayloadObj @{}
  Write-Host ("APP_STATUS_AFTER_WARP_DISCONNECT: warp_detected=" + $stDisc.value.warp_detected + " proxy_state=" + $stDisc.value.proxy_state)

  Write-Host "RUNNING: warp-cli connect"
  & warp-cli connect | Out-Null
  Start-Sleep -Seconds 7
  Write-Host ("WARP_STATUS_AFTER_CONNECT=" + ((& warp-cli status) -join " | "))
  $wConn = Print-WinInet4 "WARP_AFTER_CONNECT"
  $stConn = Invoke-AntiAdsIpc -Session $sess2 -Op "antiads_status" -PayloadObj @{}
  Write-Host ("APP_STATUS_AFTER_WARP_CONNECT: warp_detected=" + $stConn.value.warp_detected + " proxy_state=" + $stConn.value.proxy_state)

  $c7Preserved = (
    ($wDisc.ProxyEnable -eq 1) -and ($wDisc.ProxyServer -eq $wBefore.ProxyServer) -and
    ($wConn.ProxyEnable -eq 1) -and ($wConn.ProxyServer -eq $wBefore.ProxyServer)
  )
  Write-Host ("C7_PROXY_PRESERVED_ACROSS_WARP=" + $c7Preserved)

  Write-Host ""
  Write-Host "============================================================"
  Write-Host "=== C4: QUIC / H3 & UDP:443 CHECK DURING ${VideoDurationSeconds}s YOUTUBE VIDEO ==="
  Write-Host "============================================================"
  $ytCdpCode = @'
const { spawn, execSync } = require("node:child_process");
(async () => {
  const port = 9611;
  const ud = process.argv[2];
  const durationSec = parseInt(process.argv[3] || "300", 10);
  const proxyPort = parseInt(process.argv[4] || "49217", 10);
  const appPid = parseInt(process.argv[5] || "0", 10);

  // IMPORTANT: NO --disable-quic flag! Testing real consumer Chrome behavior under WinINET Proxy!
  const proc = spawn("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe", [
    `--user-data-dir=${ud}`,
    `--remote-debugging-port=${port}`,
    "--no-first-run",
    "--no-default-browser-check",
    "--autoplay-policy=no-user-gesture-required",
    "--disable-background-timer-throttling",
    "--disable-renderer-backgrounding",
    "--disable-backgrounding-occluded-windows",
    "--mute-audio",
    "--headless=new",
    "--window-size=1280,720",
    "about:blank"
  ], { stdio: "ignore" });

  let ws = null;
  try {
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
    if (!target) throw new Error("Chrome CDP not ready");
    ws = new WebSocket(target.webSocketDebuggerUrl);
    await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });

    let id = 1;
    const pending = new Map();
    const protoCounts = {};
    let h3Count = 0;
    let blockedAdReqs = 0;
    let totalReqs = 0;

    ws.onmessage = (ev) => {
      const m = JSON.parse(ev.data.toString());
      if (m.id && pending.has(m.id)) {
        pending.get(m.id)(m.result);
        pending.delete(m.id);
      } else if (m.method === "Network.responseReceived") {
        totalReqs++;
        const proto = (m.params.response?.protocol || "unknown").toLowerCase();
        protoCounts[proto] = (protoCounts[proto] || 0) + 1;
        if (proto.includes("h3") || proto.includes("quic")) {
          h3Count++;
        }
      } else if (m.method === "Network.loadingFailed") {
        const errText = m.params.errorText || "";
        if (errText.includes("ERR_TUNNEL_CONNECTION_FAILED") || errText.includes("ERR_FAILED")) {
          blockedAdReqs++;
        }
      }
    };
    const send = (method, params={}) => new Promise((res, rej) => {
      const i = id++;
      const t = setTimeout(() => { pending.delete(i); rej(new Error("timeout " + method)); }, 15000);
      pending.set(i, (v) => { clearTimeout(t); res(v); });
      ws.send(JSON.stringify({ id: i, method, params }));
    });

    await send("Page.enable");
    await send("Network.enable");
    await send("Runtime.enable");
    await send("Page.navigate", { url: "https://www.youtube.com/watch?v=aqz-KE-bpKQ" });

    for (let i = 0; i < 40; i++) {
      const hasVid = (await send("Runtime.evaluate", {
        returnByValue: true,
        expression: "Boolean(document.querySelector('video'))"
      }))?.result?.value;
      if (hasVid) break;
      await new Promise(r => setTimeout(r, 500));
    }
    await send("Runtime.evaluate", {
      expression: "(() => { const v = document.querySelector('video'); if (v) { v.muted = true; v.play().catch(()=>{}); } })()"
    });

    const startTs = Date.now();
    let maxTcpToProxy = 0;
    let maxProxyOutbound443 = 0;
    let maxTcpDirect443 = 0;
    let maxUdp443 = 0;
    let maxChromeUdpNonMdns = 0;
    let lastNetstatSample = "";
    let lastUdpSample = "";
    let lastVidTime = 0;

    while ((Date.now() - startTs) < durationSec * 1000) {
      await new Promise(r => setTimeout(r, 10000));
      const vidState = (await send("Runtime.evaluate", {
        returnByValue: true,
        expression: `(() => {
          const v = document.querySelector('video');
          if (!v) return { exists: false };
          if (v.paused) v.play().catch(()=>{});
          const adShowing = Boolean(document.querySelector('.ad-showing'));
          return { exists: true, t: Number(v.currentTime.toFixed(1)), dur: Number((v.duration||0).toFixed(1)), paused: v.paused, rs: v.readyState, ad: adShowing };
        })()`
      }))?.result?.value;
      if (vidState?.t) lastVidTime = vidState.t;

      // Walk full process tree under proc.pid (includes NetworkService utility child PID!)
      let chromePids = new Set([proc.pid]);
      try {
        const rawTree = execSync(`powershell -NoProfile -Command "Get-CimInstance Win32_Process -Filter \\"Name='chrome.exe'\\" | ForEach-Object { '{0},{1}' -f $_.ProcessId, $_.ParentProcessId }"`, { encoding: "utf8" });
        const edges = rawTree.split(/\r?\n/).map(l => l.trim().split(",")).filter(p => p.length === 2).map(([c, p]) => [parseInt(c, 10), parseInt(p, 10)]).filter(([c, p]) => !Number.isNaN(c) && !Number.isNaN(p));
        let added = true;
        while (added) {
          added = false;
          for (const [child, parent] of edges) {
            if (chromePids.has(parent) && !chromePids.has(child)) {
              chromePids.add(child);
              added = true;
            }
          }
        }
      } catch {}

      const ns = execSync("netstat -ano", { encoding: "utf8" });
      let tcpProxy = 0;
      let proxyOut443 = 0;
      let tcpDirect443 = 0;
      let udp443 = 0;
      let chromeUdpNonMdns = 0;
      const sampleLines = [];
      const udpLines = [];

      for (const raw of ns.split(/\r?\n/)) {
        const line = raw.trim();
        if (!line) continue;
        const cols = line.split(/\s+/);
        const proto = cols[0];
        const pid = parseInt(cols[cols.length - 1], 10);
        if (proto === "TCP" && appPid > 0 && pid === appPid) {
          const remote = cols[2] || "";
          if (remote.endsWith(":443")) {
            proxyOut443++;
            if (sampleLines.length < 12) sampleLines.push("PROXY_OUT: " + line);
          }
        }
        if (!chromePids.has(pid)) continue;
        if (proto === "TCP") {
          const remote = cols[2] || "";
          if (remote === `127.0.0.1:${proxyPort}`) {
            tcpProxy++;
            if (sampleLines.length < 12) sampleLines.push("CHROME_TO_PROXY: " + line);
          } else if (remote.endsWith(":443") && !remote.startsWith("127.0.0.1:")) {
            tcpDirect443++;
            sampleLines.push("DIRECT443! " + line);
          }
        } else if (proto === "UDP") {
          const local = cols[1] || "";
          const remote = cols[2] || "";
          if (!local.endsWith(":5353")) {
            chromeUdpNonMdns++;
            if (udpLines.length < 6) udpLines.push("CHROME_UDP: " + line);
          }
          if (remote.endsWith(":443") || local.endsWith(":443")) {
            udp443++;
            udpLines.push("UDP443! " + line);
          }
        }
      }

      if (tcpProxy > maxTcpToProxy) maxTcpToProxy = tcpProxy;
      if (proxyOut443 > maxProxyOutbound443) maxProxyOutbound443 = proxyOut443;
      if (tcpDirect443 > maxTcpDirect443) maxTcpDirect443 = tcpDirect443;
      if (udp443 > maxUdp443) maxUdp443 = udp443;
      if (chromeUdpNonMdns > maxChromeUdpNonMdns) maxChromeUdpNonMdns = chromeUdpNonMdns;
      if (sampleLines.length > 0) lastNetstatSample = sampleLines.join("\n");
      if (udpLines.length > 0) lastUdpSample = udpLines.join("\n");

      const elapsed = Math.round((Date.now() - startTs) / 1000);
      console.log(`[t=${elapsed}s] pids=${chromePids.size} video_t=${lastVidTime}/${vidState?.dur ?? 0}s ad=${vidState?.ad} paused=${vidState?.paused} tcp_to_proxy=${tcpProxy} proxy_out_443=${proxyOut443} tcp_direct_443=${tcpDirect443} udp_443=${udp443} chrome_udp_non_mdns=${chromeUdpNonMdns} h3_responses=${h3Count}`);
    }

    console.log("=== C4 FINAL SUMMARY ===");
    console.log("VIDEO_TIME_REACHED_SEC=" + lastVidTime);
    console.log("MAX_TCP_TO_PROXY_49217=" + maxTcpToProxy);
    console.log("MAX_PROXY_OUTBOUND_TCP_443=" + maxProxyOutbound443);
    console.log("MAX_TCP_DIRECT_443_BYPASS=" + maxTcpDirect443);
    console.log("NETSTAT_UDP_443=" + maxUdp443);
    console.log("MAX_CHROME_UDP_NON_MDNS=" + maxChromeUdpNonMdns);
    console.log("CHROME_CDP_H3_QUIC_RESPONSES=" + h3Count);
    console.log("CHROME_CDP_PROTOCOLS=" + JSON.stringify(protoCounts));
    console.log("CHROME_CDP_TOTAL_RESPONSES=" + totalReqs + " BLOCKED_OR_TUNNEL_FAIL=" + blockedAdReqs);
    console.log("NETSTAT_SAMPLE:\n" + lastNetstatSample);
    if (lastUdpSample) console.log("UDP_SAMPLE:\n" + lastUdpSample);
  } finally {
    try { ws?.close(); } catch {}
    try { execSync(`taskkill /PID ${proc.pid} /T /F`, { stdio: "ignore" }); } catch {}
  }
})();
'@
  [System.IO.File]::WriteAllText($jsC4, $ytCdpCode, (New-Object System.Text.UTF8Encoding($false)))
  $proxyPort = 49217
  if ($en2.value.status.proxy_addr -match ":(\d+)$") { $proxyPort = [int]$Matches[1] }
  & node $jsC4 "$tempUd-c4" "$VideoDurationSeconds" "$proxyPort" "$($appProc.Id)"

  # Read live proxy stats after 5-min YouTube video!
  $stAfterYt = Invoke-AntiAdsIpc -Session $sess2 -Op "antiads_status" -PayloadObj @{}
  Write-Host ("PROXY_STATS_AFTER_5MIN_YT=" + ($stAfterYt.value.proxy_stats | ConvertTo-Json -Compress))

  # Cleanly disable before CA check
  $disResp = Invoke-AntiAdsIpc -Session $sess2 -Op "antiads_disable" -PayloadObj @{ options = @{ allowUac = $false } }
  Write-Host ("DISABLE_OK=" + $disResp.ok + " MASTER=" + $disResp.value.status.master)
  Print-WinInet4 "AFTER_CLEAN_DISABLE"

  Write-Host ""
  Write-Host "============================================================"
  Write-Host "=== C6 (4.2 & 4.3): CA HYGIENE CHECKS ==="
  Write-Host "============================================================"
  $myKeys = @(Get-ChildItem Cert:\CurrentUser\My | Where-Object { $_.HasPrivateKey -and $_.Subject -like "*DriveShift*" })
  Write-Host ("CERT_CURRENTUSER_MY_DRIVESHIFT_WITH_PRIVATEKEY_COUNT=" + $myKeys.Count)

  Stop-AllDriveShift
  $uninstProc = Start-Process -FilePath $ExePath -ArgumentList "--antiads-uninstall-cleanup" -Wait -PassThru -NoNewWindow
  Write-Host ("UNINSTALL_CLEANUP_EXIT=" + $uninstProc.ExitCode)
  $rootEntries = @(Get-ChildItem Cert:\CurrentUser\Root | Where-Object { $_.Subject -like "*DriveShift*" })
  Write-Host ("CERT_CURRENTUSER_ROOT_DRIVESHIFT_AFTER_UNINSTALL_COUNT=" + $rootEntries.Count)
  Write-Host ("VERIFY_P08_DONE=1")
} finally {
  Stop-AllDriveShift
  Remove-Item -Path "$tempUd*",$jsC2,$jsC4 -Recurse -Force -ErrorAction SilentlyContinue
}

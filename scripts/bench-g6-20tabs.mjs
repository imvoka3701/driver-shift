#!/usr/bin/env node
/**
 * DriveShift Anti-Ads — Phase G6 / A9 Real-App 5-Minute 20-Tab Footprint Benchmark.
 *
 * Measures REAL `D:\DriverShift\target\release\driveshift-app.exe` WorkingSet, PeakWorkingSet,
 * and PrivateMemorySize64 when Layer A + B are ON vs OFF over 5 full minutes (300s) with 20 real
 * Microsoft Edge tabs open + continuous live DNS queries against 127.0.0.1:53.
 *
 * Rules honored:
 *  - L11: Real `driveshift-app.exe` PID + exe path + timestamp.
 *  - L12: Kills ONLY recorded PIDs (never global taskkill /IM).
 *  - L13: Starts with Layer B OFF; enables via explicit IPC `antiads_enable`.
 */
import fs from "node:fs";
import path from "node:path";
import os from "node:os";
import net from "node:net";
import dgram from "node:dgram";
import { spawn, execFileSync } from "node:child_process";

const APP_EXE = "D:\\DriverShift\\target\\release\\driveshift-app.exe";
const EDGE_EXE = "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const EXT_DIR = "D:\\DriverShift\\extensions\\antiads-chromium";
const OUT_PATH = "D:\\DriverShift\\dist\\phase-g\\g6_20tabs_5min.json";
const IPC_SESSION_FILE = path.join(
  process.env.APPDATA || path.join(os.homedir(), "AppData", "Roaming"),
  "DriveShift",
  "antiads",
  "ipc_session.json"
);
const CDP_PORT = 9426;
const SOAK_SECONDS = 300;
const SAMPLE_INTERVAL_S = 30;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const TWENTY_TAB_URLS = [
  "https://dantri.com.vn/",
  "https://kenh14.vn/",
  "https://vnexpress.net/",
  "https://tinhte.vn/",
  "https://www.youtube.com/watch?v=0e3GPea1Tyg",
  "https://www.youtube.com/results?search_query=laptop+gaming",
  "https://github.com/rust-lang/rust",
  "https://en.wikipedia.org/wiki/Domain_Name_System",
  "https://en.wikipedia.org/wiki/Ad_blocking",
  "https://developer.mozilla.org/en-US/docs/Web/API/Fetch_API",
  "https://www.rust-lang.org/",
  "https://tauri.app/",
  "https://news.ycombinator.com/",
  "https://stackoverflow.com/questions",
  "https://www.cloudflare.com/",
  "https://shopee.vn/",
  "https://tiki.vn/",
  "https://example.com/",
  "https://httpbin.org/html",
  "https://www.iana.org/domains/reserved",
];

function getProcMemMb(pid) {
  const out = execFileSync(
    "powershell.exe",
    [
      "-NoProfile",
      "-Command",
      `$p = Get-Process -Id ${pid} -ErrorAction Stop; [PSCustomObject]@{ ws=[math]::Round($p.WorkingSet64/1MB,2); peak=[math]::Round($p.PeakWorkingSet64/1MB,2); priv=[math]::Round($p.PrivateMemorySize64/1MB,2) } | ConvertTo-Json -Compress`,
    ],
    { encoding: "utf8" }
  ).trim();
  return JSON.parse(out);
}

function ipcCall(session, op, payload = {}) {
  return new Promise((resolve, reject) => {
    const [host, portStr] = session.addr.split(":");
    const sock = net.createConnection({ host, port: Number(portStr) });
    let buf = "";
    const timer = setTimeout(() => {
      sock.destroy();
      reject(new Error(`IPC timeout for ${op}`));
    }, 30000);
    sock.on("connect", () => {
      sock.write(JSON.stringify({ token: session.token, op, payload }) + "\n");
    });
    sock.on("data", (chunk) => {
      buf += chunk.toString("utf8");
      const nl = buf.indexOf("\n");
      if (nl >= 0) {
        clearTimeout(timer);
        sock.end();
        try {
          resolve(JSON.parse(buf.slice(0, nl)));
        } catch (e) {
          reject(e);
        }
      }
    });
    sock.on("error", (err) => {
      clearTimeout(timer);
      reject(err);
    });
  });
}

async function waitForAppIpc(expectedPid) {
  for (let i = 0; i < 60; i += 1) {
    try {
      const raw = fs.readFileSync(IPC_SESSION_FILE, "utf8").replace(/^\uFEFF/, "");
      const s = JSON.parse(raw);
      if (s.pid === expectedPid) {
        const pong = await ipcCall(s, "ping");
        if (pong && pong.ok) return s;
      }
    } catch {}
    await sleep(300);
  }
  throw new Error(`Timed out waiting for driveshift-app IPC (pid=${expectedPid})`);
}

function buildDnsQueryA(domain) {
  const id = Math.floor(Math.random() * 65535);
  const parts = domain.split(".").filter(Boolean);
  const labels = [];
  for (const p of parts) {
    const b = Buffer.from(p, "ascii");
    labels.push(Buffer.from([b.length]), b);
  }
  labels.push(Buffer.from([0]));
  const qname = Buffer.concat(labels);
  const hdr = Buffer.alloc(12);
  hdr.writeUInt16BE(id, 0);
  hdr.writeUInt16BE(0x0100, 2); // RD=1
  hdr.writeUInt16BE(1, 4); // QDCOUNT=1
  const tail = Buffer.alloc(4);
  tail.writeUInt16BE(1, 0); // QTYPE=A
  tail.writeUInt16BE(1, 2); // QCLASS=IN
  return Buffer.concat([hdr, qname, tail]);
}

function udpDnsQueryA(domain, server = "127.0.0.1", port = 53) {
  return new Promise((resolve) => {
    const sock = dgram.createSocket("udp4");
    const msg = buildDnsQueryA(domain);
    const timer = setTimeout(() => {
      try { sock.close(); } catch {}
      resolve({ ok: false, error: "timeout" });
    }, 2000);
    sock.once("message", (buf) => {
      clearTimeout(timer);
      try { sock.close(); } catch {}
      const rcode = buf.length >= 4 ? buf[3] & 0x0f : -1;
      const ancount = buf.length >= 8 ? buf.readUInt16BE(6) : 0;
      let last4 = null;
      if (ancount >= 1 && buf.length >= 4) {
        last4 = `${buf[buf.length - 4]}.${buf[buf.length - 3]}.${buf[buf.length - 2]}.${buf[buf.length - 1]}`;
      }
      resolve({ ok: true, rcode, ancount, last4 });
    });
    sock.send(msg, port, server, (err) => {
      if (err) {
        clearTimeout(timer);
        try { sock.close(); } catch {}
        resolve({ ok: false, error: err.message });
      }
    });
  });
}

async function waitForEdgeCdp(port) {
  for (let i = 0; i < 60; i += 1) {
    try {
      const r = await fetch(`http://127.0.0.1:${port}/json/version`);
      if (r.ok) return await r.json();
    } catch {}
    await sleep(250);
  }
  throw new Error("Edge CDP timeout");
}

function killPidTree(pid) {
  if (!pid) return;
  try {
    execFileSync("taskkill.exe", ["/PID", String(pid), "/T", "/F"], { stdio: "ignore" });
  } catch {}
}

async function main() {
  fs.mkdirSync(path.dirname(OUT_PATH), { recursive: true });
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), "ds-g6-20tabs-"));
  let appProc = null;
  let edgeProc = null;

  try {
    // 1. Spawn real DriveShift desktop app (Layer A+B start OFF per L13)
    const appLogFd = fs.openSync(path.join(path.dirname(OUT_PATH), "g6_app_stderr.log"), "w");
    appProc = spawn(APP_EXE, [], { stdio: ["ignore", appLogFd, appLogFd], detached: false });
    let appExitInfo = null;
    appProc.on("exit", (code, sig) => {
      appExitInfo = { code, sig, at: new Date().toISOString() };
      console.error("APP_EXITED_UNEXPECTEDLY:", JSON.stringify(appExitInfo));
    });
    const session = await waitForAppIpc(appProc.pid);
    await sleep(3000);

    // 2. Spawn real Edge with 20 real tabs open
    edgeProc = spawn(
      EDGE_EXE,
      [
        `--user-data-dir=${profile}`,
        `--remote-debugging-port=${CDP_PORT}`,
        "--no-first-run",
        "--no-default-browser-check",
        "--mute-audio",
        "--disable-backgrounding-occluded-windows",
        "--disable-features=CalculateNativeWinOcclusion",
        `--disable-extensions-except=${EXT_DIR}`,
        `--load-extension=${EXT_DIR}`,
        TWENTY_TAB_URLS[0],
      ],
      { stdio: "ignore" }
    );
    const edgeVer = await waitForEdgeCdp(CDP_PORT);
    for (let i = 1; i < TWENTY_TAB_URLS.length; i += 1) {
      await fetch(`http://127.0.0.1:${CDP_PORT}/json/new?${encodeURIComponent(TWENTY_TAB_URLS[i])}`, {
        method: "PUT",
      }).catch(() => {});
      await sleep(250);
    }
    await sleep(6000);
    const openTargetsOff = (await (await fetch(`http://127.0.0.1:${CDP_PORT}/json/list`)).json()).filter(
      (t) => t.type === "page"
    );

    // Sample OFF baseline with 20 tabs open
    const statusOff = await ipcCall(session, "antiads_status");
    const memOff = getProcMemMb(appProc.pid);

    // 3. Enable Layer A + Layer B inside the real app process (non-admin applySystemDns=false)
    const enableRes = await ipcCall(session, "antiads_enable", {
      options: {
        enableLayerA: true,
        enableLayerB: true,
        applySystemDns: false,
        allowUac: false,
      },
    });
    if (!enableRes.ok) {
      throw new Error(`antiads_enable failed: ${JSON.stringify(enableRes)}`);
    }
    const inv = (await ipcCall(session, "antiads_inventory")).value;
    const memOnStart = getProcMemMb(appProc.pid);

    // 4. 5-minute (300s) sustained soak sampling every 30s + live Layer B UDP queries
    const samples = [];
    let dnsQueriesSent = 0;
    let dnsBlockedHits = 0;
    let dnsAllowedHits = 0;
    const t0 = Date.now();

    for (let elapsed = 0; elapsed <= SOAK_SECONDS; elapsed += SAMPLE_INTERVAL_S) {
      if (elapsed > 0) {
        const targetMs = t0 + elapsed * 1000;
        const waitMs = targetMs - Date.now();
        if (waitMs > 0) await sleep(waitMs);
      }
      // Exercise Layer B live on 127.0.0.1:53 each tick
      const qBlk = await udpDnsQueryA("ad.doubleclick.net");
      const qBlkVn = await udpDnsQueryA("logsbin.dantri.com.vn");
      const qAllow = await udpDnsQueryA("dantri.com.vn");
      dnsQueriesSent += 3;
      if (qBlk.ok && qBlk.last4 === "0.0.0.0") dnsBlockedHits += 1;
      if (qBlkVn.ok && qBlkVn.last4 === "0.0.0.0") dnsBlockedHits += 1;
      if (qAllow.ok && qAllow.last4 && qAllow.last4 !== "0.0.0.0") dnsAllowedHits += 1;

      const mem = getProcMemMb(appProc.pid);
      const pagesNow = (await (await fetch(`http://127.0.0.1:${CDP_PORT}/json/list`)).json()).filter(
        (t) => t.type === "page"
      ).length;
      const sample = {
        elapsed_s: Math.round((Date.now() - t0) / 1000),
        ws_mb: mem.ws,
        peak_mb: mem.peak,
        priv_mb: mem.priv,
        edge_open_tabs: pagesNow,
        dns_blk_last4: qBlk.last4,
        dns_vn_blk_last4: qBlkVn.last4,
        dns_allow_last4: qAllow.last4,
      };
      samples.push(sample);
      console.log(
        `[G6 t=${String(sample.elapsed_s).padStart(3)}s] WS=${mem.ws}MB Peak=${mem.peak}MB Priv=${mem.priv}MB tabs=${pagesNow} dns=(${qBlk.last4}/${qBlkVn.last4}/${qAllow.last4})`
      );
    }

    const memOnEnd = samples[samples.length - 1];
    const report = {
      timestamp: new Date().toISOString(),
      app_pid: appProc.pid,
      app_exe: APP_EXE,
      edge_pid: edgeProc.pid,
      edge_browser: edgeVer.Browser,
      edge_tabs_opened_off: openTargetsOff.length,
      soak_duration_s: SOAK_SECONDS,
      off_status_master: statusOff.value?.master,
      off_memory_mb: memOff,
      on_start_memory_mb: memOnStart,
      on_end_memory_mb: { ws: memOnEnd.ws_mb, peak: memOnEnd.peak_mb, priv: memOnEnd.priv_mb },
      delta_on_end_vs_off_mb: {
        ws: Number((memOnEnd.ws_mb - memOff.ws).toFixed(2)),
        peak: Number((memOnEnd.peak_mb - memOff.peak).toFixed(2)),
        priv: Number((memOnEnd.priv_mb - memOff.priv).toFixed(2)),
      },
      drift_over_5min_mb: {
        ws: Number((memOnEnd.ws_mb - memOnStart.ws).toFixed(2)),
        priv: Number((memOnEnd.priv_mb - memOnStart.priv).toFixed(2)),
      },
      dns_soak_checks: {
        sent: dnsQueriesSent,
        blocked_hits: dnsBlockedHits,
        allowed_hits: dnsAllowedHits,
      },
      inventory: {
        rules_formula: inv.rules_formula,
        rules_loaded_total: inv.rules_loaded_total,
        rules_planned_total: inv.rules_planned_total,
        rules_match_inventory: inv.rules_match_inventory,
        layer_a_list_path: inv.layer_a_list_path,
        layer_a_valid_rules: inv.layer_a_stats?.valid_rule_count,
        layer_b_list_path: inv.layer_b_list_path,
        layer_b_unique_domains: inv.layer_b_unique_domains,
        layer_b_hickory_entries: inv.layer_b_hickory_entries,
        layer_b_silent_drops: inv.layer_b_silent_drops,
      },
      samples,
    };

    fs.writeFileSync(OUT_PATH, JSON.stringify(report, null, 2));
    console.log("\n=== G6 5-MIN 20-TAB SUMMARY ===");
    console.log(JSON.stringify({ ...report, samples: `${samples.length} ticks` }, null, 2));

    // Disable cleanly before exit
    await ipcCall(session, "antiads_disable", { options: { allowUac: false } }).catch(() => {});
  } finally {
    if (edgeProc) killPidTree(edgeProc.pid);
    if (appProc) killPidTree(appProc.pid);
    await sleep(600);
    try { fs.rmSync(profile, { recursive: true, force: true }); } catch {}
  }
}

main().catch((e) => {
  console.error("G6_BENCH_FATAL:", e);
  process.exit(1);
});

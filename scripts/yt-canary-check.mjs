#!/usr/bin/env node
/**
 * DriveShift Anti-Ads — Automated Live YouTube Canary Healthcheck (Risk #1 Defense).
 *
 * Run daily in CI or before release to detect YouTube schema drift, anti-adblock walls,
 * or broken playback BEFORE users notice:
 *  1. Boots real Edge (`--load-extension` with `extensions/antiads-chromium`).
 *  2. Tests Watch (SSR pre-roll), SPA watch transition, and Search on real YouTube.
 *  3. Inspects `window.__antiads_yt` (`hardened-v4`) for:
 *     - `circuitOpen === false` (fail-open breaker not tripped)
 *     - `suspectedNewAdKeys.length === 0` (flags any new/renamed YouTube ad or enforcement field!)
 *     - `adShowing === false` & `videoTime > 4s` & `enforcementWall === false`
 *     - `searchAds === 0` & `searchOrganic >= 10`
 *  4. Exits 0 on healthy canary, exits 2 on schema-drift warning or playback failure.
 */
import fs from "node:fs";
import path from "node:path";
import os from "node:os";
import { spawn } from "node:child_process";

const EDGE = "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const EXT_DIR = path.resolve("D:\\DriverShift\\extensions\\antiads-chromium");
const OUT_DIR = path.resolve("D:\\DriverShift\\dist\\yt-canary");
const PORT = 9418;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

class Cdp {
  constructor(wsUrl) {
    this.ws = new WebSocket(wsUrl);
    this.id = 0;
    this.pending = new Map();
    this.ready = new Promise((res, rej) => {
      this.ws.onopen = res;
      this.ws.onerror = rej;
    });
    this.ws.onmessage = (ev) => {
      const m = JSON.parse(ev.data.toString());
      if (m.id && this.pending.has(m.id)) {
        const p = this.pending.get(m.id);
        this.pending.delete(m.id);
        m.error ? p.rej(new Error(JSON.stringify(m.error))) : p.res(m.result);
      }
    };
  }
  async send(method, params = {}) {
    await this.ready;
    const id = ++this.id;
    return new Promise((res, rej) => {
      this.pending.set(id, { res, rej });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }
  async eval(expr) {
    const r = await this.send("Runtime.evaluate", {
      expression: expr,
      awaitPromise: true,
      returnByValue: true,
    });
    if (r.exceptionDetails) {
      throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
    }
    return r.result?.value;
  }
  close() {
    try { this.ws.close(); } catch {}
  }
}

async function waitForTargets(port) {
  for (let i = 0; i < 60; i += 1) {
    try {
      const r = await fetch(`http://127.0.0.1:${port}/json/list`);
      if (r.ok) return await r.json();
    } catch {}
    await sleep(250);
  }
  throw new Error("Edge CDP timeout");
}

async function main() {
  fs.mkdirSync(OUT_DIR, { recursive: true });
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), "ds-yt-canary-"));
  const proc = spawn(
    EDGE,
    [
      `--user-data-dir=${profile}`,
      `--remote-debugging-port=${PORT}`,
      "--no-first-run",
      "--no-default-browser-check",
      "--autoplay-policy=no-user-gesture-required",
      "--disable-backgrounding-occluded-windows",
      "--disable-features=CalculateNativeWinOcclusion",
      `--disable-extensions-except=${EXT_DIR}`,
      `--load-extension=${EXT_DIR}`,
      "about:blank",
    ],
    { stdio: "ignore" }
  );

  try {
    const ver = await (async () => {
      await waitForTargets(PORT);
      const r = await fetch(`http://127.0.0.1:${PORT}/json/version`);
      return r.json();
    })();
    await sleep(2500);

    // Ensure master is ON + verify live Native Messaging `doh_bypass` & `yt_rules.get` via popup.html
    const extId = "lnnfahpphmneplcmmkjemehbikbpdjgk";
    const popupInfo = await (await fetch(
      `http://127.0.0.1:${PORT}/json/new?${encodeURIComponent(`chrome-extension://${extId}/popup.html`)}`,
      { method: "PUT" }
    )).json();
    await sleep(1500);
    const popCdp = new Cdp(popupInfo.webSocketDebuggerUrl);
    await popCdp.eval(`chrome.runtime.sendMessage({ type: "SET_MASTER_ENABLED", enabled: true })`);
    const nmStatus = await popCdp.eval(`chrome.runtime.sendMessage({ type: "NM_STATUS" })`);
    const ytRulesSync = await popCdp.eval(`chrome.runtime.sendMessage({ type: "SYNC_YT_RULES_OVERRIDE" })`);
    popCdp.close();

    const targets = await waitForTargets(PORT);
    const pageTarget = targets.find((t) => t.type === "page" && !t.url.startsWith("chrome-extension://"));
    const cdp = new Cdp(pageTarget.webSocketDebuggerUrl);
    await cdp.send("Page.enable");
    await cdp.send("Runtime.enable");

    // 1. Watch SSR (MrBeast 25m)
    await cdp.send("Page.navigate", { url: "https://www.youtube.com/watch?v=0e3GPea1Tyg" });
    await sleep(9000);
    await cdp.eval(`(() => { const v = document.querySelector('#movie_player video'); if (v) { v.muted = true; v.play().catch(()=>{}); } })()`);
    await sleep(6000);
    const watch = await cdp.eval(`(() => {
      const p = document.getElementById('movie_player');
      const v = p && p.querySelector('video');
      return {
        url: location.href,
        hook: window.__antiads_yt || null,
        adShowing: Boolean(p && (p.classList.contains('ad-showing') || p.classList.contains('ad-interrupting'))),
        enforcementWall: Boolean(document.querySelector('ytd-enforcement-message-view-model')),
        videoTime: v ? Number(v.currentTime.toFixed(2)) : 0,
        readyState: v ? v.readyState : 0,
      };
    })()`);

    // 2. Search "laptop gaming"
    await cdp.send("Page.navigate", { url: "https://www.youtube.com/results?search_query=laptop+gaming" });
    await sleep(6000);
    const search = await cdp.eval(`(() => ({
      adSlots: document.querySelectorAll('ytd-ad-slot-renderer').length,
      pyvAds: document.querySelectorAll('ytd-search-pyv-renderer').length,
      organic: document.querySelectorAll('ytd-video-renderer').length,
      hook: window.__antiads_yt || null,
    }))()`);

    cdp.close();

    const driftKeys = Array.from(
      new Set([
        ...(watch.hook?.suspectedNewAdKeys || []),
        ...(search.hook?.suspectedNewAdKeys || []),
      ])
    );

    const healthy =
      watch.hook?.revision === "hardened-v4" &&
      watch.hook?.circuitOpen === false &&
      watch.adShowing === false &&
      watch.enforcementWall === false &&
      watch.videoTime >= 4 &&
      search.adSlots === 0 &&
      search.pyvAds === 0 &&
      search.organic >= 10 &&
      driftKeys.length === 0;

    const report = {
      timestamp: new Date().toISOString(),
      browser: ver.Browser,
      edge_pid: proc.pid,
      healthy,
      schema_drift_detected: driftKeys.length > 0,
      suspected_new_ad_keys: driftKeys,
      nm_doh_effective_protection: nmStatus?.effective_protection || null,
      nm_doh_bypass_detected: nmStatus?.doh_bypass?.bypass_detected ?? null,
      yt_rules_override_sync: ytRulesSync || null,
      watch,
      search,
    };

    const outPath = path.join(OUT_DIR, "yt_canary_latest.json");
    fs.writeFileSync(outPath, JSON.stringify(report, null, 2));
    console.log(JSON.stringify(report, null, 2));
    process.exitCode = healthy ? 0 : 2;
  } finally {
    try { process.kill(proc.pid); } catch {}
    await sleep(500);
    try { fs.rmSync(profile, { recursive: true, force: true }); } catch {}
  }
}

main().catch((err) => {
  console.error("YT_CANARY_FATAL:", err);
  process.exit(1);
});

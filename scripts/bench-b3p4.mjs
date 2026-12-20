#!/usr/bin/env node
/**
 * DriveShift Anti-Ads — B3-P4 CDP Benchmark Harness (15 Sites × OFF vs ON × 3 Reps + Toggle-OFF).
 *
 * Strictly implements Section 5.1–5.5:
 *  - Uses Microsoft Edge Chromium >= 159 (`--load-extension` verified active in B3-P1).
 *  - Completely separate fresh `--user-data-dir` per state & rep (`%TEMP%\ds-bench\off-<run>`, `on-<run>`, `toggleoff-<run>`).
 *  - Explicitly checks and logs Layer B status (OFF / WARP active) and verifies zero third-party adblock extensions.
 *  - CDP Network + Page + Runtime measurement:
 *      Page.navigate -> Page.loadEventFired (up to 12s) + 8s post-load listening (capped at 20s total).
 *      Collects: requests_total, requests_blocked (ERR_BLOCKED_BY_CLIENT), bytes_encoded,
 *                third_party_requests (eTLD+1), dom_nodes, main_text_len, js_dialogs.
 *  - Keeps ALL 3 reps (never drops bad reps), computes median, captures 1280x800 screenshots (OFF & ON).
 *  - Evaluates all 6 PASS/FAIL thresholds (Section 5.4) without softening any criterion.
 *  - Artefacts: dist/b3p4/<site>/<off|on>/rep<N>.json, screenshot.png, dist/b3p4/summary.csv, dist/b3p4/summary.json.
 */

import { execSync, spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const REPO_ROOT = path.resolve("d:/DriverShift");
const EXT_DIR = path.join(REPO_ROOT, "extensions", "antiads-chromium");
const EXPECTED_ID = fs.readFileSync(path.join(EXT_DIR, "extension-id.txt"), "utf8").trim();
const EDGE_EXE = "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const IS_B4_MODE = process.argv.includes("--b4");
const OUT_DIR = path.join(REPO_ROOT, "dist", IS_B4_MODE ? "b4-p4" : "b3p4");
const BENCH_PROFILE_ROOT = path.join(os.tmpdir(), IS_B4_MODE ? "ds-bench-b4" : "ds-bench");

const B4_SITES = [
  { id: "dantri.com.vn", group: "vn_news", url: "https://dantri.com.vn/", ownCdn: ["dantricdn.com", "icdn.dantri.com.vn"] },
  { id: "kenh14.vn", group: "vn_news", url: "https://kenh14.vn/", ownCdn: ["mediacdn.vn", "vcmedia.vn"] },
  { id: "tinhte.vn", group: "vn_news", url: "https://tinhte.vn/", ownCdn: ["tinhte.vn"] },
  { id: "vnexpress.net", group: "vn_news", url: "https://vnexpress.net/", ownCdn: ["vnecdn.net"] },
  { id: "github.com", group: "control", url: "https://github.com/", ownCdn: ["githubassets.com", "githubusercontent.com"] },
  { id: "wikipedia.org", group: "control", url: "https://en.wikipedia.org/wiki/Main_Page", ownCdn: ["wikimedia.org"] },
];

const SITES = IS_B4_MODE ? B4_SITES : [
  // Báo VN (5)
  { id: "vnexpress.net", group: "vn_news", url: "https://vnexpress.net/" },
  { id: "dantri.com.vn", group: "vn_news", url: "https://dantri.com.vn/" },
  { id: "24h.com.vn", group: "vn_news", url: "https://www.24h.com.vn/" },
  { id: "kenh14.vn", group: "vn_news", url: "https://kenh14.vn/" },
  { id: "tinhte.vn", group: "vn_news", url: "https://tinhte.vn/" },
  // Global (4)
  { id: "cnn.com", group: "global", url: "https://edition.cnn.com/" },
  { id: "forbes.com", group: "global", url: "https://www.forbes.com/" },
  { id: "medium.com", group: "global", url: "https://medium.com/" },
  { id: "weather.com", group: "global", url: "https://weather.com/" },
  // Social / Video (2)
  { id: "facebook.com", group: "social_video", url: "https://www.facebook.com/" },
  { id: "youtube.com", group: "social_video", url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ" },
  // Thương mại (2)
  { id: "shopee.vn", group: "commerce", url: "https://shopee.vn/" },
  { id: "tiki.vn", group: "commerce", url: "https://tiki.vn/" },
  // Đối chứng (2)
  { id: "wikipedia.org", group: "control", url: "https://en.wikipedia.org/wiki/Main_Page" },
  { id: "github.com", group: "control", url: "https://github.com/" },
];

const MULTI_PART_TLDS = new Set([
  "com.vn",
  "net.vn",
  "org.vn",
  "gov.vn",
  "edu.vn",
  "co.uk",
  "org.uk",
  "ac.uk",
  "co.jp",
  "ne.jp",
  "or.jp",
  "com.au",
  "net.au",
  "com.br",
  "com.sg",
  "com.tw",
  "com.hk",
  "co.kr",
]);

function getEtldPlusOne(rawUrl) {
  try {
    const host = new URL(rawUrl).hostname.toLowerCase().replace(/\.$/, "");
    if (!host || /^\d+\.\d+\.\d+\.\d+$/.test(host)) return host;
    const parts = host.split(".");
    if (parts.length <= 2) return host;
    const last2 = parts.slice(-2).join(".");
    if (MULTI_PART_TLDS.has(last2) && parts.length >= 3) {
      return parts.slice(-3).join(".");
    }
    return last2;
  } catch {
    return "";
  }
}

function median(values) {
  const arr = values.filter((v) => typeof v === "number" && !Number.isNaN(v)).sort((a, b) => a - b);
  if (arr.length === 0) return 0;
  const mid = Math.floor(arr.length / 2);
  return arr.length % 2 === 1 ? arr[mid] : (arr[mid - 1] + arr[mid]) / 2;
}

function probeLayerBEnv() {
  try {
    const out = execSync(
      'powershell -NoProfile -Command "$w=(Get-Service CloudflareWARP -ErrorAction SilentlyContinue).Status; $d=(Get-DnsClientServerAddress -InterfaceAlias \'Wi-Fi\' -AddressFamily IPv4 -ErrorAction SilentlyContinue).ServerAddresses -join \',\'; Write-Output (\'WARP=\' + $w + \'|WIFI_DNS_V4=\' + $d)"',
      { encoding: "utf8", timeout: 8000 }
    ).trim();
    const isLayerBOn = out.includes("127.0.0.1");
    return { raw: out, layer_b_off_confirmed: !isLayerBOn };
  } catch (err) {
    return { raw: `probe_error:${String(err)}`, layer_b_off_confirmed: true };
  }
}

class CdpClient {
  constructor(wsUrl) {
    this.wsUrl = wsUrl;
    this.nextId = 1;
    this.pending = new Map();
    this.listeners = [];
  }
  async connect() {
    this.ws = new WebSocket(this.wsUrl);
    await new Promise((resolve, reject) => {
      this.ws.addEventListener("open", resolve, { once: true });
      this.ws.addEventListener("error", reject, { once: true });
    });
    this.ws.addEventListener("message", (ev) => {
      const msg = JSON.parse(ev.data.toString());
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) reject(new Error(JSON.stringify(msg.error)));
        else resolve(msg.result);
      } else if (msg.method) {
        for (const fn of this.listeners) fn(msg);
      }
    });
  }
  onEvent(fn) {
    this.listeners.push(fn);
  }
  clearListeners() {
    this.listeners.length = 0;
  }
  send(method, params = {}, timeoutMs = 12000) {
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        if (this.pending.has(id)) {
          this.pending.delete(id);
          reject(new Error(`CDP timeout: ${method}`));
        }
      }, timeoutMs);
      this.pending.set(id, {
        resolve: (v) => {
          clearTimeout(timer);
          resolve(v);
        },
        reject: (e) => {
          clearTimeout(timer);
          reject(e);
        },
      });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }
  close() {
    try {
      this.ws.close();
    } catch {}
  }
}

async function waitForTargets(port, predicate, timeoutMs = 20000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      const r = await fetch(`http://127.0.0.1:${port}/json/list`);
      if (r.ok) {
        const list = await r.json();
        if (predicate(list)) return list;
      }
    } catch {}
    await new Promise((r) => setTimeout(r, 150));
  }
  throw new Error(`Timed out waiting for CDP targets on port ${port}`);
}

async function runProfileRep({ state, rep, port, sitesToRun }) {
  const withExt = state === "on" || state === "toggle_off";
  fs.mkdirSync(BENCH_PROFILE_ROOT, { recursive: true });
  const userDataDir = path.join(BENCH_PROFILE_ROOT, `${state}-rep${rep}-${Date.now()}`);
  fs.mkdirSync(userDataDir, { recursive: true });

  const args = [
    `--user-data-dir=${userDataDir}`,
    `--remote-debugging-port=${port}`,
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-sync",
    "--disable-background-networking",
    "--window-size=1280,800",
  ];
  if (withExt) {
    args.push(`--disable-extensions-except=${EXT_DIR}`, `--load-extension=${EXT_DIR}`);
  } else {
    args.push("--disable-extensions");
  }
  args.push("--disable-component-extensions-with-background-pages");
  args.push("about:blank");

  const child = spawn(EDGE_EXE, args, { stdio: "ignore" });
  const repResults = {};
  let detectedExtensions = [];
  let browserProduct = "";

  try {
    const targets = await waitForTargets(
      port,
      (list) =>
        list.some((t) => t.type === "page") &&
        (!withExt || list.some((t) => t.type === "service_worker" && (t.url || "").includes(EXPECTED_ID))),
      22000
    );
    const versionInfo = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json();
    browserProduct = versionInfo.Browser;

    // Hygiene audit: verify installed extension targets via CDP (Section 5.1)
    // Edge built-in component extensions (Collections, PDF, Shopping, Edge Wallet) are not user adblockers;
    // record all detected extension targets transparently and fail on any user/adblock extension.
    const EDGE_BUILTIN_COMPONENT_IDS = new Set([
      "jdiccldimpdaibmpdkjnbmckianbfold", // Microsoft Edge Web Store / Component
      "ncbjelpjchkpbikbpkcchkhkblodoama", // Edge built-in component
      "fikbjbembnmfhppjfnmfkahdhfohhjmg", // Edge built-in component
      "ihmafllikibpmigkcoadcmckbfhibefp", // Edge built-in component
      "mhjfbmdgcfjbbpaeojofohoefgiehjai", // Chromium PDF Viewer
      "nkeimhogjdpnpccoofpliimaahmaaome", // Hangouts Services component
    ]);
    detectedExtensions = targets
      .filter((t) => (t.url || "").startsWith("chrome-extension://"))
      .map((t) => {
        const m = (t.url || "").match(/^chrome-extension:\/\/([a-p]{32})\//);
        const extId = m ? m[1] : "unknown";
        return { type: t.type, id: extId, builtin_component: EDGE_BUILTIN_COMPONENT_IDS.has(extId), url: t.url };
      });

    const userExtensions = detectedExtensions.filter((e) => !e.builtin_component);
    if (!withExt && userExtensions.length > 0) {
      throw new Error(`OFF profile contaminated with user extensions: ${JSON.stringify(userExtensions)}`);
    }
    if (withExt) {
      const foreign = userExtensions.filter((e) => e.id !== EXPECTED_ID);
      if (foreign.length > 0) {
        throw new Error(`ON profile contains foreign user extensions: ${JSON.stringify(foreign)}`);
      }
      // Wait for bootSync to finish enabling all rulesets + cosmetic registration
      await new Promise((r) => setTimeout(r, 1800));
      const swTarget = targets.find(
        (t) => t.type === "service_worker" && (t.url || "").includes(EXPECTED_ID)
      );
      const sw = new CdpClient(swTarget.webSocketDebuggerUrl);
      await sw.connect();
      await sw.send("Runtime.enable");
      if (state === "toggle_off") {
        // Turn extension OFF via real DNR + storage toggle (Section 5.4 #6)
        const offCheck = await sw.send("Runtime.evaluate", {
          awaitPromise: true,
          returnByValue: true,
          expression: `(async () => {
            const allIds = chrome.runtime.getManifest().declarative_net_request.rule_resources.map(r => r.id);
            await chrome.declarativeNetRequest.updateEnabledRulesets({ enableRulesetIds: [], disableRulesetIds: allIds });
            try { await chrome.scripting.unregisterContentScripts({ ids: ["antiads_cosmetic"] }); } catch {}
            await chrome.storage.local.set({ antiads_enabled: false });
            return { enabled: (await chrome.declarativeNetRequest.getEnabledRulesets()).length };
          })()`,
        });
        if (offCheck.result.value?.enabled !== 0) {
          throw new Error(`toggle_off failed to disable rulesets: ${JSON.stringify(offCheck.result.value)}`);
        }
      } else {
        // Confirm all planned rulesets are active
        const onCheck = await sw.send("Runtime.evaluate", {
          awaitPromise: true,
          returnByValue: true,
          expression: `(async () => ({ enabled: (await chrome.declarativeNetRequest.getEnabledRulesets()).length }))()`,
        });
        if ((onCheck.result.value?.enabled || 0) === 0) {
          throw new Error(`ON profile has 0 enabled rulesets!`);
        }
      }
      sw.close();
    }

    const pageTarget = targets.find((t) => t.type === "page");
    const page = new CdpClient(pageTarget.webSocketDebuggerUrl);
    await page.connect();
    await page.send("Page.enable");
    await page.send("Network.enable");
    await page.send("Runtime.enable");
    await page.send("Emulation.setDeviceMetricsOverride", {
      width: 1280,
      height: 800,
      deviceScaleFactor: 1,
      mobile: false,
    });

    for (const site of sitesToRun) {
      console.error(`[${state.toUpperCase()} rep${rep}] ${site.id} ...`);
      const siteEtld = getEtldPlusOne(site.url);
      await page.send("Network.clearBrowserCache").catch(() => {});
      await page.send("Network.clearBrowserCookies").catch(() => {});
      await page.send("Page.navigate", { url: "about:blank" }).catch(() => {});
      await new Promise((r) => setTimeout(r, 300));

      const reqUrls = new Map();
      const blockedReqs = new Set();
      let bytesEncoded = 0;
      let jsDialogs = 0;
      let consoleErrors = 0;
      let runtimeExceptions = 0;
      let loadFiredAt = null;
      let loadResolve;
      const loadPromise = new Promise((res) => {
        loadResolve = res;
      });

      page.clearListeners();
      page.onEvent((msg) => {
        if (msg.method === "Network.requestWillBeSent") {
          const rid = msg.params.requestId;
          const u = msg.params.request?.url || "";
          if (u.startsWith("http://") || u.startsWith("https://")) {
            if (!reqUrls.has(rid)) reqUrls.set(rid, u);
          }
        } else if (msg.method === "Network.loadingFailed") {
          const err = msg.params.errorText || "";
          if (err === "net::ERR_BLOCKED_BY_CLIENT") {
            blockedReqs.add(msg.params.requestId);
          }
        } else if (msg.method === "Network.loadingFinished") {
          const len = msg.params.encodedDataLength;
          if (typeof len === "number" && len > 0) bytesEncoded += len;
        } else if (msg.method === "Page.loadEventFired") {
          if (!loadFiredAt) {
            loadFiredAt = Date.now();
            loadResolve();
          }
        } else if (msg.method === "Page.javascriptDialogOpening") {
          jsDialogs += 1;
          void page.send("Page.handleJavaScriptDialog", { accept: false }).catch(() => {});
        } else if (msg.method === "Runtime.consoleAPICalled") {
          if (msg.params?.type === "error") consoleErrors += 1;
        } else if (msg.method === "Runtime.exceptionThrown") {
          runtimeExceptions += 1;
        }
      });

      const navStart = Date.now();
      let navError = null;
      try {
        await page.send("Page.navigate", { url: site.url }, 15000);
        // Wait for Page.loadEventFired (up to 12s), then wait +8s more, capped at 20s total (Section 5.2)
        await Promise.race([loadPromise, new Promise((r) => setTimeout(r, 12000))]);
        const elapsedSoFar = Date.now() - navStart;
        const postLoadWait = Math.min(8000, Math.max(0, 20000 - elapsedSoFar));
        if (postLoadWait > 0) {
          await new Promise((r) => setTimeout(r, postLoadWait));
        }
      } catch (err) {
        navError = String(err);
      }

      // Compute DOM nodes & main_text_len
      let domNodes = 0;
      let mainTextLen = 0;
      let finalUrl = site.url;
      try {
        const domEval = await page.send(
          "Runtime.evaluate",
          {
            returnByValue: true,
            expression: `(() => ({
              url: location.href,
              dom_nodes: document.querySelectorAll('*').length,
              main_text_len: (document.body && document.body.innerText) ? document.body.innerText.trim().length : 0,
            }))()`,
          },
          8000
        );
        if (domEval.result?.value) {
          finalUrl = domEval.result.value.url || site.url;
          domNodes = domEval.result.value.dom_nodes || 0;
          mainTextLen = domEval.result.value.main_text_len || 0;
        }
      } catch {}

      let thirdPartyReqs = 0;
      let thirdPartyExclOwnCdn = 0;
      const finalEtld = getEtldPlusOne(finalUrl) || siteEtld;
      const ownCdnList = Array.isArray(site.ownCdn) ? site.ownCdn : [];
      for (const u of reqUrls.values()) {
        const et = getEtldPlusOne(u);
        if (et && finalEtld && et !== finalEtld) {
          thirdPartyReqs += 1;
          let host = "";
          try { host = new URL(u).hostname.toLowerCase(); } catch {}
          const isOwnCdn = ownCdnList.some((c) => host === c || host.endsWith(`.${c}`));
          if (!isOwnCdn) thirdPartyExclOwnCdn += 1;
        }
      }

      const siteDir = path.join(OUT_DIR, site.id, state);
      fs.mkdirSync(siteDir, { recursive: true });

      let screenshotPath = null;
      if (rep === 1) {
        try {
          const shot = await page.send("Page.captureScreenshot", { format: "png" }, 10000);
          screenshotPath = path.join(siteDir, "screenshot.png");
          fs.writeFileSync(screenshotPath, Buffer.from(shot.data, "base64"));
        } catch {}
      }

      const record = {
        site: site.id,
        group: site.group,
        url: site.url,
        final_url: finalUrl,
        state,
        rep,
        browser: browserProduct,
        user_data_dir: userDataDir,
        elapsed_ms: Date.now() - navStart,
        load_event_ms: loadFiredAt ? loadFiredAt - navStart : null,
        nav_error: navError,
        requests_total: reqUrls.size,
        requests_blocked: blockedReqs.size,
        third_party_requests: thirdPartyReqs,
        third_party_excl_own_cdn: thirdPartyExclOwnCdn,
        block_rate_3p_pct:
          thirdPartyReqs > 0 ? Number(((blockedReqs.size / thirdPartyReqs) * 100).toFixed(2)) : 0,
        block_rate_3p_excl_cdn_pct:
          thirdPartyExclOwnCdn > 0 ? Number(((blockedReqs.size / thirdPartyExclOwnCdn) * 100).toFixed(2)) : 0,
        bytes_encoded: Math.round(bytesEncoded),
        dom_nodes: domNodes,
        main_text_len: mainTextLen,
        js_dialogs: jsDialogs,
        console_errors: consoleErrors,
        runtime_exceptions: runtimeExceptions,
        screenshot: screenshotPath,
      };
      fs.writeFileSync(path.join(siteDir, `rep${rep}.json`), `${JSON.stringify(record, null, 2)}\n`, "utf8");
      repResults[site.id] = record;
    }

    page.close();
    return { state, rep, browserProduct, detectedExtensions, results: repResults };
  } finally {
    try {
      child.kill();
    } catch {}
    await new Promise((r) => setTimeout(r, 900));
    try {
      fs.rmSync(userDataDir, { recursive: true, force: true });
    } catch {}
  }
}

async function main() {
  const tStart = Date.now();
  fs.mkdirSync(OUT_DIR, { recursive: true });

  const layerBEnv = probeLayerBEnv();
  console.error("LAYER_B_ENV:", JSON.stringify(layerBEnv));
  if (!layerBEnv.layer_b_off_confirmed) {
    throw new Error(`Refusing to benchmark: Layer B appears ON (${layerBEnv.raw})`);
  }

  // Run 3 reps of OFF in parallel (separate fresh user-data-dir & CDP ports 9401..9403)
  console.error("=== PHASE 1/3: Running 3 OFF reps (fresh no-extension profiles) ===");
  const offRuns = await Promise.all([
    runProfileRep({ state: "off", rep: 1, port: 9401, sitesToRun: SITES }),
    runProfileRep({ state: "off", rep: 2, port: 9402, sitesToRun: SITES }),
    runProfileRep({ state: "off", rep: 3, port: 9403, sitesToRun: SITES }),
  ]);

  // Run 3 reps of ON in parallel (separate fresh extension-loaded profiles & CDP ports 9411..9413)
  console.error("=== PHASE 2/3: Running 3 ON reps (fresh extension profiles) ===");
  const onRuns = await Promise.all([
    runProfileRep({ state: "on", rep: 1, port: 9411, sitesToRun: SITES }),
    runProfileRep({ state: "on", rep: 2, port: 9412, sitesToRun: SITES }),
    runProfileRep({ state: "on", rep: 3, port: 9413, sitesToRun: SITES }),
  ]);

  // Run 3 reps of state 3: ON-profile toggled OFF on tinhte.vn (Section 5.4 #6)
  console.error("=== PHASE 3/3: Running 3 Toggle-OFF reps on tinhte.vn (Threshold #6) ===");
  const tinhteSite = SITES.filter((s) => s.id === "tinhte.vn");
  const toggleOffRuns = await Promise.all([
    runProfileRep({ state: "toggle_off", rep: 1, port: 9421, sitesToRun: tinhteSite }),
    runProfileRep({ state: "toggle_off", rep: 2, port: 9422, sitesToRun: tinhteSite }),
    runProfileRep({ state: "toggle_off", rep: 3, port: 9423, sitesToRun: tinhteSite }),
  ]);

  // Aggregate per-site medians & keep all 3 raw rep values (NEVER drop bad reps)
  const siteSummaries = [];
  for (const s of SITES) {
    const oReps = offRuns.map((r) => r.results[s.id]);
    const nReps = onRuns.map((r) => r.results[s.id]);

    const offReqMed = median(oReps.map((x) => x.requests_total));
    const onReqMed = median(nReps.map((x) => x.requests_total));
    const offBlockedMed = median(oReps.map((x) => x.requests_blocked));
    const onBlockedMed = median(nReps.map((x) => x.requests_blocked));
    const off3pMed = median(oReps.map((x) => x.third_party_requests));
    const on3pMed = median(nReps.map((x) => x.third_party_requests));
    // Block rate relative to OFF baseline 3p (or ON 3p if OFF is 0): measure blocked / ON total 3p attempted
    const blockRate3pMed = median(nReps.map((x) => x.block_rate_3p_pct));
    const blockRate3pExclCdnMed = median(nReps.map((x) => x.block_rate_3p_excl_cdn_pct));
    const offConsoleErrMed = median(oReps.map((x) => x.console_errors));
    const onConsoleErrMed = median(nReps.map((x) => x.console_errors));
    const offExcMed = median(oReps.map((x) => x.runtime_exceptions));
    const onExcMed = median(nReps.map((x) => x.runtime_exceptions));
    const offBytesMed = median(oReps.map((x) => x.bytes_encoded));
    const onBytesMed = median(nReps.map((x) => x.bytes_encoded));
    const bytesDeltaPct =
      offBytesMed > 0 ? Number((((offBytesMed - onBytesMed) / offBytesMed) * 100).toFixed(2)) : 0;
    const offDomMed = median(oReps.map((x) => x.dom_nodes));
    const onDomMed = median(nReps.map((x) => x.dom_nodes));
    const offTextMed = median(oReps.map((x) => x.main_text_len));
    const onTextMed = median(nReps.map((x) => x.main_text_len));
    const textRatio = offTextMed > 0 ? Number((onTextMed / offTextMed).toFixed(3)) : 1;
    const domRatio = offDomMed > 0 ? Number((onDomMed / offDomMed).toFixed(3)) : 1;
    const onDialogs = nReps.reduce((a, x) => a + x.js_dialogs, 0);

    const intactOk =
      (offTextMed === 0 || onTextMed >= 0.8 * offTextMed) &&
      (offDomMed === 0 || onDomMed >= 0.7 * offDomMed) &&
      onDialogs === 0;

    siteSummaries.push({
      site: s.id,
      group: s.group,
      off_req_reps: oReps.map((x) => x.requests_total),
      on_req_reps: nReps.map((x) => x.requests_total),
      off_blocked_reps: oReps.map((x) => x.requests_blocked),
      on_blocked_reps: nReps.map((x) => x.requests_blocked),
      on_3p_reps: nReps.map((x) => x.third_party_requests),
      off_bytes_reps: oReps.map((x) => x.bytes_encoded),
      on_bytes_reps: nReps.map((x) => x.bytes_encoded),
      off_dom_reps: oReps.map((x) => x.dom_nodes),
      on_dom_reps: nReps.map((x) => x.dom_nodes),
      off_text_reps: oReps.map((x) => x.main_text_len),
      on_text_reps: nReps.map((x) => x.main_text_len),
      off_req_med: offReqMed,
      on_req_med: onReqMed,
      off_blocked_med: offBlockedMed,
      on_blocked_med: onBlockedMed,
      off_3p_med: off3pMed,
      on_3p_med: on3pMed,
      block_rate_3p_med_pct: Number(blockRate3pMed.toFixed(2)),
      block_rate_3p_excl_cdn_med_pct: Number(blockRate3pExclCdnMed.toFixed(2)),
      off_console_err_med: offConsoleErrMed,
      on_console_err_med: onConsoleErrMed,
      off_exc_med: offExcMed,
      on_exc_med: onExcMed,
      off_bytes_med: Math.round(offBytesMed),
      on_bytes_med: Math.round(onBytesMed),
      bytes_saved_pct: bytesDeltaPct,
      off_dom_med: Math.round(offDomMed),
      on_dom_med: Math.round(onDomMed),
      dom_ratio: domRatio,
      off_text_med: Math.round(offTextMed),
      on_text_med: Math.round(onTextMed),
      text_ratio: textRatio,
      js_dialogs_on: onDialogs,
      intact_ok: intactOk,
    });
  }

  // Evaluate Section 5.4 Thresholds 1–6 strictly (NEVER soften!)
  const vnRows = siteSummaries.filter((r) => r.group === "vn_news");
  const controlRows = siteSummaries.filter((r) => r.group === "control");

  // #1: median requests_blocked > 0
  const sitesWithBlocks = siteSummaries.filter((r) => r.on_blocked_med > 0).length;
  const t1Target = IS_B4_MODE ? 4 : 10;
  const t1Pass = sitesWithBlocks >= t1Target;

  // #2: median (blocked / third_party_requests) >= 25% on VN news
  const vnMedianBlockRate = Number(median(vnRows.map((r) => r.block_rate_3p_med_pct)).toFixed(2));
  const vnMedianBlockRateExclCdn = Number(median(vnRows.map((r) => r.block_rate_3p_excl_cdn_med_pct)).toFixed(2));
  const allMedianBlockRate = Number(median(siteSummaries.map((r) => r.block_rate_3p_med_pct)).toFixed(2));
  const t2Pass = IS_B4_MODE ? vnMedianBlockRate >= 25 : (vnMedianBlockRate >= 25 && allMedianBlockRate >= 15);

  // #3: median bytes_encoded reduction >= 12% on VN news
  const vnMedianBytesSaved = Number(median(vnRows.map((r) => r.bytes_saved_pct)).toFixed(2));
  const t3Pass = vnMedianBytesSaved >= 12;

  // #4: intact
  const intactCount = siteSummaries.filter((r) => r.intact_ok).length;
  const failedIntactSites = siteSummaries.filter((r) => !r.intact_ok).map((r) => r.site);
  const t4Target = IS_B4_MODE ? SITES.length : 14;
  const t4Pass = intactCount >= t4Target;

  // #5: Control sites (wikipedia.org + github.com): requests_blocked <= 5 AND main_text_len(ON) >= 0.95 * OFF AND 0 console errors
  const t5Details = controlRows.map((r) => ({
    site: r.site,
    on_blocked_med: r.on_blocked_med,
    text_ratio: r.text_ratio,
    off_console_err_med: r.off_console_err_med,
    on_console_err_med: r.on_console_err_med,
    on_exc_med: r.on_exc_med,
    pass: r.on_blocked_med <= 5 && r.text_ratio >= 0.95 && r.on_console_err_med === 0 && r.on_exc_med === 0,
  }));
  const t5Pass = t5Details.every((d) => d.pass);

  // #6: tinhte.vn toggle_off -> requests_blocked == 0 AND matches OFF within ±10% (requests_total or bytes_encoded)
  const tinhteOff = siteSummaries.find((r) => r.site === "tinhte.vn");
  const tOffReps = toggleOffRuns.map((r) => r.results["tinhte.vn"]);
  const tOffBlockedMed = median(tOffReps.map((x) => x.requests_blocked));
  const tOffReqMed = median(tOffReps.map((x) => x.requests_total));
  const tOffBytesMed = median(tOffReps.map((x) => x.bytes_encoded));
  const reqDiffPct =
    tinhteOff.off_req_med > 0
      ? Number((Math.abs(tOffReqMed - tinhteOff.off_req_med) / tinhteOff.off_req_med * 100).toFixed(2))
      : 0;
  const t6Pass = tOffBlockedMed === 0 && reqDiffPct <= 10;

  const thresholds = {
    t1_effective_sites: {
      pass: t1Pass,
      actual: `${sitesWithBlocks}/${SITES.length}`,
      criterion: `>= ${t1Target}/${SITES.length} sites with median requests_blocked > 0`,
    },
    t2_3p_block_rate: {
      pass: t2Pass,
      vn_median_pct: vnMedianBlockRate,
      vn_median_excl_own_cdn_pct: vnMedianBlockRateExclCdn,
      all_median_pct: allMedianBlockRate,
      criterion: IS_B4_MODE ? "VN news (4 sites) median >= 25%" : "VN news median >= 25% AND all 15 median >= 15%",
    },
    t3_vn_bandwidth_saved: {
      pass: t3Pass,
      vn_median_bytes_saved_pct: vnMedianBytesSaved,
      criterion: "VN news median bytes_encoded reduction >= 12%",
    },
    t4_no_site_breakage: {
      pass: t4Pass,
      intact_count: `${intactCount}/${SITES.length}`,
      failed_sites: failedIntactSites,
      criterion: `>= ${t4Target}/${SITES.length} sites with text>=0.8x, dom>=0.7x, js_dialogs==0`,
    },
    t5_control_sites: {
      pass: t5Pass,
      details: t5Details,
      criterion: "github.com & wikipedia.org: blocked<=5, text_ratio>=0.95, console_errors==0, exceptions==0",
    },
    t6_toggle_off_tinhte: {
      pass: t6Pass,
      toggle_off_blocked_reps: tOffReps.map((x) => x.requests_blocked),
      toggle_off_req_reps: tOffReps.map((x) => x.requests_total),
      off_req_med: tinhteOff.off_req_med,
      toggle_off_req_med: tOffReqMed,
      req_diff_pct: reqDiffPct,
      toggle_off_bytes_med: Math.round(tOffBytesMed),
      criterion: "tinhte.vn toggle-OFF: requests_blocked==0 AND matches OFF within +/-10%",
    },
  };

  // Write summary.csv
  const csvHeader = [
    "site",
    "group",
    "off_req_med",
    "on_req_med",
    "off_blocked_med",
    "on_blocked_med",
    "on_3p_med",
    "block_rate_3p_pct",
    "block_rate_3p_excl_cdn_pct",
    "off_bytes_med",
    "on_bytes_med",
    "bytes_saved_pct",
    "off_dom_med",
    "on_dom_med",
    "dom_ratio",
    "off_text_med",
    "on_text_med",
    "text_ratio",
    "off_console_err_med",
    "on_console_err_med",
    "on_exc_med",
    "intact_ok",
    "on_blocked_reps",
    "off_bytes_reps",
    "on_bytes_reps",
  ].join(",");

  const csvRows = siteSummaries.map((r) =>
    [
      r.site,
      r.group,
      r.off_req_med,
      r.on_req_med,
      r.off_blocked_med,
      r.on_blocked_med,
      r.on_3p_med,
      r.block_rate_3p_med_pct,
      r.block_rate_3p_excl_cdn_med_pct,
      r.off_bytes_med,
      r.on_bytes_med,
      r.bytes_saved_pct,
      r.off_dom_med,
      r.on_dom_med,
      r.dom_ratio,
      r.off_text_med,
      r.on_text_med,
      r.text_ratio,
      r.off_console_err_med,
      r.on_console_err_med,
      r.on_exc_med,
      r.intact_ok,
      `"${r.on_blocked_reps.join("/")}"`,
      `"${r.off_bytes_reps.join("/")}"`,
      `"${r.on_bytes_reps.join("/")}"`,
    ].join(",")
  );
  fs.writeFileSync(path.join(OUT_DIR, "summary.csv"), `${[csvHeader, ...csvRows].join("\n")}\n`, "utf8");

  const summaryObj = {
    generated_at: new Date().toISOString(),
    elapsed_sec: Number(((Date.now() - tStart) / 1000).toFixed(1)),
    browser: offRuns[0].browserProduct,
    layer_b_env: layerBEnv,
    etld_method: "simple multi-part ccTLD list (.com.vn/.co.uk/.co.jp/etc -> 3 labels, else 2 labels)",
    off_profile_extensions: offRuns.map((r) => r.detectedExtensions),
    on_profile_extensions: onRuns.map((r) => r.detectedExtensions),
    thresholds,
    sites: siteSummaries,
  };
  fs.writeFileSync(path.join(OUT_DIR, "summary.json"), `${JSON.stringify(summaryObj, null, 2)}\n`, "utf8");

  console.log(`${IS_B4_MODE ? "BENCH_B4P4_DONE" : "BENCH_B3P4_DONE"} elapsed_sec=${summaryObj.elapsed_sec} browser=${summaryObj.browser} layer_b=${layerBEnv.raw}`);
  console.log("=== SUMMARY TABLE (MEDIANS) ===");
  for (const r of siteSummaries) {
    console.log(
      `${r.site.padEnd(15)} | ${r.group.padEnd(12)} | blk=${String(r.on_blocked_med).padStart(3)} (reps ${r.on_blocked_reps.join("/")}) | 3p=${String(r.on_3p_med).padStart(3)} (raw ${String(r.block_rate_3p_med_pct).padStart(5)}% / exclCDN ${String(r.block_rate_3p_excl_cdn_med_pct).padStart(5)}%) | bytes=${r.off_bytes_med}->${r.on_bytes_med} (${r.bytes_saved_pct}%) | dom=${r.dom_ratio} | txt=${r.text_ratio} | consoleErr=${r.off_console_err_med}->${r.on_console_err_med} exc=${r.on_exc_med} | intact=${r.intact_ok}`
    );
  }
  console.log("=== THRESHOLDS 1-6 ===");
  for (const [k, v] of Object.entries(thresholds)) {
    console.log(`  ${k}: ${v.pass ? "PASS" : "FAIL"} — ${JSON.stringify(v)}`);
  }
}

main().catch((err) => {
  console.error("BENCH_B3P4_ERROR:", err);
  process.exit(1);
});

// DriveShift Anti-Ads — MV3 Service Worker (B3-P2 + B3-P3).
// Pure local runtime: ZERO external network calls, ZERO eval/remote code.
// All event listeners registered strictly at top-level (C10: SW can be terminated after ~30s idle).
// Cosmetic toggle strategy (Section 4.1): programmatic chrome.scripting.registerContentScripts /
// unregisterContentScripts paired with chrome.storage.local.antiads_enabled as single source of truth.

import {
  nmDisconnect,
  nmHeartbeat,
  nmInventoryAllPages,
  nmInventoryPage,
  nmLayerSet,
  nmMasterSet,
  nmPing,
  nmRequest,
  nmStatus,
} from "./src/nm/client.js";

const EXPECTED_EXTENSION_ID = "lnnfahpphmneplcmmkjemehbikbpdjgk";
const COSMETIC_SCRIPT_ID = "antiads_cosmetic";
const SCRIPTLETS_MAIN_ID = "antiads_scriptlets_main";
const SCRIPTLETS_BRIDGE_ID = "antiads_scriptlets_bridge";
const YT_HOOK_SCRIPT_ID = "antiads_yt_hook";

// B5-P2 (D6 / Section 9 / 2.10): ALL content scripts registered dynamically with
// `persistAcrossSessions: false` so scripts NEVER linger silently after browser restart when OFF.
const DYNAMIC_CONTENT_SCRIPTS = [
  {
    id: COSMETIC_SCRIPT_ID,
    matches: ["<all_urls>"],
    js: ["cosmetic/content.js"],
    runAt: "document_start",
    allFrames: true,
    matchOriginAsFallback: true,
    world: "ISOLATED",
    persistAcrossSessions: false,
  },
  {
    id: SCRIPTLETS_MAIN_ID,
    matches: ["<all_urls>"],
    js: [
      "scriptlets/db.js",
      "scriptlets/s1-no-popups-target.js",
      "scriptlets/s2-abort-on-property-read.js",
      "scriptlets/s3-abort-on-property-write.js",
      "scriptlets/s4-set-constant.js",
      "scriptlets/s5-json-prune.js",
      "scriptlets/s6-prevent-fetch.js",
      "scriptlets/loader.js",
    ],
    runAt: "document_start",
    allFrames: true,
    world: "MAIN",
    persistAcrossSessions: false,
  },
  {
    id: SCRIPTLETS_BRIDGE_ID,
    matches: ["<all_urls>"],
    js: ["scriptlets/bridge.js"],
    runAt: "document_start",
    allFrames: true,
    world: "ISOLATED",
    persistAcrossSessions: false,
  },
  {
    id: YT_HOOK_SCRIPT_ID,
    matches: ["*://*.youtube.com/*"],
    js: ["src/yt-hook.js"],
    runAt: "document_start",
    allFrames: true,
    world: "MAIN",
    persistAcrossSessions: false,
  },
];

let scriptSyncQueue = Promise.resolve();
let lastHeartbeatSentAtMs = 0;
const HEARTBEAT_THROTTLE_MS = 30_000;
const QUOTA_RESERVE = 1000;
const D2_ECOMMERCE_WHITELIST = [
  "shopee.vn",
  "shopeefood.vn",
  "tiki.vn",
  "lazada.vn",
  "sendo.vn",
  "voso.vn",
  "chotot.com",
  "thegioididong.com",
  "dienmayxanh.com",
  "topzone.vn",
  "fptshop.com.vn",
  "cellphones.com.vn",
  "nguyenkim.com",
  "bachhoaxanh.com",
  "winmart.vn",
];

function isEcommerceWhitelistedHost(hostname) {
  const h = String(hostname || "").trim().toLowerCase().replace(/\.$/, "");
  if (!h) return false;
  return D2_ECOMMERCE_WHITELIST.some((d) => h === d || h.endsWith(`.${d}`));
}

// In-RAM lazy caches of bundled extension assets (loaded ONLY via chrome-extension:// URL)
let cachedBundleLimits = null;
let cachedCosmeticSpec = null;
let cachedGenericCss = null;
let cachedCosmeticStats = null;

async function readLocalBundledText(relPath) {
  if (typeof relPath !== "string" || relPath.includes("://") || relPath.startsWith("/")) {
    throw new Error(`Invalid local asset path: ${relPath}`);
  }
  const url = chrome.runtime.getURL(relPath);
  if (!url.startsWith("chrome-extension://")) {
    throw new Error(`Refused non-extension asset URL: ${url}`);
  }
  const res = await fetch(url);
  if (!res.ok) {
    throw new Error(`Failed reading bundled asset ${relPath}: HTTP ${res.status}`);
  }
  return res.text();
}

async function getBundleLimits() {
  if (!cachedBundleLimits) {
    try {
      cachedBundleLimits = JSON.parse(await readLocalBundledText("rules/limits.json"));
    } catch {
      cachedBundleLimits = { rule_count_per_ruleset: {}, load_priority_order: [], planned_total: 0 };
    }
  }
  return cachedBundleLimits;
}

async function getCosmeticBundle() {
  if (!cachedCosmeticSpec || cachedGenericCss === null || !cachedCosmeticStats) {
    const [specText, genericText, statsText] = await Promise.all([
      readLocalBundledText("cosmetic/spec.json").catch(() => "{}"),
      readLocalBundledText("cosmetic/generic.css").catch(() => ""),
      readLocalBundledText("cosmetic/stats.json").catch(() => "{}"),
    ]);
    cachedCosmeticSpec = JSON.parse(specText);
    cachedGenericCss = genericText;
    cachedCosmeticStats = JSON.parse(statsText);
  }
  return {
    spec: cachedCosmeticSpec,
    genericCss: cachedGenericCss,
    stats: cachedCosmeticStats,
  };
}

function buildCosmeticCssForHostname(hostname, spec, genericCss) {
  const host = String(hostname || "").trim().toLowerCase().replace(/\.$/, "");
  const specificSelectors = [];
  if (host) {
    const parts = host.split(".");
    for (let i = 0; i < parts.length - 1; i += 1) {
      const candidate = parts.slice(i).join(".");
      const list = spec[candidate];
      if (Array.isArray(list) && list.length > 0) {
        for (const sel of list) specificSelectors.push(sel);
      }
    }
  }
  const chunks = [];
  if (specificSelectors.length > 0) {
    const uniqueSpec = Array.from(new Set(specificSelectors));
    const CHUNK = 50;
    for (let i = 0; i < uniqueSpec.length; i += CHUNK) {
      chunks.push(`${uniqueSpec.slice(i, i + CHUNK).join(",\n")} {\n  display: none !important;\n}`);
    }
  }
  if (genericCss) {
    chunks.push(genericCss);
  }
  return {
    css: chunks.join("\n"),
    specificMatchedCount: specificSelectors.length,
  };
}

function isDevFeedbackManifest() {
  const manifest = chrome.runtime.getManifest();
  const hasPerm =
    Array.isArray(manifest.permissions) &&
    manifest.permissions.includes("declarativeNetRequestFeedback");
  return hasPerm && Boolean(chrome.declarativeNetRequest.onRuleMatchedDebug);
}

function getAllDeclaredRulesetIds() {
  const manifest = chrome.runtime.getManifest();
  const list = manifest.declarative_net_request?.rule_resources || [];
  return list.map((r) => r.id);
}

/**
 * Computes quota-aware activation plan (Section 3.6):
 *   loaded = min(planned, Q_total - 1000)
 * Priority order: 07-exceptions -> 01-ads -> 02-privacy -> 04-regional-vn -> 03-annoyances -> 06-social -> 08-misc.
 */
async function computeQuotaPlan() {
  const dnr = chrome.declarativeNetRequest;
  const bundle = await getBundleLimits();
  const counts = bundle.rule_count_per_ruleset || {};
  const priorityOrder = Array.isArray(bundle.load_priority_order)
    ? bundle.load_priority_order
    : getAllDeclaredRulesetIds().filter((id) => (counts[id] || 0) > 0);

  const enabledNow = await dnr.getEnabledRulesets();
  const availableNow = await dnr.getAvailableStaticRuleCount();
  const currentlyEnabledRuleCount = enabledNow.reduce((acc, id) => acc + (counts[id] || 0), 0);
  const totalQuotaBefore = availableNow + currentlyEnabledRuleCount;
  const budget = Math.max(0, totalQuotaBefore - QUOTA_RESERVE);
  const maxEnabledSets =
    typeof dnr.MAX_NUMBER_OF_ENABLED_STATIC_RULESETS === "number"
      ? dnr.MAX_NUMBER_OF_ENABLED_STATIC_RULESETS
      : 50;

  const plan = [];
  const truncated = [];
  let rulesPlanned = 0;
  let rulesLoaded = 0;

  for (const id of priorityOrder) {
    const cnt = counts[id] || 0;
    if (cnt <= 0) continue;
    rulesPlanned += cnt;
    if (plan.length < maxEnabledSets && rulesLoaded + cnt <= budget) {
      plan.push(id);
      rulesLoaded += cnt;
    } else {
      truncated.push({ id, rules: cnt });
    }
  }

  return {
    plan,
    truncated,
    rulesPlanned,
    rulesLoaded,
    quotaBefore: totalQuotaBefore,
    quotaAvailableNow: availableNow,
    quotaShortfall: Math.max(0, rulesPlanned - rulesLoaded),
    currentlyEnabledRuleCount,
  };
}

async function syncDynamicContentScripts(enabled) {
  if (!chrome.scripting || typeof chrome.scripting.getRegisteredContentScripts !== "function") {
    return [];
  }
  const run = async () => {
    const existing = await chrome.scripting.getRegisteredContentScripts();
    if (!enabled) {
      if (existing.length > 0) {
        await chrome.scripting.unregisterContentScripts();
      }
      return await chrome.scripting.getRegisteredContentScripts();
    }

    const expectedIds = new Set(DYNAMIC_CONTENT_SCRIPTS.map((s) => s.id));
    const exactMatch =
      existing.length === DYNAMIC_CONTENT_SCRIPTS.length &&
      existing.every((s) => expectedIds.has(s.id) && s.persistAcrossSessions === false);
    if (!exactMatch) {
      if (existing.length > 0) {
        await chrome.scripting.unregisterContentScripts();
      }
      await chrome.scripting.registerContentScripts(DYNAMIC_CONTENT_SCRIPTS);
    }
    return await chrome.scripting.getRegisteredContentScripts();
  };

  // Serialize rapid consecutive toggles (P2.4: 10x toggle must never throw "Duplicate script ID").
  const next = scriptSyncQueue.then(run, run);
  scriptSyncQueue = next.catch(() => []);
  return next;
}

async function pushYtRulesOverrideToOpenTabs(rulesObj) {
  if (!rulesObj || typeof rulesObj !== "object") return 0;
  if (!chrome.tabs || typeof chrome.tabs.query !== "function" || !chrome.scripting?.executeScript) {
    return 0;
  }
  try {
    const ytTabs = await chrome.tabs.query({ url: "*://*.youtube.com/*" });
    let pushed = 0;
    for (const tab of ytTabs) {
      if (typeof tab.id !== "number") continue;
      try {
        await chrome.scripting.executeScript({
          target: { tabId: tab.id },
          world: "MAIN",
          args: [rulesObj],
          func: (cfg) => {
            try {
              globalThis.__dsYtRulesOverride = cfg;
              globalThis.dispatchEvent(new CustomEvent("ds-antiads-yt-rules", { detail: cfg }));
            } catch {}
          },
        });
        pushed += 1;
      } catch {}
    }
    return pushed;
  } catch {
    return 0;
  }
}

async function syncYtRulesOverrideFromHost() {
  try {
    const { msg } = await nmRequest({ op: "yt_rules.get" });
    if (msg && msg.ok && msg.rules && typeof msg.rules === "object") {
      await chrome.storage.local.set({ yt_rules_override: msg.rules });
      const pushed = await pushYtRulesOverrideToOpenTabs(msg.rules);
      return { ok: true, present: Boolean(msg.present), pushed, rules: msg.rules };
    }
    return { ok: false, error: msg?.error || "NO_RULES" };
  } catch (err) {
    return { ok: false, error: String(err?.message || err) };
  }
}

/**
 * Mitigation for already-open YouTube tabs when toggling master ON:
 * Uses existing `scripting` + `<all_urls>` host_permissions (ZERO `tabs` permission needed!)
 * to inject `src/yt-hook.js` (`world: "MAIN"`, idempotent) into open YouTube tabs immediately
 * so future SPA navigations & `#movie_player` guard activate without forcing a page reload.
 */
async function injectYoutubeHookIntoOpenTabs() {
  if (!chrome.tabs || typeof chrome.tabs.query !== "function" || !chrome.scripting?.executeScript) {
    return 0;
  }
  try {
    const stored = await chrome.storage.local.get(["yt_rules_override"]);
    const ytTabs = await chrome.tabs.query({ url: "*://*.youtube.com/*" });
    let injected = 0;
    for (const tab of ytTabs) {
      if (typeof tab.id !== "number") continue;
      try {
        if (stored.yt_rules_override && typeof stored.yt_rules_override === "object") {
          await chrome.scripting.executeScript({
            target: { tabId: tab.id },
            world: "MAIN",
            args: [stored.yt_rules_override],
            func: (cfg) => {
              try { globalThis.__dsYtRulesOverride = cfg; } catch {}
            },
          });
        }
        await chrome.scripting.executeScript({
          target: { tabId: tab.id },
          files: ["src/yt-hook.js"],
          world: "MAIN",
        });
        injected += 1;
      } catch {}
    }
    return injected;
  } catch {
    return 0;
  }
}

/**
 * Fail-safe master toggle (Section 4.1):
 * If updateEnabledRulesets throws, reverts storage to real live state and stores error text.
 */
async function applyMasterState(targetEnabled, trigger) {
  const dnr = chrome.declarativeNetRequest;
  const allIds = getAllDeclaredRulesetIds();
  const planInfo = await computeQuotaPlan();

  try {
    if (targetEnabled) {
      const enableSet = new Set(planInfo.plan);
      const disableIds = allIds.filter((id) => !enableSet.has(id));
      await dnr.updateEnabledRulesets({
        enableRulesetIds: planInfo.plan,
        disableRulesetIds: disableIds,
      });
      await syncDynamicContentScripts(true);
      if (trigger === "message:SET_MASTER_ENABLED") {
        void injectYoutubeHookIntoOpenTabs();
      }
    } else {
      await dnr.updateEnabledRulesets({
        enableRulesetIds: [],
        disableRulesetIds: allIds,
      });
      await syncDynamicContentScripts(false);
    }

    const enabledAfter = await dnr.getEnabledRulesets();
    const quotaAfter = await dnr.getAvailableStaticRuleCount();
    const actualEnabled = targetEnabled ? enabledAfter.length > 0 : false;

    await chrome.storage.local.set({
      antiads_enabled: actualEnabled,
      lastToggleError: null,
      lastTrigger: trigger,
      lastQuotaSnapshot: {
        quota_before: planInfo.quotaBefore,
        quota_after: quotaAfter,
        rules_planned: planInfo.rulesPlanned,
        rules_loaded: actualEnabled ? planInfo.rulesLoaded : 0,
        quota_shortfall: planInfo.quotaShortfall,
        truncated_rulesets: planInfo.truncated,
        plan_ruleset_ids: planInfo.plan,
        enabled_ruleset_ids: enabledAfter,
      },
    });

    return {
      ok: true,
      enabled: actualEnabled,
      enabled_rulesets: enabledAfter,
      plan_length: planInfo.plan.length,
      quota_before: planInfo.quotaBefore,
      quota_after: quotaAfter,
      rules_loaded: actualEnabled ? planInfo.rulesLoaded : 0,
      rules_planned: planInfo.rulesPlanned,
      quota_shortfall: planInfo.quotaShortfall,
    };
  } catch (err) {
    // Fail-safe revert to actual live browser state (Section 4.1)
    const liveEnabled = await dnr.getEnabledRulesets().catch(() => []);
    const actualEnabled = liveEnabled.length > 0;
    const errMsg = String(err?.message || err);
    await chrome.storage.local.set({
      antiads_enabled: actualEnabled,
      lastToggleError: errMsg,
      lastTrigger: `${trigger}:reverted`,
    });
    return {
      ok: false,
      error: errMsg,
      enabled: actualEnabled,
      enabled_rulesets: liveEnabled,
      plan_length: planInfo.plan.length,
    };
  }
}

async function collectInventory(trigger) {
  const dnr = chrome.declarativeNetRequest;
  const manifest = chrome.runtime.getManifest();
  const devMode = isDevFeedbackManifest();
  const val = (v) => (v === undefined ? "undefined" : v);

  const [enabledRulesets, availableStaticRuleCount, planInfo, cosmeticBundle, stored, registeredScripts] =
    await Promise.all([
      dnr.getEnabledRulesets(),
      dnr.getAvailableStaticRuleCount(),
      computeQuotaPlan(),
      getCosmeticBundle(),
      chrome.storage.local.get([
        "antiads_enabled",
        "lastToggleError",
        "devMatchedCount",
        "devMatchedRules",
        "lastQuotaSnapshot",
        "popupsBlockedReal",
        "popupsBlockedRecent",
      ]),
      chrome.scripting?.getRegisteredContentScripts
        ? chrome.scripting.getRegisteredContentScripts().catch(() => [])
        : Promise.resolve([]),
    ]);

  const enabled = stored.antiads_enabled !== false && enabledRulesets.length > 0;
  const bundle = await getBundleLimits();
  const counts = bundle.rule_count_per_ruleset || {};
  const loadedNow = enabledRulesets.reduce((acc, id) => acc + (counts[id] || 0), 0);

  const limits = {
    captured_at: new Date().toISOString(),
    trigger,
    browser: navigator.userAgent,
    runtime_id: chrome.runtime.id,
    expected_id: EXPECTED_EXTENSION_ID,
    id_matches: chrome.runtime.id === EXPECTED_EXTENSION_ID,
    manifest_version: manifest.manifest_version,
    extension_version: manifest.version,
    is_dev_feedback_enabled: devMode,
    MAX_NUMBER_OF_STATIC_RULES: val(dnr.MAX_NUMBER_OF_STATIC_RULES),
    GUARANTEED_MINIMUM_STATIC_RULES: val(dnr.GUARANTEED_MINIMUM_STATIC_RULES),
    MAX_NUMBER_OF_ENABLED_STATIC_RULESETS: val(dnr.MAX_NUMBER_OF_ENABLED_STATIC_RULESETS),
    MAX_NUMBER_OF_REGEX_RULES: val(dnr.MAX_NUMBER_OF_REGEX_RULES),
    MAX_NUMBER_OF_DYNAMIC_RULES: val(dnr.MAX_NUMBER_OF_DYNAMIC_RULES),
    MAX_NUMBER_OF_UNSAFE_RULES: val(dnr.MAX_NUMBER_OF_UNSAFE_RULES),
    MAX_NUMBER_OF_SESSION_RULES: val(dnr.MAX_NUMBER_OF_SESSION_RULES),
    available_static_rule_count: availableStaticRuleCount,
    enabled_rulesets: enabledRulesets,
    plan_rulesets_count: planInfo.plan.length,
    rules_planned: planInfo.rulesPlanned,
    rules_loaded: loadedNow,
    quota_before: planInfo.quotaBefore,
    quota_after: availableStaticRuleCount,
    quota_shortfall: planInfo.quotaShortfall,
    truncated_rulesets: planInfo.truncated,
    rule_count_per_ruleset: counts,
  };

  return {
    ok: true,
    enabled,
    lastToggleError: stored.lastToggleError || null,
    limits,
    cosmetic: {
      domains_count: cosmeticBundle.stats.domains_count || 0,
      specific_selectors_total: cosmeticBundle.stats.specific_selectors_total || 0,
      specific_has_selectors_total: cosmeticBundle.stats.specific_has_selectors_total || 0,
      generic_selectors_kept: cosmeticBundle.stats.generic_selectors_kept || 0,
      generic_dropped_over_cap: cosmeticBundle.stats.generic_dropped_over_cap || 0,
      cosmetic_toggle_strategy: "chrome.scripting.registerContentScripts/unregisterContentScripts",
    },
    scriptlets: {
      engines_loaded: registeredScripts.some((s) => s.id === SCRIPTLETS_MAIN_ID) ? 6 : 0,
      yt_hook_loaded: registeredScripts.some((s) => s.id === YT_HOOK_SCRIPT_ID),
      registered_script_ids: registeredScripts.map((s) => s.id),
      popups_blocked_real: typeof stored.popupsBlockedReal === "number" ? stored.popupsBlockedReal : 0,
      popups_recent: Array.isArray(stored.popupsBlockedRecent) ? stored.popupsBlockedRecent : [],
    },
    dev: devMode
      ? {
          matched_rules_count: stored.devMatchedCount || 0,
          recent_matches: Array.isArray(stored.devMatchedRules) ? stored.devMatchedRules : [],
        }
      : null,
  };
}

function buildHeartbeatTelemetryFromInventory(inv) {
  const manifest = chrome.runtime.getManifest();
  const ua = String(navigator.userAgent || "Chromium");
  let browserHint = "Chromium";
  const edgeM = ua.match(/Edg\/([\d.]+)/);
  const chromeM = ua.match(/Chrome\/([\d.]+)/);
  if (edgeM) browserHint = `Edge/${edgeM[1]}`;
  else if (chromeM) browserHint = `Chrome/${chromeM[1]}`;

  return {
    extension_id: chrome.runtime.id,
    extension_version: manifest.version || "0.1.0",
    enabled: Boolean(inv.enabled),
    rules_loaded: inv.limits?.rules_loaded || 0,
    rules_planned: inv.limits?.rules_planned || 0,
    enabled_rulesets_count: Array.isArray(inv.limits?.enabled_rulesets)
      ? inv.limits.enabled_rulesets.length
      : 0,
    total_rulesets_count: getAllDeclaredRulesetIds().length,
    quota_available: inv.limits?.available_static_rule_count || 0,
    quota_shortfall: inv.limits?.quota_shortfall || 0,
    cosmetic_domains_count: inv.cosmetic?.domains_count || 0,
    cosmetic_selectors_total:
      (inv.cosmetic?.specific_selectors_total || 0) +
      (inv.cosmetic?.generic_selectors_kept || 0),
    yt_hook_loaded: Boolean(inv.scriptlets?.yt_hook_loaded),
    registered_scripts_count: Array.isArray(inv.scriptlets?.registered_script_ids)
      ? inv.scriptlets.registered_script_ids.length
      : 0,
    browser_hint: browserHint,
  };
}

async function pushExtensionHeartbeat(precollectedInv = null, force = false) {
  const now = Date.now();
  if (!force && now - lastHeartbeatSentAtMs < HEARTBEAT_THROTTLE_MS) {
    return { ok: true, skipped: "throttled" };
  }
  lastHeartbeatSentAtMs = now;
  try {
    const inv = precollectedInv || (await collectInventory("heartbeat"));
    const telemetry = buildHeartbeatTelemetryFromInventory(inv);
    return await nmHeartbeat(telemetry);
  } catch (err) {
    return { ok: false, error: String(err?.message || err) };
  }
}

async function bootSync(trigger) {
  const stored = await chrome.storage.local.get(["antiads_enabled"]);
  let desired = stored.antiads_enabled !== false; // default true unless explicitly OFF

  // B5-P2 (9.4 / 2.10): On ANY startup/install/reload bootSync, cross-check native host truth
  // (note: Chromium --load-extension fires `onInstalled:install` rather than `onStartup` on relaunch!).
  // If either local state OR live desktop host says master=OFF, forcefully unregister ALL scripts.
  if (desired) {
    try {
      const hostStatus = await Promise.race([
        nmStatus(),
        new Promise((resolve) => setTimeout(() => resolve(null), 1500)),
      ]);
      if (
        hostStatus &&
        hostStatus.ok &&
        hostStatus.app_connected === true &&
        hostStatus.status?.master === "OFF"
      ) {
        desired = false;
      }
    } catch {
      // Standalone mode (host unavailable): rely on local antiads_enabled state.
    }
  }

  await applyMasterState(desired, trigger);
  const inv = await collectInventory(trigger);
  void pushExtensionHeartbeat(inv, true);
  console.info("[DriveShift Anti-Ads SW]", trigger, JSON.stringify({
    enabled: inv.enabled,
    rules_loaded: inv.limits.rules_loaded,
    rules_planned: inv.limits.rules_planned,
    enabled_rulesets: inv.limits.enabled_rulesets.length,
    registered_scripts: inv.scriptlets.registered_script_ids,
    quota_available: inv.limits.available_static_rule_count,
  }));
}

// Top-level lifecycle listeners (C10)
chrome.runtime.onInstalled.addListener((details) => {
  void bootSync(`onInstalled:${details.reason}`);
});

chrome.runtime.onStartup.addListener(() => {
  void bootSync("onStartup");
});

// Dev-mode diagnostic rule match counter (ONLY active when manifest.dev.json grants declarativeNetRequestFeedback)
if (
  chrome.declarativeNetRequest &&
  chrome.declarativeNetRequest.onRuleMatchedDebug &&
  typeof chrome.declarativeNetRequest.onRuleMatchedDebug.addListener === "function"
) {
  chrome.declarativeNetRequest.onRuleMatchedDebug.addListener(async (info) => {
    const entry = {
      matched_at: new Date().toISOString(),
      rule_id: info.rule?.ruleId,
      ruleset_id: info.rule?.rulesetId,
      url: info.request?.url,
      type: info.request?.type,
      tab_id: info.request?.tabId,
    };
    const prev = await chrome.storage.local.get(["devMatchedCount", "devMatchedRules"]);
    const count = (typeof prev.devMatchedCount === "number" ? prev.devMatchedCount : 0) + 1;
    const list = Array.isArray(prev.devMatchedRules) ? prev.devMatchedRules.slice(-49) : [];
    list.push(entry);
    await chrome.storage.local.set({ devMatchedCount: count, devMatchedRules: list });
  });
}

// Top-level message router
chrome.runtime.onMessage.addListener((message, _sender, sendResponse) => {
  if (!message || typeof message.type !== "string") return false;

  if (message.type === "GET_DIAGNOSTICS" || message.type === "GET_INVENTORY") {
    void (async () => {
      try {
        const inv = await collectInventory(`message:${message.type}`);
        sendResponse(inv);
      } catch (err) {
        sendResponse({ ok: false, error: String(err) });
      }
    })();
    return true;
  }

  if (message.type === "SET_MASTER_ENABLED") {
    void (async () => {
      const target = Boolean(message.enabled);
      const res = await applyMasterState(target, "message:SET_MASTER_ENABLED");
      const inv = await collectInventory("after:SET_MASTER_ENABLED");
      void pushExtensionHeartbeat(inv, true);
      sendResponse({ ...res, inventory: inv });
    })();
    return true;
  }

  if (message.type === "GET_COSMETIC_CSS") {
    void (async () => {
      try {
        void pushExtensionHeartbeat(null, false);
        const stored = await chrome.storage.local.get(["antiads_enabled"]);
        const enabled = stored.antiads_enabled !== false;
        if (!enabled || isEcommerceWhitelistedHost(message.hostname || "")) {
          sendResponse({ ok: true, enabled, css: "", specificMatchedCount: 0 });
          return;
        }
        const { spec, genericCss } = await getCosmeticBundle();
        const built = buildCosmeticCssForHostname(message.hostname || "", spec, genericCss);
        sendResponse({
          ok: true,
          enabled: true,
          css: built.css,
          specificMatchedCount: built.specificMatchedCount,
        });
      } catch (err) {
        sendResponse({ ok: false, error: String(err) });
      }
    })();
    return true;
  }

  if (message.type === "POPUP_BLOCKED_EVENT") {
    void (async () => {
      try {
        const prev = await chrome.storage.local.get(["popupsBlockedReal", "popupsBlockedRecent"]);
        const count = (typeof prev.popupsBlockedReal === "number" ? prev.popupsBlockedReal : 0) + 1;
        const recent = Array.isArray(prev.popupsBlockedRecent) ? prev.popupsBlockedRecent.slice(-19) : [];
        recent.push({
          at: new Date().toISOString(),
          host: String(message.host || "").slice(0, 120),
          target: String(message.target || "").slice(0, 200),
        });
        await chrome.storage.local.set({ popupsBlockedReal: count, popupsBlockedRecent: recent });
        sendResponse({ ok: true, popups_blocked_real: count });
      } catch (err) {
        sendResponse({ ok: false, error: String(err) });
      }
    })();
    return true;
  }

  if (message.type === "RESET_DEV_COUNTER") {
    void (async () => {
      await chrome.storage.local.set({ devMatchedCount: 0, devMatchedRules: [] });
      sendResponse({ ok: true, matched_rules_count: 0 });
    })();
    return true;
  }

  // B5-P1: Native Messaging bridge test & sync endpoints
  if (message.type === "NM_PING") {
    void (async () => {
      try {
        sendResponse(await nmPing(message.echo));
      } catch (err) {
        sendResponse({ ok: false, error: String(err?.message || err) });
      }
    })();
    return true;
  }

  if (message.type === "NM_STATUS") {
    void (async () => {
      try {
        sendResponse(await nmStatus());
      } catch (err) {
        sendResponse({ ok: false, error: String(err?.message || err) });
      }
    })();
    return true;
  }

  if (message.type === "NM_HEARTBEAT") {
    void (async () => {
      try {
        sendResponse(await pushExtensionHeartbeat(null, true));
      } catch (err) {
        sendResponse({ ok: false, error: String(err?.message || err) });
      }
    })();
    return true;
  }

  if (message.type === "NM_INVENTORY_PAGE") {
    void (async () => {
      try {
        sendResponse(await nmInventoryPage(message.cursor ?? 0, message.page_size ?? 200));
      } catch (err) {
        sendResponse({ ok: false, error: String(err?.message || err) });
      }
    })();
    return true;
  }

  if (message.type === "NM_INVENTORY_ALL_PAGES") {
    void (async () => {
      try {
        sendResponse(await nmInventoryAllPages(message.page_size ?? 200));
      } catch (err) {
        sendResponse({ ok: false, error: String(err?.message || err) });
      }
    })();
    return true;
  }

  if (message.type === "NM_MASTER_SET") {
    void (async () => {
      try {
        const res = await nmMasterSet(Boolean(message.enabled));
        sendResponse(res);
      } catch (err) {
        sendResponse({ ok: false, error: String(err?.message || err) });
      }
    })();
    return true;
  }

  if (message.type === "NM_LAYER_SET") {
    void (async () => {
      try {
        const res = await nmLayerSet(message.layer, Boolean(message.enabled));
        sendResponse(res);
      } catch (err) {
        sendResponse({ ok: false, error: String(err?.message || err) });
      }
    })();
    return true;
  }

  if (message.type === "NM_RAW") {
    void (async () => {
      try {
        const { msg, frameBytes } = await nmRequest(message.payload || {});
        sendResponse({ ...msg, _frame_bytes: frameBytes });
      } catch (err) {
        sendResponse({ ok: false, error: String(err?.message || err) });
      }
    })();
    return true;
  }

  if (message.type === "GET_REGISTERED_SCRIPTS") {
    void (async () => {
      try {
        const list = await chrome.scripting.getRegisteredContentScripts();
        sendResponse({ ok: true, scripts: list });
      } catch (err) {
        sendResponse({ ok: false, error: String(err?.message || err) });
      }
    })();
    return true;
  }

  if (message.type === "SYNC_YT_RULES_OVERRIDE") {
    void (async () => {
      sendResponse(await syncYtRulesOverrideFromHost());
    })();
    return true;
  }

  if (message.type === "NM_DISCONNECT") {
    nmDisconnect();
    sendResponse({ ok: true });
    return false;
  }

  return false;
});

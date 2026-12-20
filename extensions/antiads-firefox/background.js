// DriveShift Anti-Ads — Dedicated Firefox MV3 Event Page (P4.1–P4.4).
// Uses Firefox MV3 non-persistent event page (`background.scripts` + `type: "module"`),
// dynamic `scripting.registerContentScripts` with automatic `world: "MAIN"` probe + tested
// `fallback-main-injector.js` fallback, and Native Messaging host `com.driveshift.antiads`.

const api = globalThis.browser || globalThis.chrome;
const NATIVE_HOST_NAME = "com.driveshift.antiads";
const D2_ECOMMERCE_WHITELIST = [
  "shopee.vn", "shopeefood.vn", "tiki.vn", "lazada.vn", "sendo.vn", "voso.vn",
  "chotot.com", "thegioididong.com", "dienmayxanh.com", "topzone.vn",
  "fptshop.com.vn", "cellphones.com.vn", "nguyenkim.com", "bachhoaxanh.com", "winmart.vn",
];

let syncQueue = Promise.resolve();

function buildDynamicScripts(useMainWorld) {
  const base = [
    {
      id: "antiads_cosmetic",
      matches: ["<all_urls>"],
      js: ["cosmetic/content.js"],
      runAt: "document_start",
      allFrames: true,
      persistAcrossSessions: false,
    },
    {
      id: "antiads_scriptlets_bridge",
      matches: ["<all_urls>"],
      js: ["scriptlets/bridge.js"],
      runAt: "document_start",
      allFrames: true,
      persistAcrossSessions: false,
    },
  ];
  if (useMainWorld) {
    base.push(
      {
        id: "antiads_scriptlets_main",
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
        id: "antiads_yt_hook",
        matches: ["*://*.youtube.com/*"],
        js: ["src/yt-hook.js"],
        runAt: "document_start",
        allFrames: true,
        world: "MAIN",
        persistAcrossSessions: false,
      }
    );
  } else {
    base.push({
      id: "antiads_main_fallback",
      matches: ["<all_urls>"],
      js: ["fallback-main-injector.js"],
      runAt: "document_start",
      allFrames: true,
      persistAcrossSessions: false,
    });
  }
  return base;
}

async function syncScripts(enabled) {
  const run = async () => {
    const existing = await api.scripting.getRegisteredContentScripts();
    if (!enabled) {
      if (existing.length > 0) await api.scripting.unregisterContentScripts();
      return { world_mode: "OFF", registered: [] };
    }
    if (existing.length > 0) await api.scripting.unregisterContentScripts();
    try {
      await api.scripting.registerContentScripts(buildDynamicScripts(true));
      return { world_mode: "MAIN", registered: await api.scripting.getRegisteredContentScripts() };
    } catch {
      await api.scripting.registerContentScripts(buildDynamicScripts(false));
      return {
        world_mode: "FALLBACK_SCRIPT_TAG",
        registered: await api.scripting.getRegisteredContentScripts(),
      };
    }
  };
  const next = syncQueue.then(run, run);
  syncQueue = next.catch(() => ({ world_mode: "ERROR", registered: [] }));
  return next;
}

/**
 * P4.2 Mandatory Live Firefox Capability Probe.
 * Returns structured PASS/FAIL matrix with real runtime API evidence.
 */
export async function runFirefoxCapabilityProbe() {
  const dnr = api.declarativeNetRequest;
  const results = {};

  const tryDynamicRule = async (id, rule) => {
    try {
      await dnr.updateSessionRules({ removeRuleIds: [id], addRules: [rule] });
      const active = await dnr.getSessionRules();
      await dnr.updateSessionRules({ removeRuleIds: [id] });
      return { pass: active.some((r) => r.id === id), error: null };
    } catch (e) {
      return { pass: false, error: String(e?.message || e) };
    }
  };

  results.requestDomains = await tryDynamicRule(991001, {
    id: 991001, priority: 1, action: { type: "block" },
    condition: { requestDomains: ["probe-ads.invalid"], resourceTypes: ["script"] },
  });
  results.initiatorDomains = await tryDynamicRule(991002, {
    id: 991002, priority: 1, action: { type: "block" },
    condition: { urlFilter: "||probe-ads.invalid^", initiatorDomains: ["example.com"], resourceTypes: ["script"] },
  });
  results.priority = await tryDynamicRule(991003, {
    id: 991003, priority: 5, action: { type: "block" },
    condition: { urlFilter: "||probe-prio.invalid^", resourceTypes: ["script"] },
  });
  results.allow = await tryDynamicRule(991004, {
    id: 991004, priority: 5, action: { type: "allow" },
    condition: { urlFilter: "||probe-allow.invalid^", resourceTypes: ["script"] },
  });
  results.redirect = await tryDynamicRule(991005, {
    id: 991005, priority: 2, action: { type: "redirect", redirect: { extensionPath: "/src/yt-hook.js" } },
    condition: { urlFilter: "||probe-redir.invalid^", resourceTypes: ["script"] },
  });

  try {
    const rx = await dnr.isRegexSupported({ regex: "^https?://ads\\.example\\.invalid/[0-9]+\\.js$" });
    results.regexFilter = { pass: Boolean(rx?.isSupported), detail: rx };
  } catch (e) {
    results.regexFilter = { pass: false, error: String(e?.message || e) };
  }

  try {
    const enabledSets = await dnr.getEnabledRulesets();
    results.static_rulesets = { pass: enabledSets.length > 0, enabled_count: enabledSets.length, enabledSets };
  } catch (e) {
    results.static_rulesets = { pass: false, error: String(e?.message || e) };
  }

  try {
    const avail = await dnr.getAvailableStaticRuleCount();
    results.quota = {
      pass: typeof avail === "number" && avail >= 0,
      available_static_rule_count: avail,
      MAX_NUMBER_OF_STATIC_RULES: dnr.MAX_NUMBER_OF_STATIC_RULES,
      MAX_NUMBER_OF_ENABLED_STATIC_RULESETS: dnr.MAX_NUMBER_OF_ENABLED_STATIC_RULESETS,
      MAX_NUMBER_OF_REGEX_RULES: dnr.MAX_NUMBER_OF_REGEX_RULES,
    };
  } catch (e) {
    results.quota = { pass: false, error: String(e?.message || e) };
  }

  try {
    await api.scripting.registerContentScripts([{
      id: "probe_world_main", matches: ["https://example.invalid/*"], js: ["src/yt-hook.js"],
      runAt: "document_start", world: "MAIN", persistAcrossSessions: false,
    }]);
    await api.scripting.unregisterContentScripts({ ids: ["probe_world_main"] });
    results.world_MAIN = { pass: true, fallback: null };
  } catch (e) {
    results.world_MAIN = { pass: false, error: String(e?.message || e), fallback: "fallback-main-injector.js" };
  }

  try {
    const nativeResp = await api.runtime.sendNativeMessage(NATIVE_HOST_NAME, { v: 1, op: "ping" });
    results.native_messaging = { pass: Boolean(nativeResp?.ok && nativeResp?.pong), response: nativeResp };
  } catch (e) {
    results.native_messaging = { pass: false, error: String(e?.message || e) };
  }

  return {
    browser: navigator.userAgent,
    gecko_id: api.runtime.id,
    captured_at: new Date().toISOString(),
    results,
  };
}

async function bootSync(trigger) {
  const stored = await api.storage.local.get(["antiads_enabled"]);
  let desired = stored.antiads_enabled !== false;
  if (desired) {
    try {
      const host = await api.runtime.sendNativeMessage(NATIVE_HOST_NAME, { v: 1, op: "status" });
      if (host?.ok && host.app_connected && host.status?.master === "OFF") desired = false;
    } catch {}
  }
  const allIds = (api.runtime.getManifest().declarative_net_request?.rule_resources || []).map((r) => r.id);
  if (desired) {
    const enableIds = allIds.filter((id) => id !== "ruleset_05_popups");
    await api.declarativeNetRequest.updateEnabledRulesets({ enableRulesetIds: enableIds, disableRulesetIds: ["ruleset_05_popups"] });
    await syncScripts(true);
  } else {
    await api.declarativeNetRequest.updateEnabledRulesets({ enableRulesetIds: [], disableRulesetIds: allIds });
    await syncScripts(false);
  }
  await api.storage.local.set({ antiads_enabled: desired, lastTrigger: trigger });
}

api.runtime.onInstalled.addListener((d) => { void bootSync(`onInstalled:${d.reason}`); });
api.runtime.onStartup.addListener(() => { void bootSync("onStartup"); });

api.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
  if (!msg || typeof msg.type !== "string") return false;
  if (msg.type === "RUN_FIREFOX_CAPABILITY_PROBE") {
    void runFirefoxCapabilityProbe().then(sendResponse);
    return true;
  }
  if (msg.type === "GET_COSMETIC_CSS") {
    const host = String(msg.hostname || "").toLowerCase().replace(/\.$/, "");
    if (D2_ECOMMERCE_WHITELIST.some((d) => host === d || host.endsWith(`.${d}`))) {
      sendResponse({ ok: true, enabled: true, css: "", specificMatchedCount: 0 });
      return false;
    }
    void (async () => {
      const stored = await api.storage.local.get(["antiads_enabled"]);
      if (stored.antiads_enabled === false) {
        sendResponse({ ok: true, enabled: false, css: "", specificMatchedCount: 0 });
        return;
      }
      const generic = await (await fetch(api.runtime.getURL("cosmetic/generic.css"))).text().catch(() => "");
      sendResponse({ ok: true, enabled: true, css: generic, specificMatchedCount: 0 });
    })();
    return true;
  }
  return false;
});

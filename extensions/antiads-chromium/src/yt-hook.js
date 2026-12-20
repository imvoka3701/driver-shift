// DriveShift Anti-Ads — YouTube Deep Ad-Block Hook (world: "MAIN", document_start).
// Original MIT implementation (zero third-party/GPLv3 code). Strictly fail-open.
//
// Coverage:
//  1. SSR payloads: `window.ytInitialPlayerResponse` & `window.ytInitialData`.
//  2. Network APIs (`window.fetch` & `XMLHttpRequest`):
//     - `/youtubei/v1/player` & `/youtubei/v1/player/ad_break` & `/get_midroll_info`
//     - `/youtubei/v1/next` (top-level + nested `playerResponse` + companion/watch-next ad slots)
//     - `/youtubei/v1/reel/reel_item_watch` & `/youtubei/v1/reel/reel_watch_sequence` (Shorts ads)
//     - `/youtubei/v1/browse` & `/youtubei/v1/search` (Home masthead, promoted feed & search ads)
//  3. Zero-polling `#movie_player` MutationObserver safety-net:
//     - ONLY active while `.ad-showing` or `.ad-interrupting` is set on `#movie_player`
//     - Mutes ad, clicks skip button, fast-forwards finite client-side ad stream (`<= 600s`),
//       and restores original user mute state immediately once main content resumes.
//
// Strict Safety Invariants:
//  - NEVER modifies: `po_token`, `streamingData`, `signatureCipher`, `serverAbrStreamingUrl`,
//    `playabilityStatus`, or DRM/license fields.
//  - Limitation (D10): cannot defeat pure server-side ad insertion (SABR) stitched into media streams.

(() => {
  try {
    if (globalThis.__dsYtHookInstalled) return;
    globalThis.__dsYtHookInstalled = true;
    // B5-P2 (9.5): Page-context marker verifying dynamic MAIN-world injection & clean removal on OFF + reload.
    globalThis.__dsYtHookVersion = "0.1.0";

    const PLAYER_AD_KEYS = [
      "adPlacements",
      "adSlots",
      "playerAds",
      "adBreakHeartbeatParams",
      "adBreakParams",
    ];
    const NEXT_AD_KEYS = ["adPlacements", "adSlots", "playerAds"];
    const ENFORCEMENT_KEYS = [
      "bkaEnforcementMessageViewModel",
      "enforcementMessageViewModel",
    ];
    const FEED_AD_WRAPPER_KEYS = new Set([
      "adSlotRenderer",
      "promotedSparklesWebRenderer",
      "promotedSparklesTextSearchRenderer",
      "promotedVideoRenderer",
      "displayAdRenderer",
      "actionCompanionAdRenderer",
      "inFeedAdLayoutRenderer",
      "bannerPromoRenderer",
      "statementBannerRenderer",
      "primetimePromoRenderer",
      "searchPyvRenderer",
      "videoMastheadAdV3Renderer",
      "playerLegacyDesktopWatchAdsRenderer",
      "companionSlots",
    ]);
    const PROTECTED_SUBTREES = new Set([
      "streamingData",
      "videoDetails",
      "microformat",
      "playabilityStatus",
      "captions",
      "storyboards",
      "po_token",
      "serverAbrStreamingUrl",
    ]);
    const IDENT_RE = /^[a-zA-Z0-9_-]{2,80}$/;
    const DRIFT_KEY_RE = /(adPlacement|adSlot|playerAd|adBreak|enforcement|bkaEnforcement)/i;
    const MAX_LOG = 80;
    const MAX_WALK_DEPTH = 14;
    const MAX_WALK_NODES = 6000;
    const CIRCUIT_BREAKER_THRESHOLD = 3;

    let consecutivePlayErrors = 0;

    const diag = (globalThis.__antiads_yt = {
      revision: "hardened-v4",
      pruned: 0,
      feedAdsPruned: 0,
      shortsAdsPruned: 0,
      enforcementPruned: 0,
      domAdSkips: 0,
      domOverlayClosed: 0,
      domEnforcementDismissed: 0,
      circuitOpen: false,
      consecutivePlayErrors: 0,
      rulesOverrideVersion: null,
      overrideAppliedCount: 0,
      suspectedNewAdKeys: [],
      keys: [],
      endpoints: [],
    });

    /**
     * Risk #1 Mitigation: Declarative data-only rule override (ZERO eval / ZERO remote JS;
     * strictly validates plain ASCII identifier strings & NEVER allows touching PROTECTED_SUBTREES).
     */
    const applyRulesOverride = (cfg) => {
      try {
        if (!cfg || typeof cfg !== "object" || Array.isArray(cfg)) return 0;
        let added = 0;
        const addToArr = (arr, list, cap) => {
          if (!Array.isArray(list)) return;
          for (const raw of list) {
            if (arr.length >= cap) break;
            if (typeof raw !== "string" || !IDENT_RE.test(raw)) continue;
            if (PROTECTED_SUBTREES.has(raw) || arr.includes(raw)) continue;
            arr.push(raw);
            added += 1;
          }
        };
        const addToSet = (set, list, cap) => {
          if (!Array.isArray(list)) return;
          for (const raw of list) {
            if (set.size >= cap) break;
            if (typeof raw !== "string" || !IDENT_RE.test(raw)) continue;
            if (PROTECTED_SUBTREES.has(raw) || set.has(raw)) continue;
            set.add(raw);
            added += 1;
          }
        };
        addToArr(PLAYER_AD_KEYS, cfg.extraPlayerAdKeys, 64);
        addToArr(NEXT_AD_KEYS, cfg.extraNextAdKeys, 64);
        addToArr(ENFORCEMENT_KEYS, cfg.extraEnforcementKeys, 32);
        addToSet(FEED_AD_WRAPPER_KEYS, cfg.extraFeedAdWrapperKeys, 128);
        if (typeof cfg.version === "string" && cfg.version.length <= 64) {
          diag.rulesOverrideVersion = cfg.version;
        }
        diag.overrideAppliedCount += added;
        return added;
      } catch {
        return 0;
      }
    };

    if (globalThis.__dsYtRulesOverride && typeof globalThis.__dsYtRulesOverride === "object") {
      applyRulesOverride(globalThis.__dsYtRulesOverride);
    }
    if (typeof globalThis.addEventListener === "function") {
      globalThis.addEventListener("ds-antiads-yt-rules", (ev) => {
        if (ev && ev.detail) applyRulesOverride(ev.detail);
      });
    }

    const detectSchemaDrift = (obj, knownKeys) => {
      try {
        if (!obj || typeof obj !== "object" || Array.isArray(obj)) return;
        const keys = Object.keys(obj);
        for (let i = 0; i < keys.length; i += 1) {
          const k = keys[i];
          if (PROTECTED_SUBTREES.has(k) || knownKeys.includes(k)) continue;
          if (DRIFT_KEY_RE.test(k) && !diag.suspectedNewAdKeys.includes(k)) {
            if (diag.suspectedNewAdKeys.length < 32) {
              diag.suspectedNewAdKeys.push(k);
            }
          }
        }
      } catch {}
    };

    const updateCircuitBreakerFromPlayer = (obj) => {
      try {
        const ps = obj && obj.playabilityStatus;
        if (!ps || typeof ps !== "object") return;
        const st = String(ps.status || "").toUpperCase();
        if (st === "OK") {
          consecutivePlayErrors = 0;
          diag.consecutivePlayErrors = 0;
        } else if (st === "UNPLAYABLE" || st === "ERROR") {
          consecutivePlayErrors += 1;
          diag.consecutivePlayErrors = consecutivePlayErrors;
          if (consecutivePlayErrors >= CIRCUIT_BREAKER_THRESHOLD) {
            diag.circuitOpen = true;
          }
        }
      } catch {}
    };

    const recordPrune = (endpoint, removedKeys) => {
      try {
        if (!removedKeys.length) return;
        diag.pruned += 1;
        for (const k of removedKeys) {
          if (diag.keys.length >= MAX_LOG) diag.keys.shift();
          diag.keys.push(k);
        }
        if (diag.endpoints.length >= MAX_LOG) diag.endpoints.shift();
        diag.endpoints.push(endpoint);
      } catch {}
    };

    const classifyEndpoint = (urlStr) => {
      if (typeof urlStr !== "string") return null;
      if (urlStr.includes("/youtubei/v1/player/ad_break") || urlStr.includes("/get_midroll_info")) {
        return { endpoint: "ad_break", mode: "player", keys: PLAYER_AD_KEYS };
      }
      if (urlStr.includes("/youtubei/v1/player")) {
        return { endpoint: "player", mode: "player", keys: PLAYER_AD_KEYS };
      }
      if (urlStr.includes("/youtubei/v1/next")) {
        return { endpoint: "next", mode: "next", keys: NEXT_AD_KEYS };
      }
      if (urlStr.includes("/youtubei/v1/reel/reel_item_watch")) {
        return { endpoint: "reel_item_watch", mode: "shorts", keys: PLAYER_AD_KEYS };
      }
      if (urlStr.includes("/youtubei/v1/reel/reel_watch_sequence")) {
        return { endpoint: "reel_watch_sequence", mode: "shorts_seq", keys: PLAYER_AD_KEYS };
      }
      if (urlStr.includes("/youtubei/v1/browse")) {
        return { endpoint: "browse", mode: "feed", keys: NEXT_AD_KEYS };
      }
      if (urlStr.includes("/youtubei/v1/search")) {
        return { endpoint: "search", mode: "feed", keys: NEXT_AD_KEYS };
      }
      return null;
    };

    const pruneKeysInPlace = (obj, keysToRemove, removedOut) => {
      if (!obj || typeof obj !== "object" || Array.isArray(obj)) return false;
      let changed = false;
      for (const k of keysToRemove) {
        if (Object.prototype.hasOwnProperty.call(obj, k)) {
          delete obj[k];
          removedOut.push(k);
          changed = true;
        }
      }
      return changed;
    };

    const isAdArrayItem = (item) => {
      if (!item || typeof item !== "object" || Array.isArray(item)) return false;
      for (const adKey of FEED_AD_WRAPPER_KEYS) {
        if (Object.prototype.hasOwnProperty.call(item, adKey)) return true;
      }
      // Rich grid items wrapping an adSlotRenderer (`richItemRenderer.content.adSlotRenderer`)
      const richContent = item.richItemRenderer && item.richItemRenderer.content;
      if (richContent && typeof richContent === "object") {
        for (const adKey of FEED_AD_WRAPPER_KEYS) {
          if (Object.prototype.hasOwnProperty.call(richContent, adKey)) return true;
        }
      }
      // Shorts sequence ad entries (`command.reelWatchEndpoint.adClientParams` or `adSlotRenderer`)
      const rwe = item.command && item.command.reelWatchEndpoint;
      if (rwe && typeof rwe === "object" && Object.prototype.hasOwnProperty.call(rwe, "adClientParams")) {
        return true;
      }
      return false;
    };

    /**
     * Bounded DFS pruner for `ytInitialData`, `/browse`, `/search`, `/next`, and Shorts responses.
     * Strips ONLY ad slot wrappers & nested player ad metadata; skips `streamingData`/`videoDetails`/etc.
     */
    const pruneFeedTree = (root, isShorts) => {
      if (!root || typeof root !== "object") return 0;
      let removedCount = 0;
      let visited = 0;
      const stack = [{ node: root, depth: 0 }];

      while (stack.length > 0 && visited < MAX_WALK_NODES) {
        const { node, depth } = stack.pop();
        if (!node || typeof node !== "object" || depth > MAX_WALK_DEPTH) continue;
        visited += 1;

        if (Array.isArray(node)) {
          let writeIdx = 0;
          for (let i = 0; i < node.length; i += 1) {
            const item = node[i];
            if (isAdArrayItem(item)) {
              removedCount += 1;
              continue;
            }
            node[writeIdx++] = item;
            if (item && typeof item === "object") {
              stack.push({ node: item, depth: depth + 1 });
            }
          }
          if (writeIdx !== node.length) node.length = writeIdx;
          continue;
        }

        const keys = Object.keys(node);
        for (let i = 0; i < keys.length; i += 1) {
          const k = keys[i];
          if (PROTECTED_SUBTREES.has(k)) continue;
          if (FEED_AD_WRAPPER_KEYS.has(k)) {
            delete node[k];
            removedCount += 1;
            continue;
          }
          const val = node[k];
          if (k === "playerResponse" && val && typeof val === "object" && !Array.isArray(val)) {
            const nestedRemoved = [];
            if (pruneKeysInPlace(val, PLAYER_AD_KEYS, nestedRemoved)) {
              removedCount += nestedRemoved.length;
            }
            continue;
          }
          if (val && typeof val === "object") {
            stack.push({ node: val, depth: depth + 1 });
          }
        }
      }

      if (removedCount > 0) {
        if (isShorts) diag.shortsAdsPruned += removedCount;
        else diag.feedAdsPruned += removedCount;
      }
      return removedCount;
    };

    const stripEnforcementUi = (obj, removedOut) => {
      if (!obj || typeof obj !== "object") return false;
      const msgRenderers = obj.auxiliaryUi && obj.auxiliaryUi.messageRenderers;
      if (!msgRenderers || typeof msgRenderers !== "object") return false;
      let changed = false;
      for (const k of ENFORCEMENT_KEYS) {
        if (Object.prototype.hasOwnProperty.call(msgRenderers, k)) {
          delete msgRenderers[k];
          removedOut.push(`aux:${k}`);
          diag.enforcementPruned += 1;
          changed = true;
        }
      }
      return changed;
    };

    const prunePayload = (obj, spec, sourcePrefix) => {
      if (diag.circuitOpen) return { changed: false, data: obj };
      if (!obj || typeof obj !== "object" || Array.isArray(obj)) return { changed: false, data: obj };
      const removedKeys = [];
      let changed = false;

      if (spec.mode === "player") {
        detectSchemaDrift(obj, spec.keys);
        updateCircuitBreakerFromPlayer(obj);
        if (diag.circuitOpen) return { changed: false, data: obj };
        // Shallow copy top-level for playerResponse so callers comparing object refs stay clean
        const copy = { ...obj };
        if (pruneKeysInPlace(copy, spec.keys, removedKeys)) {
          changed = true;
        }
        if (stripEnforcementUi(copy, removedKeys)) {
          changed = true;
        }
        if (copy.playerResponse && typeof copy.playerResponse === "object") {
          detectSchemaDrift(copy.playerResponse, PLAYER_AD_KEYS);
          const nestedCopy = { ...copy.playerResponse };
          if (pruneKeysInPlace(nestedCopy, PLAYER_AD_KEYS, removedKeys) || stripEnforcementUi(nestedCopy, removedKeys)) {
            copy.playerResponse = nestedCopy;
            changed = true;
          }
        }
        if (changed) {
          recordPrune(`${sourcePrefix}:${spec.endpoint}`, removedKeys);
          return { changed: true, data: copy };
        }
        return { changed: false, data: obj };
      }

      // Modes: next, shorts, shorts_seq, feed
      detectSchemaDrift(obj, spec.keys);
      if (pruneKeysInPlace(obj, spec.keys, removedKeys)) {
        changed = true;
      }
      if (stripEnforcementUi(obj, removedKeys)) {
        changed = true;
      }
      const treeRemoved = pruneFeedTree(obj, spec.mode === "shorts" || spec.mode === "shorts_seq");
      if (treeRemoved > 0) {
        removedKeys.push(`tree_ad_slots:${treeRemoved}`);
        changed = true;
      }
      if (changed) {
        recordPrune(`${sourcePrefix}:${spec.endpoint}`, removedKeys);
        return { changed: true, data: obj };
      }
      return { changed: false, data: obj };
    };

    // ------------------------------------------------------------------------
    // 1. Hook SSR `window.ytInitialPlayerResponse` & `window.ytInitialData`
    // ------------------------------------------------------------------------
    const hookGlobalJsonProp = (propName, spec) => {
      try {
        let currentVal = globalThis[propName];
        if (currentVal && typeof currentVal === "object") {
          const res = prunePayload(currentVal, spec, "ssr");
          currentVal = res.data;
        }
        const desc = Object.getOwnPropertyDescriptor(globalThis, propName);
        if (!desc || desc.configurable !== false) {
          Object.defineProperty(globalThis, propName, {
            configurable: true,
            enumerable: true,
            get() {
              return currentVal;
            },
            set(next) {
              try {
                const res = prunePayload(next, spec, "ssr");
                currentVal = res.data;
              } catch {
                currentVal = next;
              }
            },
          });
        }
      } catch {}
    };

    hookGlobalJsonProp("ytInitialPlayerResponse", {
      endpoint: "ytInitialPlayerResponse",
      mode: "player",
      keys: PLAYER_AD_KEYS,
    });
    hookGlobalJsonProp("ytInitialData", {
      endpoint: "ytInitialData",
      mode: "feed",
      keys: NEXT_AD_KEYS,
    });

    // ------------------------------------------------------------------------
    // 2. Hook `window.fetch` (ONLY YouTube API endpoints; zero overhead elsewhere)
    // ------------------------------------------------------------------------
    if (typeof globalThis.fetch === "function") {
      const origFetch = globalThis.fetch;
      globalThis.fetch = function (input, _init) {
        let urlStr = "";
        try {
          urlStr = typeof input === "string" ? input : (input && input.url) || "";
        } catch {}
        const spec = classifyEndpoint(urlStr);
        if (!spec) {
          return origFetch.apply(this, arguments);
        }
        return origFetch.apply(this, arguments).then((res) => {
          try {
            if (!res || res.status !== 200) return res;
            return res
              .clone()
              .text()
              .then((txt) => {
                try {
                  if (!txt || txt.charCodeAt(0) !== 123) return res; // Fast-reject non-JSON-object bodies
                  const parsed = JSON.parse(txt);
                  const out = prunePayload(parsed, spec, "fetch");
                  if (!out.changed) return res;
                  const headers = new Headers(res.headers);
                  headers.delete("content-length");
                  headers.delete("content-encoding");
                  return new Response(JSON.stringify(out.data), {
                    status: res.status,
                    statusText: res.statusText,
                    headers,
                  });
                } catch {
                  return res;
                }
              })
              .catch(() => res);
          } catch {
            return res;
          }
        });
      };
    }

    // ------------------------------------------------------------------------
    // 3. Hook `XMLHttpRequest` (WeakMap-backed -> zero memory leak across 20m+ soak)
    // ------------------------------------------------------------------------
    if (typeof globalThis.XMLHttpRequest === "function") {
      const xhrMeta = new WeakMap();
      const origOpen = XMLHttpRequest.prototype.open;
      XMLHttpRequest.prototype.open = function (_method, url) {
        try {
          const spec = classifyEndpoint(typeof url === "string" ? url : String(url || ""));
          if (spec) xhrMeta.set(this, { spec, cachedText: null, cachedJson: null, processed: false });
          else xhrMeta.delete(this);
        } catch {}
        return origOpen.apply(this, arguments);
      };

      const textDesc = Object.getOwnPropertyDescriptor(XMLHttpRequest.prototype, "responseText");
      const respDesc = Object.getOwnPropertyDescriptor(XMLHttpRequest.prototype, "response");

      const processXhr = (xhr, rawText) => {
        const meta = xhrMeta.get(xhr);
        if (!meta) return { changed: false, text: rawText, json: null };
        if (meta.processed) {
          return { changed: meta.cachedText !== null, text: meta.cachedText ?? rawText, json: meta.cachedJson };
        }
        meta.processed = true;
        try {
          if (xhr.readyState !== 4 || xhr.status !== 200 || typeof rawText !== "string") {
            return { changed: false, text: rawText, json: null };
          }
          const parsed = JSON.parse(rawText);
          const out = prunePayload(parsed, meta.spec, "xhr");
          if (!out.changed) return { changed: false, text: rawText, json: null };
          meta.cachedJson = out.data;
          meta.cachedText = JSON.stringify(out.data);
          return { changed: true, text: meta.cachedText, json: meta.cachedJson };
        } catch {
          return { changed: false, text: rawText, json: null };
        }
      };

      if (textDesc && textDesc.configurable && typeof textDesc.get === "function") {
        Object.defineProperty(XMLHttpRequest.prototype, "responseText", {
          configurable: true,
          enumerable: textDesc.enumerable,
          get() {
            const raw = textDesc.get.call(this);
            try {
              if (xhrMeta.has(this)) {
                return processXhr(this, raw).text;
              }
            } catch {}
            return raw;
          },
        });
      }

      if (respDesc && respDesc.configurable && typeof respDesc.get === "function") {
        Object.defineProperty(XMLHttpRequest.prototype, "response", {
          configurable: true,
          enumerable: respDesc.enumerable,
          get() {
            const raw = respDesc.get.call(this);
            try {
              const meta = xhrMeta.get(this);
              if (meta && this.readyState === 4 && this.status === 200) {
                if (typeof raw === "string") {
                  return processXhr(this, raw).text;
                }
                if (raw && typeof raw === "object" && this.responseType === "json") {
                  if (!meta.processed) {
                    meta.processed = true;
                    const out = prunePayload(raw, meta.spec, "xhr");
                    if (out.changed) meta.cachedJson = out.data;
                  }
                  if (meta.cachedJson) return meta.cachedJson;
                }
              }
            } catch {}
            return raw;
          },
        });
      }
    }

    // ------------------------------------------------------------------------
    // 4. Zero-Polling `#movie_player` Ad-State & Enforcement Safety-Net
    // ------------------------------------------------------------------------
    const SKIP_BUTTON_SEL =
      ".ytp-skip-ad-button, .ytp-ad-skip-button-modern, .ytp-ad-skip-button, .ytp-ad-skip-button-slot button";
    const OVERLAY_CLOSE_SEL = ".ytp-ad-overlay-close-button";

    let activePlayerEl = null;
    let playerClassObserver = null;
    let popupObserver = null;
    let inAdEpisode = false;
    let savedUserMuted = null;
    let savedUserRate = null;

    const dismissEnforcementModal = () => {
      try {
        const wall = document.querySelector("ytd-enforcement-message-view-model");
        if (!wall) return;
        const dialog = wall.closest("tp-yt-paper-dialog") || wall;
        if (dialog && dialog.style && dialog.style.display !== "none") {
          dialog.style.setProperty("display", "none", "important");
          const backdrop = document.querySelector("tp-yt-iron-overlay-backdrop");
          if (backdrop && backdrop.style) backdrop.style.setProperty("display", "none", "important");
          diag.domEnforcementDismissed += 1;
          const v = document.querySelector("#movie_player video.html5-main-video, #movie_player video");
          if (v && v.paused && typeof v.play === "function") {
            v.play().catch(() => {});
          }
        }
      } catch {}
    };

    const handleAdState = (player) => {
      try {
        dismissEnforcementModal();
        if (!player) return;
        const isAd =
          player.classList.contains("ad-showing") ||
          player.classList.contains("ad-interrupting");
        const video = player.querySelector("video.html5-main-video") || player.querySelector("video");

        // Close in-player overlay banner if present
        const overlayClose = player.querySelector(OVERLAY_CLOSE_SEL);
        if (overlayClose && typeof overlayClose.click === "function") {
          overlayClose.click();
          diag.domOverlayClosed += 1;
        }

        if (!isAd) {
          if (inAdEpisode) {
            inAdEpisode = false;
            if (video) {
              if (savedUserMuted !== null) video.muted = savedUserMuted;
              if (savedUserRate !== null && Number.isFinite(savedUserRate) && savedUserRate > 0) {
                try { video.playbackRate = savedUserRate; } catch {}
              }
            }
            savedUserMuted = null;
            savedUserRate = null;
          }
          return;
        }

        // Ad episode active on client-side / hybrid player
        if (!inAdEpisode) {
          inAdEpisode = true;
          savedUserMuted = video ? Boolean(video.muted) : null;
          savedUserRate = video && Number.isFinite(video.playbackRate) ? video.playbackRate : 1;
        }
        if (video) {
          video.muted = true;
          // 16x muted fast-forward fallback for hybrid ad pods where seeking is throttled
          try {
            if (video.playbackRate < 16) video.playbackRate = 16;
          } catch {}
          // Instant seek ONLY for finite short client-side ad streams (never live streams / main videos)
          if (
            Number.isFinite(video.duration) &&
            video.duration > 0 &&
            video.duration <= 600 &&
            video.currentTime < video.duration - 0.05
          ) {
            video.currentTime = video.duration;
            diag.domAdSkips += 1;
          }
        }
        const skipBtn = player.querySelector(SKIP_BUTTON_SEL);
        if (skipBtn && typeof skipBtn.click === "function") {
          skipBtn.click();
          diag.domAdSkips += 1;
        }
      } catch {}
    };

    const attachPlayerGuard = () => {
      try {
        dismissEnforcementModal();
        if (!popupObserver && typeof MutationObserver === "function") {
          const popupRoot = document.querySelector("ytd-popup-container");
          if (popupRoot) {
            popupObserver = new MutationObserver(() => dismissEnforcementModal());
            popupObserver.observe(popupRoot, { childList: true });
          }
        }
        const player = document.getElementById("movie_player");
        if (!player || player === activePlayerEl) {
          if (player) handleAdState(player);
          return;
        }
        if (playerClassObserver) {
          playerClassObserver.disconnect();
          playerClassObserver = null;
        }
        activePlayerEl = player;
        handleAdState(player);

        if (typeof MutationObserver === "function") {
          playerClassObserver = new MutationObserver(() => handleAdState(player));
          // Observe ONLY class attribute on `#movie_player` (zero document-wide subtree cost!)
          playerClassObserver.observe(player, { attributes: true, attributeFilter: ["class"] });
        }

        const video = player.querySelector("video.html5-main-video") || player.querySelector("video");
        if (video && !video.__dsAdEvtAttached) {
          video.__dsAdEvtAttached = true;
          const onMeta = () => {
            if (
              player.classList.contains("ad-showing") ||
              player.classList.contains("ad-interrupting")
            ) {
              handleAdState(player);
            }
          };
          video.addEventListener("loadedmetadata", onMeta, { passive: true });
          video.addEventListener("durationchange", onMeta, { passive: true });
        }
      } catch {}
    };

    if (typeof document !== "undefined") {
      if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", attachPlayerGuard, { once: true });
      } else {
        attachPlayerGuard();
      }
      // YouTube SPA navigation event fires on every watch/home/shorts transition
      globalThis.addEventListener("yt-navigate-finish", attachPlayerGuard, { passive: true });
      globalThis.addEventListener("yt-page-data-updated", attachPlayerGuard, { passive: true });
    }
  } catch {}
})();

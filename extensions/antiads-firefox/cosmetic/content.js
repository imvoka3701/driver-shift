// DriveShift Anti-Ads — Cosmetic CSS Content Script (B3-P3, Section 4.2).
// Runs at document_start, all_frames: true, matchOriginAsFallback: true.
// Pure CSS-only hiding: asks SW for cached specific + generic CSS and injects <style> directly
// into document.documentElement without waiting for a scripting.insertCSS round-trip.
// Listens to chrome.storage.onChanged so toggling OFF removes injected <style> immediately.

(() => {
  const STYLE_ID = "driveshift-antiads-cosmetic";

  function removeStyle() {
    const existing = document.getElementById(STYLE_ID);
    if (existing && existing.parentNode) {
      existing.parentNode.removeChild(existing);
    }
  }

  function injectStyle(cssText) {
    if (!cssText) {
      removeStyle();
      return;
    }
    let styleEl = document.getElementById(STYLE_ID);
    if (!styleEl) {
      styleEl = document.createElement("style");
      styleEl.id = STYLE_ID;
      styleEl.setAttribute("data-ds-antiads", "1");
      const root = document.documentElement || document.head;
      if (root) {
        root.appendChild(styleEl);
      } else {
        document.addEventListener(
          "DOMContentLoaded",
          () => {
            const target = document.documentElement || document.head;
            if (target && !document.getElementById(STYLE_ID)) {
              target.appendChild(styleEl);
            }
          },
          { once: true }
        );
      }
    }
    if (styleEl.textContent !== cssText) {
      styleEl.textContent = cssText;
    }
  }

  function requestAndApply() {
    let hostname = "";
    try {
      hostname = (window.location && window.location.hostname) || "";
      if (!hostname && window.top && window.top !== window) {
        hostname = window.top.location.hostname || "";
      }
    } catch {
      // Cross-origin frame: hostname may be empty; SW still returns generic CSS.
    }

    chrome.runtime.sendMessage({ type: "GET_COSMETIC_CSS", hostname }, (resp) => {
      if (chrome.runtime.lastError || !resp || !resp.ok) {
        return;
      }
      if (!resp.enabled) {
        removeStyle();
        return;
      }
      injectStyle(resp.css || "");
    });
  }

  // Immediate injection at document_start
  requestAndApply();

  // Live toggle reaction on already-open tabs
  if (chrome.storage && chrome.storage.onChanged) {
    chrome.storage.onChanged.addListener((changes, areaName) => {
      if (areaName !== "local" || !changes.antiads_enabled) return;
      const enabled = changes.antiads_enabled.newValue !== false;
      if (!enabled) {
        removeStyle();
      } else {
        requestAndApply();
      }
    });
  }
})();

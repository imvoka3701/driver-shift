// DriveShift Anti-Ads (Firefox MV3 Fallback Injector — ISOLATED -> page <script> via moz-extension://).
// Used ONLY if Firefox runtime rejects `world: "MAIN"` in `scripting.registerContentScripts` (P4.2).
// Zero inline eval/remote code: loads strictly bundled `web_accessible_resources` script URLs.
(() => {
  try {
    const api = globalThis.browser || globalThis.chrome;
    if (!api?.runtime?.getURL) return;
    const files = [
      "scriptlets/db.js",
      "scriptlets/s1-no-popups-target.js",
      "scriptlets/s2-abort-on-property-read.js",
      "scriptlets/s3-abort-on-property-write.js",
      "scriptlets/s4-set-constant.js",
      "scriptlets/s5-json-prune.js",
      "scriptlets/s6-prevent-fetch.js",
      "scriptlets/loader.js",
    ];
    if (/(^|\.)youtube\.com$/i.test(location.hostname || "")) {
      files.push("src/yt-hook.js");
    }
    const parent = document.documentElement || document.head;
    if (!parent) return;
    for (const rel of files) {
      const s = document.createElement("script");
      s.src = api.runtime.getURL(rel);
      s.async = false;
      s.onload = () => s.remove();
      s.onerror = () => s.remove();
      parent.appendChild(s);
    }
  } catch {}
})();

// DriveShift Anti-Ads S6: prevent-fetch (original MIT implementation, <= 2KB, world MAIN)
(() => {
  try {
    const reg = (globalThis.__dsScriptlets = globalThis.__dsScriptlets || Object.create(null));
    if (reg.s6) return;
    const patterns = [];
    let wrapped = false;

    const matches = (url) => {
      if (!url) return false;
      const low = String(url).toLowerCase();
      if (low === location.href.toLowerCase()) return false;
      for (const p of patterns) {
        if (p && low.includes(p)) return true;
      }
      return false;
    };

    const install = () => {
      if (wrapped || typeof window.fetch !== "function") return;
      wrapped = true;
      const origFetch = window.fetch;
      window.fetch = function (input, init) {
        try {
          const mode = (init && init.mode) || (input && typeof input === "object" && input.mode) || "";
          if (mode !== "navigate") {
            const rawUrl = typeof input === "string" ? input : (input && input.url) || "";
            if (rawUrl && matches(rawUrl)) {
              return Promise.resolve(new Response("", { status: 200, statusText: "OK" }));
            }
          }
        } catch {}
        return origFetch.apply(this, arguments);
      };
    };

    reg.s6 = (patternStr) => {
      try {
        if (typeof patternStr !== "string") return;
        const clean = patternStr.trim().replace(/^url:/i, "").toLowerCase();
        if (clean.length < 4 || clean === "*" || clean === "/") return;
        if (!patterns.includes(clean)) patterns.push(clean);
        install();
      } catch {}
    };
  } catch {}
})();

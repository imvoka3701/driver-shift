// DriveShift S3: abort-on-property-write (original MIT, <=2KB, world MAIN)
(() => {
  try {
    const r = (globalThis.__dsScriptlets = globalThis.__dsScriptlets || Object.create(null));
    if (r.s3) return;
    const tag = "__ds_aopw_" + Math.random().toString(36).slice(2, 10);
    const seen = new Set();
    window.addEventListener("error", (e) => {
      try { if (e && typeof e.message === "string" && e.message.includes(tag)) e.preventDefault(); } catch {}
    }, true);
    const trap = (obj, parts, i) => {
      try {
        if (!obj || (typeof obj !== "object" && typeof obj !== "function")) return;
        const k = parts[i];
        if (!k) return;
        const d = Object.getOwnPropertyDescriptor(obj, k);
        if (d && d.configurable === false) return;
        if (i === parts.length - 1) {
          let v = obj[k];
          Object.defineProperty(obj, k, {
            configurable: true, enumerable: d ? d.enumerable : true,
            get() { return v; },
            set() { throw new ReferenceError(tag); },
          });
          return;
        }
        let v = obj[k];
        if (v && typeof v === "object") { trap(v, parts, i + 1); return; }
        Object.defineProperty(obj, k, {
          configurable: true, enumerable: true,
          get() { return v; },
          set(n) { v = n; if (v && typeof v === "object") trap(v, parts, i + 1); },
        });
      } catch {}
    };
    r.s3 = (p) => {
      try {
        if (typeof p !== "string" || !p || seen.has(p)) return;
        const parts = p.split(".").filter(Boolean);
        if (!parts.length || parts.length > 6) return;
        seen.add(p);
        trap(window, parts, 0);
      } catch {}
    };
  } catch {}
})();

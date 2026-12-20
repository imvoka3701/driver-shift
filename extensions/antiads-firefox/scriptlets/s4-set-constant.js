// DriveShift S4: set-constant (original MIT, <=2KB, world MAIN)
(() => {
  try {
    const r = (globalThis.__dsScriptlets = globalThis.__dsScriptlets || Object.create(null));
    if (r.s4) return;
    const seen = new Set();
    const decode = (raw) => {
      const s = String(raw ?? "").trim();
      if (s === "undefined") return undefined;
      if (s === "false") return false;
      if (s === "true") return true;
      if (s === "null") return null;
      if (s === "''" || s === '""' || s === "emptyStr") return "";
      if (s === "noopFunc") return () => {};
      if (s === "trueFunc") return () => true;
      if (s === "falseFunc") return () => false;
      if (s === "emptyObj") return {};
      if (s === "emptyArr") return [];
      return /^-?\d+(\.\d+)?$/.test(s) ? Number(s) : null;
    };
    const pin = (obj, parts, i, val) => {
      try {
        if (!obj || (typeof obj !== "object" && typeof obj !== "function")) return;
        const k = parts[i];
        if (!k) return;
        const d = Object.getOwnPropertyDescriptor(obj, k);
        if (d && d.configurable === false) return;
        if (i === parts.length - 1) {
          Object.defineProperty(obj, k, { configurable: true, enumerable: true, get: () => val, set() {} });
          return;
        }
        let cur = obj[k];
        if (cur && typeof cur === "object") { pin(cur, parts, i + 1, val); return; }
        Object.defineProperty(obj, k, {
          configurable: true, enumerable: true,
          get() { return cur; },
          set(n) { cur = n; if (cur && typeof cur === "object") pin(cur, parts, i + 1, val); },
        });
      } catch {}
    };
    r.s4 = (p, raw) => {
      try {
        const key = `${p}=${raw}`;
        if (typeof p !== "string" || !p || seen.has(key)) return;
        const parts = p.split(".").filter(Boolean);
        if (!parts.length || parts.length > 6) return;
        seen.add(key);
        pin(window, parts, 0, decode(raw));
      } catch {}
    };
  } catch {}
})();

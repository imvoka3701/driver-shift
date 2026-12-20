// DriveShift S5: json-prune (original MIT, <=2KB, world MAIN)
(() => {
  try {
    const r = (globalThis.__dsScriptlets = globalThis.__dsScriptlets || Object.create(null));
    if (r.s5) return;
    const specs = [];
    let on = false;
    const del = (o, seg, i) => {
      if (!o || typeof o !== "object") return false;
      const k = seg[i];
      if (k === "[]" && Array.isArray(o)) {
        let hit = false;
        for (const it of o) if (del(it, seg, i + 1)) hit = true;
        return hit;
      }
      if (!(k in o)) return false;
      if (i === seg.length - 1) { delete o[k]; return true; }
      return del(o[k], seg, i + 1);
    };
    const has = (o, seg) => {
      let c = o;
      for (const s of seg) { if (!c || typeof c !== "object" || !(s in c)) return false; c = c[s]; }
      return true;
    };
    const hook = () => {
      if (on) return;
      on = true;
      const orig = JSON.parse;
      JSON.parse = function () {
        const res = orig.apply(this, arguments);
        try {
          if (res && typeof res === "object") {
            for (const sp of specs) {
              if (sp.req && !sp.req.every((q) => has(res, q))) continue;
              for (const p of sp.paths) del(res, p, 0);
            }
          }
        } catch {}
        return res;
      };
    };
    r.s5 = (pStr, reqStr) => {
      try {
        if (typeof pStr !== "string" || !pStr.trim()) return;
        const paths = pStr.trim().split(/\s+/).filter(Boolean).map((p) => p.split(".").filter(Boolean));
        const req = typeof reqStr === "string" && reqStr.trim()
          ? reqStr.trim().split(/\s+/).filter(Boolean).map((p) => p.split(".").filter(Boolean))
          : null;
        if (!paths.length) return;
        specs.push({ paths, req });
        hook();
      } catch {}
    };
  } catch {}
})();

// DriveShift Scriptlet Loader (original MIT, <=2KB, world MAIN, document_start)
(() => {
  try {
    if (globalThis.__dsLoaderRan) return;
    globalThis.__dsLoaderRan = true;
    const r = globalThis.__dsScriptlets;
    const db = globalThis.__dsScriptletDb;
    if (!r || !db) return;
    const host = (location.hostname || "").toLowerCase().replace(/\.$/, "");
    const fired = (globalThis.__dsScriptletsFired = []);
    if (host && Array.isArray(db.skipHosts)) {
      for (const s of db.skipHosts) if (host === s || host.endsWith("." + s)) return;
    }
    const chain = [];
    if (host) {
      const p = host.split(".");
      const n = Math.min(3, Math.max(1, p.length - 1));
      for (let i = 0; i < n; i++) chain.push(p.slice(i).join("."));
    }
    if (r.s1 && location.protocol !== "file:") {
      const siteHosts = [];
      let blockCrossSite = false;
      for (const h of chain) {
        const sr = db.popupSiteTargets && db.popupSiteTargets[h];
        if (Array.isArray(sr)) for (const t of sr) siteHosts.push(t);
        if (db.popupBlockAllSites && db.popupBlockAllSites[h]) blockCrossSite = true;
      }
      r.s1({ globalHosts: new Set(db.popupGlobalHosts || []), siteHosts, blockCrossSite });
    }
    for (const h of chain) {
      const dirs = db.siteDirectives && db.siteDirectives[h];
      if (!Array.isArray(dirs)) continue;
      for (const [k, a1, a2] of dirs) {
        if (k === "s1" && r.s1) r.s1({ token: a1 || "" });
        else if (r[k]) r[k](a1, a2);
        fired.push({ host: h, id: k, args: [a1, a2] });
      }
    }
  } catch {}
})();

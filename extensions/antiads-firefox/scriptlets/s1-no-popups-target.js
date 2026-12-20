// DriveShift S1: no-popups-target (original MIT, <=2KB, world MAIN)
(() => {
  try {
  const r = (globalThis.__dsScriptlets = globalThis.__dsScriptlets || Object.create(null));
  if (r.s1) return;
  const st = { on: 0, g: null, s: new Set(), all: 0, tok: [] };
  const hit = (h, set) => {
    if (!h || !set?.size) return 0;
    const p = h.toLowerCase().replace(/\.$/, "").split(".");
    for (let i = 0; i < p.length - 1; i++) if (set.has(p.slice(i).join("."))) return 1;
    return 0;
  };
  const match = (raw) => {
    try {
    const u = new URL(String(raw || ""), location.href), h = u.hostname.toLowerCase();
    if (!h || h === location.hostname.toLowerCase()) return 0;
    if (st.all || hit(h, st.s) || hit(h, st.g)) return 1;
    return st.tok.some((t) => t && u.href.toLowerCase().includes(t)) ? 1 : 0;
    } catch { return 0; }
  };
  const emit = (t) => {
    try {
    globalThis.__dsPopupBlocked = (globalThis.__dsPopupBlocked || 0) + 1;
    document.dispatchEvent(new CustomEvent("ds-antiads-popup-blocked", { detail: { target: String(t || "") } }));
    } catch {}
  };
  const hook = () => {
    if (st.on) return;
    st.on = 1;
    const orig = window.open;
    if (typeof orig === "function") {
    window.open = function (u) {
      try { if (match(u)) { emit(u); return null; } } catch {}
      return orig.apply(this, arguments);
    };
    }
    document.addEventListener("click", (e) => {
    try {
      const a = e.target?.closest?.('a[target="_blank"][href]');
      if (a && match(a.href)) { e.preventDefault(); e.stopImmediatePropagation(); emit(a.href); }
    } catch {}
    }, true);
  };
  r.s1 = (c) => {
    try {
    if (!c) return;
    if (c.globalHosts) st.g = c.globalHosts;
    if (Array.isArray(c.siteHosts)) c.siteHosts.forEach((h) => st.s.add(h));
    if (c.blockCrossSite) st.all = 1;
    if (typeof c.token === "string" && c.token.length >= 3) st.tok.push(c.token.toLowerCase());
    hook();
    } catch {}
  };
  } catch {}
})();

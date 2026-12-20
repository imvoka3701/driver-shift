// DriveShift Anti-Ads S2: abort-on-property-read (original MIT implementation, <= 2KB, world MAIN)
(() => {
  try {
    const reg = (globalThis.__dsScriptlets = globalThis.__dsScriptlets || Object.create(null));
    if (reg.s2) return;
    const tag = "__ds_aopr_" + Math.random().toString(36).slice(2, 10);
    const active = new Set();

    const abort = () => {
      throw new ReferenceError(tag);
    };

    window.addEventListener("error", (ev) => {
      try {
        if (ev && typeof ev.message === "string" && ev.message.includes(tag)) {
          ev.preventDefault();
        }
      } catch {}
    }, true);

    const trap = (owner, parts, idx) => {
      try {
        if (!owner || (typeof owner !== "object" && typeof owner !== "function")) return;
        const prop = parts[idx];
        if (!prop) return;
        const isLeaf = idx === parts.length - 1;
        const desc = Object.getOwnPropertyDescriptor(owner, prop);
        if (desc && desc.configurable === false) return;

        if (isLeaf) {
          Object.defineProperty(owner, prop, {
            configurable: true,
            enumerable: desc ? desc.enumerable : true,
            get: abort,
            set() {},
          });
          return;
        }

        let val = owner[prop];
        if (val && typeof val === "object") {
          trap(val, parts, idx + 1);
          return;
        }
        Object.defineProperty(owner, prop, {
          configurable: true,
          enumerable: true,
          get() { return val; },
          set(next) {
            val = next;
            if (val && typeof val === "object") trap(val, parts, idx + 1);
          },
        });
      } catch {}
    };

    reg.s2 = (propPath) => {
      try {
        if (typeof propPath !== "string" || !propPath || active.has(propPath)) return;
        const parts = propPath.split(".").filter(Boolean);
        if (parts.length === 0 || parts.length > 6) return;
        active.add(propPath);
        trap(window, parts, 0);
      } catch {}
    };
  } catch {}
})();

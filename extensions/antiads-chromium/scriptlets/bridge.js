// DriveShift Anti-Ads — Isolated-world bridge relaying real S1 popup blocks to Service Worker.
(() => {
  try {
    document.addEventListener("ds-antiads-popup-blocked", (ev) => {
      try {
        const target = ev && ev.detail && typeof ev.detail.target === "string" ? ev.detail.target : "";
        chrome.runtime.sendMessage({
          type: "POPUP_BLOCKED_EVENT",
          host: location.hostname || "",
          target: target.slice(0, 200),
        });
      } catch {}
    });
  } catch {}
})();

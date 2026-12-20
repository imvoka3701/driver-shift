// DriveShift Anti-Ads — Popup UI (B3-P3, Section 4.1 & 4.3).
// Displays ONLY real measurable inventory (rules_loaded/planned, rulesets enabled/plan,
// cosmetic domains/selectors, quota available/shortfall, browser & runtime limits).
// ZERO fabricated ad-blocked counters in production builds.

let currentEnabled = true;

function renderInventory(inv) {
  if (!inv || !inv.ok || !inv.limits) return;
  const lim = inv.limits;
  const cosm = inv.cosmetic || {};
  const scr = inv.scriptlets || {};
  currentEnabled = Boolean(inv.enabled);

  const toggleBtn = document.getElementById("master-toggle");
  const stateEl = document.getElementById("layer-d-state");
  const errEl = document.getElementById("toggle-error");

  toggleBtn.disabled = false;
  toggleBtn.textContent = currentEnabled ? "Đang BẬT — Tắt" : "Đang TẮT — Bật";
  toggleBtn.classList.toggle("off", !currentEnabled);
  stateEl.textContent = currentEnabled
    ? `Đang bảo vệ (${lim.enabled_rulesets.length}/${lim.plan_rulesets_count} rulesets)`
    : "Đã tắt (0 ruleset hoạt động)";

  if (inv.lastToggleError) {
    errEl.style.display = "block";
    errEl.textContent = `Lỗi chuyển trạng thái (đã hoàn tác): ${inv.lastToggleError}`;
  } else {
    errEl.style.display = "none";
    errEl.textContent = "";
  }

  document.getElementById("rules-loaded").textContent =
    `${(lim.rules_loaded ?? 0).toLocaleString()} / ${(lim.rules_planned ?? 0).toLocaleString()}`;
  document.getElementById("rulesets-count").textContent =
    `${lim.enabled_rulesets.length} / ${lim.plan_rulesets_count}`;
  document.getElementById("cosmetic-stats").textContent =
    `${(cosm.domains_count ?? 0).toLocaleString()} domain / ${(cosm.specific_selectors_total ?? 0).toLocaleString()} + ${(cosm.generic_selectors_kept ?? 0).toLocaleString()} (:has=${(cosm.specific_has_selectors_total ?? 0).toLocaleString()})`;
  document.getElementById("scriptlet-stats").textContent =
    `${scr.engines_loaded ?? 6} S1–S6 · YT prune · popup S1=${(scr.popups_blocked_real ?? 0).toLocaleString()}`;
  document.getElementById("quota-info").textContent =
    `${(lim.available_static_rule_count ?? 0).toLocaleString()} / thiếu ${(lim.quota_shortfall ?? 0).toLocaleString()}`;
  document.getElementById("build-mode").textContent = lim.is_dev_feedback_enabled
    ? "dev build (feedback)"
    : "production (không đếm DNR)";

  const devCard = document.getElementById("dev-card");
  if (lim.is_dev_feedback_enabled && inv.dev) {
    devCard.style.display = "block";
    document.getElementById("dev-matched-count").textContent = String(
      inv.dev.matched_rules_count ?? 0
    );
  } else {
    devCard.style.display = "none";
  }

  const uaShort = String(lim.browser || "").match(/(Edg|Chrome)\/[\d.]+/g)?.join(" ") || "Chromium";
  document.getElementById("runtime-limits").textContent =
    `${uaShort} | guaranteed=${lim.GUARANTEED_MINIMUM_STATIC_RULES} | maxSets=${lim.MAX_NUMBER_OF_ENABLED_STATIC_RULESETS} | regex=${lim.MAX_NUMBER_OF_REGEX_RULES} | dyn=${lim.MAX_NUMBER_OF_DYNAMIC_RULES}`;
}

async function refresh() {
  const manifest = chrome.runtime.getManifest();
  document.getElementById("ext-ver").textContent = `v${manifest.version}`;
  document.getElementById("ext-id").textContent = chrome.runtime.id;
  try {
    const inv = await chrome.runtime.sendMessage({ type: "GET_INVENTORY" });
    renderInventory(inv);
  } catch (err) {
    document.getElementById("layer-d-state").textContent = `Lỗi SW: ${String(err)}`;
  }
}

document.getElementById("master-toggle").addEventListener("click", async () => {
  const btn = document.getElementById("master-toggle");
  btn.disabled = true;
  try {
    const resp = await chrome.runtime.sendMessage({
      type: "SET_MASTER_ENABLED",
      enabled: !currentEnabled,
    });
    if (resp && resp.inventory) {
      renderInventory(resp.inventory);
    } else {
      await refresh();
    }
  } catch (err) {
    const errEl = document.getElementById("toggle-error");
    errEl.style.display = "block";
    errEl.textContent = String(err);
    btn.disabled = false;
  }
});

document.getElementById("dev-reset-btn").addEventListener("click", async () => {
  await chrome.runtime.sendMessage({ type: "RESET_DEV_COUNTER" });
  await refresh();
});

void refresh();

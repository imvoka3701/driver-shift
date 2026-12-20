#!/usr/bin/env node
/**
 * DriveShift Anti-Ads — Strict MV3 Manifest & DNR Ruleset Validator (B3-P1 + B3-P2 Section 3.8).
 *
 * Exits 1 if ANY error check fails:
 *  1. Strict JSON.parse on manifest (catches trailing commas / malformed JSON).
 *  2. manifest.key is valid single-line base64 AND parses as valid SPKI DER public key.
 *  3. Extension ID recomputed from manifest.key === extension-id.txt (32 chars [a-p]).
 *  4. Permissions strictly within declared allowlist (no tabs/webRequest/<all_urls>/feedback in prod).
 *  5. No unknown top-level schema fields (e.g. rejects "enterprise").
 *  6. All declared rule_resources exist on disk, cover buckets 01..08, respect static ruleset limits.
 *  7. Every rule `id` is a positive integer, globally unique, AND within its bucket ID range:
 *       01 -> 100001..199999, 02 -> 200001..299999, ..., 08 -> 800001..899999 (+999001 selftest).
 *  8. Phase 2a: action.type strictly in {"block", "allow"}.
 *  9. condition has exactly one non-empty ASCII `urlFilter` or `regexFilter`.
 * 10. Trap 3.3: `condition.resourceTypes` MUST be present/non-empty; default catch-all MUST NOT contain `main_frame`.
 * 11. [F7] Rejects deprecated `condition.domains` / `condition.excludedDomains`.
 * 12. [F7] `initiatorDomains` / `excludedInitiatorDomains` must be non-empty arrays of pure ASCII domains.
 * 13. Priority invariant: for any `allow` and normal `block` (<6) sharing the same urlFilter, `allow.priority > block.priority`;
 *     and every `allow` rule must have priority >= 5.
 * 14. Global regex rule count <= runtime `MAX_NUMBER_OF_REGEX_RULES` (1000).
 * 15. Warnings (non-fatal): total rules > available_static_rule_count (Q); any ruleset file > 5 MB.
 */

import fs from "node:fs";
import path from "node:path";
import { computeExtensionIdFromBase64Key } from "./ext-id.mjs";

const ALLOWED_TOP_LEVEL_FIELDS = new Set([
  "manifest_version",
  "name",
  "version",
  "description",
  "minimum_chrome_version",
  "key",
  "permissions",
  "host_permissions",
  "background",
  "action",
  "declarative_net_request",
  "content_scripts",
  "icons",
]);

const PROD_ALLOWED_PERMISSIONS = new Set([
  "declarativeNetRequest",
  "storage",
  "scripting",
  "alarms",
  "nativeMessaging",
]);

const DEV_EXTRA_PERMISSIONS = new Set(["declarativeNetRequestFeedback"]);
const PHASE2A_ALLOWED_ACTIONS = new Set(["block", "allow"]);
const VALID_RESOURCE_TYPES = new Set([
  "main_frame",
  "sub_frame",
  "stylesheet",
  "script",
  "image",
  "font",
  "object",
  "xmlhttprequest",
  "ping",
  "csp_report",
  "media",
  "websocket",
  "webtransport",
  "webbundle",
  "other",
]);

const BUCKET_ID_RANGES = new Map([
  ["01", [100001, 199999]],
  ["02", [200001, 299999]],
  ["03", [300001, 399999]],
  ["04", [400001, 499999]],
  ["05", [500001, 599999]],
  ["06", [600001, 699999]],
  ["07", [700001, 799999]],
  ["08", [800001, 899999]],
]);

const SELFTEST_RULE_ID = 999001;
const HARD_RULE_CEILING = 16000;
const FIVE_MB = 5 * 1024 * 1024;

function isAsciiNonEmpty(str) {
  if (typeof str !== "string" || str.length === 0) return false;
  for (let i = 0; i < str.length; i += 1) {
    const c = str.charCodeAt(i);
    if (c < 0x20 || c > 0x7e) return false;
  }
  return true;
}

function isAsciiDomainToken(str) {
  if (typeof str !== "string" || str.length === 0) return false;
  for (let i = 0; i < str.length; i += 1) {
    const c = str.charCodeAt(i);
    if (c < 0x21 || c > 0x7e) return false;
  }
  return /^[a-z0-9.-]+$/i.test(str);
}

function extractBucketPrefix(rulesetPath) {
  const base = path.basename(rulesetPath);
  const m = base.match(/^(0[1-8])[a-z]?-/);
  return m ? m[1] : null;
}

function parseArgs(argv) {
  const opts = {
    dir: path.resolve("extensions/antiads-chromium"),
    manifestName: "manifest.json",
    allowDev: false,
    skipLimits: false,
  };
  for (let i = 0; i < argv.length; i += 1) {
    const a = argv[i];
    if (a === "--dir" && argv[i + 1]) opts.dir = path.resolve(argv[++i]);
    else if (a === "--manifest" && argv[i + 1]) opts.manifestName = argv[++i];
    else if (a === "--allow-dev") opts.allowDev = true;
    else if (a === "--skip-limits") opts.skipLimits = true;
    else {
      console.error(`Unknown option: ${a}`);
      process.exit(1);
    }
  }
  return opts;
}

function main() {
  const opts = parseArgs(process.argv.slice(2));
  const errors = [];
  const warnings = [];
  const manifestPath = path.join(opts.dir, opts.manifestName);

  // 1. Strict JSON.parse
  let manifest;
  try {
    const raw = fs.readFileSync(manifestPath, "utf8");
    manifest = JSON.parse(raw);
  } catch (err) {
    errors.push(`[JSON] Failed to read/parse ${manifestPath}: ${err.message}`);
    reportAndExit(errors, warnings);
  }

  if (manifest.manifest_version !== 3) {
    errors.push(`[SCHEMA] manifest_version must be 3, got ${manifest.manifest_version}`);
  }

  // 5. No unknown top-level schema fields
  for (const field of Object.keys(manifest)) {
    if (!ALLOWED_TOP_LEVEL_FIELDS.has(field)) {
      errors.push(`[SCHEMA] Unexpected/disallowed top-level manifest field: "${field}"`);
    }
  }

  // 2 & 3. Valid base64 SPKI DER key & ID matches extension-id.txt
  let computedId = null;
  try {
    computedId = computeExtensionIdFromBase64Key(manifest.key);
    if (!/^[a-p]{32}$/.test(computedId)) {
      errors.push(`[KEY] Computed extension ID has invalid format: "${computedId}"`);
    }
  } catch (err) {
    errors.push(`[KEY] Invalid manifest.key: ${err.message}`);
  }

  const extIdFile = path.join(opts.dir, "extension-id.txt");
  if (!fs.existsSync(extIdFile)) {
    errors.push(`[ID] Missing extension-id.txt at ${extIdFile}`);
  } else {
    const expectedId = fs.readFileSync(extIdFile, "utf8").trim();
    if (!/^[a-p]{32}$/.test(expectedId)) {
      errors.push(`[ID] extension-id.txt invalid format: "${expectedId}"`);
    } else if (computedId && computedId !== expectedId) {
      errors.push(`[ID] Mismatch: computed from manifest.key="${computedId}" != extension-id.txt="${expectedId}"`);
    }
  }

  // 4. Permissions allowlist check
  if (!Array.isArray(manifest.permissions)) {
    errors.push("[PERMISSIONS] manifest.permissions must be an array");
  } else {
    for (const perm of manifest.permissions) {
      const okProd = PROD_ALLOWED_PERMISSIONS.has(perm);
      const okDev = opts.allowDev && DEV_EXTRA_PERMISSIONS.has(perm);
      if (!okProd && !okDev) {
        errors.push(`[PERMISSIONS] Disallowed permission "${perm}" (allowDev=${opts.allowDev})`);
      }
    }
  }

  const localPathsToCheck = [];
  if (manifest.background?.service_worker) localPathsToCheck.push(manifest.background.service_worker);
  if (manifest.action?.default_popup) localPathsToCheck.push(manifest.action.default_popup);
  if (Array.isArray(manifest.content_scripts)) {
    for (const cs of manifest.content_scripts) {
      if (Array.isArray(cs.js)) {
        for (const jf of cs.js) localPathsToCheck.push(jf);
      }
      if (Array.isArray(cs.css)) {
        for (const cf of cs.css) localPathsToCheck.push(cf);
      }
    }
  }

  // Read runtime limits from rules/limits.json (NEVER hardcoded!)
  let staticRuleLimit = null;
  let regexRuleCap = 1000;
  let availableStaticQuota = null;
  let maxEnabledRulesets = 50;
  const limitsPath = path.join(opts.dir, "rules", "limits.json");
  if (!opts.skipLimits) {
    if (!fs.existsSync(limitsPath)) {
      errors.push(`[LIMITS] Missing runtime limits file: ${limitsPath}`);
    } else {
      try {
        const limits = JSON.parse(fs.readFileSync(limitsPath, "utf8"));
        const limitCandidate =
          typeof limits.MAX_NUMBER_OF_STATIC_RULES === "number"
            ? limits.MAX_NUMBER_OF_STATIC_RULES
            : typeof limits.GUARANTEED_MINIMUM_STATIC_RULES === "number"
              ? limits.GUARANTEED_MINIMUM_STATIC_RULES
              : null;
        if (limitCandidate === null || limitCandidate <= 0) {
          errors.push("[LIMITS] rules/limits.json does not contain a valid positive numeric static rule limit");
        } else {
          staticRuleLimit = limitCandidate;
        }
        if (typeof limits.MAX_NUMBER_OF_REGEX_RULES === "number" && limits.MAX_NUMBER_OF_REGEX_RULES > 0) {
          regexRuleCap = limits.MAX_NUMBER_OF_REGEX_RULES;
        }
        if (typeof limits.available_static_rule_count === "number") {
          availableStaticQuota = limits.available_static_rule_count;
        }
        if (typeof limits.MAX_NUMBER_OF_ENABLED_STATIC_RULESETS === "number") {
          maxEnabledRulesets = limits.MAX_NUMBER_OF_ENABLED_STATIC_RULESETS;
        }
      } catch (err) {
        errors.push(`[LIMITS] Failed to parse rules/limits.json: ${err.message}`);
      }
    }
  }

  // 6..15. Rulesets & deep per-rule checks
  const resources = manifest.declarative_net_request?.rule_resources;
  if (!Array.isArray(resources)) {
    errors.push("[DNR] declarative_net_request.rule_resources must be an array");
  } else {
    if (resources.length < 8) {
      errors.push(`[DNR] Expected >= 8 rule_resources covering buckets 01..08, found ${resources.length}`);
    }
    if (resources.length > 100) {
      errors.push(`[DNR] Declared rulesets (${resources.length}) exceeds MAX_NUMBER_OF_STATIC_RULESETS (100)`);
    }
    const enabledCount = resources.filter((r) => r.enabled === true).length;
    if (enabledCount > maxEnabledRulesets) {
      errors.push(`[DNR] Enabled rulesets (${enabledCount}) exceeds MAX_NUMBER_OF_ENABLED_STATIC_RULESETS (${maxEnabledRulesets})`);
    }

    const seenRulesetIds = new Set();
    const seenBuckets = new Set();
    const seenRuleIds = new Map();
    const blockMinNormalPriorityByFilter = new Map(); // urlFilter -> { priority, id, file }
    const allowMinPriorityByFilter = new Map(); // urlFilter -> { priority, id, file }

    let totalRules = 0;
    let totalRegexRules = 0;
    const perRuleErrorCap = 25;
    let ruleErrorCount = 0;

    function pushRuleError(msg) {
      ruleErrorCount += 1;
      if (ruleErrorCount <= perRuleErrorCap) {
        errors.push(msg);
      }
    }

    for (const rs of resources) {
      if (!rs.id || seenRulesetIds.has(rs.id)) {
        errors.push(`[DNR] Duplicate or missing ruleset id: "${rs.id}"`);
      }
      seenRulesetIds.add(rs.id);

      if (typeof rs.path !== "string" || /^https?:\/\//i.test(rs.path)) {
        errors.push(`[DNR] Invalid/remote ruleset path: "${rs.path}"`);
        continue;
      }
      localPathsToCheck.push(rs.path);

      const bucketPrefix = extractBucketPrefix(rs.path);
      if (!bucketPrefix) {
        errors.push(`[DNR] Ruleset path "${rs.path}" does not match bucket naming 01..08`);
      } else {
        seenBuckets.add(bucketPrefix);
      }

      const fullPath = path.join(opts.dir, rs.path);
      if (!fs.existsSync(fullPath)) {
        errors.push(`[DNR] Missing ruleset file declared in manifest: ${rs.path}`);
        continue;
      }

      const stat = fs.statSync(fullPath);
      if (stat.size > FIVE_MB) {
        warnings.push(`[SIZE] Ruleset ${rs.path} is ${(stat.size / (1024 * 1024)).toFixed(2)} MB (> 5 MB warning threshold)`);
      }

      let rules;
      try {
        rules = JSON.parse(fs.readFileSync(fullPath, "utf8"));
      } catch (err) {
        errors.push(`[DNR] Invalid JSON in ${rs.path}: ${err.message}`);
        continue;
      }

      if (!Array.isArray(rules)) {
        errors.push(`[DNR] Ruleset ${rs.path} must be a JSON array`);
        continue;
      }

      if (staticRuleLimit !== null && rules.length > staticRuleLimit) {
        errors.push(`[DNR] Ruleset ${rs.path} has ${rules.length} rules > runtime limit ${staticRuleLimit}`);
      }

      const range = bucketPrefix ? BUCKET_ID_RANGES.get(bucketPrefix) : null;

      for (const rule of rules) {
        // ID uniqueness + bucket range check (Section 3.7 & 3.8)
        if (!Number.isInteger(rule.id) || rule.id <= 0) {
          pushRuleError(`[DNR-ID] Non-positive/invalid rule id in ${rs.path}: ${rule.id}`);
        } else {
          if (seenRuleIds.has(rule.id)) {
            pushRuleError(
              `[DNR-ID] Duplicate rule id ${rule.id} found in ${rs.path} (already defined in ${seenRuleIds.get(rule.id)})`
            );
          } else {
            seenRuleIds.set(rule.id, rs.path);
          }

          if (range) {
            const isValidSelftest = bucketPrefix === "08" && rule.id === SELFTEST_RULE_ID;
            if (!isValidSelftest && (rule.id < range[0] || rule.id > range[1])) {
              pushRuleError(
                `[DNR-RANGE] Rule id ${rule.id} in ${rs.path} outside bucket ${bucketPrefix} range [${range[0]}..${range[1]}]`
              );
            }
          }
        }

        // Action type check (Phase 2a: block | allow only)
        const actionType = rule.action?.type;
        if (!PHASE2A_ALLOWED_ACTIONS.has(actionType)) {
          pushRuleError(`[DNR-ACTION] Rule ${rule.id} in ${rs.path} has disallowed Phase 2a action.type="${actionType}"`);
        }

        const cond = rule.condition;
        if (!cond || typeof cond !== "object") {
          pushRuleError(`[DNR-COND] Rule ${rule.id} in ${rs.path} missing condition object`);
          continue;
        }

        // D3: Rule MUST have >= 1 of {urlFilter, regexFilter, requestDomains} (and NEVER both urlFilter and regexFilter)
        const hasUrl = Object.prototype.hasOwnProperty.call(cond, "urlFilter");
        const hasRegex = Object.prototype.hasOwnProperty.call(cond, "regexFilter");
        const hasReqDomains = Object.prototype.hasOwnProperty.call(cond, "requestDomains");
        if (hasUrl && hasRegex) {
          pushRuleError(`[DNR-FILTER] Rule ${rule.id} in ${rs.path} cannot set both urlFilter and regexFilter`);
        }
        if (!hasUrl && !hasRegex && !hasReqDomains) {
          pushRuleError(
            `[DNR-FILTER-MISSING] Rule ${rule.id} in ${rs.path} must set >= 1 of {urlFilter, regexFilter, requestDomains}`
          );
        }
        if (hasUrl && !isAsciiNonEmpty(cond.urlFilter)) {
          pushRuleError(`[DNR-FILTER] Rule ${rule.id} in ${rs.path} has empty or non-ASCII urlFilter`);
        }
        if (hasRegex) {
          if (!isAsciiNonEmpty(cond.regexFilter)) {
            pushRuleError(`[DNR-FILTER] Rule ${rule.id} in ${rs.path} has empty or non-ASCII regexFilter`);
          }
          totalRegexRules += 1;
        }
        for (const rField of ["requestDomains", "excludedRequestDomains"]) {
          if (Object.prototype.hasOwnProperty.call(cond, rField)) {
            const arr = cond[rField];
            if (!Array.isArray(arr) || arr.length === 0) {
              pushRuleError(`[DNR-REQDOM] Rule ${rule.id} in ${rs.path} has empty/invalid ${rField}`);
            } else {
              for (const dom of arr) {
                if (!isAsciiDomainToken(dom)) {
                  pushRuleError(
                    `[DNR-REQDOM-ASCII] Rule ${rule.id} in ${rs.path} has non-ASCII/invalid domain "${dom}" in ${rField}`
                  );
                }
              }
            }
          }
        }

        // [F7] Reject deprecated domains / excludedDomains
        if (
          Object.prototype.hasOwnProperty.call(cond, "domains") ||
          Object.prototype.hasOwnProperty.call(cond, "excludedDomains")
        ) {
          pushRuleError(
            `[DNR-DEPRECATED] Rule ${rule.id} in ${rs.path} uses deprecated condition.domains/excludedDomains (use initiatorDomains)`
          );
        }

        // [F7] initiatorDomains / excludedInitiatorDomains must be non-empty ASCII arrays
        for (const field of ["initiatorDomains", "excludedInitiatorDomains"]) {
          if (Object.prototype.hasOwnProperty.call(cond, field)) {
            const arr = cond[field];
            if (!Array.isArray(arr) || arr.length === 0) {
              pushRuleError(`[DNR-INITIATOR] Rule ${rule.id} in ${rs.path} has empty/invalid ${field}`);
            } else {
              for (const dom of arr) {
                if (!isAsciiDomainToken(dom)) {
                  pushRuleError(
                    `[DNR-INITIATOR-ASCII] Rule ${rule.id} in ${rs.path} has non-ASCII/invalid domain "${dom}" in ${field}`
                  );
                }
              }
            }
          }
        }

        // Explicit resourceTypes required (D6: Chrome omits main_frame when absent, but explicit resourceTypes ensures ABP $document/$subdocument/$popup fidelity)
        if (!Array.isArray(cond.resourceTypes) || cond.resourceTypes.length === 0) {
          pushRuleError(
            `[DNR-RTYPE-MISSING] Rule ${rule.id} in ${rs.path} must set explicit non-empty condition.resourceTypes`
          );
        } else {
          for (const rt of cond.resourceTypes) {
            if (!VALID_RESOURCE_TYPES.has(rt)) {
              pushRuleError(`[DNR-RTYPE] Rule ${rule.id} in ${rs.path} has invalid resourceType "${rt}"`);
            }
          }
          if (cond.resourceTypes.includes("main_frame") && cond.resourceTypes.length >= 10) {
            pushRuleError(
              `[DNR-MAINFRAME-TRAP] Rule ${rule.id} in ${rs.path} includes main_frame in a default catch-all resourceTypes list (${cond.resourceTypes.length} types)`
            );
          }
        }

        // Priority tracking (Section 3.5 & 3.8)
        const prio = Number.isInteger(rule.priority) ? rule.priority : 1;
        const filterKey = hasUrl ? `u:${cond.urlFilter}` : hasRegex ? `r:${cond.regexFilter}` : null;
        if (actionType === "allow") {
          if (prio < 5) {
            pushRuleError(
              `[DNR-PRIORITY] Allow rule ${rule.id} in ${rs.path} has priority=${prio} (< 5; violates Section 3.5 allow priority policy)`
            );
          }
          if (filterKey) {
            const prev = allowMinPriorityByFilter.get(filterKey);
            if (!prev || prio < prev.priority) {
              allowMinPriorityByFilter.set(filterKey, { priority: prio, id: rule.id, file: rs.path });
            }
          }
        } else if (actionType === "block" && filterKey && prio < 6) {
          // Track normal (non-$important) block rules to verify allow.priority > block.priority
          const prev = blockMinNormalPriorityByFilter.get(filterKey);
          if (!prev || prio > prev.priority) {
            blockMinNormalPriorityByFilter.set(filterKey, { priority: prio, id: rule.id, file: rs.path });
          }
        }
      }

      totalRules += rules.length;
    }

    if (ruleErrorCount > perRuleErrorCap) {
      errors.push(`[DNR] ...and ${ruleErrorCount - perRuleErrorCap} additional rule error(s) suppressed`);
    }

    // Verify all 8 logical buckets 01..08 are present
    for (const prefix of BUCKET_ID_RANGES.keys()) {
      if (!seenBuckets.has(prefix)) {
        errors.push(`[DNR] Missing bucket ${prefix} in declarative_net_request.rule_resources`);
      }
    }

    // Cross-ruleset priority check: allow.priority > normal block.priority for same filter
    for (const [filterKey, allowInfo] of allowMinPriorityByFilter.entries()) {
      const blockInfo = blockMinNormalPriorityByFilter.get(filterKey);
      if (blockInfo && allowInfo.priority <= blockInfo.priority) {
        errors.push(
          `[DNR-PRIORITY] Allow rule ${allowInfo.id} (${allowInfo.file}, priority=${allowInfo.priority}) <= Block rule ${blockInfo.id} (${blockInfo.file}, priority=${blockInfo.priority}) for same filter ${filterKey}`
        );
      }
    }

    // D1 hard rule ceiling check (<= 16,000)
    if (totalRules > HARD_RULE_CEILING) {
      errors.push(`[DNR-CEILING] Total static rules (${totalRules}) exceeds D1 ceiling (${HARD_RULE_CEILING})`);
    }

    // Global regex cap check
    if (totalRegexRules > regexRuleCap) {
      errors.push(`[DNR-REGEX-CAP] Total regexFilter rules (${totalRegexRules}) > limit (${regexRuleCap})`);
    }

    // Quota warning (Section 3.8: total rules > Q -> WARNING with numbers)
    if (availableStaticQuota !== null && totalRules > availableStaticQuota) {
      warnings.push(
        `[QUOTA] Total planned static rules (${totalRules}) exceeds available_static_rule_count Q (${availableStaticQuota}); shortfall=${totalRules - availableStaticQuota}`
      );
    }

    if (errors.length === 0) {
      console.log(
        `VALIDATOR_OK dir=${opts.dir} manifest=${opts.manifestName} id=${computedId} rulesets=${resources.length} enabled=${enabledCount} total_rules=${totalRules} regex_rules=${totalRegexRules}/${regexRuleCap} static_limit=${staticRuleLimit ?? "skipped"}`
      );
    }
  }

  for (const rel of localPathsToCheck) {
    if (/https?:/i.test(rel)) {
      errors.push(`[PATH] Remote URL not allowed in manifest path: "${rel}"`);
    } else if (!fs.existsSync(path.join(opts.dir, rel))) {
      errors.push(`[PATH] Referenced file does not exist: "${rel}"`);
    }
  }

  reportAndExit(errors, warnings);
}

function reportAndExit(errors, warnings) {
  for (const w of warnings) {
    console.warn(`VALIDATOR_WARN: ${w}`);
  }
  if (errors.length > 0) {
    console.error(`VALIDATOR_FAILED (${errors.length} error(s)):`);
    for (const e of errors) {
      console.error(`  - ${e}`);
    }
    process.exit(1);
  }
  process.exit(0);
}

main();

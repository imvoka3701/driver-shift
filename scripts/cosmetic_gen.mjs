#!/usr/bin/env node
/**
 * DriveShift Anti-Ads — Cosmetic CSS Generator (B4-P3, Section 4.2).
 *
 * Parses real upstream ABP/uBO lists into pure CSS hiding artefacts (CSS Selectors Level 4):
 *   - extensions/antiads-chromium/cosmetic/spec.json    (hostname -> [selector, ...])
 *   - extensions/antiads-chromium/cosmetic/generic.css  (capped at 3,000 generic selectors)
 *   - extensions/antiads-chromium/cosmetic/stats.json   (exact procedural accounting + reason codes + SHA-256)
 *
 * B4-P3 `:has()` upgrade:
 *   - Accepts standard CSS `:has(...)` (including chained sibling `:has(...)` clauses on Chromium 105+).
 *   - Rejects truly nested `:has(... :has(...))` (invalid in CSS Selectors Level 4).
 *   - Converts `#?#` / `#@?#` rules that contain ONLY standard CSS `:has(...)` or `:-abp-has(...)`.
 *   - Converts pure-CSS `:upward(1)` and `:upward(2)` rules into `:not(html):not(body):has(> ...)`
 *     when the base selector is safe and free of non-CSS procedural pseudo-classes.
 *   - Accounts for 100% of dropped procedural rules by exact reason code (ZERO silent drops).
 * Idempotent: running twice produces identical SHA-256 hashes.
 */

import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { domainToASCII } from "node:url";

const REPO_ROOT = path.resolve("d:/DriverShift");
const EXT_DIR = path.join(REPO_ROOT, "extensions", "antiads-chromium");
const COSMETIC_DIR = path.join(EXT_DIR, "cosmetic");
const DEFAULT_LIST_DIR = path.join(os.tmpdir(), "driveshift-b1-bench");

const GENERIC_CAP = 3000;
const MAX_SELECTOR_LEN = 240;

const SOURCE_FILES = [
  "easylist.txt",
  "easyprivacy.txt",
  "ublock-annoyances.txt",
  "abpvn.txt",
  "fanboy-social.txt",
  "ublock-filters.txt",
];

// Bare structural/global tags that MUST NEVER be hidden standalone
const BARE_DANGEROUS_SELECTORS = new Set([
  "*",
  "html",
  "body",
  ":root",
  "head",
  "script",
  "style",
  "main",
  "article",
  "header",
  "footer",
  "nav",
  "section",
  "aside",
  "div",
  "span",
  "p",
  "a",
  "img",
  "iframe",
  "ul",
  "ol",
  "li",
  "table",
  "form",
  "input",
  "button",
  "video",
  "audio",
  "canvas",
  "svg",
]);

// Non-CSS procedural pseudo-classes that cannot be executed by pure CSS
const NON_CSS_PROCEDURAL_RE =
  /:(has-text|xpath|style|matches-css-before|matches-css-after|matches-css|matches-attr|matches-path|matches-media|min-text-length|watch-attr|remove-attr|remove-class|remove|others|-abp-contains|-abp-properties)\b/i;

function sha256(buf) {
  return crypto.createHash("sha256").update(buf).digest("hex");
}

function toAsciiDomain(raw) {
  const d = raw.trim().toLowerCase().replace(/^\.+|\.+$/g, "");
  if (!d || d.includes("*") || d.includes("/") || d.includes(" ") || d.includes(":")) return null;
  const ascii = domainToASCII(d);
  if (!ascii || !/^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?(?:\.[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?)+$/i.test(ascii)) {
    return null;
  }
  return ascii.toLowerCase();
}

function isBalanced(str) {
  let paren = 0;
  let bracket = 0;
  let inSingle = false;
  let inDouble = false;
  for (let i = 0; i < str.length; i += 1) {
    const ch = str[i];
    const prev = i > 0 ? str[i - 1] : "";
    if (ch === "'" && !inDouble && prev !== "\\") inSingle = !inSingle;
    else if (ch === '"' && !inSingle && prev !== "\\") inDouble = !inDouble;
    else if (!inSingle && !inDouble) {
      if (ch === "(") paren += 1;
      else if (ch === ")") paren -= 1;
      else if (ch === "[") bracket += 1;
      else if (ch === "]") bracket -= 1;
      if (paren < 0 || bracket < 0) return false;
    }
  }
  return paren === 0 && bracket === 0 && !inSingle && !inDouble;
}

/**
 * Checks whether a selector contains truly nested `:has(... :has(...))`, which CSS Level 4 forbids.
 * Chained sibling `:has(...)` (e.g. `li:not(:has(li)):has(.ad)`) is VALID CSS Level 4 and returns false!
 */
function hasNestedHasPseudo(sel) {
  const lower = sel.toLowerCase();
  let idx = 0;
  while ((idx = lower.indexOf(":has(", idx)) !== -1) {
    let depth = 1;
    let i = idx + 5;
    let inS = false;
    let inD = false;
    while (i < lower.length && depth > 0) {
      const ch = lower[i];
      const prev = i > 0 ? lower[i - 1] : "";
      if (ch === "'" && !inD && prev !== "\\") inS = !inS;
      else if (ch === '"' && !inS && prev !== "\\") inD = !inD;
      else if (!inS && !inD) {
        if (ch === "(") depth += 1;
        else if (ch === ")") depth -= 1;
        else if (lower.startsWith(":has(", i)) return true;
      }
      i += 1;
    }
    idx = i;
  }
  return false;
}

function classifyNonCssProcedural(sel) {
  const m = sel.match(NON_CSS_PROCEDURAL_RE);
  if (!m) {
    if (/:upward\(/i.test(sel)) return "DROP_UPWARD_COMPLEX";
    return "DROP_EXT_OTHER";
  }
  const tok = m[1].toLowerCase();
  if (tok === "style") return "DROP_STYLE";
  if (tok === "has-text" || tok === "-abp-contains" || tok === "min-text-length") return "DROP_HAS_TEXT";
  if (tok === "remove" || tok === "remove-attr" || tok === "remove-class") return "DROP_REMOVE_ACTION";
  if (tok === "xpath") return "DROP_XPATH";
  if (tok === "matches-css" || tok === "matches-css-before" || tok === "matches-css-after") return "DROP_MATCHES_CSS";
  if (tok === "matches-attr" || tok === "matches-path" || tok === "matches-media") return "DROP_MATCHES_ATTR_PATH";
  if (tok === "-abp-properties") return "DROP_ABP_PROPERTIES";
  if (tok === "watch-attr" || tok === "others") return "DROP_WATCH_OTHERS";
  return "DROP_EXT_OTHER";
}

/**
 * Attempts to convert safe procedural rules to standard CSS Selectors Level 4 `:has(...)`.
 * Returns `{ converted: true, selector, conversionType }` or `{ converted: false, reason }`.
 */
function tryConvertProceduralToHas(rawSelector, fromExtendedMarker) {
  let sel = rawSelector.trim().replace(/\s+/g, " ");

  // 1. If any non-CSS procedural pseudo-class is present, cannot convert to pure CSS
  if (NON_CSS_PROCEDURAL_RE.test(sel)) {
    return { converted: false, reason: classifyNonCssProcedural(sel) };
  }

  // 2. Convert `:-abp-has(` -> `:has(`
  let conversionType = null;
  if (/:-abp-has\(/i.test(sel)) {
    sel = sel.replace(/:-abp-has\(/gi, ":has(");
    conversionType = "CONVERTED_ABP_HAS_TO_CSS_HAS";
  }

  // 3. Convert simple `:upward(1)` or `:upward(2)` -> `:not(html):not(body):has(> ...)`
  if (/:upward\(/i.test(sel)) {
    const upMatch = sel.match(/^(.+):upward\(([12])\)$/);
    if (!upMatch) {
      return { converted: false, reason: "DROP_UPWARD_COMPLEX" };
    }
    const base = upMatch[1].trim();
    const depth = Number(upMatch[2]);
    // Do not wrap complex comma lists, existing :has(), or bare dangerous tags
    if (!base || base.includes(",") || /:has\(/i.test(base) || BARE_DANGEROUS_SELECTORS.has(base.toLowerCase())) {
      return { converted: false, reason: "DROP_UPWARD_COMPLEX" };
    }
    sel = depth === 1
      ? `:not(html):not(body):has(> ${base})`
      : `:not(html):not(body):has(> * > ${base})`;
    conversionType = "CONVERTED_UPWARD_TO_CSS_HAS";
  } else if (fromExtendedMarker) {
    if (!/:has\(/i.test(sel)) {
      return { converted: false, reason: "DROP_EXT_OTHER" };
    }
    conversionType = conversionType || "CONVERTED_HASHQ_HAS_TO_CSS_HAS";
  }

  if (!conversionType) {
    return { converted: false, reason: "DROP_EXT_OTHER" };
  }

  if (hasNestedHasPseudo(sel)) {
    return { converted: false, reason: "DROP_NESTED_HAS" };
  }
  return { converted: true, selector: sel, conversionType };
}

/**
 * Classifies pure CSS selector safety (including CSS Selectors Level 4 `:has()`).
 * Returns `{ ok: true, normalized, isHas, wasMultiHas }` or `{ ok: false, reason }`.
 */
function validateCssSelector(rawSelector) {
  const sel = rawSelector.trim().replace(/\s+/g, " ");
  if (!sel || sel.length > MAX_SELECTOR_LEN) {
    return { ok: false, reason: "SELECTOR_UNSAFE_SKIPPED" };
  }
  if (NON_CSS_PROCEDURAL_RE.test(sel) || /:upward\(|:-abp-has\(/i.test(sel)) {
    return { ok: false, reason: classifyNonCssProcedural(sel) };
  }
  if (/[{};\r\n\0]/.test(sel) || /<\/style/i.test(sel)) {
    return { ok: false, reason: "SELECTOR_UNSAFE_SKIPPED" };
  }
  if (/^[>+~,]/.test(sel) || /[>+~,]$/.test(sel)) {
    return { ok: false, reason: "SELECTOR_UNSAFE_SKIPPED" };
  }
  if (!isBalanced(sel)) {
    return { ok: false, reason: "SELECTOR_UNSAFE_SKIPPED" };
  }
  if (hasNestedHasPseudo(sel)) {
    return { ok: false, reason: "DROP_NESTED_HAS" };
  }
  const hasMatches = sel.match(/:has\(/gi);
  const isHas = Boolean(hasMatches && hasMatches.length > 0);
  const wasMultiHas = Boolean(hasMatches && hasMatches.length > 1);

  const parts = sel.split(",").map((p) => p.trim());
  for (const part of parts) {
    if (!part) return { ok: false, reason: "SELECTOR_UNSAFE_SKIPPED" };
    const low = part.toLowerCase();
    if (BARE_DANGEROUS_SELECTORS.has(low)) {
      return { ok: false, reason: "SELECTOR_UNSAFE_SKIPPED" };
    }
    if (/^(?:html|body|:root)(?:\s*>\s*\*|\s+\*)?$/i.test(low)) {
      return { ok: false, reason: "SELECTOR_UNSAFE_SKIPPED" };
    }
  }
  return { ok: true, normalized: sel, isHas, wasMultiHas };
}

function parseCosmeticLine(line) {
  if (!line || line.startsWith("!") || (line.startsWith("[") && line.endsWith("]"))) return null;
  if (line.startsWith("#") && !/^#[@$?%#]/.test(line)) return null;
  if (line.startsWith("/")) return null;

  // Scriptlets (`##+js(` / `#@#+js(`) — handled by P1 scriptlet generator in ab2dnr.mjs
  if (/##\+js\(|#@#\+js\(/.test(line)) {
    return { kind: "SCRIPTLET_DEFERRED" };
  }
  // Extended procedural markers (`#$#`, `#?#`, `#%#`, `#@$#`, `#@?#`, `#@%#`)
  const extMatch = line.match(/^([^#]*)(#@?[$?%]#)(.+)$/);
  if (extMatch) {
    const marker = extMatch[2];
    return {
      kind: marker.startsWith("#@") ? "EXT_EXCEPTION" : "EXT_HIDE",
      marker,
      domainsRaw: extMatch[1].trim(),
      selectorRaw: extMatch[3].trim(),
    };
  }
  // Standard cosmetic exception `#@#`
  const excIdx = line.indexOf("#@#");
  if (excIdx !== -1) {
    return {
      kind: "EXCEPTION",
      domainsRaw: line.slice(0, excIdx).trim(),
      selectorRaw: line.slice(excIdx + 3).trim(),
    };
  }
  // Standard cosmetic hide `##`
  const hideIdx = line.indexOf("##");
  if (hideIdx !== -1) {
    return {
      kind: "HIDE",
      domainsRaw: line.slice(0, hideIdx).trim(),
      selectorRaw: line.slice(hideIdx + 2).trim(),
    };
  }
  return null;
}

function main() {
  const t0 = Date.now();
  const listDir = process.argv.includes("--list-dir")
    ? path.resolve(process.argv[process.argv.indexOf("--list-dir") + 1])
    : DEFAULT_LIST_DIR;

  const files = SOURCE_FILES.map((f) => path.join(listDir, f)).filter((p) => fs.existsSync(p));
  if (files.length === 0) {
    throw new Error(`No source lists found in ${listDir}`);
  }

  let cosmeticLinesSeen = 0;
  let scriptletDeferred = 0;
  let selectorUnsafeSkipped = 0;
  let genericRawValid = 0;
  let specificRawValid = 0;
  let exceptionRulesSeen = 0;
  let hasSelectorsAcceptedTotal = 0;

  // Exact accounting for B4-P3 Section 4.2 (procedural + :has() migration)
  const proceduralConvertedByType = {
    CONVERTED_HASHQ_HAS_TO_CSS_HAS: 0,
    CONVERTED_ABP_HAS_TO_CSS_HAS: 0,
    CONVERTED_UPWARD_TO_CSS_HAS: 0,
    UNLOCKED_MULTI_SIBLING_HAS: 0,
  };
  const proceduralDroppedByReason = {
    DROP_STYLE: 0,
    DROP_HAS_TEXT: 0,
    DROP_REMOVE_ACTION: 0,
    DROP_UPWARD_COMPLEX: 0,
    DROP_XPATH: 0,
    DROP_MATCHES_CSS: 0,
    DROP_MATCHES_ATTR_PATH: 0,
    DROP_ABP_PROPERTIES: 0,
    DROP_WATCH_OTHERS: 0,
    DROP_NESTED_HAS: 0,
    DROP_EXT_OTHER: 0,
  };

  const bumpDrop = (reason) => {
    if (reason in proceduralDroppedByReason) proceduralDroppedByReason[reason] += 1;
    else proceduralDroppedByReason.DROP_EXT_OTHER += 1;
  };

  const genericOrder = [];
  const genericSet = new Set();
  const globalExceptions = new Set();
  const specificMap = new Map();
  const specificExceptions = new Map();

  for (const fp of files) {
    const raw = fs.readFileSync(fp, "utf8").replace(/^\uFEFF/, "");
    for (const rawLine of raw.split(/\r?\n/)) {
      const line = rawLine.trim();
      const parsed = parseCosmeticLine(line);
      if (!parsed) continue;
      cosmeticLinesSeen += 1;

      if (parsed.kind === "SCRIPTLET_DEFERRED") {
        scriptletDeferred += 1;
        continue;
      }

      let effectiveKind = parsed.kind;
      let effectiveSelectorRaw = parsed.selectorRaw;
      let convertedType = null;

      // Handle extended markers (`#?#`, `#@?#`, `#$#`, `#%#`) or procedural pseudo-classes on `##`
      const isExt = parsed.kind === "EXT_HIDE" || parsed.kind === "EXT_EXCEPTION";
      const hasProceduralPseudo =
        NON_CSS_PROCEDURAL_RE.test(effectiveSelectorRaw) ||
        /:upward\(|:-abp-has\(/i.test(effectiveSelectorRaw);

      if (isExt || hasProceduralPseudo) {
        if (isExt && parsed.marker !== "#?#" && parsed.marker !== "#@?#") {
          bumpDrop("DROP_EXT_OTHER");
          continue;
        }
        const conv = tryConvertProceduralToHas(effectiveSelectorRaw, isExt);
        if (!conv.converted) {
          bumpDrop(conv.reason);
          continue;
        }
        effectiveSelectorRaw = conv.selector;
        convertedType = conv.conversionType;
        effectiveKind = parsed.kind === "EXT_EXCEPTION" ? "EXCEPTION" : (parsed.kind === "EXT_HIDE" ? "HIDE" : parsed.kind);
      }

      const v = validateCssSelector(effectiveSelectorRaw);
      if (!v.ok) {
        if (v.reason === "SELECTOR_UNSAFE_SKIPPED") selectorUnsafeSkipped += 1;
        else bumpDrop(v.reason);
        continue;
      }

      if (convertedType) {
        proceduralConvertedByType[convertedType] += 1;
      } else if (v.wasMultiHas) {
        proceduralConvertedByType.UNLOCKED_MULTI_SIBLING_HAS += 1;
      }
      if (v.isHas) hasSelectorsAcceptedTotal += 1;

      const sel = v.normalized;

      if (effectiveKind === "EXCEPTION") {
        exceptionRulesSeen += 1;
        if (!parsed.domainsRaw) {
          globalExceptions.add(sel);
        } else {
          for (const dRaw of parsed.domainsRaw.split(",")) {
            const clean = dRaw.trim().replace(/^~/, "");
            const ascii = toAsciiDomain(clean);
            if (!ascii) continue;
            if (!specificExceptions.has(ascii)) specificExceptions.set(ascii, new Set());
            specificExceptions.get(ascii).add(sel);
          }
        }
        continue;
      }

      // HIDE rule
      if (!parsed.domainsRaw) {
        genericRawValid += 1;
        if (!genericSet.has(sel)) {
          genericSet.add(sel);
          genericOrder.push(sel);
        }
      } else {
        const domTokens = parsed.domainsRaw
          .split(",")
          .map((d) => d.trim())
          .filter(Boolean);
        const positives = [];
        const negatives = [];
        for (const tok of domTokens) {
          if (tok.startsWith("~")) {
            const ascii = toAsciiDomain(tok.slice(1));
            if (ascii) negatives.push(ascii);
          } else {
            const ascii = toAsciiDomain(tok);
            if (ascii) positives.push(ascii);
          }
        }
        if (positives.length === 0) {
          genericRawValid += 1;
          if (!genericSet.has(sel)) {
            genericSet.add(sel);
            genericOrder.push(sel);
          }
          for (const neg of negatives) {
            if (!specificExceptions.has(neg)) specificExceptions.set(neg, new Set());
            specificExceptions.get(neg).add(sel);
          }
        } else {
          specificRawValid += 1;
          for (const pos of positives) {
            if (!specificMap.has(pos)) specificMap.set(pos, new Set());
            specificMap.get(pos).add(sel);
          }
          for (const neg of negatives) {
            if (!specificExceptions.has(neg)) specificExceptions.set(neg, new Set());
            specificExceptions.get(neg).add(sel);
          }
        }
      }
    }
  }

  let exceptionsApplied = 0;
  const filteredGeneric = [];
  for (const sel of genericOrder) {
    if (globalExceptions.has(sel)) {
      exceptionsApplied += 1;
      continue;
    }
    filteredGeneric.push(sel);
  }

  const genericKept = filteredGeneric.slice(0, GENERIC_CAP);
  const genericDroppedOverCap = Math.max(0, filteredGeneric.length - GENERIC_CAP);

  const sortedDomains = Array.from(specificMap.keys()).sort();
  const specObj = {};
  let specificSelectorsTotal = 0;
  let specificHasSelectors = 0;
  for (const dom of sortedDomains) {
    const excForDom = specificExceptions.get(dom);
    const kept = Array.from(specificMap.get(dom))
      .filter((sel) => {
        if (globalExceptions.has(sel) || (excForDom && excForDom.has(sel))) {
          exceptionsApplied += 1;
          return false;
        }
        return true;
      })
      .sort();
    if (kept.length > 0) {
      specObj[dom] = kept;
      specificSelectorsTotal += kept.length;
      for (const s of kept) if (/:has\(/i.test(s)) specificHasSelectors += 1;
    }
  }

  fs.mkdirSync(COSMETIC_DIR, { recursive: true });
  const specPath = path.join(COSMETIC_DIR, "spec.json");
  const specStr = `${JSON.stringify(specObj)}\n`;
  fs.writeFileSync(specPath, specStr, "utf8");
  const specBuf = Buffer.from(specStr, "utf8");

  const genericCssPath = path.join(COSMETIC_DIR, "generic.css");
  const cssBlocks = [
    "/* DriveShift Anti-Ads Generic Cosmetic CSS (B4-P3 — CSS Selectors Level 4 + :has(), capped at 3000) */",
  ];
  const CHUNK_SIZE = 60;
  for (let i = 0; i < genericKept.length; i += CHUNK_SIZE) {
    const group = genericKept.slice(i, i + CHUNK_SIZE);
    cssBlocks.push(`${group.join(",\n")} {\n  display: none !important;\n}`);
  }
  const genericCssStr = `${cssBlocks.join("\n")}\n`;
  fs.writeFileSync(genericCssPath, genericCssStr, "utf8");
  const genericBuf = Buffer.from(genericCssStr, "utf8");

  const proceduralConvertedTotal = Object.values(proceduralConvertedByType).reduce((a, b) => a + b, 0);
  const proceduralDroppedTotal = Object.values(proceduralDroppedByReason).reduce((a, b) => a + b, 0);
  const accountingCheck =
    scriptletDeferred +
    proceduralDroppedTotal +
    selectorUnsafeSkipped +
    exceptionRulesSeen +
    genericRawValid +
    specificRawValid ===
    cosmeticLinesSeen;

  const stats = {
    elapsed_ms: Date.now() - t0,
    cosmetic_lines_seen: cosmeticLinesSeen,
    accounting_exact: accountingCheck,
    domains_count: Object.keys(specObj).length,
    specific_selectors_total: specificSelectorsTotal,
    specific_has_selectors_total: specificHasSelectors,
    has_selectors_accepted_raw: hasSelectorsAcceptedTotal,
    specific_bytes: specBuf.length,
    specific_sha256: sha256(specBuf),
    generic_unique_before_cap: filteredGeneric.length,
    generic_selectors_kept: genericKept.length,
    generic_dropped_over_cap: genericDroppedOverCap,
    generic_cap: GENERIC_CAP,
    generic_bytes: genericBuf.length,
    generic_sha256: sha256(genericBuf),
    exception_rules_seen: exceptionRulesSeen,
    exceptions_applied: exceptionsApplied,
    SCRIPTLET_DEFERRED: scriptletDeferred,
    PROCEDURAL_CONVERTED_TO_HAS: proceduralConvertedTotal,
    procedural_converted_by_type: proceduralConvertedByType,
    PROCEDURAL_UNSUPPORTED: proceduralDroppedTotal,
    procedural_dropped_by_reason: proceduralDroppedByReason,
    SELECTOR_UNSAFE_SKIPPED: selectorUnsafeSkipped,
    generic_raw_valid: genericRawValid,
    specific_raw_valid: specificRawValid,
  };

  const statsPath = path.join(COSMETIC_DIR, "stats.json");
  fs.writeFileSync(statsPath, `${JSON.stringify(stats, null, 2)}\n`, "utf8");

  console.log(`COSMETIC_GEN_OK elapsed_ms=${stats.elapsed_ms} accounting_exact=${stats.accounting_exact}`);
  console.log(
    `SPEC domains=${stats.domains_count} selectors=${stats.specific_selectors_total} has_selectors=${stats.specific_has_selectors_total} bytes=${stats.specific_bytes} sha256=${stats.specific_sha256}`
  );
  console.log(
    `GENERIC kept=${stats.generic_selectors_kept}/${stats.generic_cap} dropped_over_cap=${stats.generic_dropped_over_cap} bytes=${stats.generic_bytes} sha256=${stats.generic_sha256}`
  );
  console.log(`PROCEDURAL_CONVERTED_TO_HAS=${proceduralConvertedTotal} ${JSON.stringify(proceduralConvertedByType)}`);
  console.log(`PROCEDURAL_DROPPED=${proceduralDroppedTotal} ${JSON.stringify(proceduralDroppedByReason)}`);
  console.log(`OTHER SCRIPTLET_DEFERRED=${scriptletDeferred} SELECTOR_UNSAFE_SKIPPED=${selectorUnsafeSkipped} exceptions_applied=${exceptionsApplied}`);
}

main();

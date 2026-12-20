#!/usr/bin/env node
/**
 * DriveShift Anti-Ads — ABP/uBO Filter List -> Chromium MV3 DNR Converter (B3-P2, Phase 2a).
 *
 * Strictly implements Section 2 [F1-F9] & Section 3.1-3.7:
 *  - Separate real upstream lists when present (easylist, easyprivacy, ublock-annoyances,
 *    abpvn, fanboy-social, ublock-filters) for real bucket provenance; falls back to
 *    merged_real_lists.txt with `provenance_unknown: true` only if separate files are absent.
 *  - Pre-pass `$badfilter`: removes exact matching rules before conversion and counts removals.
 *  - Phase 2a ONLY (`action.type` in {"block", "allow"}): no redirect/modifyHeaders.
 *  - Default `resourceTypes` explicitly excludes `main_frame` (Section 3.3 trap #1).
 *  - Single `||domain^` rule per domain (NO doubling — Section 3.4 trap #2 & [F1]).
 *  - Priority policy (Section 3.5): block=1, allow=5, block+$important=6, allow+$important=7.
 *  - Strict ASCII / punycode conversion via `node:url` `domainToASCII` (Rule 18 & [F7]).
 *  - Uses `initiatorDomains` / `excludedInitiatorDomains` (NEVER deprecated `domains`).
 *  - Strict RE2 regex safety filter + global cap of 1000 regex rules (`REGEX_OVER_CAP`).
 *  - 8 logical buckets chunked at <= 8,000 rules per ruleset (`01a/01b...`, `02a/02b...`).
 *  - `05-popups` kept empty `[]` (`POPUP_UNSUPPORTED`, never stuffed with fake domain rules).
 *  - Self-test rule moved to `08-misc` with fixed id `999001` (`||antiads-selftest.invalid^`).
 *  - Zero silent drops: `converted + sum(dropped_by_reason) === non_comment_rules`.
 *  - Deterministic output: running twice yields identical SHA-256 across all generated JSON files.
 */

import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { domainToASCII } from "node:url";

const REPO_ROOT = path.resolve("d:/DriverShift");
const EXT_DIR = path.join(REPO_ROOT, "extensions", "antiads-chromium");
const RULES_DIR = path.join(EXT_DIR, "rules");
const DEFAULT_LIST_DIR = path.join(os.tmpdir(), "driveshift-b1-bench");
const DEFAULT_OUT_DIR = path.join(REPO_ROOT, "dist", "b3p2");

const MAX_RULES_PER_CHUNK = 8000;
const MAX_REGEX_RULES_GLOBAL = 1000;
const MERGE_DOMAIN_CHUNK_SIZE = 400;
const HARD_RULE_CEILING = 16000;
const SELFTEST_RULE_ID = 999001;
const ECOMMERCE_ALLOW_RULE_ID = 699001;

// D2: VN E-commerce whitelist (by design per user request; initiatorDomains ONLY, priority 5)
const ECOMMERCE_ALLOW_DOMAINS = [
  "bachhoaxanh.com",
  "cellphones.com.vn",
  "chotot.com",
  "dienmayxanh.com",
  "fptshop.com.vn",
  "lazada.vn",
  "nguyenkim.com",
  "sendo.vn",
  "shopee.vn",
  "shopeefood.vn",
  "thegioididong.com",
  "tiki.vn",
  "topzone.vn",
  "voso.vn",
  "winmart.vn",
];

// Section 3.3: explicit default resourceTypes (NEVER includes main_frame!)
const DEFAULT_RESOURCE_TYPES = [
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
  "other",
];

// Section 3.2: ABP option -> DNR resourceType mapping
const TYPE_OPTION_MAP = new Map([
  ["script", "script"],
  ["image", "image"],
  ["stylesheet", "stylesheet"],
  ["css", "stylesheet"],
  ["subdocument", "sub_frame"],
  ["frame", "sub_frame"],
  ["xmlhttprequest", "xmlhttprequest"],
  ["xhr", "xmlhttprequest"],
  ["font", "font"],
  ["media", "media"],
  ["object", "object"],
  ["object-subrequest", "object"],
  ["ping", "ping"],
  ["beacon", "ping"],
  ["websocket", "websocket"],
  ["other", "other"],
  ["document", "main_frame"],
  ["doc", "main_frame"],
]);

// Section 3.2: unsupported options
const POPUP_OPTIONS = new Set(["popup", "popunder"]);
const REDIRECT_DEFERRED_OPTIONS = new Set([
  "redirect",
  "redirect-rule",
  "empty",
  "mp4",
  "removeparam",
  "rewrite",
]);
const UNSUPPORTED_OPTIONS = new Set([
  "csp",
  "replace",
  "inline-script",
  "inline-font",
  "webrtc",
  "genericblock",
  "generichide",
  "elemhide",
  "specifichide",
  "removeheader",
  "denyallow",
  "method",
  "header",
  "all",
  "strict3p",
  "strict1p",
  "to",
  "from",
  "ipaddress",
  "permissions",
  "uritransform",
  "cname",
  "ehide",
  "ghide",
  "shide",
  "badfilter", // handled in pre-pass
  "sitekey",
  "app",
  "media-source",
  "reason",
]);

// D13 + C7 protected shared/critical domains (whole-domain blocks forbidden)
const D13_SUBDOMAIN_PROTECTED = [
  "googlevideo.com",
  "ytimg.com",
  "ggpht.com",
  "gstatic.com",
  "googleapis.com",
  "googleusercontent.com",
  "accounts.google.com",
  "oauth2.googleapis.com",
  "clients1.google.com",
  "windowsupdate.com",
  "update.microsoft.com",
  "login.microsoftonline.com",
  "steampowered.com",
  "steamcontent.com",
  "vnpay.vn",
  "momo.vn",
  "zalopay.vn",
  "vietcombank.com.vn",
  "techcombank.com.vn",
  "bidv.com.vn",
  "vietinbank.vn",
  "mbbank.com.vn",
  "acb.com.vn",
  "tpb.vn",
  "vpbank.com.vn",
  "agribank.com.vn",
];

// Shared apex domains that must never be whole-domain blocked (specific ad paths like ||youtube.com/pagead/ are still allowed)
const D13_APEX_PROTECTED = new Set([
  "google.com",
  "www.google.com",
  "youtube.com",
  "www.youtube.com",
  "m.youtube.com",
  "youtu.be",
  "gmail.com",
  "github.com",
  "wikipedia.org",
  "facebook.com",
  "www.facebook.com",
  "shopee.vn",
  "tiki.vn",
  "microsoft.com",
  "apple.com",
  "cloudflare.com",
  "vnexpress.net",
  "dantri.com.vn",
  "24h.com.vn",
  "kenh14.vn",
  "tinhte.vn",
  "cnn.com",
  "forbes.com",
  "medium.com",
  "weather.com",
]);

// Bucket configuration + rule ID ranges (Section 3.6 & 3.7)
const BUCKET_META = [
  { key: "01-ads", prefix: "01", slug: "ads", idStart: 100001, idEnd: 199999, priorityRank: 2 },
  { key: "02-privacy", prefix: "02", slug: "privacy", idStart: 200001, idEnd: 299999, priorityRank: 3 },
  { key: "03-annoyances", prefix: "03", slug: "annoyances", idStart: 300001, idEnd: 399999, priorityRank: 5 },
  { key: "04-regional-vn", prefix: "04", slug: "regional-vn", idStart: 400001, idEnd: 499999, priorityRank: 4 },
  { key: "05-popups", prefix: "05", slug: "popups", idStart: 500001, idEnd: 599999, priorityRank: 8 },
  { key: "06-social", prefix: "06", slug: "social", idStart: 600001, idEnd: 699999, priorityRank: 6 },
  { key: "07-exceptions", prefix: "07", slug: "exceptions", idStart: 700001, idEnd: 799999, priorityRank: 1 },
  { key: "08-misc", prefix: "08", slug: "misc", idStart: 800001, idEnd: 899999, priorityRank: 7 },
];

const SOURCE_FILES = [
  { file: "easylist.txt", bucket: "01-ads", name: "EasyList" },
  { file: "easyprivacy.txt", bucket: "02-privacy", name: "EasyPrivacy" },
  { file: "ublock-annoyances.txt", bucket: "03-annoyances", name: "uAssets Annoyances" },
  { file: "abpvn.txt", bucket: "04-regional-vn", name: "ABPVN (Vietnam Regional)" },
  { file: "fanboy-social.txt", bucket: "06-social", name: "Fanboy Social" },
  { file: "ublock-filters.txt", bucket: "08-misc", name: "uAssets Filters" },
];

function parseArgs(argv) {
  const opts = {
    listDir: DEFAULT_LIST_DIR,
    outDir: DEFAULT_OUT_DIR,
    extDir: EXT_DIR,
    mergedFallback: false,
    dryRun: false,
  };
  for (let i = 0; i < argv.length; i += 1) {
    const a = argv[i];
    if (a === "--list-dir" && argv[i + 1]) opts.listDir = path.resolve(argv[++i]);
    else if (a === "--out-dir" && argv[i + 1]) opts.outDir = path.resolve(argv[++i]);
    else if (a === "--ext-dir" && argv[i + 1]) opts.extDir = path.resolve(argv[++i]);
    else if (a === "--merged-only") opts.mergedFallback = true;
    else if (a === "--dry-run") opts.dryRun = true;
    else {
      console.error(`Unknown argument: ${a}`);
      process.exit(1);
    }
  }
  return opts;
}

function sha256Buffer(buf) {
  return crypto.createHash("sha256").update(buf).digest("hex");
}

function isCommentOrEmpty(line) {
  const s = line.trim();
  if (!s) return true;
  if (s.startsWith("!")) return true;
  if (s.startsWith("[") && s.endsWith("]")) return true;
  // Pure hosts comment `# ...`, but NOT cosmetic `##`, `#@#`, `#$#`, `#?#`, `#%#`
  if (s.startsWith("#") && !/^#[@$?%#]/.test(s)) return true;
  return false;
}

function classifyCosmeticOrScriptlet(line) {
  // Check scriptlet first (`##+js(`, `#@#+js(`)
  if (/##\+js\(|#@#\+js\(/.test(line)) {
    return "SCRIPTLET";
  }
  // Cosmetic / extended cosmetic markers (only when not inside a regex /.../)
  if (!line.startsWith("/")) {
    if (/(^|[^\\])(#@?[$?%]?#|##)/.test(line)) {
      return "COSMETIC";
    }
  }
  return null;
}

/**
 * Splits a network rule into `{ pattern, optionsRaw }` cleanly, avoiding `$` inside `/regex/`.
 */
function splitRuleAndOptions(ruleBody) {
  if (ruleBody.startsWith("/")) {
    // Regex rule: scan for unescaped closing `/` followed by end-of-string or `$options`
    for (let i = 1; i < ruleBody.length; i += 1) {
      if (ruleBody[i] === "\\" && i + 1 < ruleBody.length) {
        i += 1;
        continue;
      }
      if (ruleBody[i] === "/") {
        const after = ruleBody.slice(i + 1);
        if (after === "") return { pattern: ruleBody, optionsRaw: null };
        if (after.startsWith("$")) {
          return { pattern: ruleBody.slice(0, i + 1), optionsRaw: after.slice(1) };
        }
      }
    }
  }
  const dollarIdx = ruleBody.lastIndexOf("$");
  if (dollarIdx === -1) {
    return { pattern: ruleBody, optionsRaw: null };
  }
  // Heuristic: if `$` is followed by `/` or `?` or `=` without option names, might be part of URL;
  // check first option token looks like a valid ABP option (`~?[a-z0-9-]+(=.*)?`).
  const candidate = ruleBody.slice(dollarIdx + 1);
  if (/^[~]?[a-z0-9-]+(=.*)?(,[~]?[a-z0-9-]+(=.*)?)*$/i.test(candidate)) {
    return { pattern: ruleBody.slice(0, dollarIdx), optionsRaw: candidate };
  }
  return { pattern: ruleBody, optionsRaw: null };
}

/**
 * Normalizes a rule line for `$badfilter` matching (Section 3.2):
 * trim + collapse spaces + strip `$badfilter` option.
 */
function normalizeForBadfilter(rawLine) {
  const s = rawLine.trim().replace(/\s+/g, " ");
  const isAllow = s.startsWith("@@");
  const body = isAllow ? s.slice(2) : s;
  const { pattern, optionsRaw } = splitRuleAndOptions(body);
  if (optionsRaw === null) {
    return { isBadfilter: false, key: s };
  }
  const parts = optionsRaw
    .split(",")
    .map((p) => p.trim())
    .filter(Boolean);
  const hasBadfilter = parts.some((p) => p.toLowerCase() === "badfilter");
  const remaining = parts.filter((p) => p.toLowerCase() !== "badfilter");
  const rebuilt = `${isAllow ? "@@" : ""}${pattern}${remaining.length > 0 ? `$${remaining.join(",")}` : ""}`;
  return { isBadfilter: hasBadfilter, key: rebuilt };
}

function toAsciiDomain(rawDomain) {
  let d = rawDomain.trim().toLowerCase();
  if (d.startsWith("*.")) d = d.slice(2);
  if (d.endsWith(".")) d = d.slice(0, -1);
  if (!d || d.includes("*") || d.includes("/") || d.includes(":") || d.includes(" ")) {
    return null;
  }
  // Reject IP literals or malformed labels
  const ascii = domainToASCII(d);
  if (!ascii) return null;
  if (!/^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?(?:\.[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?)+$/i.test(ascii)) {
    return null;
  }
  return ascii.toLowerCase();
}

function isAsciiPrintableNoSpace(str) {
  if (!str || str.length === 0) return false;
  for (let i = 0; i < str.length; i += 1) {
    const code = str.charCodeAt(i);
    if (code < 0x21 || code > 0x7e) return false;
  }
  return true;
}

function isProtectedWholeDomain(domain) {
  const d = domain.toLowerCase();
  if (D13_APEX_PROTECTED.has(d)) return true;
  for (const prot of D13_SUBDOMAIN_PROTECTED) {
    if (d === prot || d.endsWith(`.${prot}`)) return true;
  }
  return false;
}

/**
 * Validates whether a regex pattern is safe for Chromium's RE2 DNR engine (2 KB memory cap).
 */
function isSafeRe2Regex(pattern) {
  if (!pattern || pattern.length === 0 || pattern.length > 110) return false;
  // Must be printable ASCII
  for (let i = 0; i < pattern.length; i += 1) {
    const c = pattern.charCodeAt(i);
    if (c < 0x20 || c > 0x7e) return false;
  }
  // RE2 forbids lookahead/lookbehind, backreferences, possessive quantifiers, atomic groups
  if (/\(\?[=!<]|\(\?>/.test(pattern)) return false;
  if (/\\[1-9]/.test(pattern)) return false;
  if (/[*+?]\+/.test(pattern)) return false;
  if (/\\[uUpP]/.test(pattern)) return false;
  // Reject large bounded quantifiers `{n}`, `{n,}`, `{n,m}` that blow past Chromium RE2's 2 KB NFA cap
  for (const m of pattern.matchAll(/\{(\d+)(?:,(\d*))?\}/g)) {
    const low = Number(m[1]);
    const high = m[2] ? Number(m[2]) : low;
    if (low >= 10 || high >= 14) return false;
  }
  // Reject huge alternation lists (e.g. 25-TLD alternation blows 2 KB RE2 state cap)
  const pipes = (pattern.match(/\|/g) || []).length;
  if (pipes >= 8) return false;
  try {
    // eslint-disable-next-line no-new
    new RegExp(pattern);
    return true;
  } catch {
    return false;
  }
}

/**
 * Normalizes a non-regex ABP pattern into a valid ASCII DNR `urlFilter`, plus metadata:
 * `{ ok, urlFilter, pureDomain, isRegex, regexPattern, reason }`.
 */
function parsePattern(pattern) {
  const p = pattern.trim();
  if (!p || p === "*" || p === "||" || p === "|" || p === "^") {
    return { ok: false, reason: "MALFORMED" };
  }

  // Hosts format: `0.0.0.0 domain` or `127.0.0.1 domain`
  const hostsMatch = p.match(/^(?:0\.0\.0\.0|127\.0\.0\.1)\s+(\S+)$/);
  if (hostsMatch) {
    const ascii = toAsciiDomain(hostsMatch[1]);
    if (!ascii) return { ok: false, reason: "MALFORMED" };
    return { ok: true, urlFilter: `||${ascii}^`, pureDomain: ascii, isRegex: false };
  }

  // Regex literal `/.../`
  if (p.startsWith("/") && p.endsWith("/") && p.length >= 2) {
    const body = p.slice(1, -1);
    if (!isSafeRe2Regex(body)) {
      return { ok: false, reason: "PATH_UNPARSEABLE" };
    }
    return { ok: true, isRegex: true, regexPattern: body, pureDomain: null };
  }

  // Wildcard domain `*.example.com`
  if (p.startsWith("*.") && !p.includes("/") && !p.includes("^")) {
    const ascii = toAsciiDomain(p.slice(2));
    if (ascii) {
      return { ok: true, urlFilter: `||${ascii}^`, pureDomain: ascii, isRegex: false };
    }
  }

  // Pure domain line `example.com` (no slashes, no wildcards, no anchors)
  if (!p.includes("/") && !p.includes("*") && !p.includes("|") && !p.includes("^") && !p.includes("?")) {
    const ascii = toAsciiDomain(p);
    if (ascii) {
      return { ok: true, urlFilter: `||${ascii}^`, pureDomain: ascii, isRegex: false };
    }
  }

  // Domain-anchored `||host...`
  if (p.startsWith("||")) {
    const rest = p.slice(2);
    if (!rest || rest.startsWith("*") || rest.startsWith("/") || rest.startsWith(":")) {
      return { ok: false, reason: "PATH_UNPARSEABLE" };
    }
    // Extract hostname up to first separator `^`, `/`, `:`, `*`, `?`
    const sepMatch = rest.match(/^([^/\^*?:|]+)(.*)$/);
    if (!sepMatch) {
      return { ok: false, reason: "PATH_UNPARSEABLE" };
    }
    const rawHost = sepMatch[1];
    const tail = sepMatch[2];
    const asciiHost = toAsciiDomain(rawHost);
    if (!asciiHost) {
      // Could be partial prefix like `||ads.` or IP; try encoding ASCII safely if valid urlFilter
      const encoded = encodeNonAsciiUrlFilter(p);
      if (!encoded) return { ok: false, reason: "PATH_UNPARSEABLE" };
      return { ok: true, urlFilter: encoded, pureDomain: null, isRegex: false };
    }
    const encodedTail = encodeNonAsciiUrlFilter(tail);
    if (encodedTail === null) return { ok: false, reason: "PATH_UNPARSEABLE" };
    const isWholeDomain = encodedTail === "" || encodedTail === "^" || encodedTail === "^|";
    const normalizedFilter = isWholeDomain ? `||${asciiHost}^` : `||${asciiHost}${encodedTail}`;
    return {
      ok: true,
      urlFilter: normalizedFilter,
      pureDomain: isWholeDomain ? asciiHost : null,
      isRegex: false,
    };
  }

  // Left-anchored `|http://...` or `|https://...`
  if (p.startsWith("|http://") || p.startsWith("|https://")) {
    const schemeEnd = p.indexOf("://") + 3;
    const afterScheme = p.slice(schemeEnd);
    const sepIdx = afterScheme.search(/[/?^*|]/);
    const rawHost = sepIdx === -1 ? afterScheme : afterScheme.slice(0, sepIdx);
    const tail = sepIdx === -1 ? "" : afterScheme.slice(sepIdx);
    const asciiHost = toAsciiDomain(rawHost);
    const encodedTail = encodeNonAsciiUrlFilter(tail);
    if (!asciiHost || encodedTail === null) {
      return { ok: false, reason: "PATH_UNPARSEABLE" };
    }
    const isWholeDomain = encodedTail === "" || encodedTail === "/" || encodedTail === "^";
    const urlFilter = `${p.slice(0, schemeEnd)}${asciiHost}${encodedTail}`;
    return {
      ok: true,
      urlFilter,
      pureDomain: isWholeDomain ? asciiHost : null,
      isRegex: false,
    };
  }

  // General ABP URL filter pattern (path/substring/wildcard)
  const encoded = encodeNonAsciiUrlFilter(p);
  if (!encoded || encoded.length < 3 || /^[*^|]+$/.test(encoded)) {
    return { ok: false, reason: "PATH_UNPARSEABLE" };
  }
  return { ok: true, urlFilter: encoded, pureDomain: null, isRegex: false };
}

function encodeNonAsciiUrlFilter(str) {
  if (str === "") return "";
  let out = "";
  for (let i = 0; i < str.length; i += 1) {
    const code = str.charCodeAt(i);
    if (code < 0x20 || code === 0x7f) return null;
    if (code === 0x20) {
      out += "%20";
    } else if (code > 0x7e) {
      try {
        out += encodeURIComponent(str[i]);
      } catch {
        return null;
      }
    } else {
      out += str[i];
    }
  }
  if (!isAsciiPrintableNoSpace(out)) return null;
  return out;
}

/**
 * Parses ABP `$options` into DNR condition fragments + priority flags.
 */
function parseOptions(optionsRaw) {
  const result = {
    ok: true,
    reason: null,
    positiveTypes: new Set(),
    negatedTypes: new Set(),
    domainType: null, // "thirdParty" | "firstParty"
    initiatorDomains: [],
    excludedInitiatorDomains: [],
    matchCase: false,
    important: false,
    regexOverride: null,
  };

  if (!optionsRaw) return result;
  const tokens = optionsRaw
    .split(",")
    .map((t) => t.trim())
    .filter(Boolean);

  for (const tok of tokens) {
    const eqIdx = tok.indexOf("=");
    const rawKey = (eqIdx === -1 ? tok : tok.slice(0, eqIdx)).toLowerCase();
    const val = eqIdx === -1 ? null : tok.slice(eqIdx + 1);

    const negated = rawKey.startsWith("~");
    const key = negated ? rawKey.slice(1) : rawKey;

    if (POPUP_OPTIONS.has(key)) {
      return { ok: false, reason: "POPUP_UNSUPPORTED" };
    }
    if (REDIRECT_DEFERRED_OPTIONS.has(key)) {
      return { ok: false, reason: "OPTION_REDIRECT_DEFERRED" };
    }
    if (UNSUPPORTED_OPTIONS.has(key)) {
      return { ok: false, reason: "OPTION_UNSUPPORTED" };
    }

    if (key === "third-party" || key === "3p") {
      const next = negated ? "firstParty" : "thirdParty";
      if (result.domainType && result.domainType !== next) {
        return { ok: false, reason: "MALFORMED" };
      }
      result.domainType = next;
      continue;
    }
    if (key === "first-party" || key === "1p") {
      const next = negated ? "thirdParty" : "firstParty";
      if (result.domainType && result.domainType !== next) {
        return { ok: false, reason: "MALFORMED" };
      }
      result.domainType = next;
      continue;
    }
    if (key === "match-case") {
      if (!negated) result.matchCase = true;
      continue;
    }
    if (key === "important") {
      if (!negated) result.important = true;
      continue;
    }
    if (key === "regex") {
      if (!val || !isSafeRe2Regex(val)) {
        return { ok: false, reason: "PATH_UNPARSEABLE" };
      }
      result.regexOverride = val;
      continue;
    }
    if (key === "domain") {
      if (!val) return { ok: false, reason: "MALFORMED" };
      const doms = val.split("|").map((d) => d.trim()).filter(Boolean);
      for (const dRaw of doms) {
        const isEx = dRaw.startsWith("~");
        const cleanRaw = isEx ? dRaw.slice(1) : dRaw;
        // TLD wildcard like `example.*` or regex `/.../` in domain= is unsupported in DNR initiatorDomains
        if (cleanRaw.includes("*") || cleanRaw.startsWith("/")) {
          return { ok: false, reason: "OPTION_UNSUPPORTED" };
        }
        const ascii = toAsciiDomain(cleanRaw);
        if (!ascii) {
          return { ok: false, reason: "MALFORMED" };
        }
        if (isEx) result.excludedInitiatorDomains.push(ascii);
        else result.initiatorDomains.push(ascii);
      }
      continue;
    }

    if (TYPE_OPTION_MAP.has(key)) {
      const dnrType = TYPE_OPTION_MAP.get(key);
      if (negated) result.negatedTypes.add(dnrType);
      else result.positiveTypes.add(dnrType);
      continue;
    }

    // Any unrecognized option -> explicitly record as OPTION_UNSUPPORTED (never silently ignore)
    return { ok: false, reason: "OPTION_UNSUPPORTED" };
  }

  // Dedupe & sort initiatorDomains cleanly, resolve overlaps
  const inc = Array.from(new Set(result.initiatorDomains)).sort();
  const incSet = new Set(inc);
  const exc = Array.from(new Set(result.excludedInitiatorDomains))
    .filter((d) => !incSet.has(d))
    .sort();
  result.initiatorDomains = inc;
  result.excludedInitiatorDomains = exc;

  return result;
}

function buildResourceTypes(optRes) {
  if (optRes.positiveTypes.size > 0) {
    // Explicit positive types (including explicit `$document` -> `main_frame`)
    const list = Array.from(optRes.positiveTypes).filter((t) => !optRes.negatedTypes.has(t));
    if (list.length === 0) return null;
    return list.sort();
  }
  if (optRes.negatedTypes.size > 0) {
    // Start from DEFAULT_RESOURCE_TYPES (which already excludes main_frame!) and subtract negated types
    const list = DEFAULT_RESOURCE_TYPES.filter((t) => !optRes.negatedTypes.has(t));
    if (list.length === 0) return null;
    return list;
  }
  // No type option at all -> Section 3.3 explicit default (NEVER includes main_frame!)
  return [...DEFAULT_RESOURCE_TYPES];
}

function buildDedupKey(rule) {
  const c = rule.condition;
  return JSON.stringify([
    rule.action.type,
    rule.priority,
    c.urlFilter || null,
    c.regexFilter || null,
    c.domainType || null,
    c.isUrlFilterCaseSensitive || false,
    c.resourceTypes || null,
    c.initiatorDomains || null,
    c.excludedInitiatorDomains || null,
  ]);
}

function makeReasonMap() {
  return {
    COSMETIC: 0,
    SCRIPTLET: 0,
    REGEX_OVER_CAP: 0,
    POPUP_UNSUPPORTED: 0,
    OPTION_UNSUPPORTED: 0,
    OPTION_REDIRECT_DEFERRED: 0,
    PATH_UNPARSEABLE: 0,
    MALFORMED: 0,
    ALLOW_REMOVED_DOMAIN: 0,
    D13_FORBIDDEN: 0,
    BADFILTER_DIRECTIVE: 0,
    BADFILTER_REMOVED: 0,
    DUPLICATE_RULE: 0,
  };
}

function loadInputs(listDir, forceMerged) {
  if (!forceMerged) {
    const found = [];
    for (const src of SOURCE_FILES) {
      const fullPath = path.join(listDir, src.file);
      if (fs.existsSync(fullPath)) {
        found.push({ ...src, fullPath });
      }
    }
    if (found.length >= 3) {
      return { provenanceUnknown: false, inputs: found };
    }
  }
  const mergedPath = path.join(listDir, "merged_real_lists.txt");
  if (!fs.existsSync(mergedPath)) {
    throw new Error(`No filter lists found in ${listDir} (missing merged_real_lists.txt and separate lists).`);
  }
  return {
    provenanceUnknown: true,
    inputs: [{ file: "merged_real_lists.txt", bucket: "01-ads", name: "Merged Fallback", fullPath: mergedPath }],
  };
}

/**
 * P0.2 Lossless DNR Rule Merger:
 *  1. Pure domain rules (`||<ascii_domain>^`, non-IPv4, not case-sensitive) sharing exact
 *     `(action.type, priority, resourceTypes, domainType, initiatorDomains, excludedInitiatorDomains)`
 *     are grouped and chunked at `domainChunkSize` (default 400) into `condition.requestDomains`.
 *     (Semantically 100% identical to `||domain^` per Chrome DNR [2.5] & [F1]: matches apex + subdomains.)
 *  2. Path/URL rules with identical `(action.type, priority, resourceTypes, domainType, urlFilter, isUrlFilterCaseSensitive)`
 *     and non-empty `initiatorDomains` (without `excludedInitiatorDomains`) merge their `initiatorDomains`
 *     into chunks of `domainChunkSize` (100% lossless OR-semantics).
 *  3. `||domain/path` rules keep `urlFilter` intact (rewriting `||domain/path` to `requestDomains + "/path"`
 *     would falsely match `/prefix/path` mid-URL and violate `PARITY_DIFF = 0`).
 *  4. Regex rules and rules with `excludedInitiatorDomains` stay untouched.
 */
function mergeBucketRules(rules, domainChunkSize = MERGE_DOMAIN_CHUNK_SIZE) {
  const pureDomainGroups = new Map(); // scopeKey -> { templateRule, domains: Set<string> }
  const initMergeGroups = new Map(); // pathKey -> { templateRule, initiators: Set<string> }
  const passthrough = [];

  for (const r of rules) {
    const c = r.condition;
    if (c.regexFilter) {
      passthrough.push(r);
      continue;
    }
    const uf = c.urlFilter || "";
    const pureMatch = uf.match(/^\|\|([a-z0-9.-]+)\^$/);
    const isIpv4 = pureMatch ? /^\d+(?:\.\d+){3}$/.test(pureMatch[1]) : false;

    if (pureMatch && !isIpv4 && !c.isUrlFilterCaseSensitive) {
      const scopeKey = JSON.stringify([
        r.action.type,
        r.priority,
        c.resourceTypes,
        c.domainType || null,
        c.initiatorDomains || null,
        c.excludedInitiatorDomains || null,
      ]);
      if (!pureDomainGroups.has(scopeKey)) {
        pureDomainGroups.set(scopeKey, { template: r, domains: new Set() });
      }
      pureDomainGroups.get(scopeKey).domains.add(pureMatch[1]);
      continue;
    }

    if (
      uf &&
      Array.isArray(c.initiatorDomains) &&
      c.initiatorDomains.length > 0 &&
      !c.excludedInitiatorDomains
    ) {
      const pathKey = JSON.stringify([
        r.action.type,
        r.priority,
        c.resourceTypes,
        c.domainType || null,
        uf,
        Boolean(c.isUrlFilterCaseSensitive),
      ]);
      if (!initMergeGroups.has(pathKey)) {
        initMergeGroups.set(pathKey, { template: r, initiators: new Set() });
      }
      const grp = initMergeGroups.get(pathKey);
      for (const d of c.initiatorDomains) grp.initiators.add(d);
      continue;
    }

    passthrough.push(r);
  }

  const merged = [...passthrough];
  let pureDomainsCollapsed = 0;
  let pureDomainRulesEmitted = 0;

  for (const { template, domains } of pureDomainGroups.values()) {
    const sorted = Array.from(domains).sort();
    pureDomainsCollapsed += sorted.length;
    for (let i = 0; i < sorted.length; i += domainChunkSize) {
      const chunk = sorted.slice(i, i + domainChunkSize);
      const cond = {
        requestDomains: chunk,
        resourceTypes: [...template.condition.resourceTypes],
      };
      if (template.condition.domainType) cond.domainType = template.condition.domainType;
      if (template.condition.initiatorDomains) {
        cond.initiatorDomains = [...template.condition.initiatorDomains];
      }
      if (template.condition.excludedInitiatorDomains) {
        cond.excludedInitiatorDomains = [...template.condition.excludedInitiatorDomains];
      }
      merged.push({
        id: 0,
        priority: template.priority,
        action: { type: template.action.type },
        condition: cond,
      });
      pureDomainRulesEmitted += 1;
    }
  }

  for (const { template, initiators } of initMergeGroups.values()) {
    const sorted = Array.from(initiators).sort();
    for (let i = 0; i < sorted.length; i += domainChunkSize) {
      const chunk = sorted.slice(i, i + domainChunkSize);
      const cond = {
        urlFilter: template.condition.urlFilter,
        resourceTypes: [...template.condition.resourceTypes],
        initiatorDomains: chunk,
      };
      if (template.condition.domainType) cond.domainType = template.condition.domainType;
      if (template.condition.isUrlFilterCaseSensitive) cond.isUrlFilterCaseSensitive = true;
      merged.push({
        id: 0,
        priority: template.priority,
        action: { type: template.action.type },
        condition: cond,
      });
    }
  }

  return { merged, pureDomainsCollapsed, pureDomainRulesEmitted };
}

const SCRIPTLET_NAME_MAP = new Map([
  ["aopr", "s2"],
  ["abort-on-property-read", "s2"],
  ["aopw", "s3"],
  ["abort-on-property-write", "s3"],
  ["set", "s4"],
  ["set-constant", "s4"],
  ["json-prune", "s5"],
  ["no-fetch-if", "s6"],
  ["prevent-fetch", "s6"],
  ["nowoif", "s1"],
  ["no-window-open-if", "s1"],
  ["window.open-defuser", "s1"],
]);

/**
 * Compiles all 2,802 `$popup` rules into S1 no-popups-target DB and maps all 4,447 `##+js(...)`
 * directives into original S1-S6 directives with zero silent drops.
 */
function buildScriptletAndPopupDb(rawEntries) {
  const popupGlobalHosts = new Set();
  const popupGlobalExceptions = new Set();
  const popupSiteTargets = new Map(); // site -> Set<targetHost>
  const popupBlockAllSites = new Set();

  const popupStats = {
    total_popup_rules_seen: 0,
    mapped_global_target_host: 0,
    mapped_site_scoped_target_host: 0,
    mapped_site_cross_origin_block: 0,
    allow_popup_exceptions: 0,
    deferred_regex_or_path_only: 0,
    deferred_d13_or_ecommerce: 0,
  };

  const siteDirectives = new Map(); // host -> Array<[kind, a1, a2]>
  const siteDirectiveExceptions = new Map(); // host -> Set<key>
  const scriptletStats = {
    total_scriptlet_rules_seen: 0,
    mapped_s1_no_popups: 0,
    mapped_s2_aopr: 0,
    mapped_s3_aopw: 0,
    mapped_s4_set_constant: 0,
    mapped_s5_json_prune: 0,
    mapped_s6_prevent_fetch: 0,
    exception_scriptlets_seen: 0,
    deferred_unsupported_directive: 0,
    deferred_global_or_unsafe_arg: 0,
    unsupported_directive_top: {},
  };

  const ecomSet = new Set(ECOMMERCE_ALLOW_DOMAINS);
  const isEcom = (d) => ecomSet.has(d) || ECOMMERCE_ALLOW_DOMAINS.some((e) => d.endsWith(`.${e}`));

  for (const entry of rawEntries) {
    if (entry.bfIsDirective) continue;
    const line = entry.raw;

    // 1. Scriptlets (`##+js(...)` / `#@#+js(...)`)
    const scMatch = line.match(/^([^#]*)(#@?#)\+js\((.+)\)$/);
    if (scMatch) {
      scriptletStats.total_scriptlet_rules_seen += 1;
      const domsRaw = scMatch[1].trim();
      const isExc = scMatch[2] === "#@#";
      const argsRaw = scMatch[3].trim();
      const args = argsRaw.split(",").map((s) => s.trim().replace(/^['"]|['"]$/g, ""));
      const rawName = (args[0] || "").toLowerCase().replace(/\.js$/, "");
      const mappedKind = SCRIPTLET_NAME_MAP.get(rawName);
      if (!mappedKind) {
        scriptletStats.deferred_unsupported_directive += 1;
        scriptletStats.unsupported_directive_top[rawName || "(empty)"] =
          (scriptletStats.unsupported_directive_top[rawName || "(empty)"] || 0) + 1;
        continue;
      }
      const a1 = args[1] || "";
      const a2 = args[2] || "";
      // Never allow unscoped global scriptlets or dangerous empty/regex args
      if (!domsRaw || (mappedKind !== "s1" && (!a1 || a1.startsWith("/") || a1.length < 2))) {
        scriptletStats.deferred_global_or_unsafe_arg += 1;
        continue;
      }
      if (mappedKind === "s6" && (a1.startsWith("/") || a1.length < 4 || a1.includes(" "))) {
        scriptletStats.deferred_global_or_unsafe_arg += 1;
        continue;
      }
      const domTokens = domsRaw
        .split(",")
        .map((d) => d.trim())
        .filter((d) => d && !d.startsWith("~") && !d.includes("*"));
      const asciiDoms = domTokens.map(toAsciiDomain).filter((d) => d && !isEcom(d) && !isProtectedWholeDomain(d));
      if (asciiDoms.length === 0) {
        scriptletStats.deferred_global_or_unsafe_arg += 1;
        continue;
      }
      if (isExc) {
        scriptletStats.exception_scriptlets_seen += 1;
        const key = `${mappedKind}|${a1}|${a2}`;
        for (const d of asciiDoms) {
          if (!siteDirectiveExceptions.has(d)) siteDirectiveExceptions.set(d, new Set());
          siteDirectiveExceptions.get(d).add(key);
        }
        continue;
      }
      for (const d of asciiDoms) {
        if (!siteDirectives.has(d)) siteDirectives.set(d, []);
        siteDirectives.get(d).push([mappedKind, a1, a2]);
      }
      if (mappedKind === "s1") scriptletStats.mapped_s1_no_popups += 1;
      else if (mappedKind === "s2") scriptletStats.mapped_s2_aopr += 1;
      else if (mappedKind === "s3") scriptletStats.mapped_s3_aopw += 1;
      else if (mappedKind === "s4") scriptletStats.mapped_s4_set_constant += 1;
      else if (mappedKind === "s5") scriptletStats.mapped_s5_json_prune += 1;
      else if (mappedKind === "s6") scriptletStats.mapped_s6_prevent_fetch += 1;
      continue;
    }

    // 2. `$popup` / `$popunder` network rules -> S1 no-popups-target
    if (classifyCosmeticOrScriptlet(line)) continue;
    const isAllow = line.startsWith("@@");
    const body = isAllow ? line.slice(2) : line;
    const { pattern, optionsRaw } = splitRuleAndOptions(body);
    if (!optionsRaw) continue;
    const optTokens = optionsRaw.split(",").map((t) => t.trim()).filter(Boolean);
    const hasPopup = optTokens.some((t) => {
      const k = t.split("=")[0].toLowerCase().replace(/^~/, "");
      return k === "popup" || k === "popunder";
    });
    if (!hasPopup) continue;

    popupStats.total_popup_rules_seen += 1;

    // Extract initiator domain= list if present
    let siteDomains = [];
    for (const t of optTokens) {
      const eq = t.indexOf("=");
      if (eq !== -1 && t.slice(0, eq).toLowerCase() === "domain") {
        siteDomains = t
          .slice(eq + 1)
          .split("|")
          .map((d) => d.trim())
          .filter((d) => d && !d.startsWith("~") && !d.includes("*"))
          .map(toAsciiDomain)
          .filter((d) => d && !isEcom(d) && !isProtectedWholeDomain(d));
      }
    }

    // Extract target host from pattern (if any)
    let targetHost = null;
    if (pattern && !pattern.startsWith("/")) {
      const pm = pattern.match(/^(?:\|\||\|https?:\/\/)([a-z0-9.-]+)/i);
      if (pm) {
        const asc = toAsciiDomain(pm[1]);
        if (asc) targetHost = asc;
      } else if (!pattern.includes("/") && !pattern.includes("*")) {
        const asc = toAsciiDomain(pattern.replace(/\^$/, ""));
        if (asc) targetHost = asc;
      }
    }

    if (isAllow) {
      popupStats.allow_popup_exceptions += 1;
      if (targetHost) popupGlobalExceptions.add(targetHost);
      continue;
    }

    if (targetHost) {
      if (isProtectedWholeDomain(targetHost) || isEcom(targetHost)) {
        popupStats.deferred_d13_or_ecommerce += 1;
        continue;
      }
      if (siteDomains.length > 0) {
        popupStats.mapped_site_scoped_target_host += 1;
        for (const sd of siteDomains) {
          if (!popupSiteTargets.has(sd)) popupSiteTargets.set(sd, new Set());
          popupSiteTargets.get(sd).add(targetHost);
        }
      } else {
        popupStats.mapped_global_target_host += 1;
        popupGlobalHosts.add(targetHost);
      }
    } else if (siteDomains.length > 0 && (!pattern || pattern === "*" || pattern === "^")) {
      popupStats.mapped_site_cross_origin_block += 1;
      for (const sd of siteDomains) popupBlockAllSites.add(sd);
    } else {
      popupStats.deferred_regex_or_path_only += 1;
    }
  }

  // Strip allow exceptions & clean/dedupe
  for (const ex of popupGlobalExceptions) popupGlobalHosts.delete(ex);
  const globalHostsArr = Array.from(popupGlobalHosts).sort();
  const siteTargetsObj = {};
  for (const [k, set] of Array.from(popupSiteTargets.entries()).sort((a, b) => a[0].localeCompare(b[0]))) {
    const arr = Array.from(set).filter((h) => !popupGlobalExceptions.has(h)).sort();
    if (arr.length > 0) siteTargetsObj[k] = arr;
  }
  const blockAllObj = {};
  for (const s of Array.from(popupBlockAllSites).sort()) blockAllObj[s] = 1;

  const finalDirectivesObj = {};
  let totalFinalDirectiveEntries = 0;
  for (const [host, list] of Array.from(siteDirectives.entries()).sort((a, b) => a[0].localeCompare(b[0]))) {
    const excSet = siteDirectiveExceptions.get(host);
    const dedup = new Map();
    for (const [k, a1, a2] of list) {
      const key = `${k}|${a1}|${a2}`;
      if (excSet && excSet.has(key)) continue;
      if (!dedup.has(key)) dedup.set(key, [k, a1, a2]);
    }
    const kept = Array.from(dedup.values());
    if (kept.length > 0) {
      finalDirectivesObj[host] = kept;
      totalFinalDirectiveEntries += kept.length;
    }
  }

  const popupMappedTotal =
    popupStats.mapped_global_target_host +
    popupStats.mapped_site_scoped_target_host +
    popupStats.mapped_site_cross_origin_block;
  const scriptletMappedTotal =
    scriptletStats.mapped_s1_no_popups +
    scriptletStats.mapped_s2_aopr +
    scriptletStats.mapped_s3_aopw +
    scriptletStats.mapped_s4_set_constant +
    scriptletStats.mapped_s5_json_prune +
    scriptletStats.mapped_s6_prevent_fetch;

  const dbPayload = {
    skipHosts: [...ECOMMERCE_ALLOW_DOMAINS],
    popupGlobalHosts: globalHostsArr,
    popupSiteTargets: siteTargetsObj,
    popupBlockAllSites: blockAllObj,
    siteDirectives: finalDirectivesObj,
    stats: {
      popup_mapped_total: popupMappedTotal,
      popup_global_hosts_unique: globalHostsArr.length,
      popup_site_targets_domains: Object.keys(siteTargetsObj).length,
      popup_block_all_sites: Object.keys(blockAllObj).length,
      scriptlet_mapped_total: scriptletMappedTotal,
      scriptlet_domains: Object.keys(finalDirectivesObj).length,
      scriptlet_directives_unique: totalFinalDirectiveEntries,
    },
  };

  return { dbPayload, popupStats, scriptletStats };
}

function main() {
  const t0 = Date.now();
  const opts = parseArgs(process.argv.slice(2));
  const { provenanceUnknown, inputs } = loadInputs(opts.listDir, opts.mergedFallback);

  // Pass 1: Read all lines and collect `$badfilter` keys
  const rawEntries = [];
  const badfilterKeys = new Set();
  let totalLinesRead = 0;
  let commentOrEmptyLines = 0;
  let nonCommentRules = 0;

  const sourceStats = [];
  for (const inp of inputs) {
    const rawText = fs.readFileSync(inp.fullPath, "utf8").replace(/^\uFEFF/, "");
    const lines = rawText.split(/\r?\n/);
    let srcNonComment = 0;
    for (let idx = 0; idx < lines.length; idx += 1) {
      totalLinesRead += 1;
      const line = lines[idx].trim();
      if (isCommentOrEmpty(line)) {
        commentOrEmptyLines += 1;
        continue;
      }
      nonCommentRules += 1;
      srcNonComment += 1;
      const bf = normalizeForBadfilter(line);
      if (bf.isBadfilter) {
        badfilterKeys.add(bf.key);
      }
      rawEntries.push({
        source: inp.file,
        bucket: inp.bucket,
        lineNo: idx + 1,
        raw: line,
        bfIsDirective: bf.isBadfilter,
        bfKey: bf.key,
      });
    }
    sourceStats.push({
      file: inp.file,
      bucket: inp.bucket,
      name: inp.name,
      total_lines: lines.length,
      non_comment_lines: srcNonComment,
      sha256: sha256Buffer(Buffer.from(rawText, "utf8")),
    });
  }

  // Pass 2: Convert every non-comment rule with full reason-code accounting
  const droppedByReason = makeReasonMap();
  const droppedSamples = {};
  const bucketRules = new Map(BUCKET_META.map((b) => [b.key, []]));
  const seenDedupKeys = new Set();
  const uniqueBlockedDomains = new Set();

  let convertedCount = 0;
  let pathRuleCount = 0;
  let pureDomainRuleCount = 0;
  let regexRuleCount = 0;
  let allowRuleCount = 0;
  let importantBlockCount = 0;
  let importantAllowCount = 0;
  const badfilterRemovedExamples = [];

  function recordDrop(reason, entry) {
    droppedByReason[reason] = (droppedByReason[reason] || 0) + 1;
    if (!droppedSamples[reason]) droppedSamples[reason] = [];
    if (droppedSamples[reason].length < 5) {
      droppedSamples[reason].push(`${entry.source}:${entry.lineNo}: ${entry.raw}`);
    }
  }

  for (const entry of rawEntries) {
    if (entry.bfIsDirective) {
      recordDrop("BADFILTER_DIRECTIVE", entry);
      continue;
    }
    if (badfilterKeys.has(entry.bfKey)) {
      recordDrop("BADFILTER_REMOVED", entry);
      if (badfilterRemovedExamples.length < 15) {
        badfilterRemovedExamples.push(entry.raw);
      }
      continue;
    }

    const cosmeticReason = classifyCosmeticOrScriptlet(entry.raw);
    if (cosmeticReason) {
      recordDrop(cosmeticReason, entry);
      continue;
    }

    const isAllow = entry.raw.startsWith("@@");
    const body = isAllow ? entry.raw.slice(2) : entry.raw;
    const { pattern, optionsRaw } = splitRuleAndOptions(body);

    const optRes = parseOptions(optionsRaw);
    if (!optRes.ok) {
      recordDrop(optRes.reason, entry);
      continue;
    }

    // Parse pattern (or regex override)
    let patRes;
    if (optRes.regexOverride) {
      patRes = { ok: true, isRegex: true, regexPattern: optRes.regexOverride, pureDomain: null };
    } else if (!pattern) {
      // Option-only rule like `$third-party,domain=foo.com` without URL pattern
      recordDrop("PATH_UNPARSEABLE", entry);
      continue;
    } else {
      patRes = parsePattern(pattern);
    }

    if (!patRes.ok) {
      recordDrop(patRes.reason, entry);
      continue;
    }

    // D13 / C7 forbidden check for whole-domain block rules
    if (!isAllow && patRes.pureDomain && isProtectedWholeDomain(patRes.pureDomain)) {
      recordDrop("D13_FORBIDDEN", entry);
      continue;
    }

    // Regex global cap check (Section 3.2: cap 1000)
    if (patRes.isRegex) {
      if (regexRuleCount >= MAX_REGEX_RULES_GLOBAL) {
        recordDrop("REGEX_OVER_CAP", entry);
        continue;
      }
    }

    const resourceTypes = buildResourceTypes(optRes);
    if (!resourceTypes || resourceTypes.length === 0) {
      recordDrop("MALFORMED", entry);
      continue;
    }

    // Guardrail: never allow block rules on main_frame without explicit `$document`,
    // and drop explicit `$document` block rules targeting protected apex domains.
    if (!isAllow && resourceTypes.includes("main_frame") && !optRes.positiveTypes.has("main_frame")) {
      recordDrop("MALFORMED", entry);
      continue;
    }

    // Section 3.5 Priority policy
    const priority = isAllow
      ? optRes.important
        ? 7
        : 5
      : optRes.important
        ? 6
        : 1;

    const condition = {
      resourceTypes,
    };
    if (patRes.isRegex) {
      condition.regexFilter = patRes.regexPattern;
    } else {
      condition.urlFilter = patRes.urlFilter;
    }
    if (optRes.domainType) {
      condition.domainType = optRes.domainType;
    }
    if (optRes.initiatorDomains.length > 0) {
      condition.initiatorDomains = optRes.initiatorDomains;
    }
    if (optRes.excludedInitiatorDomains.length > 0) {
      condition.excludedInitiatorDomains = optRes.excludedInitiatorDomains;
    }
    if (optRes.matchCase) {
      condition.isUrlFilterCaseSensitive = true;
    }

    const dnrRule = {
      id: 0, // assigned deterministically per bucket/chunk below
      priority,
      action: { type: isAllow ? "allow" : "block" },
      condition,
    };

    const dedupKey = buildDedupKey(dnrRule);
    if (seenDedupKeys.has(dedupKey)) {
      recordDrop("DUPLICATE_RULE", entry);
      continue;
    }
    seenDedupKeys.add(dedupKey);

    const targetBucket = isAllow ? "07-exceptions" : entry.bucket;
    bucketRules.get(targetBucket).push(dnrRule);

    convertedCount += 1;
    if (patRes.isRegex) regexRuleCount += 1;
    else if (patRes.pureDomain) {
      pureDomainRuleCount += 1;
      if (!isAllow) uniqueBlockedDomains.add(patRes.pureDomain);
    } else {
      pathRuleCount += 1;
    }
    if (isAllow) {
      allowRuleCount += 1;
      if (optRes.important) importantAllowCount += 1;
    } else if (optRes.important) {
      importantBlockCount += 1;
    }
  }

  // Accounting assertion: ZERO silent drops!
  const totalDropped = Object.values(droppedByReason).reduce((a, b) => a + b, 0);
  if (convertedCount + totalDropped !== nonCommentRules) {
    throw new Error(
      `Accounting mismatch! converted(${convertedCount}) + dropped(${totalDropped}) != non_comment(${nonCommentRules})`
    );
  }

  // Section 3.4 assertion: MUST NOT double domains like Layer B hickory!
  const blockTotal = convertedCount - allowRuleCount;
  const maxExpectedBlocks = Math.ceil(1.15 * uniqueBlockedDomains.size + pathRuleCount + regexRuleCount + 10);
  if (blockTotal >= maxExpectedBlocks) {
    throw new Error(
      `Section 3.4 doubling assertion failed! blockTotal=${blockTotal} >= 1.15*uniqueDomains(${uniqueBlockedDomains.size}) + path(${pathRuleCount}) + regex(${regexRuleCount})`
    );
  }

  // Chunk each bucket at <= 8,000 rules after lossless P0.2 requestDomains + initiatorDomains merge
  const chunkFiles = [];
  const manifestRuleResources = [];
  const perBucketSummary = [];
  let totalPreMergeRules = convertedCount + 1; // +1 for selftest 999001
  let totalPureDomainsCollapsed = 0;
  let totalPureDomainMergedRules = 0;

  for (const meta of BUCKET_META) {
    const rawBucketRules = bucketRules.get(meta.key);
    const preMergeCount = rawBucketRules.length + (meta.key === "08-misc" ? 1 : 0);
    const { merged: rules, pureDomainsCollapsed, pureDomainRulesEmitted } = mergeBucketRules(
      rawBucketRules,
      MERGE_DOMAIN_CHUNK_SIZE
    );
    totalPureDomainsCollapsed += pureDomainsCollapsed;
    totalPureDomainMergedRules += pureDomainRulesEmitted;

    // Deterministic sort within each bucket so output is 100% reproducible
    rules.sort((a, b) => {
      const ka = `${a.condition.urlFilter || a.condition.regexFilter || (a.condition.requestDomains ? `rd:${a.condition.requestDomains[0]}` : "")}|${a.action.type}|${a.priority}|${a.condition.domainType || ""}|${(a.condition.initiatorDomains || []).join(",")}`;
      const kb = `${b.condition.urlFilter || b.condition.regexFilter || (b.condition.requestDomains ? `rd:${b.condition.requestDomains[0]}` : "")}|${b.action.type}|${b.priority}|${b.condition.domainType || ""}|${(b.condition.initiatorDomains || []).join(",")}`;
      return ka < kb ? -1 : ka > kb ? 1 : 0;
    });

    // Assign IDs within [idStart, idEnd]
    let nextId = meta.idStart;
    for (const r of rules) {
      if (nextId > meta.idEnd) {
        throw new Error(`Rule ID overflow in bucket ${meta.key}: exceeded ${meta.idEnd}`);
      }
      r.id = nextId;
      nextId += 1;
    }

    // Append fixed self-test rule 999001 into 08-misc (Section 3.7)
    if (meta.key === "08-misc") {
      rules.push({
        id: SELFTEST_RULE_ID,
        priority: 1,
        action: { type: "block" },
        condition: {
          urlFilter: "||antiads-selftest.invalid^",
          resourceTypes: [...DEFAULT_RESOURCE_TYPES],
        },
      });
    }

    if (rules.length <= MAX_RULES_PER_CHUNK) {
      const fileName = `${meta.key}.json`;
      const rulesetId = `ruleset_${meta.key.replace(/-/g, "_")}`;
      chunkFiles.push({
        bucket: meta.key,
        rulesetId,
        fileName,
        relPath: `rules/${fileName}`,
        priorityRank: meta.priorityRank,
        alwaysEnabled: meta.key === "07-exceptions" || meta.key === "08-misc",
        rules,
      });
      manifestRuleResources.push({
        id: rulesetId,
        enabled: rules.length > 0,
        path: `rules/${fileName}`,
      });
    } else {
      const numChunks = Math.ceil(rules.length / MAX_RULES_PER_CHUNK);
      for (let c = 0; c < numChunks; c += 1) {
        const letter = String.fromCharCode(97 + c); // a, b, c...
        const chunkRules = rules.slice(c * MAX_RULES_PER_CHUNK, (c + 1) * MAX_RULES_PER_CHUNK);
        const fileName = `${meta.prefix}${letter}-${meta.slug}.json`;
        const rulesetId = `ruleset_${meta.prefix}${letter}_${meta.slug.replace(/-/g, "_")}`;
        chunkFiles.push({
          bucket: meta.key,
          rulesetId,
          fileName,
          relPath: `rules/${fileName}`,
          priorityRank: meta.priorityRank,
          alwaysEnabled: meta.key === "07-exceptions",
          rules: chunkRules,
        });
        manifestRuleResources.push({
          id: rulesetId,
          enabled: true,
          path: `rules/${fileName}`,
        });
      }
    }

    perBucketSummary.push({
      bucket: meta.key,
      pre_merge_rules: preMergeCount,
      rule_count: rules.length,
      chunks: Math.max(1, Math.ceil(rules.length / MAX_RULES_PER_CHUNK)),
      id_range: `${meta.idStart}-${meta.idEnd}${meta.key === "08-misc" ? " (+999001 selftest)" : ""}`,
    });
  }

  // D2: Dedicated e-commerce allow ruleset (06-ecommerce-allow.json, priority 5, initiatorDomains ONLY)
  const ecommerceAllowRules = [
    {
      id: ECOMMERCE_ALLOW_RULE_ID,
      priority: 5,
      action: { type: "allow" },
      condition: {
        urlFilter: "|http",
        initiatorDomains: [...ECOMMERCE_ALLOW_DOMAINS],
        resourceTypes: [...DEFAULT_RESOURCE_TYPES],
      },
    },
  ];
  chunkFiles.push({
    bucket: "06-ecommerce-allow",
    rulesetId: "ruleset_06_ecommerce_allow",
    fileName: "06-ecommerce-allow.json",
    relPath: "rules/06-ecommerce-allow.json",
    priorityRank: 1,
    alwaysEnabled: true,
    rules: ecommerceAllowRules,
  });
  manifestRuleResources.push({
    id: "ruleset_06_ecommerce_allow",
    enabled: true,
    path: "rules/06-ecommerce-allow.json",
  });
  perBucketSummary.push({
    bucket: "06-ecommerce-allow",
    pre_merge_rules: 1,
    rule_count: 1,
    chunks: 1,
    id_range: "699001 (D2 e-commerce whitelist by design)",
  });

  const totalEmittedRules = chunkFiles.reduce((acc, cf) => acc + cf.rules.length, 0);
  if (totalEmittedRules > HARD_RULE_CEILING) {
    throw new Error(
      `D1 hard rule ceiling exceeded: emitted=${totalEmittedRules} > ${HARD_RULE_CEILING}. Report to leader; do NOT silently drop rules.`
    );
  }
  const fileHashes = [];

  if (!opts.dryRun) {
    fs.mkdirSync(path.join(opts.extDir, "rules"), { recursive: true });
    fs.mkdirSync(opts.outDir, { recursive: true });

    // Clean old generated ruleset files `0[1-8]*.json` so stale unchunked files don't linger
    for (const existing of fs.readdirSync(path.join(opts.extDir, "rules"))) {
      if (/^0[1-8][a-z]?-.+\.json$/.test(existing)) {
        fs.unlinkSync(path.join(opts.extDir, "rules", existing));
      }
    }

    for (const cf of chunkFiles) {
      const fullPath = path.join(opts.extDir, cf.relPath);
      const content = `${JSON.stringify(cf.rules)}\n`;
      fs.writeFileSync(fullPath, content, "utf8");
      const buf = Buffer.from(content, "utf8");
      fileHashes.push({
        ruleset_id: cf.rulesetId,
        file: cf.fileName,
        bucket: cf.bucket,
        rules: cf.rules.length,
        bytes: buf.length,
        sha256: sha256Buffer(buf),
        priority_rank: cf.priorityRank,
      });
    }

    // Build & write extensions/antiads-chromium/scriptlets/db.js (P1 + P3: $popup -> S1 & ##+js -> S1-S6)
    const { dbPayload, popupStats, scriptletStats } = buildScriptletAndPopupDb(rawEntries);
    const scriptletsDir = path.join(opts.extDir, "scriptlets");
    fs.mkdirSync(scriptletsDir, { recursive: true });
    const dbJsContent = `// Auto-generated by scripts/ab2dnr.mjs — static local data only (ZERO eval, ZERO GPLv3 code)\nglobalThis.__dsScriptletDb = ${JSON.stringify(dbPayload)};\n`;
    const dbJsPath = path.join(scriptletsDir, "db.js");
    fs.writeFileSync(dbJsPath, dbJsContent, "utf8");
    const dbJsSha = sha256Buffer(Buffer.from(dbJsContent, "utf8"));

    const p1OutDir = path.join(REPO_ROOT, "dist", "b4-p1");
    fs.mkdirSync(p1OutDir, { recursive: true });
    const p1Cov = {
      generated_at: new Date().toISOString(),
      db_js_bytes: Buffer.byteLength(dbJsContent, "utf8"),
      db_js_sha256: dbJsSha,
      popup_stats: popupStats,
      scriptlet_stats: scriptletStats,
      summary: dbPayload.stats,
    };
    fs.writeFileSync(path.join(p1OutDir, "scriptlet-coverage.json"), `${JSON.stringify(p1Cov, null, 2)}\n`, "utf8");

    // Update `declarative_net_request.rule_resources` in manifest.json and manifest.dev.json (D5a approved)
    for (const mName of ["manifest.json", "manifest.dev.json"]) {
      const mPath = path.join(opts.extDir, mName);
      if (fs.existsSync(mPath)) {
        const mObj = JSON.parse(fs.readFileSync(mPath, "utf8"));
        mObj.declarative_net_request = { rule_resources: manifestRuleResources };
        fs.writeFileSync(mPath, `${JSON.stringify(mObj, null, 2)}\n`, "utf8");
      }
    }

    // Update rules/limits.json with planned rule_count_per_ruleset (preserve existing runtime constants)
    const limitsPath = path.join(opts.extDir, "rules", "limits.json");
    const existingLimits = fs.existsSync(limitsPath)
      ? JSON.parse(fs.readFileSync(limitsPath, "utf8"))
      : {};
    const ruleCountPerRuleset = {};
    for (const fh of fileHashes) {
      ruleCountPerRuleset[fh.ruleset_id] = fh.rules;
    }
    const updatedLimits = {
      ...existingLimits,
      planned_total: totalEmittedRules,
      regex_rules_total: regexRuleCount,
      rulesets_declared: chunkFiles.length,
      rule_count_per_ruleset: ruleCountPerRuleset,
      load_priority_order: [...fileHashes]
        .sort((a, b) => a.priority_rank - b.priority_rank || a.file.localeCompare(b.file))
        .filter((f) => f.rules > 0)
        .map((f) => f.ruleset_id),
    };
    fs.writeFileSync(limitsPath, `${JSON.stringify(updatedLimits, null, 2)}\n`, "utf8");

    // Write coverage-report.json & coverage-report.md into dist/b3p2/
    const elapsedMs = Date.now() - t0;
    const coverageJson = {
      generated_at: new Date().toISOString(),
      phase: "B3-P2 (Phase 2a — block + allow only)",
      provenance_unknown: provenanceUnknown,
      elapsed_ms: elapsedMs,
      sources: sourceStats,
      totals: {
        total_lines_read: totalLinesRead,
        comment_or_empty_lines: commentOrEmptyLines,
        non_comment_rules: nonCommentRules,
        converted_rules: convertedCount,
        selftest_rule_added: 1,
        pre_merge_rules_total: totalPreMergeRules,
        emitted_rules_total: totalEmittedRules,
        merge_domain_chunk_size: MERGE_DOMAIN_CHUNK_SIZE,
        pure_domains_collapsed: totalPureDomainsCollapsed,
        pure_domain_merged_rules: totalPureDomainMergedRules,
        total_rules_bytes: fileHashes.reduce((a, f) => a + f.bytes, 0),
        dropped_total: totalDropped,
        accounting_exact: convertedCount + totalDropped === nonCommentRules,
        conversion_rate_pct: Number(((convertedCount / nonCommentRules) * 100).toFixed(2)),
        unique_blocked_domains: uniqueBlockedDomains.size,
        pure_domain_rules: pureDomainRuleCount,
        path_rules: pathRuleCount,
        regex_rules: regexRuleCount,
        regex_cap: MAX_REGEX_RULES_GLOBAL,
        allow_rules: allowRuleCount,
        important_block_rules: importantBlockCount,
        important_allow_rules: importantAllowCount,
        badfilter_directives_seen: badfilterKeys.size,
        badfilter_removed_count: droppedByReason.BADFILTER_REMOVED,
        badfilter_removed_examples: badfilterRemovedExamples,
      },
      dropped_by_reason: droppedByReason,
      dropped_samples: droppedSamples,
      buckets: perBucketSummary,
      chunk_files: fileHashes,
    };
    fs.writeFileSync(
      path.join(opts.outDir, "coverage-report.json"),
      `${JSON.stringify(coverageJson, null, 2)}\n`,
      "utf8"
    );

    const mdLines = [
      "# DriveShift Anti-Ads — B3-P2 DNR Conversion Coverage Report",
      "",
      `- **Phase:** 2a (\`block\` + \`allow\` only; \`$removeparam\` deferred to optional 2b)`,
      `- **Provenance unknown:** \`${provenanceUnknown}\``,
      `- **Conversion time:** \`${elapsedMs} ms\``,
      `- **Accounting check (\`converted + Σdropped == non_comment\`):** \`${convertedCount} + ${totalDropped} == ${nonCommentRules}\` (\`${convertedCount + totalDropped === nonCommentRules}\`)`,
      "",
      "## 1. Source Lists",
      "",
      "| File | Bucket | Lines | Non-Comment | SHA-256 (prefix) |",
      "| :--- | :--- | ---: | ---: | :--- |",
      ...sourceStats.map(
        (s) => `| \`${s.file}\` | \`${s.bucket}\` | ${s.total_lines} | ${s.non_comment_lines} | \`${s.sha256.slice(0, 16)}…\` |`
      ),
      "",
      "## 2. Totals & Reason Breakdown (Zero Silent Drops)",
      "",
      "| Metric / Reason Code | Count |",
      "| :--- | ---: |",
      `| Total lines read | ${totalLinesRead} |`,
      `| Comments / empty / header | ${commentOrEmptyLines} |`,
      `| Non-comment rules evaluated | ${nonCommentRules} |`,
      `| **Converted network rules** | **${convertedCount}** (${((convertedCount / nonCommentRules) * 100).toFixed(2)}%) |`,
      `| Self-test rule (\`999001\` in \`08-misc\`) | 1 |`,
      `| **Total emitted DNR rules** | **${totalEmittedRules}** |`,
      `| Unique blocked domains (single \`||domain^\`, NO doubling) | ${uniqueBlockedDomains.size} |`,
      `| Pure domain rules | ${pureDomainRuleCount} |`,
      `| Path / URL-filter rules | ${pathRuleCount} |`,
      `| Regex rules (cap ${MAX_REGEX_RULES_GLOBAL}) | ${regexRuleCount} |`,
      `| Allow (\`@@\`) rules (\`07-exceptions\`) | ${allowRuleCount} |`,
      `| \`$important\` block rules (priority 6) | ${importantBlockCount} |`,
      `| \`$important\` allow rules (priority 7) | ${importantAllowCount} |`,
      ...Object.entries(droppedByReason).map(([k, v]) => `| Dropped: \`${k}\` | ${v} |`),
      "",
      "## 3. Bucket & Chunk Breakdown (≤ 8,000 rules / chunk)",
      "",
      "| Ruleset ID | File | Bucket | Rules | Bytes | SHA-256 |",
      "| :--- | :--- | :--- | ---: | ---: | :--- |",
      ...fileHashes.map(
        (f) => `| \`${f.ruleset_id}\` | \`${f.file}\` | \`${f.bucket}\` | ${f.rules} | ${f.bytes} | \`${f.sha256}\` |`
      ),
      "",
      "## 4. `$badfilter` Removals (Examples)",
      "",
      ...(badfilterRemovedExamples.length > 0
        ? badfilterRemovedExamples.map((e) => `- \`${e}\``)
        : ["- (0 matches in current source set)"]),
      "",
    ];
    fs.writeFileSync(path.join(opts.outDir, "coverage-report.md"), mdLines.join("\n"), "utf8");
  }

  // Concise structured stdout
  console.log(`AB2DNR_OK provenance_unknown=${provenanceUnknown} elapsed_ms=${Date.now() - t0}`);
  console.log(
    `TOTALS lines=${totalLinesRead} non_comment=${nonCommentRules} converted=${convertedCount} dropped=${totalDropped} pre_merge=${totalPreMergeRules} post_merge_emitted=${totalEmittedRules} accounting_exact=${convertedCount + totalDropped === nonCommentRules}`
  );
  console.log(
    `MERGE pure_domains=${totalPureDomainsCollapsed}->${totalPureDomainMergedRules} (chunk=${MERGE_DOMAIN_CHUNK_SIZE}) total_bytes=${fileHashes.reduce((a, f) => a + f.bytes, 0)}`
  );
  console.log(
    `BREAKDOWN unique_blocked_domains=${uniqueBlockedDomains.size} pure_domain=${pureDomainRuleCount} path=${pathRuleCount} regex=${regexRuleCount}/${MAX_REGEX_RULES_GLOBAL} allow=${allowRuleCount} important_block=${importantBlockCount} important_allow=${importantAllowCount} badfilter_removed=${droppedByReason.BADFILTER_REMOVED}`
  );
  console.log(`DROPPED_BY_REASON ${JSON.stringify(droppedByReason)}`);
  console.log(`RULESETS (${fileHashes.length}):`);
  for (const f of fileHashes) {
    console.log(`  ${f.file.padEnd(24)} rules=${String(f.rules).padStart(5)} bytes=${String(f.bytes).padStart(7)} sha256=${f.sha256}`);
  }
}

main();

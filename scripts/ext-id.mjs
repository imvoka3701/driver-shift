#!/usr/bin/env node
/**
 * DriveShift Anti-Ads — Chromium Extension RSA-2048 Key & Deterministic ID Tool (B3-P1).
 *
 * Modes:
 *   node scripts/ext-id.mjs --generate [--dir extensions/antiads-chromium] [--dry-run]
 *     Generates RSA-2048 keypair if keys/private-key.pem does not exist (idempotent),
 *     derives single-line SPKI DER base64 public key for manifest.json `"key"`,
 *     computes Chrome Extension ID (first 16 bytes of SHA-256(SPKI DER), nibbles mapped 0..15 -> 'a'..'p'),
 *     and writes extension-id.txt.
 *
 *   node scripts/ext-id.mjs --from-manifest <manifest.json>
 *     Reads `"key"` from manifest.json, validates SPKI DER, and prints the 32-char Extension ID.
 */

import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";

export function computeExtensionIdFromSpkiDer(spkiDerBuffer) {
  // Validate that the DER bytes actually parse as a valid SPKI public key.
  crypto.createPublicKey({ key: spkiDerBuffer, format: "der", type: "spki" });
  const digest = crypto.createHash("sha256").update(spkiDerBuffer).digest();
  let id = "";
  for (let i = 0; i < 16; i += 1) {
    const byte = digest[i];
    id += String.fromCharCode(97 + ((byte >> 4) & 0x0f));
    id += String.fromCharCode(97 + (byte & 0x0f));
  }
  return id;
}

export function computeExtensionIdFromBase64Key(keyBase64) {
  if (typeof keyBase64 !== "string" || keyBase64.length === 0) {
    throw new Error("manifest key must be a non-empty string");
  }
  if (/[\r\n\s]/.test(keyBase64) || keyBase64.includes("BEGIN PUBLIC KEY")) {
    throw new Error("manifest key must be single-line SPKI DER base64 (not PEM, no whitespace)");
  }
  if (!/^[A-Za-z0-9+/]+=*$/.test(keyBase64)) {
    throw new Error("manifest key contains invalid base64 characters");
  }
  const der = Buffer.from(keyBase64, "base64");
  if (der.length === 0 || der.toString("base64") !== keyBase64) {
    throw new Error("manifest key base64 round-trip mismatch");
  }
  return computeExtensionIdFromSpkiDer(der);
}

function parseArgs(argv) {
  const opts = {
    generate: false,
    dryRun: false,
    dir: path.resolve("extensions/antiads-chromium"),
    fromManifest: null,
    json: false,
  };
  for (let i = 0; i < argv.length; i += 1) {
    const a = argv[i];
    if (a === "--generate") opts.generate = true;
    else if (a === "--dry-run") opts.dryRun = true;
    else if (a === "--json") opts.json = true;
    else if (a === "--dir" && argv[i + 1]) {
      opts.dir = path.resolve(argv[++i]);
    } else if (a === "--from-manifest" && argv[i + 1]) {
      opts.fromManifest = path.resolve(argv[++i]);
    } else {
      throw new Error(`Unknown option: ${a}`);
    }
  }
  return opts;
}

function main() {
  const opts = parseArgs(process.argv.slice(2));

  if (opts.fromManifest) {
    const raw = fs.readFileSync(opts.fromManifest, "utf8");
    const manifest = JSON.parse(raw);
    const id = computeExtensionIdFromBase64Key(manifest.key);
    if (opts.json) {
      console.log(JSON.stringify({ manifest: opts.fromManifest, extensionId: id }, null, 2));
    } else {
      console.log(id);
    }
    return;
  }

  const keysDir = path.join(opts.dir, "keys");
  const privKeyPath = path.join(keysDir, "private-key.pem");
  const idPath = path.join(opts.dir, "extension-id.txt");

  if (!opts.generate) {
    // Default: compute from manifest.json in opts.dir
    const manifestPath = path.join(opts.dir, "manifest.json");
    const raw = fs.readFileSync(manifestPath, "utf8");
    const manifest = JSON.parse(raw);
    const id = computeExtensionIdFromBase64Key(manifest.key);
    console.log(id);
    return;
  }

  let privateKeyPem;
  let keyStatus = "already applied";

  if (fs.existsSync(privKeyPath)) {
    privateKeyPem = fs.readFileSync(privKeyPath, "utf8");
  } else {
    keyStatus = "generated";
    const { privateKey } = crypto.generateKeyPairSync("rsa", {
      modulusLength: 2048,
      privateKeyEncoding: { type: "pkcs8", format: "pem" },
      publicKeyEncoding: { type: "spki", format: "pem" },
    });
    privateKeyPem = privateKey;
    if (!opts.dryRun) {
      fs.mkdirSync(keysDir, { recursive: true });
      fs.writeFileSync(privKeyPath, privateKeyPem, { encoding: "utf8", mode: 0o600 });
    }
  }

  const pubKeyObj = crypto.createPublicKey(privateKeyPem);
  const spkiDer = pubKeyObj.export({ type: "spki", format: "der" });
  const spkiBase64 = spkiDer.toString("base64");
  const extensionId = computeExtensionIdFromSpkiDer(spkiDer);

  let idStatus = "updated";
  if (fs.existsSync(idPath) && fs.readFileSync(idPath, "utf8").trim() === extensionId) {
    idStatus = "already applied";
  } else if (!opts.dryRun) {
    fs.mkdirSync(opts.dir, { recursive: true });
    fs.writeFileSync(idPath, `${extensionId}\n`, "utf8");
  }

  const payload = {
    dryRun: opts.dryRun,
    privateKeyPath: privKeyPath,
    privateKeyStatus: keyStatus,
    extensionIdPath: idPath,
    extensionIdStatus: idStatus,
    extensionId,
    spkiBase64,
  };

  if (opts.json) {
    console.log(JSON.stringify(payload, null, 2));
  } else {
    console.log(`EXTENSION_ID=${extensionId}`);
    console.log(`PRIVATE_KEY_STATUS=${keyStatus} (${privKeyPath} — GITIGNORED, DO NOT COMMIT)`);
    console.log(`EXTENSION_ID_STATUS=${idStatus} (${idPath})`);
    console.log(`MANIFEST_KEY_BASE64=${spkiBase64}`);
  }
}

const isMain =
  process.argv[1] &&
  path.resolve(process.argv[1]) === path.resolve(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, "$1"));

if (isMain) {
  try {
    main();
  } catch (err) {
    console.error(`ext-id.mjs error: ${err.message}`);
    process.exit(1);
  }
}

# DriveShift Anti-Ads Chromium MV3 Manifest Notes (B3-P1)

## 1. `minimum_chrome_version: "111"`
- `declarativeNetRequest` baseline landed in Chrome 84 (`getAvailableStaticRuleCount` in Chrome 89, `getEnabledRulesets` in Chrome 84, `scripting` in Chrome 88).
- `world: "MAIN"` for `content_scripts` (required in Batch B4 for YouTube player hook, C6) requires **Chrome >= 111**.
- Verified installed browsers on dev host: Google Chrome `156.0.8078.79`, Microsoft Edge `159.0.4402.55` — both far above `111`.

## 2. Permission Choice (C11 & C1)
- Uses `"declarativeNetRequest"` (NOT `"declarativeNetRequestWithHostAccess"`): allows blocking requests declaratively even before explicit host grants, while `"host_permissions": ["<all_urls>"]` prepares for cosmetic CSS/content scripts in P3/B4.
- Uses `"alarms"` (plural — Chromium MV3's exact API permission name; singular `"alarm"` is rejected by Chrome).
- **Production (`manifest.json`) omits `"declarativeNetRequestFeedback"`** because Chrome Web Store restricts `getMatchedRules` / `onRuleMatchedDebug` to unpacked developer extensions (C1).
- **Dev (`manifest.dev.json`)** adds `"declarativeNetRequestFeedback"` solely for unpacked self-test and diagnostic counter verification (`scripts/build-extensions.ps1 -Dev`).

## 3. Pinned Extension ID (C3)
- Generated deterministically via `node scripts/ext-id.mjs --generate` using an RSA-2048 keypair.
- Private key is stored at `extensions/antiads-chromium/keys/private-key.pem` and excluded via `.gitignore` (NEVER committed).
- Single-line SPKI DER base64 public key is embedded in `manifest.json` `"key"`.
- Computed Extension ID (`extension-id.txt`): `lnnfahpphmneplcmmkjemehbikbpdjgk`.
- Re-verify anytime via `node scripts/ext-id.mjs --from-manifest extensions/antiads-chromium/manifest.json`.

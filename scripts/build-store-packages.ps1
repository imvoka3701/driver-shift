<#
.SYNOPSIS
  Builds Store-compliant Chrome Web Store & Microsoft Edge Add-ons submission ZIPs
  from `extensions/antiads-chromium` (strips `"key"` from manifest.json as required by CWS/Edge Store,
  preserves all DNR rulesets, scriptlets, cosmetic rules, YouTube hook, and Native Messaging).
#>
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
$extSrc = Join-Path $repoRoot 'extensions\antiads-chromium'
$outDir = Join-Path $repoRoot 'dist\store'
if (!(Test-Path $extSrc)) { throw "Missing $extSrc" }
New-Item -ItemType Directory -Path $outDir -Force | Out-Null

$manifestRaw = Get-Content (Join-Path $extSrc 'manifest.json') -Raw
$manifestObj = $manifestRaw | ConvertFrom-Json
$ver = $manifestObj.version
if (!$ver) { $ver = '0.1.0' }

# Chrome Web Store & Edge Add-ons Store REJECT manifests containing the unpacked dev "key" property!
$storeManifestObj = $manifestRaw | ConvertFrom-Json
if ($storeManifestObj.PSObject.Properties['key']) {
  $storeManifestObj.PSObject.Properties.Remove('key')
}
$storeManifestJson = ($storeManifestObj | ConvertTo-Json -Depth 12) + "`n"

$stageDir = Join-Path $env:TEMP ("ds-store-stage-" + [Guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Path $stageDir -Force | Out-Null

try {
  # Copy production extension assets (excluding dev-only manifest.dev.json)
  Get-ChildItem -Path $extSrc -Force | Where-Object { $_.Name -ne 'manifest.dev.json' } | ForEach-Object {
    Copy-Item -Path $_.FullName -Destination (Join-Path $stageDir $_.Name) -Recurse -Force
  }
  [System.IO.File]::WriteAllText(
    (Join-Path $stageDir 'manifest.json'),
    $storeManifestJson,
    (New-Object System.Text.UTF8Encoding($false))
  )

  # Verify stripped manifest has NO "key" and valid JSON
  $checkObj = Get-Content (Join-Path $stageDir 'manifest.json') -Raw | ConvertFrom-Json
  if ($checkObj.PSObject.Properties['key']) {
    throw "Store manifest still contains forbidden 'key' property!"
  }
  if ($checkObj.manifest_version -ne 3) {
    throw "Expected manifest_version 3"
  }

  $cwsZip = Join-Path $outDir "driveshift-antiads-chrome-web-store-$ver.zip"
  $edgeZip = Join-Path $outDir "driveshift-antiads-edge-addons-$ver.zip"
  if (Test-Path $cwsZip) { Remove-Item $cwsZip -Force }
  if (Test-Path $edgeZip) { Remove-Item $edgeZip -Force }

  Compress-Archive -Path (Join-Path $stageDir '*') -DestinationPath $cwsZip -CompressionLevel Optimal
  Copy-Item -Path $cwsZip -Destination $edgeZip -Force

  $cwsHash = (Get-FileHash $cwsZip -Algorithm SHA256).Hash
  $edgeHash = (Get-FileHash $edgeZip -Algorithm SHA256).Hash
  Write-Host ("CWS_ZIP=" + $cwsZip + " SIZE=" + (Get-Item $cwsZip).Length + " SHA256=" + $cwsHash)
  Write-Host ("EDGE_ZIP=" + $edgeZip + " SIZE=" + (Get-Item $edgeZip).Length + " SHA256=" + $edgeHash)
  Write-Host "STORE_MANIFEST_KEY_STRIPPED=true"
  Write-Host "STORE_PACKAGE_EXIT=0"
} finally {
  if (Test-Path $stageDir) { Remove-Item $stageDir -Recurse -Force -ErrorAction SilentlyContinue }
}

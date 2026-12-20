<#
.SYNOPSIS
  DriveShift Anti-Ads Chromium MV3 Extension Packager (B3-P1, Section 3.6).
  Creates dist/antiads-chromium-0.1.0.zip with manifest.json strictly at the ROOT of the archive.
  Excludes private keys (keys/private-key.pem), manifest.dev.json (unless -Dev), and docs.
#>
param(
    [switch]$Dev,
    [switch]$DryRun
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
$extDir   = Join-Path $repoRoot 'extensions\antiads-chromium'
$distDir  = Join-Path $repoRoot 'dist'

$manifestSrcName = if ($Dev) { 'manifest.dev.json' } else { 'manifest.json' }
$manifestSrcPath = Join-Path $extDir $manifestSrcName
if (-not (Test-Path $manifestSrcPath)) {
    throw "Missing manifest source: $manifestSrcPath"
}

$manifestObj = Get-Content $manifestSrcPath -Raw | ConvertFrom-Json
$version = $manifestObj.version
if (-not $version) { throw "Manifest missing version field" }

$zipName = if ($Dev) { "antiads-chromium-$version-dev.zip" } else { "antiads-chromium-$version.zip" }
$zipPath = Join-Path $distDir $zipName

# Validate manifest before packaging
$valArgs = @((Join-Path $repoRoot 'scripts\validate-manifest.mjs'), '--dir', $extDir, '--manifest', $manifestSrcName)
if ($Dev) { $valArgs += '--allow-dev' }
& node @valArgs
if ($LASTEXITCODE -ne 0) {
    throw "validate-manifest.mjs failed with exit code $LASTEXITCODE"
}

# Build exact deterministic list of (archiveEntryName -> sourceFullPath)
$entries = New-Object System.Collections.Generic.List[object]
$entries.Add([PSCustomObject]@{ Entry = 'manifest.json'; Source = $manifestSrcPath })

foreach ($rel in @('background.js', 'popup.html', 'popup.js', 'extension-id.txt')) {
    $full = Join-Path $extDir $rel
    if (-not (Test-Path $full)) { throw "Missing required extension file: $full" }
    $entries.Add([PSCustomObject]@{ Entry = $rel; Source = $full })
}

$rulesDir = Join-Path $extDir 'rules'
Get-ChildItem -Path $rulesDir -Filter '*.json' | Sort-Object Name | ForEach-Object {
    $entries.Add([PSCustomObject]@{ Entry = "rules/$($_.Name)"; Source = $_.FullName })
}

$cosmeticDir = Join-Path $extDir 'cosmetic'
if (Test-Path $cosmeticDir) {
    Get-ChildItem -Path $cosmeticDir -File | Sort-Object Name | ForEach-Object {
        $entries.Add([PSCustomObject]@{ Entry = "cosmetic/$($_.Name)"; Source = $_.FullName })
    }
}

$scriptletsDir = Join-Path $extDir 'scriptlets'
if (Test-Path $scriptletsDir) {
    Get-ChildItem -Path $scriptletsDir -File | Sort-Object Name | ForEach-Object {
        $entries.Add([PSCustomObject]@{ Entry = "scriptlets/$($_.Name)"; Source = $_.FullName })
    }
}

$srcDir = Join-Path $extDir 'src'
if (Test-Path $srcDir) {
    $srcRootNorm = (Resolve-Path $srcDir).Path.TrimEnd('\', '/')
    Get-ChildItem -Path $srcDir -Recurse -File | ForEach-Object {
        $relPath = $_.FullName.Substring($srcRootNorm.Length).TrimStart('\', '/').Replace('\', '/')
        $entries.Add([PSCustomObject]@{ Entry = "src/$relPath"; Source = $_.FullName })
    }
}

$noticesPath = Join-Path $repoRoot 'THIRD_PARTY_NOTICES.md'
if (Test-Path $noticesPath) {
    $entries.Add([PSCustomObject]@{ Entry = 'THIRD_PARTY_NOTICES.md'; Source = $noticesPath })
}

# B5-P2 (2.11): Sort ALL archive entries deterministically (ordinal ASCII) for 100% idempotent SHA-256!
$sortedEntries = [System.Collections.Generic.List[object]]::new()
$entries | Sort-Object -Property @{ Expression = { $_.Entry } } -CaseSensitive | ForEach-Object {
    $sortedEntries.Add($_)
}
$entries = $sortedEntries

# Safety check: NEVER include private keys or nested root folder!
foreach ($e in $entries) {
    if ($e.Entry -match '\.pem$' -or $e.Entry -match '^keys/' -or $e.Entry -match '^antiads-chromium/') {
        throw "Forbidden archive entry detected: $($e.Entry)"
    }
}

if ($DryRun) {
    Write-Output "DRY_RUN zip=$zipPath entries=$($entries.Count)"
    foreach ($e in $entries) {
        Write-Output "  [ENTRY] $($e.Entry)"
    }
    exit 0
}

New-Item -ItemType Directory -Force -Path $distDir | Out-Null
$existedBefore = Test-Path $zipPath

Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem

$tmpZip = "$zipPath.tmp_$([Guid]::NewGuid().ToString('N').Substring(0,8))"
$fixedTime = New-Object System.DateTimeOffset(2026, 12, 17, 0, 0, 0, [TimeSpan]::Zero)

$fs = [System.IO.File]::Open($tmpZip, [System.IO.FileMode]::Create)
try {
    $archive = New-Object System.IO.Compression.ZipArchive($fs, [System.IO.Compression.ZipArchiveMode]::Create, $false)
    try {
        foreach ($item in $entries) {
            $zipEntry = $archive.CreateEntry($item.Entry, [System.IO.Compression.CompressionLevel]::Optimal)
            $zipEntry.LastWriteTime = $fixedTime
            $entryStream = $zipEntry.Open()
            try {
                $bytes = [System.IO.File]::ReadAllBytes($item.Source)
                $entryStream.Write($bytes, 0, $bytes.Length)
            } finally {
                $entryStream.Dispose()
            }
        }
    } finally {
        $archive.Dispose()
    }
} finally {
    $fs.Dispose()
}

if (Test-Path $zipPath) {
    Remove-Item -Force $zipPath
}
Move-Item -Force $tmpZip $zipPath

# Verify zip structure directly by re-opening archive
$verifyEntries = New-Object System.Collections.Generic.List[string]
$verifyArc = [System.IO.Compression.ZipFile]::OpenRead($zipPath)
try {
    foreach ($ze in $verifyArc.Entries) {
        $verifyEntries.Add("$($ze.FullName) ($($ze.Length) B)")
    }
} finally {
    $verifyArc.Dispose()
}

if (-not ($verifyEntries | Where-Object { $_ -like 'manifest.json (*' })) {
    throw "Archive verification failed: manifest.json is NOT at ROOT of $zipPath!"
}

$hash = (Get-FileHash -Path $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
$size = (Get-Item $zipPath).Length
$status = if ($existedBefore) { 'rebuilt' } else { 'built' }

Write-Output "BUILD_STATUS=$status"
Write-Output "ZIP_PATH=$zipPath"
Write-Output "ZIP_BYTES=$size"
Write-Output "ZIP_SHA256=$hash"
Write-Output "ZIP_ENTRIES ($($verifyEntries.Count)):"
foreach ($ve in $verifyEntries) {
    Write-Output "  $ve"
}

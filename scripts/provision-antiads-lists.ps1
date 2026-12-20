<#
.SYNOPSIS
  DriveShift Anti-Ads P0.7-CONT — Provision canonical filter lists into %LOCALAPPDATA%\DriveShift\antiads\lists\.
  Eliminates all dependency on %TEMP%\driveshift-b1-bench (Lỗ 1) and generates D7.2/D8.1 Layer B
  domain blocklist via drive-core::antiads::list_gen (no host promotion).
#>
param(
    [string]$SourceMergedList = '',
    [string]$TargetDir = (Join-Path $env:LOCALAPPDATA 'DriveShift\antiads\lists')
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$env:PATH = "D:\DevTools\rust\bin;$env:PATH"

New-Item -ItemType Directory -Force -Path $TargetDir | Out-Null
$targetMerged = Join-Path $TargetDir 'merged_real_lists.txt'
$targetDns = Join-Path $TargetDir 'antiads-domain-blocklist.txt'

if (-not $SourceMergedList) {
    $candidates = @(
        $targetMerged,
        (Join-Path $env:TEMP 'driveshift-b1-bench\merged_real_lists.txt'),
        (Join-Path $env:TEMP 'driveshift-b1-bench_renamed\merged_real_lists.txt')
    )
    foreach ($c in $candidates) {
        if (Test-Path $c) {
            $SourceMergedList = $c
            break
        }
    }
}

if (-not $SourceMergedList -or -not (Test-Path $SourceMergedList)) {
    throw "Source merged_real_lists.txt not found. Pass -SourceMergedList <path>."
}

if ([System.IO.Path]::GetFullPath($SourceMergedList) -ne [System.IO.Path]::GetFullPath($targetMerged)) {
    Copy-Item -Path $SourceMergedList -Destination $targetMerged -Force
    Write-Host "Copied $SourceMergedList -> $targetMerged"
} else {
    Write-Host "Canonical merged list already present: $targetMerged"
}

$env:ANTIADS_BENCH_LIST = $targetMerged
$env:ANTIADS_BENCH_OUT_DIR = $TargetDir
Write-Host "Generating D7.2/D8.1 Layer B blocklist into $TargetDir ..."
& cargo test -p drive-core --test antiads_p04_listgen antiads_p04_real_list_pipeline_bench -- --ignored --nocapture
if ($LASTEXITCODE -ne 0) {
    throw "Layer B list generation failed with exit code $LASTEXITCODE"
}

if (-not (Test-Path $targetDns)) {
    throw "Expected generated blocklist missing: $targetDns"
}

$mergedLines = (Get-Content -Path $targetMerged | Measure-Object -Line).Lines
$dnsLines = (Get-Content -Path $targetDns | Measure-Object -Line).Lines
$mergedHash = (Get-FileHash -Algorithm SHA256 -Path $targetMerged).Hash
$dnsHash = (Get-FileHash -Algorithm SHA256 -Path $targetDns).Hash

Write-Host "PROVISION_OK"
Write-Host "  CANONICAL_DIR=$TargetDir"
Write-Host "  LAYER_A=$targetMerged (lines=$mergedLines, sha256=$mergedHash)"
Write-Host "  LAYER_B=$targetDns (lines=$dnsLines, sha256=$dnsHash)"

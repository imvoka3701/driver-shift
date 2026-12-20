<#
.SYNOPSIS
  DriveShift Anti-Ads P0.4.3 — Elevated End-to-End Verification on Real Internet Adapter (Wi-Fi).
  Run manually in an elevated PowerShell ("Run as Administrator").
  Temporarily:
    1. Disables Chromium/Edge Secure DNS (DoH) via policy DnsOverHttpsMode="off" so browser DNS cannot bypass Layer B.
    2. Stops CloudflareWARP (if running) so Wi-Fi is not pinned to 127.0.2.2/127.0.2.3.
    3. Starts driveshift-cli Layer B loopback DNS on 127.0.0.1:53 / [::1]:53 and binds Wi-Fi DNS to 127.0.0.1 & ::1.
    4. Runs OS-level Resolve-DnsName (without -Server) + prints matching timestamped server query logs.
    5. Restores DoH policies, Wi-Fi DNS, and CloudflareWARP inside finally{}.
#>
param(
    [string]$Adapter = 'Wi-Fi',
    [string]$CliExe = 'D:\DriverShift\target\debug\driveshift-cli.exe',
    [string]$Upstream = '1.1.1.1,8.8.8.8',
    [switch]$PauseForBrowserCheck
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    Write-Error 'BLOCKED: Must run in an elevated PowerShell ("Run as Administrator") to manage CloudflareWARP, Wi-Fi DNS, and HKLM DoH policy.'
    exit 1
}

if (-not (Test-Path $CliExe)) {
    Write-Error "Missing CLI binary: $CliExe. Build first with: cargo build -p drive-cli"
    exit 1
}

$policyKeys = @(
    'HKLM:\SOFTWARE\Policies\Microsoft\Edge',
    'HKLM:\SOFTWARE\Policies\Google\Chrome'
)

function Get-PolicySnapshot($keyPath) {
    $existedKey = Test-Path $keyPath
    $existedVal = $false
    $oldVal = $null
    if ($existedKey) {
        $props = Get-ItemProperty -Path $keyPath -ErrorAction SilentlyContinue
        if ($null -ne $props -and ($props.PSObject.Properties.Name -contains 'DnsOverHttpsMode')) {
            $existedVal = $true
            $oldVal = $props.DnsOverHttpsMode
        }
    }
    return [PSCustomObject]@{
        Path       = $keyPath
        ExistedKey = $existedKey
        ExistedVal = $existedVal
        OldVal     = $oldVal
    }
}

$policySnapshots = @()
foreach ($k in $policyKeys) {
    $policySnapshots += Get-PolicySnapshot $k
}

$origV4 = (Get-DnsClientServerAddress -InterfaceAlias $Adapter -AddressFamily IPv4).ServerAddresses
$origV6 = (Get-DnsClientServerAddress -InterfaceAlias $Adapter -AddressFamily IPv6).ServerAddresses
$warpSvc = Get-Service -Name 'CloudflareWARP' -ErrorAction SilentlyContinue
$warpBefore = if ($warpSvc) { $warpSvc.Status.ToString() } else { 'NotInstalled' }

Write-Host "=== BEFORE ==="
Write-Host "Adapter=$Adapter | WARP=$warpBefore"
Write-Host "Wi-Fi IPv4: $($origV4 -join ', ')"
Write-Host "Wi-Fi IPv6: $($origV6 -join ', ')"
foreach ($snap in $policySnapshots) {
    Write-Host "Policy $($snap.Path)\DnsOverHttpsMode: existed=$($snap.ExistedVal) val=$($snap.OldVal)"
}

$logOut = Join-Path $env:TEMP 'p043_dns.log'
$logErr = Join-Path $env:TEMP 'p043_dns.err'
$srv = $null

try {
    Write-Host "`n=== STEP 1: Disable Browser Secure DNS (DoH) via Policy DnsOverHttpsMode=off ==="
    foreach ($k in $policyKeys) {
        if (-not (Test-Path $k)) {
            New-Item -Path $k -Force | Out-Null
        }
        Set-ItemProperty -Path $k -Name 'DnsOverHttpsMode' -Value 'off' -Type String
        $readBack = (Get-ItemProperty -Path $k -Name 'DnsOverHttpsMode').DnsOverHttpsMode
        Write-Host "  SET $k\DnsOverHttpsMode = $readBack"
    }
    Write-Host "  NOTE: Restart any open Edge/Chrome window (or check edge://settings/privacy -> Use secure DNS OFF) before browser tests."

    if ($warpBefore -eq 'Running') {
        Write-Host "`n=== STEP 2: Stop CloudflareWARP temporarily ==="
        Stop-Service -Name 'CloudflareWARP' -Force -ErrorAction Stop
        Start-Sleep -Seconds 2
        Write-Host "  WARP status now: $((Get-Service -Name 'CloudflareWARP').Status)"
    }

    Write-Host "`n=== STEP 3: Start Layer B Loopback DNS Server (127.0.0.1:53 / [::1]:53) ==="
    Remove-Item -Force -ErrorAction SilentlyContinue $logOut, $logErr
    $srv = Start-Process -FilePath $CliExe `
        -ArgumentList 'antiads','dns','serve','--port','53','--upstream',$Upstream,'--log-queries' `
        -RedirectStandardOutput $logOut -RedirectStandardError $logErr -PassThru
    Start-Sleep -Seconds 2

    Write-Host "`n=== STEP 4: Point $Adapter IPv4 + IPv6 DNS to 127.0.0.1 / ::1 ==="
    & netsh interface ip set dns name="$Adapter" static 127.0.0.1 primary
    & netsh interface ipv6 set dnsservers name="$Adapter" static ::1 primary
    Clear-DnsClientCache

    Write-Host "`n=== STEP 5a: OS Resolve-DnsName doubleclick.net (NO -Server) ==="
    Resolve-DnsName doubleclick.net -Type A | Format-Table Name, Type, IPAddress -AutoSize

    Write-Host "`n=== STEP 5b: OS Resolve-DnsName googlevideo.com (NO -Server) ==="
    Resolve-DnsName googlevideo.com -Type A | Format-Table Name, Type, IPAddress -AutoSize

    Write-Host "`n=== STEP 5c: Matching Server Log Lines ==="
    Start-Sleep -Seconds 1
    if (Test-Path $logOut) {
        Get-Content $logOut | Select-String 'doubleclick\.net|googlevideo\.com'
    }

    if ($PauseForBrowserCheck) {
        Write-Host "`n[PAUSE] Open Edge/Chrome now (DoH policy = off) to capture 3-site ON screenshots, then press Enter to restore..."
        Read-Host | Out-Null
    }
} finally {
    Write-Host "`n=== FINALLY: Restoring DNS, Browser DoH Policy, and CloudflareWARP ==="
    if ($srv -and -not $srv.HasExited) {
        Stop-Process -Id $srv.Id -Force -ErrorAction SilentlyContinue
    }

    & netsh interface ip set dns name="$Adapter" source=dhcp | Out-Null
    & netsh interface ipv6 set dnsservers name="$Adapter" source=dhcp | Out-Null

    foreach ($snap in $policySnapshots) {
        if ($snap.ExistedVal) {
            Set-ItemProperty -Path $snap.Path -Name 'DnsOverHttpsMode' -Value $snap.OldVal -Type String
        } elseif (Test-Path $snap.Path) {
            Remove-ItemProperty -Path $snap.Path -Name 'DnsOverHttpsMode' -ErrorAction SilentlyContinue
        }
    }

    if ($warpBefore -eq 'Running') {
        Start-Service -Name 'CloudflareWARP' -ErrorAction SilentlyContinue
        Start-Sleep -Seconds 2
    }

    Clear-DnsClientCache

    Write-Host "`n=== AFTER RESTORE ==="
    if ($warpSvc) {
        Get-Service -Name 'CloudflareWARP' | Format-Table Name, Status -AutoSize
    }
    Get-DnsClientServerAddress -InterfaceAlias $Adapter | Format-Table InterfaceAlias, AddressFamily, ServerAddresses -AutoSize
    foreach ($k in $policyKeys) {
        $afterVal = if (Test-Path $k) { (Get-ItemProperty -Path $k -ErrorAction SilentlyContinue).DnsOverHttpsMode } else { $null }
        Write-Host "Policy $k\DnsOverHttpsMode restored to: $(if ($null -eq $afterVal) { '<removed>' } else { $afterVal })"
    }
}

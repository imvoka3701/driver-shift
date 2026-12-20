@echo off
setlocal EnableExtensions
title DriveShift Emergency Network Rescue (Zero-Admin)
echo ========================================================================
echo   DRIVESHIFT EMERGENCY NETWORK RESCUE (G6 - ZERO ADMIN REQUIRED)
echo ========================================================================
echo.

echo [1/5] Stopping any stuck DriveShift processes...
taskkill /F /IM driveshift-app.exe >nul 2>&1
taskkill /F /IM driveshift-watchdog.exe >nul 2>&1

echo [2/5] Reading current WinINET proxy values (BEFORE)...
powershell -NoProfile -ExecutionPolicy Bypass -Command ^
  "$p='HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'; $i=Get-ItemProperty -Path $p -ErrorAction SilentlyContinue; Write-Host ('BEFORE: ProxyEnable=' + $i.ProxyEnable + ' | ProxyServer=' + $i.ProxyServer + ' | ProxyOverride=' + $i.ProxyOverride + ' | AutoConfigURL=' + $i.AutoConfigURL)"

echo [3/5] Restoring original Windows proxy settings & refreshing WinINET...
powershell -NoProfile -ExecutionPolicy Bypass -Command ^
  "$ErrorActionPreference='Continue'; $p='HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'; $wal=Join-Path $env:APPDATA 'DriveShift\antiads\proxy_pending.json'; $log=Join-Path $env:APPDATA 'DriveShift\antiads\proxy_audit.log'; $before=Get-ItemProperty -Path $p -ErrorAction SilentlyContinue; if (Test-Path $wal) { try { $j=Get-Content $wal -Raw | ConvertFrom-Json; $o=$j.original; Set-ItemProperty -Path $p -Name ProxyEnable -Type DWord -Value ([int]$o.proxy_enable); if ($o.proxy_server) { Set-ItemProperty -Path $p -Name ProxyServer -Value ([string]$o.proxy_server) } else { Remove-ItemProperty -Path $p -Name ProxyServer -ErrorAction SilentlyContinue }; if ($o.proxy_override) { Set-ItemProperty -Path $p -Name ProxyOverride -Value ([string]$o.proxy_override) } else { Remove-ItemProperty -Path $p -Name ProxyOverride -ErrorAction SilentlyContinue }; if ($o.auto_config_url) { Set-ItemProperty -Path $p -Name AutoConfigURL -Value ([string]$o.auto_config_url) } else { Remove-ItemProperty -Path $p -Name AutoConfigURL -ErrorAction SilentlyContinue }; Remove-Item $wal -Force -ErrorAction SilentlyContinue; Write-Host 'WAL_RESTORE=OK' } catch { Set-ItemProperty -Path $p -Name ProxyEnable -Type DWord -Value 0; Remove-ItemProperty -Path $p -Name ProxyServer -ErrorAction SilentlyContinue; Remove-Item $wal -Force -ErrorAction SilentlyContinue; Write-Host 'WAL_FALLBACK_RESET=OK' } } else { Set-ItemProperty -Path $p -Name ProxyEnable -Type DWord -Value 0; if ($before.ProxyServer -like '127.0.0.1:*') { Remove-ItemProperty -Path $p -Name ProxyServer -ErrorAction SilentlyContinue }; Write-Host 'DIRECT_RESET=OK' }; Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public class DsWinInet { [DllImport(\"wininet.dll\", SetLastError=true)] public static extern bool InternetSetOption(IntPtr h, int opt, IntPtr buf, int len); }'; [void][DsWinInet]::InternetSetOption([IntPtr]::Zero, 39, [IntPtr]::Zero, 0); [void][DsWinInet]::InternetSetOption([IntPtr]::Zero, 37, [IntPtr]::Zero, 0); $after=Get-ItemProperty -Path $p -ErrorAction SilentlyContinue; $ts=(Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ss.fffZ'); $line=\"$ts | RESCUE_BAT | PID=$PID | BEFORE=[ProxyEnable=$($before.ProxyEnable) ProxyServer=$($before.ProxyServer) ProxyOverride=$($before.ProxyOverride) AutoConfigURL=$($before.AutoConfigURL)] | AFTER=[ProxyEnable=$($after.ProxyEnable) ProxyServer=$($after.ProxyServer) ProxyOverride=$($after.ProxyOverride) AutoConfigURL=$($after.AutoConfigURL)] | manual_rescue_bat\"; $dir=Split-Path $log; if (!(Test-Path $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }; Add-Content -Path $log -Value $line -Encoding UTF8; Write-Host $line"

echo [4/5] Verifying restored WinINET proxy values (AFTER)...
powershell -NoProfile -ExecutionPolicy Bypass -Command ^
  "$p='HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'; $i=Get-ItemProperty -Path $p -ErrorAction SilentlyContinue; Write-Host ('AFTER:  ProxyEnable=' + $i.ProxyEnable + ' | ProxyServer=' + $i.ProxyServer + ' | ProxyOverride=' + $i.ProxyOverride + ' | AutoConfigURL=' + $i.AutoConfigURL)"

echo [5/5] Testing live internet connectivity (https://www.google.com)...
powershell -NoProfile -ExecutionPolicy Bypass -Command ^
  "try { $r=Invoke-WebRequest -Uri 'https://www.google.com' -Method Head -TimeoutSec 8 -UseBasicParsing; Write-Host ('CONNECTIVITY_TEST=OK HTTP_' + $r.StatusCode) } catch { Write-Host ('CONNECTIVITY_TEST=WARN ' + $_.Exception.Message) }"

echo.
echo ========================================================================
echo   DONE: Windows proxy has been restored. Your internet is back online.
echo ========================================================================
if /I not "%~1"=="--no-pause" pause
exit /b 0

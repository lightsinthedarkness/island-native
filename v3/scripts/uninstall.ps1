<#
.SYNOPSIS
  Cleanly uninstall IslandNative v3 and restore Windows Taskbar & original Desktop wallpaper.
.PARAMETER PurgeData
  Also remove user settings, cached themes/wallpapers, and Telegram TDLib session (%LOCALAPPDATA%\IslandNative).
#>
param(
    [switch]$PurgeData
)

$ErrorActionPreference = "Continue"

$dataDir = Join-Path $env:LOCALAPPDATA "IslandNative"
$installDir = Join-Path $dataDir "v3"

Write-Host "=== IslandNative v3 Uninstaller ===" -ForegroundColor Cyan

# 1. Stop running processes gracefully (lets WM_DESTROY restore taskbar & tiled windows)
Write-Host "[1/5] Stopping IslandNative processes..."
$procs = Get-Process -Name "IslandNativeV3", "IslandNativeTg" -ErrorAction SilentlyContinue
foreach ($p in $procs) {
    try { if ($p.MainWindowHandle -ne [IntPtr]::Zero) { $null = $p.CloseMainWindow() } } catch {}
}
if ($procs) {
    Start-Sleep -Milliseconds 1200
    Get-Process -Name "IslandNativeV3", "IslandNativeTg" -ErrorAction SilentlyContinue |
        Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 400
}

# 2. Safety: explicitly restore Windows Taskbar & original desktop wallpaper backup if present
Write-Host "[2/5] Ensuring Windows Taskbar and original wallpaper are restored..."
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class WinRestore {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll")]
    public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern bool SystemParametersInfo(int action, int uParam, string vParam, int winIni);
}
"@ -ErrorAction SilentlyContinue

try {
    $tb = [WinRestore]::FindWindow("Shell_TrayWnd", $null)
    if ($tb -ne [IntPtr]::Zero) { [void][WinRestore]::ShowWindow($tb, 5) }
    $tb2 = [WinRestore]::FindWindow("Shell_SecondaryTrayWnd", $null)
    if ($tb2 -ne [IntPtr]::Zero) { [void][WinRestore]::ShowWindow($tb2, 5) }
} catch {}

$settingsPath = Join-Path $dataDir "v3-settings.json"
if (Test-Path $settingsPath) {
    try {
        $cfg = Get-Content $settingsPath -Raw | ConvertFrom-Json
        if ($cfg.OriginalWallpaperBackup -and (Test-Path $cfg.OriginalWallpaperBackup)) {
            [void][WinRestore]::SystemParametersInfo(20, 0, $cfg.OriginalWallpaperBackup, 3)
            Write-Host "  Restored original wallpaper: $($cfg.OriginalWallpaperBackup)"
        }
    } catch {}
}

# 3. Remove startup registry entry, Start Menu shortcut, and Uninstall entry
Write-Host "[3/5] Removing startup entry and shortcuts..."
Remove-ItemProperty -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -Name "IslandNative" -ErrorAction SilentlyContinue
Remove-Item -Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\IslandNativeV3" -Recurse -Force -ErrorAction SilentlyContinue
$lnkPath = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\IslandNative v3.lnk"
if (Test-Path $lnkPath) { Remove-Item $lnkPath -Force -ErrorAction SilentlyContinue }

# 4. Remove installed binaries
Write-Host "[4/5] Removing installed binaries..."
if (Test-Path $installDir) {
    Remove-Item -Recurse -Force $installDir -ErrorAction SilentlyContinue
}

# 5. Optional data purge
if ($PurgeData -and (Test-Path $dataDir)) {
    Write-Host "[5/5] Purging user data at $dataDir..."
    Remove-Item -Recurse -Force $dataDir -ErrorAction SilentlyContinue
} else {
    Write-Host "[5/5] User settings/session preserved at $dataDir (pass -PurgeData to delete)."
}

Write-Host "IslandNative v3 uninstalled cleanly." -ForegroundColor Green

<#
.SYNOPSIS
  Install IslandNative v3 (Pure Rust) for the current Windows 11 user.
.DESCRIPTION
  Supports both:
    1) Local offline install when run from an extracted release ZIP containing IslandNativeV3.exe.
    2) Online one-liner install:
       irm https://raw.githubusercontent.com/lightsinthedarkness/island-native/main/v3/scripts/install.ps1 | iex
  Installs to %LOCALAPPDATA%\IslandNative\v3, creates a Start Menu shortcut, registers Windows
  Installed Apps uninstall entry, and optionally adds auto-start on login. No admin rights required.
#>
param(
    [string]$Version = "latest",
    [switch]$NoStartup,
    [switch]$NoLaunch
)

$ErrorActionPreference = "Stop"

$repo = "lightsinthedarkness/island-native"
$dataDir = Join-Path $env:LOCALAPPDATA "IslandNative"
$installDir = Join-Path $dataDir "v3"
$scriptDir = if ($PSScriptRoot) { $PSScriptRoot } else { "" }

Write-Host "=== IslandNative v3 Installer ===" -ForegroundColor Cyan

# Determine whether binaries exist locally next to install.ps1
$localApp = if ($scriptDir) { Join-Path $scriptDir "IslandNativeV3.exe" } else { "" }
$localTg  = if ($scriptDir) { Join-Path $scriptDir "IslandNativeTg.exe" } else { "" }
$tempStage = $null

try {
    if ($localApp -and (Test-Path $localApp) -and (Test-Path $localTg)) {
        Write-Host "[1/5] Using local release binaries from $scriptDir"
        $srcDir = $scriptDir
    } else {
        Write-Host "[1/5] Fetching release metadata from GitHub ($repo)..."
        [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
        $apiUrl = if ($Version -eq "latest") {
            "https://api.github.com/repos/$repo/releases/latest"
        } else {
            "https://api.github.com/repos/$repo/releases/tags/$Version"
        }
        $headers = @{ "User-Agent" = "IslandNative-Installer" }
        $release = Invoke-RestMethod -Uri $apiUrl -Headers $headers
        $zipAsset = $release.assets | Where-Object { $_.name -like "IslandNative-*-win64.zip" } | Select-Object -First 1
        if (-not $zipAsset) {
            throw "No win64 ZIP asset found in GitHub release '$($release.tag_name)'."
        }
        $sumAsset = $release.assets | Where-Object { $_.name -eq "SHA256SUMS.txt" } | Select-Object -First 1

        $tempStage = Join-Path $env:TEMP ("IslandNative-Install-" + [guid]::NewGuid().ToString("N"))
        New-Item -ItemType Directory -Force -Path $tempStage | Out-Null
        $zipPath = Join-Path $tempStage $zipAsset.name
        Write-Host "  Downloading $($zipAsset.name) ($($release.tag_name))..."
        Invoke-WebRequest -Uri $zipAsset.browser_download_url -Headers $headers -OutFile $zipPath

        if ($sumAsset) {
            $sumPath = Join-Path $tempStage "SHA256SUMS.txt"
            Invoke-WebRequest -Uri $sumAsset.browser_download_url -Headers $headers -OutFile $sumPath
            $expectedLine = Get-Content $sumPath | Where-Object { $_ -match [regex]::Escape($zipAsset.name) } | Select-Object -First 1
            if ($expectedLine) {
                $expectedHash = ($expectedLine.Trim() -split "\s+")[0].ToUpperInvariant()
                $actualHash = (Get-FileHash -Path $zipPath -Algorithm SHA256).Hash.ToUpperInvariant()
                if ($actualHash -ne $expectedHash) {
                    throw "SHA256 verification failed! Expected $expectedHash, got $actualHash."
                }
                Write-Host "  SHA256 verified: $actualHash" -ForegroundColor Green
            }
        }

        $extractDir = Join-Path $tempStage "extracted"
        Expand-Archive -Path $zipPath -DestinationPath $extractDir -Force
        $srcDir = $extractDir
    }

    $exeApp = Join-Path $srcDir "IslandNativeV3.exe"
    $exeTg  = Join-Path $srcDir "IslandNativeTg.exe"
    if (-not (Test-Path $exeApp)) { throw "Missing IslandNativeV3.exe in $srcDir" }
    if (-not (Test-Path $exeTg))  { throw "Missing IslandNativeTg.exe in $srcDir" }

    # Stop any running instances gracefully
    Write-Host "[2/5] Stopping any running IslandNative processes..."
    $procs = Get-Process -Name "IslandNativeV3", "IslandNativeTg" -ErrorAction SilentlyContinue
    foreach ($p in $procs) {
        try { if ($p.MainWindowHandle -ne [IntPtr]::Zero) { $null = $p.CloseMainWindow() } } catch {}
    }
    if ($procs) {
        Start-Sleep -Milliseconds 1000
        Get-Process -Name "IslandNativeV3", "IslandNativeTg" -ErrorAction SilentlyContinue |
            Stop-Process -Force -ErrorAction SilentlyContinue
        Start-Sleep -Milliseconds 400
    }

    # Copy binaries and uninstall helper (preserving existing settings & td\ session)
    Write-Host "[3/5] Installing files to $installDir..."
    New-Item -ItemType Directory -Force -Path $installDir | Out-Null
    Copy-Item $exeApp (Join-Path $installDir "IslandNativeV3.exe") -Force
    Copy-Item $exeTg  (Join-Path $installDir "IslandNativeTg.exe") -Force

    $localUninst = Join-Path $srcDir "uninstall.ps1"
    if (Test-Path $localUninst) {
        Copy-Item $localUninst (Join-Path $installDir "uninstall.ps1") -Force
    }

    # Create Start Menu shortcut
    Write-Host "[4/5] Creating Start Menu shortcut and Windows Installed Apps entry..."
    $deployedExe = Join-Path $installDir "IslandNativeV3.exe"
    $startMenuDir = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
    $lnkPath = Join-Path $startMenuDir "IslandNative v3.lnk"
    $wsh = New-Object -ComObject WScript.Shell
    $sc = $wsh.CreateShortcut($lnkPath)
    $sc.TargetPath = $deployedExe
    $sc.WorkingDirectory = $installDir
    $sc.IconLocation = "$deployedExe,0"
    $sc.Description = "IslandNative v3 - Pure Rust Dynamic Island & Desktop Workspace"
    $sc.Save()

    # Register per-user Add/Remove Programs entry
    $uninstKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\IslandNativeV3"
    New-Item -Path $uninstKey -Force | Out-Null
    $uninstScript = Join-Path $installDir "uninstall.ps1"
    $uninstCmd = if (Test-Path $uninstScript) {
        "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$uninstScript`""
    } else {
        "powershell.exe -NoProfile -Command `"Remove-Item -Recurse -Force '$installDir'`""
    }
    $sizeKb = [int][math]::Ceiling(((Get-Item $deployedExe).Length + (Get-Item (Join-Path $installDir "IslandNativeTg.exe")).Length) / 1KB)
    Set-ItemProperty -Path $uninstKey -Name "DisplayName" -Value "IslandNative v3"
    Set-ItemProperty -Path $uninstKey -Name "DisplayVersion" -Value "3.0.0"
    Set-ItemProperty -Path $uninstKey -Name "Publisher" -Value "IslandNative"
    Set-ItemProperty -Path $uninstKey -Name "InstallLocation" -Value $installDir
    Set-ItemProperty -Path $uninstKey -Name "DisplayIcon" -Value $deployedExe
    Set-ItemProperty -Path $uninstKey -Name "UninstallString" -Value $uninstCmd
    Set-ItemProperty -Path $uninstKey -Name "EstimatedSize" -Value $sizeKb -Type DWord
    Set-ItemProperty -Path $uninstKey -Name "NoModify" -Value 1 -Type DWord
    Set-ItemProperty -Path $uninstKey -Name "NoRepair" -Value 1 -Type DWord

    if (-not $NoStartup) {
        $runKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
        Set-ItemProperty -Path $runKey -Name "IslandNative" -Value "`"$deployedExe`""
    }

    Write-Host "[5/5] Installation complete!" -ForegroundColor Green
    Write-Host "  Installed to: $installDir"
    if (-not $NoLaunch) {
        Start-Process -FilePath $deployedExe -WorkingDirectory $installDir
        Write-Host "  Launched IslandNative v3." -ForegroundColor Green
    }
} finally {
    if ($tempStage -and (Test-Path $tempStage)) {
        Remove-Item -Recurse -Force $tempStage -ErrorAction SilentlyContinue
    }
}

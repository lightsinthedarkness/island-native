param(
    [switch]$SkipBuild,
    [switch]$NoLaunch
)

$ErrorActionPreference = "Stop"

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$v3Root = Split-Path -Parent $scriptDir
$dataDir = Join-Path $env:LOCALAPPDATA "IslandNative"
$v2Dir = Join-Path $dataDir "v2"
$v3Dir = Join-Path $dataDir "v3"
$tdDir = Join-Path $dataDir "td"

Write-Host "=== IslandNative v3 (Rust) Deployment ===" -ForegroundColor Cyan

# 1. Build & Test
if (-not $SkipBuild) {
    Push-Location $v3Root
    try {
        Write-Host "[1/6] Running cargo test --workspace..."
        cargo test --workspace
        if ($LASTEXITCODE -ne 0) { throw "cargo test failed with exit code $LASTEXITCODE" }

        Write-Host "[2/6] Building release binaries..."
        cargo build --workspace --release
        if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed with exit code $LASTEXITCODE" }
    } finally {
        Pop-Location
    }
}

$exeApp = Join-Path $v3Root "target\release\IslandNativeV3.exe"
$exeTg  = Join-Path $v3Root "target\release\IslandNativeTg.exe"
if (-not (Test-Path $exeApp)) { throw "Missing $exeApp" }
if (-not (Test-Path $exeTg))  { throw "Missing $exeTg" }

# Record TDLib session integrity BEFORE touching anything
$tdExistedBefore = Test-Path $tdDir
$tdFilesBefore = if ($tdExistedBefore) { (Get-ChildItem $tdDir -Recurse -File -ErrorAction SilentlyContinue).Count } else { 0 }
Write-Host "[3/6] Verifying TDLib session ($tdDir): exists=$tdExistedBefore files=$tdFilesBefore"

# 2. Gracefully stop old IslandNative v2 and any previous v3/tg instances
Write-Host "[4/6] Stopping old IslandNative (v2) and previous v3 instances..."
$targets = Get-Process -Name "IslandNative", "IslandNativeV3", "IslandNativeTg" -ErrorAction SilentlyContinue
foreach ($p in $targets) {
    try {
        Write-Host ("  Stopping {0} (PID {1}, WS {2:F1} MB)..." -f $p.Name, $p.Id, ($p.WorkingSet64 / 1MB))
        if ($p.MainWindowHandle -ne [IntPtr]::Zero) {
            $null = $p.CloseMainWindow()
        }
    } catch {}
}
if ($targets) {
    Start-Sleep -Milliseconds 1200
    Get-Process -Name "IslandNative", "IslandNativeV3", "IslandNativeTg" -ErrorAction SilentlyContinue |
        Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 500
}

# 3. Stage v3 executables + copy TDLib DLLs (leaving v2\ and td\ 100% untouched!)
Write-Host "[5/6] Deploying binaries to $v3Dir..."
New-Item -ItemType Directory -Force -Path $v3Dir | Out-Null
Copy-Item $exeApp (Join-Path $v3Dir "IslandNativeV3.exe") -Force
Copy-Item $exeTg  (Join-Path $v3Dir "IslandNativeTg.exe") -Force

$tdDlls = @("tdjson.dll", "libcrypto-3-x64.dll", "libssl-3-x64.dll", "z.dll")
foreach ($dll in $tdDlls) {
    $src = Join-Path $v2Dir $dll
    if (Test-Path $src) {
        Copy-Item $src (Join-Path $v3Dir $dll) -Force
    }
}

# Verify td\ and v2\ are untouched
$tdFilesAfter = if (Test-Path $tdDir) { (Get-ChildItem $tdDir -Recurse -File -ErrorAction SilentlyContinue).Count } else { 0 }
if ($tdExistedBefore -and $tdFilesAfter -lt $tdFilesBefore) {
    throw "SAFETY CHECK FAILED: td\ file count decreased ($tdFilesBefore -> $tdFilesAfter)!"
}
$v2ExeIntact = Test-Path (Join-Path $v2Dir "IslandNative.exe")
Write-Host "  Safety verified: td\ intact ($tdFilesAfter files), v2\ rollback intact=$v2ExeIntact"

# 4. Update HKCU Run startup registry to v3
$runKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
$deployedExe = Join-Path $v3Dir "IslandNativeV3.exe"
Set-ItemProperty -Path $runKey -Name "IslandNative" -Value "`"$deployedExe`""
Write-Host "  Updated HKCU Run\IslandNative -> `"$deployedExe`""

# 5. Launch new Rust v3 ONLY if running on the interactive user desktop ("Default"),
#    so a sandboxed/hidden desktop never holds the single-instance mutex invisibly.
if (-not $NoLaunch) {
    $desktopName = "Default"
    try {
        Add-Type -TypeDefinition 'using System; using System.Text; using System.Runtime.InteropServices; public class DeskCheck { [DllImport("user32.dll")] public static extern IntPtr GetThreadDesktop(uint tid); [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId(); [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern bool GetUserObjectInformationW(IntPtr h, int idx, StringBuilder buf, int len, out int needed); }' -ErrorAction SilentlyContinue
        $dt = [DeskCheck]::GetThreadDesktop([DeskCheck]::GetCurrentThreadId())
        $sb = New-Object System.Text.StringBuilder 128
        $need = 0
        if ([DeskCheck]::GetUserObjectInformationW($dt, 2, $sb, 256, [ref]$need)) {
            $desktopName = $sb.ToString()
        }
    } catch {}

    if ($desktopName -ne "Default") {
        Write-Host "[6/6] Skipped launch because current shell desktop is isolated ('$desktopName', not 'Default')." -ForegroundColor Yellow
        Write-Host "      Launch directly on your main desktop: `"$deployedExe`"" -ForegroundColor Yellow
    } else {
        Write-Host "[6/6] Launching IslandNative v3..."
        Start-Process -FilePath $deployedExe
        Start-Sleep -Seconds 4

        $live = Get-Process -Name "IslandNative*" -ErrorAction SilentlyContinue
        Write-Host "=== LIVE PROCESSES ===" -ForegroundColor Green
        $live | Select-Object Name, Id,
            @{N='WS_MB';E={[math]::Round($_.WorkingSet64/1MB, 2)}},
            @{N='Private_MB';E={[math]::Round($_.PrivateMemorySize64/1MB, 2)}},
            @{N='Threads';E={$_.Threads.Count}} | Format-Table -AutoSize
    }
}

Write-Host "Deployment complete!" -ForegroundColor Green

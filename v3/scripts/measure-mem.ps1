param(
    [string]$ExePath = "",
    [int]$WarmupSeconds = 20,
    [int]$SampleSeconds = 60,
    [int]$IntervalSeconds = 2,
    [string[]]$ExtraArgs = @("--no-tdlib", "--benchmark")
)

$ErrorActionPreference = "Stop"

if ([string]::IsNullOrWhiteSpace($ExePath)) {
    $scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
    $ExePath = Join-Path (Split-Path -Parent $scriptDir) "target\release\IslandNativeV3.exe"
}

if (-not (Test-Path $ExePath)) {
    Write-Error "Executable not found: $ExePath"
    exit 1
}

# Stage to Medium-IL AppData folder if running from Low-IL workspace
$runExe = $ExePath
if ($ExePath -match '\\\.zcode\\workspace\\') {
    $stage = "$env:LOCALAPPDATA\IslandNative\v3-bench"
    New-Item -ItemType Directory -Force -Path $stage | Out-Null
    Copy-Item $ExePath "$stage\IslandNativeV3.exe" -Force
    $tgSrc = Join-Path (Split-Path -Parent $ExePath) "IslandNativeTg.exe"
    if (Test-Path $tgSrc) { Copy-Item $tgSrc "$stage\IslandNativeTg.exe" -Force }
    $runExe = "$stage\IslandNativeV3.exe"
}

# Ensure no stale v3 processes are running
Get-Process -Name "IslandNativeV3", "IslandNativeTg" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 400

Write-Host "Starting $runExe ($($ExtraArgs -join ' '))..."
$proc = Start-Process -FilePath $runExe -ArgumentList $ExtraArgs -PassThru

Write-Host "Warming up for $WarmupSeconds s..."
Start-Sleep -Seconds $WarmupSeconds

$v3Ws = [System.Collections.Generic.List[double]]::new()
$v3Priv = [System.Collections.Generic.List[double]]::new()
$v3Threads = [System.Collections.Generic.List[int]]::new()

$tgWs = [System.Collections.Generic.List[double]]::new()
$tgPriv = [System.Collections.Generic.List[double]]::new()

$samples = [Math]::Max(1, [int]($SampleSeconds / $IntervalSeconds))
Write-Host "Sampling $samples times (every $IntervalSeconds s for $SampleSeconds s)..."

for ($i = 0; $i -lt $samples; $i++) {
    $p3 = Get-Process -Name "IslandNativeV3" -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($p3) {
        $v3Ws.Add($p3.WorkingSet64 / 1MB)
        $v3Priv.Add($p3.PrivateMemorySize64 / 1MB)
        $v3Threads.Add($p3.Threads.Count)
    } else {
        Write-Warning "IslandNativeV3 exited early at sample $i!"
        break
    }

    $ptg = Get-Process -Name "IslandNativeTg" -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($ptg) {
        $tgWs.Add($ptg.WorkingSet64 / 1MB)
        $tgPriv.Add($ptg.PrivateMemorySize64 / 1MB)
    }

    if ($i -lt $samples - 1) {
        Start-Sleep -Seconds $IntervalSeconds
    }
}

# Stop processes cleanly
Get-Process -Name "IslandNativeV3", "IslandNativeTg" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

function Format-Stats($name, $wsList, $privList, $threadList) {
    if ($wsList.Count -eq 0) {
        Write-Host "${name}: not running"
        return
    }
    $wsAvg = ($wsList | Measure-Object -Average).Average
    $wsMax = ($wsList | Measure-Object -Maximum).Maximum
    $prAvg = ($privList | Measure-Object -Average).Average
    $prMax = ($privList | Measure-Object -Maximum).Maximum
    $thAvg = if ($threadList -and $threadList.Count -gt 0) { [math]::Round(($threadList | Measure-Object -Average).Average, 1) } else { "n/a" }
    Write-Host ("{0}: samples={1} | WS avg={2:F2} MB max={3:F2} MB | Private avg={4:F2} MB max={5:F2} MB | Threads avg={6}" -f $name, $wsList.Count, $wsAvg, $wsMax, $prAvg, $prMax, $thAvg)
}

Write-Host "=== MEMORY SUMMARY ==="
Format-Stats "IslandNativeV3" $v3Ws $v3Priv $v3Threads
Format-Stats "IslandNativeTg" $tgWs $tgPriv $null

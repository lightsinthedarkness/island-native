param(
    [switch]$KeepRegistry
)

$ErrorActionPreference = "Stop"

$ServiceName = "IslandNativeSvc"
$SysRoot = $env:SystemRoot
$PowerShellExe = Join-Path $SysRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
$ScExe = Join-Path $SysRoot "System32\sc.exe"

function Test-NoReparsePoint([string]$PathToCheck) {
    $item = Get-Item -LiteralPath $PathToCheck -Force -ErrorAction Stop
    return (($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -eq 0)
}

function Escape-PsArg([string]$Value) {
    if ($Value -match '[\r\n\0]') { throw "Invalid control character in argument." }
    return '"' + ($Value -replace '(\\*)"', '$1$1\"' -replace '(\\+)$', '$1$1') + '"'
}

$scriptPath = $MyInvocation.MyCommand.Path
if (-not (Test-NoReparsePoint $scriptPath)) {
    throw "Refusing to execute reparse-point uninstaller script."
}

$principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    $argsList = @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", (Escape-PsArg $scriptPath))
    if ($KeepRegistry) { $argsList += "-KeepRegistry" }
    $p = Start-Process -FilePath $PowerShellExe -ArgumentList ($argsList -join ' ') -Verb RunAs -PassThru -Wait
    exit $p.ExitCode
}

$existing = Get-Service -Name $ServiceName -ErrorAction SilentlyContinue
if ($existing) {
    if ($existing.Status -ne [System.ServiceProcess.ServiceControllerStatus]::Stopped) {
        Stop-Service -Name $ServiceName -Force -ErrorAction SilentlyContinue
        $existing.WaitForStatus([System.ServiceProcess.ServiceControllerStatus]::Stopped, [TimeSpan]::FromSeconds(10))
    }
    & $ScExe delete $ServiceName | Out-Null
    if ($LASTEXITCODE -ne 0) {
        throw "sc.exe delete failed with exit code $LASTEXITCODE"
    }
}

$installDir = Join-Path $env:ProgramFiles "IslandNativeSvc"
if (Test-Path -LiteralPath $installDir) {
    if (-not (Test-NoReparsePoint $installDir)) {
        throw "Refusing to remove reparse-point directory: $installDir"
    }
    Remove-Item -LiteralPath $installDir -Recurse -Force -ErrorAction SilentlyContinue
}

if (-not $KeepRegistry) {
    $regPath = "HKLM:\SOFTWARE\IslandNative\Service"
    if (Test-Path -LiteralPath $regPath) {
        Remove-Item -LiteralPath $regPath -Recurse -Force -ErrorAction SilentlyContinue
    }
}

Write-Host "Removed $ServiceName cleanly. IslandNative continues working in non-admin mode." -ForegroundColor Green

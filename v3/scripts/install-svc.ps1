param(
    [string]$BinaryPath = "",
    [string]$UserSid = "",
    [string]$ExpectedSha256 = "",
    [switch]$AllowLocalBinary
)

$ErrorActionPreference = "Stop"

$ServiceName = "IslandNativeSvc"
$DisplayName = "IslandNative Privileged Ops Service"
$SysRoot = $env:SystemRoot
$PowerShellExe = Join-Path $SysRoot "System32\WindowsPowerShell\v1.0\powershell.exe"
$ScExe = Join-Path $SysRoot "System32\sc.exe"
$IcaclsExe = Join-Path $SysRoot "System32\icacls.exe"

function Test-NoReparsePoint([string]$PathToCheck) {
    $item = Get-Item -LiteralPath $PathToCheck -Force -ErrorAction Stop
    return (($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -eq 0)
}

function Escape-PsArg([string]$Value) {
    if ($Value -match '[\r\n\0]') { throw "Invalid control character in argument." }
    return '"' + ($Value -replace '(\\*)"', '$1$1\"' -replace '(\\+)$', '$1$1') + '"'
}

if (-not $UserSid) {
    $UserSid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
}
if ($UserSid -notmatch '\AS-1-5-21(-\d{1,10}){4}\z' -and $UserSid -notmatch '\AS-1-5-18\z') {
    throw "Invalid UserSid format: $UserSid"
}

$scriptPath = $MyInvocation.MyCommand.Path
if (-not (Test-NoReparsePoint $scriptPath)) {
    throw "Refusing to execute reparse-point installer script."
}

$principal = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    $argsList = @("-NoProfile", "-ExecutionPolicy", "Bypass", "-File", (Escape-PsArg $scriptPath), "-UserSid", (Escape-PsArg $UserSid))
    if ($BinaryPath) { $argsList += @("-BinaryPath", (Escape-PsArg $BinaryPath)) }
    if ($ExpectedSha256) { $argsList += @("-ExpectedSha256", (Escape-PsArg $ExpectedSha256)) }
    if ($AllowLocalBinary) { $argsList += "-AllowLocalBinary" }
    $p = Start-Process -FilePath $PowerShellExe -ArgumentList ($argsList -join ' ') -Verb RunAs -PassThru -Wait
    exit $p.ExitCode
}

$scriptDir = Split-Path -Parent $scriptPath
$v3Root = Split-Path -Parent $scriptDir
if (-not $BinaryPath) {
    $releaseCandidate = Join-Path $v3Root "target\release\IslandNativeSvc.exe"
    if (Test-Path -LiteralPath $releaseCandidate -PathType Leaf) {
        $BinaryPath = $releaseCandidate
    } elseif ($AllowLocalBinary) {
        $BinaryPath = Join-Path $env:LOCALAPPDATA "IslandNative\v3\IslandNativeSvc.exe"
    }
}
if (-not $BinaryPath -or -not (Test-Path -LiteralPath $BinaryPath -PathType Leaf)) {
    throw "IslandNativeSvc.exe not found. Pass -BinaryPath <path> (or build target\release first; pass -AllowLocalBinary to use %LOCALAPPDATA%\IslandNative\v3)."
}
if (-not (Test-NoReparsePoint $BinaryPath)) {
    throw "Refusing to install a symlink/reparse-point binary: $BinaryPath"
}
$resolvedBin = (Resolve-Path -LiteralPath $BinaryPath).Path
$actualHash = (Get-FileHash -LiteralPath $resolvedBin -Algorithm SHA256).Hash.ToLowerInvariant()
if ($ExpectedSha256) {
    if ($actualHash -ne $ExpectedSha256.Trim().ToLowerInvariant()) {
        throw "SHA-256 mismatch! Expected=$ExpectedSha256 Actual=$actualHash"
    }
} else {
    Write-Host "Binary SHA-256: $actualHash" -ForegroundColor Yellow
}

$installDir = Join-Path $env:ProgramFiles "IslandNativeSvc"
if (Test-Path -LiteralPath $installDir) {
    if (-not (Test-NoReparsePoint $installDir)) {
        throw "Refusing to write to reparse-point directory: $installDir"
    }
} else {
    New-Item -ItemType Directory -Force -Path $installDir | Out-Null
}

# Lock down directory ACL BEFORE copying the LocalSystem binary (SID syntax, locale-independent).
$acl = New-Object System.Security.AccessControl.DirectorySecurity
$acl.SetAccessRuleProtection($true, $false)
$inherit = [System.Security.AccessControl.InheritanceFlags]::ContainerInherit -bor [System.Security.AccessControl.InheritanceFlags]::ObjectInherit
$propNone = [System.Security.AccessControl.PropagationFlags]::None
$allow = [System.Security.AccessControl.AccessControlType]::Allow
$acl.AddAccessRule((New-Object System.Security.AccessControl.FileSystemAccessRule((New-Object System.Security.Principal.SecurityIdentifier("S-1-5-18")), "FullControl", $inherit, $propNone, $allow)))
$acl.AddAccessRule((New-Object System.Security.AccessControl.FileSystemAccessRule((New-Object System.Security.Principal.SecurityIdentifier("S-1-5-32-544")), "FullControl", $inherit, $propNone, $allow)))
$acl.AddAccessRule((New-Object System.Security.AccessControl.FileSystemAccessRule((New-Object System.Security.Principal.SecurityIdentifier("S-1-5-32-545")), "ReadAndExecute", $inherit, $propNone, $allow)))
Set-Acl -LiteralPath $installDir -AclObject $acl
# Double-verify via SID-based icacls and fail closed on non-zero exit code.
& $IcaclsExe $installDir /inheritance:r /grant:r "*S-1-5-18:(OI)(CI)F" "*S-1-5-32-544:(OI)(CI)F" "*S-1-5-32-545:(OI)(CI)RX" | Out-Null
if ($LASTEXITCODE -ne 0) { throw "icacls.exe failed with exit code $LASTEXITCODE" }

$existing = Get-Service -Name $ServiceName -ErrorAction SilentlyContinue
if ($existing) {
    if ($existing.Status -ne [System.ServiceProcess.ServiceControllerStatus]::Stopped) {
        Stop-Service -Name $ServiceName -Force -ErrorAction SilentlyContinue
        $existing.WaitForStatus([System.ServiceProcess.ServiceControllerStatus]::Stopped, [TimeSpan]::FromSeconds(10))
    }
    & $ScExe delete $ServiceName | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "sc.exe delete failed with exit code $LASTEXITCODE" }
    Start-Sleep -Milliseconds 300
}

$destExe = Join-Path $installDir "IslandNativeSvc.exe"
if ((Test-Path -LiteralPath $destExe) -and -not (Test-NoReparsePoint $destExe)) {
    throw "Refusing to overwrite reparse-point file: $destExe"
}
Copy-Item -LiteralPath $resolvedBin -Destination $destExe -Force

# Store authorized interactive user SID under HKLM (Admins/SYSTEM write only).
$regPath = "HKLM:\SOFTWARE\IslandNative\Service"
New-Item -Path $regPath -Force | Out-Null
Set-ItemProperty -Path $regPath -Name "AuthorizedSid" -Value $UserSid -Type String
Set-ItemProperty -Path $regPath -Name "InstalledBinary" -Value $destExe -Type String
Set-ItemProperty -Path $regPath -Name "InstalledSha256" -Value $actualHash -Type String

# Quoted LocalSystem BINARY_PATH_NAME (prevents CWE-428 unquoted service path).
$binPathQuoted = '"' + $destExe + '" --service'
New-Service -Name $ServiceName -BinaryPathName $binPathQuoted -DisplayName $DisplayName -StartupType Manual -Description "Optional privileged helper for IslandNative Ops Manager (whitelist Named Pipe, no shell execution)." | Out-Null

$svcInfo = Get-CimInstance -ClassName Win32_Service -Filter "Name='$ServiceName'"
if (-not $svcInfo -or -not ($svcInfo.PathName.StartsWith('"') -and $svcInfo.PathName.EndsWith('" --service'))) {
    throw "Service PathName safety assertion failed: $($svcInfo.PathName)"
}

Start-Service -Name $ServiceName
Write-Host "Installed and started $ServiceName ($($svcInfo.PathName), SID: $UserSid)." -ForegroundColor Green

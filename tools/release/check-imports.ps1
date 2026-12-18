<#
.SYNOPSIS
Checks that the release exes import only the system DLLs on the allowlist.

.DESCRIPTION
Runs dumpbin /dependents on each exe (M0 check 13: "system DLLs only") and
fails on any DLL, normal or delay-loaded, that isn't on the allowlist below.
The allowlist is the one in the README's Size section: change both together.
dumpbin comes from the newest Visual Studio with the C++ tools, found with
vswhere.

.PARAMETER Exe
The exes to check. Default: target\release\clipjump-rs.exe and the UI-access
exe that tools\installer\build.ps1 builds in %TEMP%.

.EXAMPLE
powershell -ExecutionPolicy Bypass -File tools\release\check-imports.ps1
#>
[CmdletBinding()]
param(
    [string[]]$Exe
)

$ErrorActionPreference = 'Stop'
# Windows PowerShell 5.1 has no $PSScriptRoot yet in parameter defaults.
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
if (-not $Exe) {
    $Exe = @(
        (Join-Path $repo 'target\release\clipjump-rs.exe'),
        (Join-Path $env:TEMP 'clipjump-rs-uiaccess-target\release\clipjump-rs.exe')
    )
}

# README.md, Size: "The release exe imports only system DLLs: ..."
$allowed = @(
    'kernel32.dll', 'user32.dll', 'gdi32.dll', 'advapi32.dll', 'shell32.dll', 'comctl32.dll', 'wtsapi32.dll',
    'ntdll.dll', 'ole32.dll', 'oleaut32.dll', 'combase.dll', 'windowscodecs.dll', 'oleacc.dll',
    'bcryptprimitives.dll', 'winhttp.dll', 'dwmapi.dll', 'uxtheme.dll', 'api-ms-win-core-synch-l1-*.dll',
    'api-ms-win-shcore-scaling-l1-*.dll'
)

$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
if (-not (Test-Path $vswhere)) { throw "vswhere.exe not found at $vswhere" }
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vs) { throw 'No Visual Studio with the C++ tools (vswhere found none).' }
$toolsVersion = (Get-Content (Join-Path $vs 'VC\Auxiliary\Build\Microsoft.VCToolsVersion.default.txt')).Trim()
$dumpbin = Join-Path $vs "VC\Tools\MSVC\$toolsVersion\bin\Hostx64\x64\dumpbin.exe"
if (-not (Test-Path $dumpbin)) { throw "dumpbin.exe not found at $dumpbin" }

$failed = $false
foreach ($e in $Exe) {
    if (-not (Test-Path $e)) { throw "$e is missing: build it first." }
    $out = & $dumpbin /nologo /dependents $e
    if ($LASTEXITCODE -ne 0) { throw "dumpbin failed on $e ($LASTEXITCODE)" }
    # The DLL names are the indented lines between "Image has the following
    # [delay load] dependencies:" and "Summary".
    $dlls = @()
    $inList = $false
    foreach ($line in $out) {
        if ($line -match 'Image has the following (delay load )?dependencies') { $inList = $true; continue }
        if ($line -match '^\s*Summary') { break }
        if ($inList -and $line -match '^\s+(\S+\.dll)\s*$') { $dlls += $Matches[1].ToLowerInvariant() }
    }
    $dlls = $dlls | Sort-Object -Unique
    if (-not $dlls) { throw "dumpbin listed no DLLs for $e" }
    $bad = $dlls | Where-Object { $d = $_; -not ($allowed | Where-Object { $d -like $_ }) }
    if ($bad) {
        Write-Host "FAIL ${e}: imports DLLs not on the allowlist: $($bad -join ', ')"
        $failed = $true
    } else {
        Write-Host "OK   ${e}: $($dlls -join ', ')"
    }
}
if ($failed) { exit 1 }

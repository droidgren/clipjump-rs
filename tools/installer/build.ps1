<#
.SYNOPSIS
Builds the Clipjump Rust setup (PLAN.md section 3, v0.7).

.DESCRIPTION
Builds both programs and packs them into one setup with NSIS:
1. the portable exe (cargo build --release), which the setup installs just
   for you;
2. the exe with UI access (--features uiaccess), unsigned, which the setup
   installs for all users and signs on that computer. It is built in its own
   cargo target folder, so target\release keeps the portable exe;
3. target\installer\clipjump-rs-setup-<version>.exe, with makensis from NSIS
   (winget install NSIS.NSIS).
The version comes from Cargo.toml.

.PARAMETER TargetDir
Cargo's target folder for the UI-access build. Default: a folder in %TEMP%,
since a release build takes several hundred MB.

.PARAMETER SkipBuild
Use the exes already built.

.EXAMPLE
powershell -ExecutionPolicy Bypass -File tools\installer\build.ps1
#>
[CmdletBinding()]
param(
    [string]$TargetDir,
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
# Windows PowerShell 5.1 has no $PSScriptRoot yet in parameter defaults.
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
if (-not $TargetDir) { $TargetDir = Join-Path $env:TEMP 'clipjump-rs-uiaccess-target' }

# True if the exe's embedded manifest asks for UI access.
function Test-UiAccessManifest([string]$Path) {
    $text = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($Path))
    return $text.Contains('uiAccess="true"')
}

$makensis = (Get-Command makensis -ErrorAction SilentlyContinue).Source
if (-not $makensis) {
    $makensis = @("${env:ProgramFiles(x86)}\NSIS\makensis.exe", "$env:ProgramFiles\NSIS\makensis.exe") |
        Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $makensis) { throw 'makensis.exe not found. Install NSIS: winget install NSIS.NSIS' }

$cargoToml = Get-Content (Join-Path $repo 'Cargo.toml') -Raw
if ($cargoToml -notmatch '(?m)^version\s*=\s*"(\d+)\.(\d+)\.(\d+)([^"]*)"') { throw 'No version in Cargo.toml' }
$version = "$($Matches[1]).$($Matches[2]).$($Matches[3])$($Matches[4])"
$version4 = "$($Matches[1]).$($Matches[2]).$($Matches[3]).0"

$portable = Join-Path $repo 'target\release\clipjump-rs.exe'
$uiAccess = Join-Path $TargetDir 'release\clipjump-rs.exe'

if (-not $SkipBuild) {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        $env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
    }
    Push-Location $repo
    try {
        Write-Host 'Building the portable exe...'
        & cargo build --release
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }
        Write-Host "Building the exe with UI access in $TargetDir..."
        & cargo build --release --features uiaccess --target-dir $TargetDir
        if ($LASTEXITCODE -ne 0) { throw "cargo build --features uiaccess failed ($LASTEXITCODE)" }
    } finally {
        Pop-Location
    }
}
foreach ($f in $portable, $uiAccess) {
    if (-not (Test-Path $f)) { throw "$f is missing: build without -SkipBuild." }
}
if (Test-UiAccessManifest $portable) { throw "$portable asks for UI access: it must be the portable build." }
if (-not (Test-UiAccessManifest $uiAccess)) { throw "$uiAccess doesn't ask for UI access: was it built with --features uiaccess?" }

$outDir = Join-Path $repo 'target\installer'
New-Item -ItemType Directory -Force $outDir | Out-Null
$setup = Join-Path $outDir "clipjump-rs-setup-$version.exe"

Write-Host "Making $setup..."
& $makensis /V2 /INPUTCHARSET UTF8 `
    "/DVERSION=$version" "/DVERSION4=$version4" `
    "/DPORTABLE_EXE=$portable" "/DUIACCESS_EXE=$uiAccess" `
    "/DREPO=$repo" "/DOUTFILE=$setup" `
    (Join-Path $PSScriptRoot 'clipjump-rs.nsi')
if ($LASTEXITCODE -ne 0) { throw "makensis failed ($LASTEXITCODE)" }

$size = (Get-Item $setup).Length
Write-Host ''
Write-Host ("Done: {0} ({1:N1} KB, {2:N0} bytes)" -f $setup, ($size / 1024), $size)

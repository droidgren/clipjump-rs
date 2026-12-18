<#
.SYNOPSIS
Sets a new version: Cargo.toml, Cargo.lock and the CHANGELOG's headings.

.DESCRIPTION
1. Sets the package version in Cargo.toml and runs cargo update -p clipjump-rs.
2. Turns "## [Unreleased]" in CHANGELOG.md into "## [X.Y.Z] - <today>", with
   a fresh "## [Unreleased]" above it.
Review the changes, commit them, and tag vX.Y.Z (tools\release\check.ps1
checks the tag).

.PARAMETER Version
The new version, X.Y.Z.

.EXAMPLE
powershell -ExecutionPolicy Bypass -File tools\release\bump.ps1 0.7.0
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true, Position = 0)][string]$Version
)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw "The version must look like 1.2.3, not '$Version'." }
$utf8 = New-Object System.Text.UTF8Encoding $false

$tomlPath = Join-Path $repo 'Cargo.toml'
$toml = [System.IO.File]::ReadAllText($tomlPath)
# The first version line is the package's, under [package].
$re = [regex]'(?m)^version\s*=\s*"[^"]*"'
if (-not $re.IsMatch($toml)) { throw 'No version in Cargo.toml' }
$toml = $re.Replace($toml, "version = `"$Version`"", 1)
[System.IO.File]::WriteAllText($tomlPath, $toml, $utf8)

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { $env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path" }
Push-Location $repo
try {
    & cargo update -p clipjump-rs
    if ($LASTEXITCODE -ne 0) { throw "cargo update failed ($LASTEXITCODE)" }
} finally {
    Pop-Location
}

$logPath = Join-Path $repo 'CHANGELOG.md'
$log = [System.IO.File]::ReadAllText($logPath)
if ($log -notmatch '(?m)^## \[Unreleased\]\s*$') { throw 'CHANGELOG.md has no "## [Unreleased]" heading.' }
if ($log -match ('(?m)^## \[' + [regex]::Escape($Version) + '\]')) { throw "CHANGELOG.md already has a section for $Version." }
$today = Get-Date -Format 'yyyy-MM-dd'
$log = ([regex]'(?m)^## \[Unreleased\][ \t]*$').Replace($log, "## [Unreleased]`n`n## [$Version] - $today", 1)
[System.IO.File]::WriteAllText($logPath, $log, $utf8)

Write-Host "Version $Version set in Cargo.toml, Cargo.lock and CHANGELOG.md ($today)."

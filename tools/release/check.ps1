<#
.SYNOPSIS
Checks that a release tag matches the version, and writes its release notes.

.DESCRIPTION
For tag vX.Y.Z (the release workflow, or by hand before tagging):
1. the version in Cargo.toml must be X.Y.Z, and Cargo.lock must agree;
2. CHANGELOG.md must have a "## [X.Y.Z] - YYYY-MM-DD" section;
3. that section is written to target\release-notes.md, for the release,
   with lines linking to the website and the code signing policy at the end.

.PARAMETER Tag
The tag, such as v0.7.0.

.EXAMPLE
powershell -ExecutionPolicy Bypass -File tools\release\check.ps1 -Tag v0.7.0
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][string]$Tag
)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path

if ($Tag -notmatch '^v(\d+\.\d+\.\d+)$') { throw "The tag must look like v1.2.3, not '$Tag'." }
$version = $Matches[1]

$cargoToml = Get-Content (Join-Path $repo 'Cargo.toml') -Raw
if ($cargoToml -notmatch '(?m)^version\s*=\s*"([^"]+)"') { throw 'No version in Cargo.toml' }
if ($Matches[1] -ne $version) { throw "Cargo.toml has version $($Matches[1]), but the tag is $Tag." }

$lock = Get-Content (Join-Path $repo 'Cargo.lock') -Raw
if ($lock -notmatch '(?m)^name = "clipjump-rs"\r?\nversion = "([^"]+)"') { throw 'clipjump-rs is not in Cargo.lock' }
if ($Matches[1] -ne $version) {
    throw "Cargo.lock has clipjump-rs $($Matches[1]), but Cargo.toml has $version. Run: cargo update -p clipjump-rs"
}

$changelog = Get-Content (Join-Path $repo 'CHANGELOG.md') -Encoding UTF8
$heading = '^## \[' + [regex]::Escape($version) + '\] - \d{4}-\d{2}-\d{2}\s*$'
$start = -1
for ($i = 0; $i -lt $changelog.Count; $i++) {
    if ($changelog[$i] -match $heading) { $start = $i; break }
}
if ($start -lt 0) { throw "CHANGELOG.md has no '## [$version] - YYYY-MM-DD' section." }
$end = $changelog.Count
for ($i = $start + 1; $i -lt $changelog.Count; $i++) {
    if ($changelog[$i] -match '^## ') { $end = $i; break }
}
$notes = ($changelog[($start + 1)..($end - 1)] -join "`n").Trim()
if (-not $notes) { throw "CHANGELOG.md's section for $version is empty." }
$notes += "`n`n**Website:** https://droidgren.github.io/clipjump-rs/"
$notes += "`n`n**Code signing policy:** https://github.com/droidgren/clipjump-rs#code-signing-policy"

$outDir = Join-Path $repo 'target'
New-Item -ItemType Directory -Force $outDir | Out-Null
$out = Join-Path $outDir 'release-notes.md'
[System.IO.File]::WriteAllText($out, $notes + "`n", (New-Object System.Text.UTF8Encoding $false))
Write-Host "OK: $Tag matches Cargo.toml and Cargo.lock; release notes in $out"

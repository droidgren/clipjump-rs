<#
.SYNOPSIS
Packs a release: the portable zip, the setup and SHA256SUMS.txt.

.DESCRIPTION
Run after tools\installer\build.ps1. In target\dist it makes:
- clipjump-rs-<version>-portable.zip: the exe, LICENSE, NOTICE, README.md
  and CHANGELOG.md;
- clipjump-rs-setup-<version>.exe, copied from target\installer;
- SHA256SUMS.txt for both, in the format of sha256sum (check it with
  Get-FileHash or sha256sum -c).
It then prints the sizes, also as a table in the GitHub job summary when
run by a workflow, to compare with the README's Size table.

.PARAMETER UiAccessExe
The UI-access exe, for its size only. Default: where build.ps1 builds it.

.EXAMPLE
powershell -ExecutionPolicy Bypass -File tools\release\package.ps1
#>
[CmdletBinding()]
param(
    [string]$UiAccessExe
)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
if (-not $UiAccessExe) { $UiAccessExe = Join-Path $env:TEMP 'clipjump-rs-uiaccess-target\release\clipjump-rs.exe' }

$cargoToml = Get-Content (Join-Path $repo 'Cargo.toml') -Raw
if ($cargoToml -notmatch '(?m)^version\s*=\s*"([^"]+)"') { throw 'No version in Cargo.toml' }
$version = $Matches[1]

$exe = Join-Path $repo 'target\release\clipjump-rs.exe'
$setupSrc = Join-Path $repo "target\installer\clipjump-rs-setup-$version.exe"
foreach ($f in $exe, $setupSrc) {
    if (-not (Test-Path $f)) { throw "$f is missing: run tools\installer\build.ps1 first." }
}

$dist = Join-Path $repo 'target\dist'
if (Test-Path $dist) { Remove-Item -Recurse -Force $dist }
New-Item -ItemType Directory -Force $dist | Out-Null

# The zip's contents, in a folder named like the zip.
$name = "clipjump-rs-$version-portable"
$stage = Join-Path $repo "target\$name"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item $exe $stage
foreach ($f in 'LICENSE', 'NOTICE', 'README.md', 'CHANGELOG.md') { Copy-Item (Join-Path $repo $f) $stage }
$zip = Join-Path $dist "$name.zip"
Add-Type -AssemblyName System.IO.Compression.FileSystem
[System.IO.Compression.ZipFile]::CreateFromDirectory($stage, $zip, [System.IO.Compression.CompressionLevel]::Optimal, $false)
Remove-Item -Recurse -Force $stage

$setup = Join-Path $dist (Split-Path $setupSrc -Leaf)
Copy-Item $setupSrc $setup

$sums = foreach ($f in $zip, $setup) {
    '{0} *{1}' -f (Get-FileHash -Algorithm SHA256 $f).Hash.ToLowerInvariant(), (Split-Path $f -Leaf)
}
[System.IO.File]::WriteAllText((Join-Path $dist 'SHA256SUMS.txt'), (($sums -join "`n") + "`n"), (New-Object System.Text.UTF8Encoding $false))

$rows = @(
    @('clipjump-rs.exe', $exe),
    @('clipjump-rs.exe with UI access (unsigned)', $UiAccessExe),
    @("clipjump-rs-setup-$version.exe", $setup),
    @("$name.zip", $zip)
)
$table = @('| File | Size |', '|---|---|')
foreach ($r in $rows) {
    if (Test-Path $r[1]) {
        $len = (Get-Item $r[1]).Length
        $table += '| {0} | {1:N1} KB ({2:N0} B) |' -f $r[0], ($len / 1024), $len
    } else {
        $table += '| {0} | missing |' -f $r[0]
    }
}
$table | ForEach-Object { Write-Host $_ }
if ($env:GITHUB_STEP_SUMMARY) {
    $summary = @("### Sizes of $version", '') + $table + @('', 'Compare with the Size table in README.md.')
    Add-Content -Path $env:GITHUB_STEP_SUMMARY -Value $summary -Encoding UTF8
}
Write-Host "Packed in $dist"

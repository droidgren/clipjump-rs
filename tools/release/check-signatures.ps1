<#
.SYNOPSIS
Checks that the portable exe and the setup are signed.

.DESCRIPTION
Run after signing and before package.ps1. For a release, both files must have
a signature Windows accepts (status Valid) with a timestamp, so that it stays
valid after the certificate expires. The UI-access exe isn't checked: the
setup signs it on the computer it is installed on.

.PARAMETER Test
For SignPath's test certificate, which Windows doesn't trust: only check that
the files are signed and unchanged since.

.EXAMPLE
powershell -ExecutionPolicy Bypass -File tools\release\check-signatures.ps1
#>
[CmdletBinding()]
param(
    [switch]$Test
)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path

$cargoToml = Get-Content (Join-Path $repo 'Cargo.toml') -Raw
if ($cargoToml -notmatch '(?m)^version\s*=\s*"([^"]+)"') { throw 'No version in Cargo.toml' }
$version = $Matches[1]

$failed = $false
foreach ($f in 'target\release\clipjump-rs.exe', "target\installer\clipjump-rs-setup-$version.exe") {
    $path = Join-Path $repo $f
    if (-not (Test-Path $path)) { throw "$path is missing: build it first." }
    $sig = Get-AuthenticodeSignature -LiteralPath $path
    $problem = $null
    if (-not $sig.SignerCertificate) {
        $problem = 'not signed'
    } elseif ($sig.Status -eq 'HashMismatch') {
        $problem = 'changed after it was signed'
    } elseif (-not $Test) {
        if ($sig.Status -ne 'Valid') { $problem = "$($sig.Status): $($sig.StatusMessage)" }
        elseif (-not $sig.TimeStamperCertificate) { $problem = 'no timestamp' }
    }
    if ($problem) {
        Write-Host "FAIL ${f}: $problem"
        $failed = $true
    } else {
        Write-Host "OK   ${f}: $($sig.Status), signed by $($sig.SignerCertificate.Subject)"
    }
}
if ($failed) { exit 1 }

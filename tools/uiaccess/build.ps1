<#
.SYNOPSIS
Builds the installed variant of Clipjump Rust and signs it (PLAN.md section 3, v0.6).

.DESCRIPTION
The installed variant is clipjump-rs.exe built with the "uiaccess" feature:
its manifest asks for UI access, which lets paste mode work in programs
running as administrator. Windows starts such an exe only if it is signed
with a certificate this computer trusts and it is in a protected folder such
as Program Files. install.ps1 does those two steps, as administrator.

Run this script as yourself, not as administrator. It:
1. finds or makes a code-signing certificate in your own certificate store
   (Cert:\CurrentUser\My, "CN=Clipjump Rust local code signing"). Its private
   key can't be exported and never leaves the store;
2. builds the release exe with the uiaccess feature, in a separate target
   folder, so the portable target\release\clipjump-rs.exe stays as it is;
3. signs the exe with that certificate (SHA-256, no timestamp: nothing is
   sent anywhere; the signature is valid until the certificate expires);
4. writes clipjump-rs.exe and clipjump-rs-signing.cer (the certificate
   without its key) to -OutDir.

.PARAMETER OutDir
Where the signed exe and the certificate go. Default: target\uiaccess.

.PARAMETER TargetDir
Cargo's target folder for this build. Default: a folder in %TEMP%, since a
release build takes several hundred MB.

.EXAMPLE
powershell -ExecutionPolicy Bypass -File tools\uiaccess\build.ps1
#>
[CmdletBinding()]
param(
    [string]$OutDir,
    [string]$TargetDir
)

$ErrorActionPreference = 'Stop'
# Windows PowerShell 5.1 has no $PSScriptRoot yet in parameter defaults.
. (Join-Path $PSScriptRoot 'common.ps1')
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
if (-not $OutDir) { $OutDir = Join-Path $repo 'target\uiaccess' }
if (-not $TargetDir) { $TargetDir = Join-Path $env:TEMP 'clipjump-rs-uiaccess-target' }

# 1. The certificate.
$cert = Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert |
    Where-Object { $_.Subject -eq $CertSubject -and $_.HasPrivateKey -and $_.NotAfter -gt (Get-Date).AddDays(30) } |
    Sort-Object NotAfter -Descending | Select-Object -First 1
if ($cert) {
    Write-Host "Signing certificate: $($cert.Thumbprint), valid until $($cert.NotAfter.ToString('yyyy-MM-dd'))"
} else {
    Write-Host "Making a signing certificate in your certificate store ($CertSubject)..."
    $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject $CertSubject `
        -FriendlyName 'Clipjump Rust local code signing' `
        -CertStoreLocation Cert:\CurrentUser\My -KeyExportPolicy NonExportable `
        -KeyAlgorithm RSA -KeyLength 3072 -HashAlgorithm SHA256 `
        -TextExtension @('2.5.29.19={critical}{text}ca=0') `
        -NotAfter (Get-Date).AddYears(10)
    Write-Host "Made $($cert.Thumbprint), valid until $($cert.NotAfter.ToString('yyyy-MM-dd'))"
}

# 2. The build.
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    $env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
}
Write-Host "Building with the uiaccess feature in $TargetDir..."
Push-Location $repo
try {
    & cargo build --release --features uiaccess --target-dir $TargetDir
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }
} finally {
    Pop-Location
}
$built = Join-Path $TargetDir 'release\clipjump-rs.exe'
if (-not (Test-UiAccessManifest $built)) { throw "$built doesn't ask for UI access: was it built with --features uiaccess?" }

# 3 and 4. Copy, sign and export.
New-Item -ItemType Directory -Force $OutDir | Out-Null
$OutDir = (Resolve-Path $OutDir).Path
$exe = Join-Path $OutDir 'clipjump-rs.exe'
$cer = Join-Path $OutDir $CertFileName
Copy-Item $built $exe -Force
& (Find-SignTool) sign /sha1 $cert.Thumbprint /s My /fd SHA256 /d 'Clipjump Rust' $exe
if ($LASTEXITCODE -ne 0) { throw "signtool failed ($LASTEXITCODE)" }
Export-Certificate -Cert $cert -FilePath $cer -Force | Out-Null

$sig = Get-AuthenticodeSignature $exe
if ($sig.SignerCertificate.Thumbprint -ne $cert.Thumbprint) { throw "$exe is not signed with $($cert.Thumbprint)" }

Write-Host ''
Write-Host "Done: $exe"
Write-Host "      $cer"
Write-Host ''
Write-Host 'Next, install it: open PowerShell as administrator and run'
Write-Host "  powershell -ExecutionPolicy Bypass -File `"$(Join-Path $PSScriptRoot 'install.ps1')`" -From `"$OutDir`""

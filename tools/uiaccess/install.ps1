#Requires -RunAsAdministrator
<#
.SYNOPSIS
Installs the installed variant of Clipjump Rust, made by build.ps1 (PLAN.md section 3, v0.6).

.DESCRIPTION
Run in PowerShell started as administrator. It:
1. checks that clipjump-rs.exe asks for UI access and is signed with the
   certificate next to it, and that the certificate is the local
   code-signing certificate build.ps1 makes (not a certificate authority);
2. trusts that certificate on this computer: adds it to the computer's
   Trusted Root Certification Authorities (Cert:\LocalMachine\Root),
   replacing an older one of the same name. Windows needs this to start an
   exe that asks for UI access. Check first that your organization allows it;
3. copies the exe (and LICENSE and NOTICE) to -InstallDir, by default
   C:\Program Files\Clipjump Rust, which only administrators can change;
4. adds "Clipjump Rust" to the Start menu for all users.
Running it again updates the installed copy. Exit Clipjump Rust first.

.PARAMETER From
The folder build.ps1 wrote to. Default: target\uiaccess.

.PARAMETER InstallDir
Where to install. It must be in a protected folder: Program Files, or
Windows\System32.
#>
[CmdletBinding()]
param(
    [string]$From,
    [string]$InstallDir
)

$ErrorActionPreference = 'Stop'
# Windows PowerShell 5.1 has no $PSScriptRoot yet in parameter defaults.
. (Join-Path $PSScriptRoot 'common.ps1')
if (-not $From) { $From = Join-Path $PSScriptRoot '..\..\target\uiaccess' }
if (-not $InstallDir) { $InstallDir = $DefaultInstallDir }

$exe = Join-Path $From 'clipjump-rs.exe'
$cer = Join-Path $From $CertFileName
foreach ($f in $exe, $cer) {
    if (-not (Test-Path $f)) { throw "$f is missing. Run build.ps1 first (as yourself, not as administrator)." }
}

# 1. Checks.
if (-not (Test-UiAccessManifest $exe)) { throw "$exe doesn't ask for UI access: build it with build.ps1." }
$cert = New-Object System.Security.Cryptography.X509Certificates.X509Certificate2 -ArgumentList (Resolve-Path $cer).Path
if ($cert.Subject -ne $CertSubject) { throw "$cer is not the Clipjump Rust signing certificate (its subject is $($cert.Subject))." }
$bc = $cert.Extensions | Where-Object { $_ -is [System.Security.Cryptography.X509Certificates.X509BasicConstraintsExtension] }
if (-not $bc -or $bc.CertificateAuthority) { throw "$cer could act as a certificate authority; it is not trusted." }
$eku = $cert.Extensions | Where-Object { $_ -is [System.Security.Cryptography.X509Certificates.X509EnhancedKeyUsageExtension] }
if (-not $eku -or @($eku.EnhancedKeyUsages | ForEach-Object Value) -notcontains '1.3.6.1.5.5.7.3.3') {
    throw "$cer is not a code-signing certificate."
}
$sig = Get-AuthenticodeSignature $exe
if ($sig.SignerCertificate.Thumbprint -ne $cert.Thumbprint) { throw "$exe is not signed with $cer." }

$running = Get-Process clipjump-rs -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -and $_.Path.StartsWith($InstallDir, [StringComparison]::OrdinalIgnoreCase) }
if ($running) { throw 'The installed Clipjump Rust is running. Exit it (tray menu > Exit), then run this again.' }

# 2. Trust the certificate.
$root = 'Cert:\LocalMachine\Root'
foreach ($old in Get-ChildItem $root | Where-Object { $_.Subject -eq $CertSubject -and $_.Thumbprint -ne $cert.Thumbprint }) {
    Write-Host "Removing an older Clipjump Rust certificate from the trusted roots: $($old.Thumbprint)"
    Remove-Item $old.PSPath
}
if (Test-Path (Join-Path $root $cert.Thumbprint)) {
    Write-Host "The certificate is already trusted: $($cert.Thumbprint)"
} else {
    Write-Host "Trusting the certificate on this computer: $($cert.Thumbprint)"
    Import-Certificate -FilePath $cer -CertStoreLocation $root | Out-Null
}

# 3. Copy.
New-Item -ItemType Directory -Force $InstallDir | Out-Null
$target = Join-Path $InstallDir 'clipjump-rs.exe'
Copy-Item $exe $target -Force
foreach ($doc in 'LICENSE', 'NOTICE') {
    $p = Join-Path $PSScriptRoot "..\..\$doc"
    if (Test-Path $p) { Copy-Item $p (Join-Path $InstallDir "$doc.txt") -Force }
}
$status = (Get-AuthenticodeSignature $target).Status
if ($status -ne 'Valid') { Write-Warning "Windows doesn't accept the installed exe's signature ($status): it won't start." }

# 4. Start menu.
$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut($ShortcutPath)
$link.TargetPath = $target
$link.WorkingDirectory = $InstallDir
$link.Description = 'Clipjump Rust clipboard manager'
$link.Save()

Write-Host ''
Write-Host "Installed: $target"
Write-Host "Start menu: $ShortcutPath"
Write-Host ''
Write-Host 'Next, as yourself:'
Write-Host ' - Exit the portable Clipjump Rust if it is running (only one copy runs at a time).'
Write-Host ' - The installed copy keeps its settings and clips in %APPDATA%\clipjump-rs. To keep using the'
Write-Host '   portable copy''s, copy its clipjump-rs.toml and data folder there while neither copy runs.'
Write-Host ' - Start Clipjump Rust from the Start menu. To start it at logon, turn on Run at startup in its'
Write-Host '   tray menu: that points the startup entry at the installed copy.'

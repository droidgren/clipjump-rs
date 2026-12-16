#Requires -RunAsAdministrator
<#
.SYNOPSIS
Removes what install.ps1 added: the installed Clipjump Rust, its Start menu
shortcut, and the trust in its signing certificate.

.DESCRIPTION
Run in PowerShell started as administrator. Exit Clipjump Rust first, and
turn off its Run at startup, or the logon entry will point at a missing exe.

Left alone, since they belong to your own account: your settings and clips
in %APPDATA%\clipjump-rs, and the signing certificate in your own
certificate store. To delete that certificate, run as yourself:
  Get-ChildItem Cert:\CurrentUser\My | Where-Object Subject -eq 'CN=Clipjump Rust local code signing' | Remove-Item

.PARAMETER InstallDir
The folder install.ps1 installed to.

.PARAMETER KeepCertificate
Keep trusting the certificate (to install a new build later without asking
again).
#>
[CmdletBinding()]
param(
    [string]$InstallDir,
    [switch]$KeepCertificate
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'common.ps1')
if (-not $InstallDir) { $InstallDir = $DefaultInstallDir }

$running = Get-Process clipjump-rs -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -and $_.Path.StartsWith($InstallDir, [StringComparison]::OrdinalIgnoreCase) }
if ($running) { throw 'The installed Clipjump Rust is running. Exit it (tray menu > Exit), then run this again.' }

if (Test-Path $ShortcutPath) {
    Remove-Item $ShortcutPath
    Write-Host "Removed $ShortcutPath"
}
if (Test-Path $InstallDir) {
    foreach ($f in 'clipjump-rs.exe', 'LICENSE.txt', 'NOTICE.txt') {
        $p = Join-Path $InstallDir $f
        if (Test-Path $p) { Remove-Item $p }
    }
    if (-not (Get-ChildItem $InstallDir -Force)) {
        Remove-Item $InstallDir
        Write-Host "Removed $InstallDir"
    } else {
        Write-Warning "Removed Clipjump Rust from $InstallDir, but other files are in it, so the folder stays."
    }
}
if (-not $KeepCertificate) {
    foreach ($c in Get-ChildItem Cert:\LocalMachine\Root | Where-Object Subject -eq $CertSubject) {
        Remove-Item $c.PSPath
        Write-Host "No longer trusted: $($c.Thumbprint)"
    }
}

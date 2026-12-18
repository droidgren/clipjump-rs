# Signs the copy of Clipjump Rust installed for all users (PLAN.md section 3,
# v0.7, and decision 21). Part of the setup; not meant to be run by hand.
#
# Windows starts an exe that asks for UI access only if it is signed with a
# certificate the computer trusts. So the setup, running as administrator,
# makes a certificate on this computer, signs the exe with it, trusts the
# certificate (without its key) and then deletes the certificate and its key.
# Nothing else can ever be signed with a certificate this computer trusts.
#
# The setup runs it with Windows PowerShell 5.1 as
#   powershell -NoProfile -NonInteractive -Command "Invoke-Expression (Get-Content -Raw -LiteralPath $env:CJRS_SCRIPT)"
# which the execution policy doesn't apply to. Inputs are environment variables:
#   CJRS_PHASE  sign     make the certificate, sign CJRS_EXE, trust the
#                        certificate and delete its key
#               cleanup  stop trusting older Clipjump Rust certificates: all
#                        but CJRS_KEEP, and M9's
#               remove   stop trusting every Clipjump Rust certificate
#                        (uninstall)
#   CJRS_EXE    the exe to sign (sign)
#   CJRS_KEEP   the thumbprint to keep trusting (cleanup)
# It prints one line, "OK [thumbprint]" or "ERROR: <what went wrong>", and
# exits with 0 or 1.

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$Subject = 'CN=Clipjump Rust (this computer)'
# The certificate M9's tools\uiaccess\install.ps1 trusted.
$M9Subject = 'CN=Clipjump Rust local code signing'
$My = 'Cert:\LocalMachine\My'
# The stores by name, for X509Store. The Cert: drive isn't used to find or
# delete certificates: on a computer where nothing has used LocalMachine\My
# before, it doesn't see the certificate New-SelfSignedCertificate has just
# made there, so deleting it by its Cert: path fails (and a search by the
# drive finds nothing, which would leave the key behind).
$MyName = 'My'
$RootName = 'Root'

function Stop-WithError([string]$Why) {
    Write-Output "ERROR: $Why"
    exit 1
}

if ($ExecutionContext.SessionState.LanguageMode -ne 'FullLanguage') {
    Stop-WithError "PowerShell runs in $($ExecutionContext.SessionState.LanguageMode) mode on this computer (application control), so the setup can't sign Clipjump Rust."
}

function Open-Store([string]$Name, [string]$Mode) {
    $store = New-Object System.Security.Cryptography.X509Certificates.X509Store -ArgumentList $Name, 'LocalMachine'
    $store.Open($Mode)
    $store
}

# How many certificates in a LocalMachine store match $Which.
function Get-CertificateCount([string]$Name, [scriptblock]$Which) {
    $store = Open-Store $Name 'ReadOnly'
    try { @($store.Certificates | Where-Object $Which).Count } finally { $store.Close() }
}

# Deletes a certificate's private key: a CNG key (what
# New-SelfSignedCertificate makes) or an older CryptoAPI one.
function Remove-PrivateKey($Cert) {
    if (-not $Cert.HasPrivateKey) { return }
    $rsa = [System.Security.Cryptography.X509Certificates.RSACertificateExtensions]::GetRSAPrivateKey($Cert)
    if ($rsa -is [System.Security.Cryptography.RSACng]) {
        $rsa.Key.Delete()
    } elseif ($rsa -is [System.Security.Cryptography.RSACryptoServiceProvider]) {
        $rsa.PersistKeyInCsp = $false
        $rsa.Clear()
    } else {
        throw "The key of $($Cert.Subject) is of a kind this setup can't delete."
    }
}

# Certificates of ours in a LocalMachine store; -DeleteKey also deletes a
# private key.
function Remove-Certificates([string]$Name, [scriptblock]$Which, [switch]$DeleteKey) {
    $store = Open-Store $Name 'ReadWrite'
    try {
        foreach ($c in @($store.Certificates | Where-Object $Which)) {
            if ($DeleteKey) { Remove-PrivateKey $c }
            $store.Remove($c)
        }
    } finally {
        $store.Close()
    }
}

function Add-TrustedRoot($Cert) {
    $public = New-Object System.Security.Cryptography.X509Certificates.X509Certificate2 -ArgumentList (, $Cert.RawData)
    $store = Open-Store $RootName 'ReadWrite'
    try { $store.Add($public) } finally { $store.Close() }
}

switch ($env:CJRS_PHASE) {
    'sign' {
        $exe = $env:CJRS_EXE
        if (-not $exe -or -not (Test-Path -LiteralPath $exe)) { Stop-WithError "There is no exe to sign: $exe" }
        $cert = $null
        try {
            # Left over from a run that was interrupted.
            Remove-Certificates $MyName { $_.Subject -eq $Subject } -DeleteKey

            # An end entity for code signing only (basic constraints CA=false,
            # critical), so trusting it can't make it a certificate authority.
            # Signatures have no timestamp (nothing is sent anywhere), so they
            # are valid as long as the certificate: 50 years. Each update
            # makes a new one.
            $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject $Subject `
                -FriendlyName 'Clipjump Rust (this computer)' -CertStoreLocation $My `
                -KeyExportPolicy NonExportable -KeyAlgorithm RSA -KeyLength 3072 -HashAlgorithm SHA256 `
                -TextExtension @('2.5.29.19={critical}{text}ca=0') -NotAfter (Get-Date).AddYears(50)

            $sig = Set-AuthenticodeSignature -LiteralPath $exe -Certificate $cert -HashAlgorithm SHA256
            if (-not $sig.SignerCertificate -or $sig.SignerCertificate.Thumbprint -ne $cert.Thumbprint) {
                throw "Signing failed: $($sig.StatusMessage)"
            }
            Add-TrustedRoot $cert

            # Destroy the key: nothing else can be signed with it.
            $t = $cert.Thumbprint
            Remove-Certificates $MyName { $_.Thumbprint -eq $t } -DeleteKey
            if ((Get-CertificateCount $MyName { $_.Subject -eq $Subject }) -ne 0) {
                throw "The signing certificate could not be deleted from $My."
            }
            if ((Get-CertificateCount $RootName { $_.Thumbprint -eq $t }) -ne 1) {
                throw 'The certificate is not among the trusted roots.'
            }

            $status = (Get-AuthenticodeSignature -LiteralPath $exe).Status
            if ($status -ne 'Valid') { throw "Windows doesn't accept the signature ($status)." }
            Write-Output "OK $($cert.Thumbprint)"
            exit 0
        } catch {
            $why = $_.Exception.Message
            # Undo: no key and no new trust are left behind.
            if ($cert) {
                $t = $cert.Thumbprint
                try { Remove-Certificates $MyName { $_.Thumbprint -eq $t } -DeleteKey } catch {}
                try { Remove-Certificates $RootName { $_.Thumbprint -eq $t } } catch {}
            }
            Stop-WithError $why
        }
    }
    'cleanup' {
        $keep = $env:CJRS_KEEP
        try {
            Remove-Certificates $RootName { ($_.Subject -eq $Subject -and $_.Thumbprint -ne $keep) -or $_.Subject -eq $M9Subject }
        } catch {
            Stop-WithError $_.Exception.Message
        }
        Write-Output 'OK'
        exit 0
    }
    'remove' {
        try {
            Remove-Certificates $MyName { $_.Subject -eq $Subject } -DeleteKey
            Remove-Certificates $RootName { $_.Subject -eq $Subject -or $_.Subject -eq $M9Subject }
        } catch {
            Stop-WithError $_.Exception.Message
        }
        Write-Output 'OK'
        exit 0
    }
    default {
        Stop-WithError "Unknown phase: $($env:CJRS_PHASE)"
    }
}

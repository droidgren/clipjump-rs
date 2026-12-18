<#
.SYNOPSIS
Tests the setup's silent install, update and uninstall in Windows Sandbox
(docs/manual-tests.md, M10).

.DESCRIPTION
On this computer, run it with -Prepare <folder> (a folder on C:, since Windows
Sandbox can't map a drive whose root denies SYSTEM). It copies the newest
setup from target\installer and this script to <folder>\in, makes
<folder>\out, and writes <folder>\installer.wsb. Open that file to start the
sandbox (only one sandbox runs at a time). The sandbox runs the tests, writes
<folder>\out\results.txt plus logs, and shuts itself down.

In the sandbox (no -Prepare) it runs:
- just for me, as a basic user (runas /trustlevel): install, start, update
  while running (--exit), --exit, uninstall with /DeleteData;
- for all users, as administrator: install and uninstall on the fresh
  computer (before anything has used LocalMachine\My), then install over a
  planted M9 certificate,
  start, update while running, uninstall; a folder outside Program Files and
  /CurrentUser while elevated are refused.
Clipjump Rust never touches the computer's clipboard there: clipboard
redirection is off.
#>
[CmdletBinding()]
param(
    [string]$Prepare
)

$ErrorActionPreference = 'Stop'

if ($Prepare) {
    $repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
    $setup = Get-ChildItem (Join-Path $repo 'target\installer') -Filter 'clipjump-rs-setup-*.exe' |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $setup) { throw 'No setup in target\installer: run tools\installer\build.ps1 first.' }
    $in = Join-Path $Prepare 'in'
    $out = Join-Path $Prepare 'out'
    foreach ($d in $in, $out) {
        if (Test-Path $d) { Remove-Item -Recurse -Force $d }
        New-Item -ItemType Directory -Force $d | Out-Null
    }
    Copy-Item $setup.FullName (Join-Path $in 'setup.exe')
    Copy-Item $PSCommandPath $in
    $wsb = Join-Path $Prepare 'installer.wsb'
    @"
<Configuration>
  <Networking>Disable</Networking>
  <ClipboardRedirection>Disable</ClipboardRedirection>
  <MappedFolders>
    <MappedFolder><HostFolder>$in</HostFolder><SandboxFolder>C:\cjrs-in</SandboxFolder><ReadOnly>true</ReadOnly></MappedFolder>
    <MappedFolder><HostFolder>$out</HostFolder><SandboxFolder>C:\cjrs-out</SandboxFolder><ReadOnly>false</ReadOnly></MappedFolder>
  </MappedFolders>
  <LogonCommand>
    <Command>powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\cjrs-in\test-installer.ps1</Command>
  </LogonCommand>
</Configuration>
"@ | Set-Content -Encoding UTF8 $wsb
    Write-Host "Setup: $($setup.Name)"
    Write-Host "Open $wsb to run the tests; results in $out\results.txt"
    return
}

# ---------------------------------------------------------------------------
# In the sandbox.

$ErrorActionPreference = 'Continue'
$Out = 'C:\cjrs-out'
$Results = Join-Path $Out 'results.txt'
$Setup = 'C:\setup.exe'
$UserDir = Join-Path $env:LOCALAPPDATA 'Programs\Clipjump Rust'
$MachineDir = Join-Path $env:ProgramFiles 'Clipjump Rust'
$UninstKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\clipjump-rs'
$Data = Join-Path $env:APPDATA 'clipjump-rs'
$UserLink = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\Clipjump Rust.lnk'
$MachineLink = Join-Path $env:ProgramData 'Microsoft\Windows\Start Menu\Programs\Clipjump Rust.lnk'
$Subject = 'CN=Clipjump Rust (this computer)'
$M9Subject = 'CN=Clipjump Rust local code signing'
$script:failed = 0

function Note([string]$s) { Add-Content -Path $Results -Value $s }
function Check([string]$Name, [bool]$Ok, [string]$Detail = '') {
    if (-not $Ok) { $script:failed++ }
    Note ('{0} {1}{2}' -f $(if ($Ok) { 'PASS' } else { 'FAIL' }), $Name, $(if ($Detail) { " ($Detail)" } else { '' }))
}

# Runs a command line as a basic user (no administrator token), waits, and
# returns its exit code.
$script:n = 0
function Invoke-AsUser([string]$CommandLine, [int]$TimeoutS = 30) {
    $script:n++
    # A basic user can't write to C:\, but to C:\Users\Public.
    $rc = "C:\Users\Public\cjrs-rc$($script:n).txt"
    $cmd = "C:\Users\Public\cjrs-run$($script:n).cmd"
    # The redirection goes first: in "echo 0> file", cmd takes the 0 for a handle.
    Set-Content -Encoding ASCII $cmd "@>`"$rc.start`" echo started`r`n@$CommandLine`r`n@>`"$rc`" echo %ERRORLEVEL%"
    & runas.exe /trustlevel:0x20000 "cmd /c $cmd" | Out-Null
    $deadline = (Get-Date).AddSeconds($TimeoutS)
    # cmd creates the file before it writes the number.
    while ((Get-Date) -lt $deadline) {
        $text = if (Test-Path $rc) { Get-Content $rc -Raw -ErrorAction SilentlyContinue } else { $null }
        if ($text -and $text.Trim() -match '^-?\d+$') { return [int]$text.Trim() }
        Start-Sleep -Milliseconds 250
    }
    $started = Test-Path "$rc.start"
    return "timeout (the command started: $started)"
}

# Starts a program as a basic user without waiting.
function Start-AsUser([string]$CommandLine) {
    $script:n++
    $cmd = "C:\Users\Public\cjrs-run$($script:n).cmd"
    Set-Content -Encoding ASCII $cmd "@start `"`" $CommandLine"
    & runas.exe /trustlevel:0x20000 "cmd /c $cmd" | Out-Null
}

function Invoke-Elevated([string]$Exe, [string]$Arguments) {
    $p = Start-Process $Exe -ArgumentList $Arguments -Wait -PassThru
    return $p.ExitCode
}

# Our certificates in a LocalMachine store ('Cert:\LocalMachine\My' or
# '...\Root'), read with X509Store: the Cert: drive can miss a certificate
# made since it was first used.
function Get-Ours([string]$Store, [string]$Which) {
    $s = New-Object System.Security.Cryptography.X509Certificates.X509Store -ArgumentList (Split-Path -Leaf $Store), 'LocalMachine'
    $s.Open('ReadOnly')
    try { @($s.Certificates | Where-Object { $_.Subject -eq $Which }) } finally { $s.Close() }
}

function Wait-Until([scriptblock]$Condition, [int]$TimeoutS = 20) {
    $deadline = (Get-Date).AddSeconds($TimeoutS)
    while ((Get-Date) -lt $deadline) {
        if (& $Condition) { return $true }
        Start-Sleep -Milliseconds 250
    }
    return [bool](& $Condition)
}

function Get-App { @(Get-Process clipjump-rs -ErrorAction SilentlyContinue) }

try {
    Set-Content -Path $Results -Value "Clipjump Rust setup tests, $(Get-Date -Format s)"
    Copy-Item 'C:\cjrs-in\setup.exe' $Setup
    $elevated = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole(
        [Security.Principal.WindowsBuiltInRole]::Administrator)
    Note "Windows $([Environment]::OSVersion.Version); elevated: $elevated"

    # --- Just for me ---------------------------------------------------------
    Note ''
    Note '== Just for me (basic user) =='
    $rc = Invoke-AsUser "$Setup /S /CurrentUser"
    Check 'install exit code 0' ($rc -eq 0) "$rc"
    foreach ($f in 'clipjump-rs.exe', 'LICENSE.txt', 'NOTICE.txt', 'clipjump-rs.installed', 'uninstall.exe') {
        Check "file $f" (Test-Path (Join-Path $UserDir $f))
    }
    $k = Get-ItemProperty "HKCU:\$UninstKey" -ErrorAction SilentlyContinue
    Check 'HKCU uninstall entry' ($k -and $k.DisplayName -eq 'Clipjump Rust' -and $k.InstallLocation -eq $UserDir) "$($k.DisplayVersion)"
    Check 'Start menu shortcut' (Test-Path $UserLink)
    Check 'no HKLM entry' (-not (Test-Path "HKLM:\$UninstKey"))

    $exe = Join-Path $UserDir 'clipjump-rs.exe'
    Start-AsUser "`"$exe`" --debug"
    Check 'app starts' (Wait-Until { (Get-App).Count -eq 1 -and (Test-Path (Join-Path $Data 'clipjump-rs.toml')) })
    Start-Sleep 2
    $log = Join-Path $Data 'data\clipjump-rs.log'
    Check 'app knows it is installed for you' ([bool](Select-String -Path $log -Pattern 'ForYou, mode AppData' -Quiet))

    $rc = Invoke-AsUser "$Setup /S"
    Check 'update while running: exit code 0' ($rc -eq 0) "$rc"
    Check 'update: the app was asked to exit' ([bool](Select-String -Path $log -Pattern 'asked to exit \(--exit\)' -Quiet))
    Check 'update: the app is gone' ((Get-App).Count -eq 0)
    Check 'update: still installed just for you' ((Test-Path (Join-Path $UserDir 'clipjump-rs.installed')) -and -not (Test-Path $MachineDir))

    Start-AsUser "`"$exe`" --debug"
    Check 'app starts again' (Wait-Until { (Get-App).Count -eq 1 })
    Start-Sleep 2
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $rc = Invoke-AsUser "`"$exe`" --exit"
    Check '--exit: exit code 0' ($rc -eq 0) "$rc, $($sw.ElapsedMilliseconds) ms"
    Check '--exit: the app is gone' ((Get-App).Count -eq 0)
    $rc = Invoke-AsUser "`"$exe`" --exit"
    Check '--exit with nothing running: 0' ($rc -eq 0) "$rc"

    # Run at startup pointing at the installed exe is removed by the uninstaller.
    New-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name 'clipjump-rs' -Value "`"$exe`"" -Force | Out-Null
    Copy-Item $log (Join-Path $Out 'user-app.log') -ErrorAction SilentlyContinue
    # As Settings > Apps runs it: the uninstaller copies itself to %TEMP% first.
    Invoke-AsUser "`"$UserDir\uninstall.exe`" /S /DeleteData" | Out-Null
    Check 'uninstall: folder gone' (Wait-Until { -not (Test-Path $UserDir) })
    Check 'uninstall: HKCU entry gone' (-not (Test-Path "HKCU:\$UninstKey"))
    Check 'uninstall: shortcut gone' (-not (Test-Path $UserLink))
    Check 'uninstall: data deleted (/DeleteData)' (-not (Test-Path $Data))
    $run = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -ErrorAction SilentlyContinue).'clipjump-rs'
    Check 'uninstall: Run entry removed' (-not $run) "$run"

    # --- For all users -------------------------------------------------------
    Note ''
    Note '== For all users (administrator) =='
    if (-not $elevated) {
        Note 'SKIPPED: the sandbox session is not elevated.'
    } else {
        # First, while nothing has used LocalMachine\My on this computer: up
        # to 0.10.0 the signing failed exactly then (the Cert: drive didn't
        # see the certificate it had just made), so a first install for all
        # users failed and a second one worked.
        $rc = Invoke-Elevated $Setup '/S /AllUsers'
        Check 'fresh computer: install exit code 0' ($rc -eq 0) "$rc"
        $sig = Get-AuthenticodeSignature (Join-Path $MachineDir 'clipjump-rs.exe')
        Check 'fresh computer: signature Valid' ($sig.Status -eq 'Valid') "$($sig.Status)"
        Check 'fresh computer: no key left' ((Get-Ours 'Cert:\LocalMachine\My' $Subject).Count -eq 0)
        Check 'fresh computer: one trusted root' ((Get-Ours 'Cert:\LocalMachine\Root' $Subject).Count -eq 1)
        $rc = Invoke-Elevated (Join-Path $MachineDir 'uninstall.exe') "/S _?=$MachineDir"
        Check 'fresh computer: uninstall exit code 0' ($rc -eq 0) "$rc"
        Check 'fresh computer: no trusted root after uninstall' ((Get-Ours 'Cert:\LocalMachine\Root' $Subject).Count -eq 0)
        # In place (_?=), the uninstaller can't delete itself.
        Remove-Item -Recurse -Force $MachineDir -ErrorAction SilentlyContinue

        $rc = Invoke-Elevated $Setup '/S /CurrentUser'
        Check 'elevated /CurrentUser refused (2)' ($rc -eq 2) "$rc"
        $rc = Invoke-Elevated $Setup '/S /AllUsers /D=C:\Elsewhere'
        Check 'folder outside Program Files refused (2)' ($rc -eq 2) "$rc"
        Check 'nothing in C:\Elsewhere' (-not (Test-Path 'C:\Elsewhere\clipjump-rs.exe'))
        Check 'no key left after the refusal' ((Get-Ours 'Cert:\LocalMachine\My' $Subject).Count -eq 0)

        # A certificate as M9's install.ps1 trusted it.
        $m9 = New-SelfSignedCertificate -Type CodeSigningCert -Subject $M9Subject -CertStoreLocation Cert:\LocalMachine\My
        $cer = 'C:\m9.cer'
        Export-Certificate -Cert $m9 -FilePath $cer | Out-Null
        Import-Certificate -FilePath $cer -CertStoreLocation Cert:\LocalMachine\Root | Out-Null
        Remove-Item $m9.PSPath -DeleteKey
        Check 'planted the M9 root' ((Get-Ours 'Cert:\LocalMachine\Root' $M9Subject).Count -eq 1)

        $rc = Invoke-Elevated $Setup '/S /AllUsers'
        Check 'install exit code 0' ($rc -eq 0) "$rc"
        foreach ($f in 'clipjump-rs.exe', 'LICENSE.txt', 'NOTICE.txt', 'uninstall.exe') {
            Check "file $f" (Test-Path (Join-Path $MachineDir $f))
        }
        Check 'no marker file' (-not (Test-Path (Join-Path $MachineDir 'clipjump-rs.installed')))
        $k = Get-ItemProperty "HKLM:\$UninstKey" -ErrorAction SilentlyContinue
        Check 'HKLM uninstall entry' ($k -and $k.InstallLocation -eq $MachineDir) "$($k.DisplayVersion)"
        Check 'Start menu shortcut for all users' (Test-Path $MachineLink)
        $mexe = Join-Path $MachineDir 'clipjump-rs.exe'
        $sig = Get-AuthenticodeSignature $mexe
        Check 'signature Valid' ($sig.Status -eq 'Valid') "$($sig.Status) $($sig.SignerCertificate.Subject)"
        Check 'no key: LocalMachine\My has no Clipjump Rust certificate' ((Get-Ours 'Cert:\LocalMachine\My' $Subject).Count -eq 0)
        $roots = Get-Ours 'Cert:\LocalMachine\Root' $Subject
        Check 'exactly one trusted root' ($roots.Count -eq 1) "$($roots.Count)"
        Check 'the M9 root is gone' ((Get-Ours 'Cert:\LocalMachine\Root' $M9Subject).Count -eq 0)
        $first = if ($roots.Count -ge 1) { $roots[0].Thumbprint } else { '' }
        if ($roots.Count -ge 1) {
            $r = $roots[0]
            $bc = $r.Extensions | Where-Object { $_ -is [System.Security.Cryptography.X509Certificates.X509BasicConstraintsExtension] }
            Check 'root is not a CA' ($bc -and -not $bc.CertificateAuthority)
            Check 'root has no private key' (-not $r.HasPrivateKey)
            Note "  root valid until $($r.NotAfter.ToString('yyyy-MM-dd')), thumbprint $($r.Thumbprint)"
        }

        # The UI-access exe starts only if Windows accepts it (ShellExecute).
        Start-Process $mexe -ArgumentList '--debug'
        Check 'the UI-access app starts' (Wait-Until { (Get-App).Count -eq 1 })
        Start-Sleep 3
        $log = Join-Path $Data 'data\clipjump-rs.log'
        Check 'app knows it is installed for all users' ([bool](Select-String -Path $log -Pattern 'ForAllUsers, mode AppData' -Quiet))
        $ua = Select-String -Path $log -Pattern 'UI access: \w+' | Select-Object -First 1
        Note "  log: $($ua.Line)"

        $rc = Invoke-Elevated $Setup '/S'
        Check 'update while running: exit code 0' ($rc -eq 0) "$rc"
        Check 'update: the app is gone' ((Get-App).Count -eq 0)
        $roots = Get-Ours 'Cert:\LocalMachine\Root' $Subject
        Check 'update: exactly one trusted root, a new one' ($roots.Count -eq 1 -and $roots[0].Thumbprint -ne $first) "$($roots.Count)"
        Check 'update: signature Valid' ((Get-AuthenticodeSignature $mexe).Status -eq 'Valid')
        Check 'update: still no key' ((Get-Ours 'Cert:\LocalMachine\My' $Subject).Count -eq 0)
        Copy-Item $log (Join-Path $Out 'machine-app.log') -ErrorAction SilentlyContinue

        # In place (_?=) so its exit code can be read.
        $rc = Invoke-Elevated (Join-Path $MachineDir 'uninstall.exe') "/S _?=$MachineDir"
        Check 'uninstall exit code 0' ($rc -eq 0) "$rc"
        Check 'uninstall: exe gone' (-not (Test-Path $mexe))
        Check 'uninstall: HKLM entry gone' (-not (Test-Path "HKLM:\$UninstKey"))
        Check 'uninstall: shortcut gone' (-not (Test-Path $MachineLink))
        Check 'uninstall: no trusted root' ((Get-Ours 'Cert:\LocalMachine\Root' $Subject).Count -eq 0)
        Check 'uninstall: data kept (no /DeleteData)' (Test-Path $Data)
    }
} catch {
    $script:failed++
    Note "FAIL exception: $_ $($_.InvocationInfo.PositionMessage)"
} finally {
    Note ''
    Note "$($script:failed) failed"
    Note 'END'
    Stop-Computer -Force
}

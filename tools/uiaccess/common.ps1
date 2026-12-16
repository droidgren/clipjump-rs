# Shared by build.ps1, install.ps1 and uninstall.ps1 (dot-sourced).

# The local code-signing certificate (build.ps1 makes it; install.ps1 trusts it).
$CertSubject = 'CN=Clipjump Rust local code signing'
$CertFileName = 'clipjump-rs-signing.cer'

# Where install.ps1 puts the exe, and its Start menu shortcut (all users).
$DefaultInstallDir = Join-Path $env:ProgramFiles 'Clipjump Rust'
$ShortcutPath = Join-Path $env:ProgramData 'Microsoft\Windows\Start Menu\Programs\Clipjump Rust.lnk'

# True if the exe's embedded manifest asks for UI access.
function Test-UiAccessManifest([string]$Path) {
    $text = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($Path))
    return $text.Contains('uiAccess="true"')
}

# The newest x64 signtool.exe of the installed Windows SDKs.
function Find-SignTool {
    $kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    $tool = Get-ChildItem -Path $kits -Filter signtool.exe -Recurse -ErrorAction SilentlyContinue |
        Where-Object { $_.Directory.Name -eq 'x64' } |
        Sort-Object { $v = $null; if ([version]::TryParse($_.Directory.Parent.Name, [ref]$v)) { $v } else { [version]'0.0' } } -Descending |
        Select-Object -First 1
    if (-not $tool) { throw "signtool.exe not found under $kits. Install a Windows SDK (it comes with the VS Build Tools)." }
    return $tool.FullName
}

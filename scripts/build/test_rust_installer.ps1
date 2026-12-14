# Exercise only the isolated Rust Preview installer on a Windows runner.
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'test_rust_gui.ps1')
$root = Join-Path $env:RUNNER_TEMP ("multifora-install-" + [guid]::NewGuid())
$destination = Join-Path $root 'application'
$profile = Join-Path $root 'persistent-profile'
New-Item -ItemType Directory -Path $profile -Force | Out-Null
$sentinel = Join-Path $profile 'user-data.txt'
Set-Content -LiteralPath $sentinel -Value 'preserve user data'
$installers = @(Get-ChildItem 'dist/rust-migration/installer/Multifora-Rust-Preview-Setup-*.exe')
if ($installers.Count -ne 1) { throw 'Expected exactly one preview installer' }
$installer = $installers[0].FullName
function Run-Checked([string]$File, [string[]]$Arguments, [int]$TimeoutMs) {
    $proc = Start-Process -FilePath $File -ArgumentList $Arguments -PassThru
    $null = $proc.Handle
    if (-not $proc.WaitForExit($TimeoutMs)) {
        Stop-Process -Id $proc.Id -Force
        throw "Timed out: $File"
    }
    if ($proc.ExitCode -ne 0) { throw "Exit code $($proc.ExitCode): $File" }
}
function Assert-Preserved {
    if ((Get-Content -LiteralPath $sentinel -Raw).Trim() -ne 'preserve user data') {
        throw 'User data changed or disappeared'
    }
}
function Install-Preview {
    Run-Checked $installer @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/TASKS=',('/DIR="' + $destination + '"'),('/LOG="' + (Join-Path $root 'install.log') + '"')) 180000
    if (-not (Test-Path -LiteralPath (Join-Path $destination 'Multifora.exe'))) { throw 'Missing installed EXE' }
    if ((Get-Content -LiteralPath (Join-Path $destination 'rust-release-channel.txt') -Raw).Trim() -ne 'preview') { throw 'Incorrect release channel' }
    Assert-Preserved
}
function Smoke-Installed([string]$Name) {
    $exe = Join-Path $destination 'Multifora.exe'
    $testProfile = Join-Path $root $Name
    $oldPath = $env:PATH
    $oldPythonHome = $env:PYTHONHOME
    $oldPythonPath = $env:PYTHONPATH
    try {
        # The installed GUI must run without access to runner Python via PATH.
        $env:PATH = "$env:SystemRoot\System32;$env:SystemRoot"
        $env:PYTHONHOME = ''
        $env:PYTHONPATH = ''
        if (Get-Command python.exe -ErrorAction SilentlyContinue) { throw 'Python remains on the restricted PATH' }
        Invoke-RustGuiTest $exe $testProfile
    } finally {
        $env:PATH = $oldPath
        $env:PYTHONHOME = $oldPythonHome
        $env:PYTHONPATH = $oldPythonPath
    }
}
function Uninstall-Preview {
    $uninstaller = @(Get-ChildItem -LiteralPath $destination -Filter 'unins*.exe')
    if ($uninstaller.Count -ne 1) { throw 'Expected exactly one preview uninstaller' }
    Run-Checked $uninstaller[0].FullName @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART') 180000
    if (Test-Path -LiteralPath (Join-Path $destination 'Multifora.exe')) { throw 'Uninstall left the executable' }
    Assert-Preserved
}
try {
    Install-Preview
    Smoke-Installed 'first-launch'
    Uninstall-Preview
    Install-Preview
    Smoke-Installed 'second-launch'
    # Same-version reinstall over the existing preview, not over the Python release.
    Install-Preview
    Smoke-Installed 'after-reinstall'
} finally {
    if (Get-ChildItem -LiteralPath $destination -Filter 'unins*.exe' -ErrorAction SilentlyContinue) {
        Uninstall-Preview
    }
}
Write-Host 'Preview install, launch, uninstall, reinstall and same-version overwrite passed.'

# Проверка установщика Multifora на Windows.
param(
    [ValidateSet('preview','production')][string]$Channel = 'preview',
    [switch]$ManualInstall
)

$ErrorActionPreference = 'Stop'
if ($ManualInstall -and $Channel -ne 'production') { throw 'Режим ручной установки предназначен для стабильного канала.' }
. (Join-Path $PSScriptRoot 'test_rust_gui.ps1')
$root = Join-Path $env:RUNNER_TEMP ("multifora-install-" + [guid]::NewGuid())
$destination = Join-Path $root 'application'
$profile = Join-Path $root 'persistent-profile'
New-Item -ItemType Directory -Path $profile -Force | Out-Null
$sentinel = Join-Path $profile 'user-data.txt'
Set-Content -LiteralPath $sentinel -Value 'preserve user data'
$pattern = if ($ManualInstall) {
    'dist/rust-release/installer/Multifora-Rust-Manual-Setup-*.exe'
} elseif ($Channel -eq 'production') {
    'dist/rust-release/installer/Multifora-Rust-Setup-*.exe'
} else {
    'dist/rust-migration/installer/Multifora-Rust-Preview-Setup-*.exe'
}
$installers = @(Get-ChildItem $pattern)
if ($installers.Count -ne 1) { throw 'Ожидается один установщик выбранного канала.' }
$installer = $installers[0].FullName
if ($ManualInstall -and (Get-AuthenticodeSignature -FilePath $installer).Status -ne 'NotSigned') {
    throw 'Пакет ручной установки должен быть без подписи.'
}
function Run-Checked([string]$File, [string[]]$Arguments, [int]$TimeoutMs) {
    $proc = Start-Process -FilePath $File -ArgumentList $Arguments -WindowStyle Hidden -PassThru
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
function Install-Package {
    Run-Checked $installer @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/TASKS=',('/DIR="' + $destination + '"'),('/LOG="' + (Join-Path $root 'install.log') + '"')) 180000
    if (-not (Test-Path -LiteralPath (Join-Path $destination 'Multifora.exe'))) { throw 'Missing installed EXE' }
    if ((Get-Content -LiteralPath (Join-Path $destination 'rust-release-channel.txt') -Raw).Trim() -ne $Channel) { throw 'Неверный канал установленного пакета.' }
    Assert-Preserved
}
function Smoke-Installed {
    $exe = Join-Path $destination 'Multifora.exe'
    $testProfile = Join-Path $root ("launch-" + [guid]::NewGuid())
    $oldPath = $env:PATH
    try {
        # Системный PATH выявляет зависимости от инструментов среды сборки.
        $env:PATH = "$env:SystemRoot\System32;$env:SystemRoot"
        Invoke-RustGuiTest $exe $testProfile
        Assert-Preserved
    } finally {
        $env:PATH = $oldPath
    }
}
function Uninstall-Package {
    $uninstaller = @(Get-ChildItem -LiteralPath $destination -Filter 'unins*.exe')
    if ($uninstaller.Count -ne 1) { throw 'Ожидается один деинсталлятор.' }
    if ($Channel -eq 'production') {
        $expected = if ($ManualInstall) { 'NotSigned' } else { 'Valid' }
        if ((Get-AuthenticodeSignature -FilePath $uninstaller[0].FullName).Status -ne $expected) {
            throw 'Подпись деинсталлятора не соответствует режиму упаковки.'
        }
    }
    Run-Checked $uninstaller[0].FullName @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART') 180000
    if (Test-Path -LiteralPath (Join-Path $destination 'Multifora.exe')) { throw 'Uninstall left the executable' }
    Assert-Preserved
}
try {
    Install-Package
    Smoke-Installed
    Uninstall-Package
    Install-Package
    Smoke-Installed
    # Повторно устанавливаем ту же версию поверх существующей установки.
    Install-Package
    Smoke-Installed
} finally {
    if (Get-ChildItem -LiteralPath $destination -Filter 'unins*.exe' -ErrorAction SilentlyContinue) {
        Uninstall-Package
    }
}
Write-Host "Проверены установка, запуск, удаление и повторная установка канала $Channel."

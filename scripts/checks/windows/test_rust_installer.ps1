# Проверка установщика Multifora на Windows.
param(
    [ValidateSet('preview','production')][string]$Channel = 'preview',
    [switch]$Signed
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'test_rust_gui.ps1')
$root = Join-Path $env:RUNNER_TEMP ("multifora-install-" + [guid]::NewGuid())
$destination = Join-Path $root 'application'
$profile = Join-Path $root 'persistent-profile'
New-Item -ItemType Directory -Path $profile -Force | Out-Null
$sentinel = Join-Path $profile 'user-data.txt'
Set-Content -LiteralPath $sentinel -Value 'preserve user data'
$pattern = if ($Channel -eq 'production' -and $Signed) {
    'dist/rust-release/installer/Multifora-Rust-Setup-*.exe'
} elseif ($Channel -eq 'production') {
    'dist/rust-release/installer/Multifora-Rust-Manual-Setup-*.exe'
} elseif ($Signed) {
    'dist/rust-migration/installer/Multifora-Rust-Preview-Signed-Setup-*.exe'
} else {
    'dist/rust-migration/installer/Multifora-Rust-Preview-Setup-*.exe'
}
$installers = @(Get-ChildItem $pattern)
if ($installers.Count -ne 1) { throw 'Ожидается один установщик выбранного канала.' }
$installer = $installers[0].FullName
# Проверяем SHA-256 именно того установщика, который будет запущен.
$checksumPath = $installer + '.sha256'
$checksum = (Get-Content -LiteralPath $checksumPath -Raw).Trim()
$expectedHash = (Get-FileHash -LiteralPath $installer -Algorithm SHA256).Hash.ToLowerInvariant()
$expectedChecksum = "$expectedHash  $([IO.Path]::GetFileName($installer))"
if ($checksum -cne $expectedChecksum) { throw 'Контрольная сумма установщика не совпадает.' }

# Сверяем содержимое установленного пакета с подготовленной сборкой.
$bundlePath = if ($Channel -eq 'production') { 'dist/rust-release/Multifora' } else { 'dist/rust-migration/Multifora' }
$bundle = (Resolve-Path -LiteralPath $bundlePath).Path
$bundleFiles = @(Get-ChildItem -LiteralPath $bundle -Recurse -File)
if ($bundleFiles.Count -eq 0) { throw 'Каталог сборки пуст.' }
$expectedFiles = @(foreach ($file in $bundleFiles) {
    [PSCustomObject]@{
        RelativePath = [IO.Path]::GetRelativePath($bundle, $file.FullName)
        Hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
    }
})
function Assert-InstalledFiles {
    foreach ($file in $expectedFiles) {
        $installed = Join-Path $destination $file.RelativePath
        if (-not (Test-Path -LiteralPath $installed -PathType Leaf)) {
            throw "Missing installed file: $($file.RelativePath)"
        }
        if ((Get-FileHash -LiteralPath $installed -Algorithm SHA256).Hash -ne $file.Hash) {
            throw "Installed file differs from package: $($file.RelativePath)"
        }
    }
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
    Assert-InstalledFiles
    Assert-Preserved
}
function Smoke-Installed {
    $script:smokeProfiles = @()
    $exe = Join-Path $destination 'Multifora.exe'
    $legacyJson = '{"theme_mode":"dark","release_probe":{"nested":[1,true,"keep"]}}'
    $oldPath = $env:PATH
    try {
        # Системный PATH выявляет зависимости от инструментов среды сборки.
        $env:PATH = "$env:SystemRoot\System32;$env:SystemRoot"

        # В 2.0.2 основной профиль уже находится в AppData/Roaming/Multifora.
        $currentProfile = Join-Path $root ("upgrade-" + [guid]::NewGuid())
        $currentDirectory = Join-Path $currentProfile 'AppData\Roaming\Multifora'
        New-Item -ItemType Directory -Path $currentDirectory -Force | Out-Null
        $script:smokeProfiles += $currentProfile
        $currentSettings = Join-Path $currentDirectory 'multifora_settings.json'
        [IO.File]::WriteAllText($currentSettings, $legacyJson, [Text.UTF8Encoding]::new($false))
        $currentLogsDirectory = Join-Path $currentDirectory 'logs'
        New-Item -ItemType Directory -Path $currentLogsDirectory -Force | Out-Null
        $currentLog = Join-Path $currentLogsDirectory 'multifora_logs.txt'
        $logText = '2.0.2 log preservation probe'
        [IO.File]::WriteAllText($currentLog, $logText, [Text.UTF8Encoding]::new($false))
        Invoke-RustGuiTest $exe $currentProfile
        $currentBackup = Join-Path $currentDirectory 'rust-initial-profile-backup\settings-current.json'
        $logBackup = Join-Path $currentDirectory 'rust-initial-profile-backup\journal-current.txt'
        $currentLogAfter = [IO.File]::ReadAllText($currentLog)
        $currentSettingsAfter = Get-Content -LiteralPath $currentSettings -Raw | ConvertFrom-Json
        $currentProbe = $currentSettingsAfter.release_probe.nested
        if (-not (Test-Path -LiteralPath $currentBackup -PathType Leaf) -or
            [IO.File]::ReadAllText($currentBackup) -cne $legacyJson -or
            $currentProbe.Count -ne 3 -or
            $currentProbe[0] -ne 1 -or
            $currentProbe[1] -ne $true -or
            $currentProbe[2] -ne 'keep' -or
            -not (Test-Path -LiteralPath $logBackup -PathType Leaf) -or
            [IO.File]::ReadAllText($logBackup) -cne $logText -or
            -not $currentLogAfter.StartsWith($logText, [StringComparison]::Ordinal)) {
            throw 'The existing 2.0.2 profile data and original backup were not preserved.'
        }

        # Дополнительно проверяем импорт из более раннего каталога python/Multifora.
        $legacyProfile = Join-Path $root ("legacy-" + [guid]::NewGuid())
        $legacyDirectory = Join-Path $legacyProfile 'AppData\Roaming\python\Multifora'
        New-Item -ItemType Directory -Path $legacyDirectory -Force | Out-Null
        $script:smokeProfiles += $legacyProfile
        $legacySettings = Join-Path $legacyDirectory 'multifora_settings.json'
        [IO.File]::WriteAllText($legacySettings, $legacyJson, [Text.UTF8Encoding]::new($false))
        Invoke-RustGuiTest $exe $legacyProfile
        $migratedSettings = Join-Path $legacyProfile 'AppData\Roaming\Multifora\multifora_settings.json'
        if (-not (Test-Path -LiteralPath $migratedSettings -PathType Leaf)) {
            throw 'Legacy settings were not migrated to the current profile.'
        }
        $migrated = Get-Content -LiteralPath $migratedSettings -Raw | ConvertFrom-Json
        if ($migrated.release_probe.nested.Count -ne 3 -or
            $migrated.release_probe.nested[0] -ne 1 -or
            $migrated.release_probe.nested[1] -ne $true -or
            $migrated.release_probe.nested[2] -ne 'keep') {
            throw 'Unknown legacy profile fields were not preserved.'
        }
        $backup = Join-Path $legacyProfile 'AppData\Roaming\Multifora\rust-initial-profile-backup\settings-legacy-python.json'
        if (-not (Test-Path -LiteralPath $backup -PathType Leaf) -or
            [IO.File]::ReadAllText($backup) -cne $legacyJson) {
            throw 'The original legacy settings were not preserved in the migration backup.'
        }
        if ([IO.File]::ReadAllText($legacySettings) -cne $legacyJson) {
            throw 'Migration modified the original legacy settings file.'
        }
        Assert-Preserved
    } finally {
        $env:PATH = $oldPath
    }
}
function Uninstall-Package {
    $uninstaller = @(Get-ChildItem -LiteralPath $destination -Filter 'unins*.exe')
    if ($uninstaller.Count -ne 1) { throw 'Ожидается один деинсталлятор.' }
    Run-Checked $uninstaller[0].FullName @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART') 180000
    if (Test-Path -LiteralPath (Join-Path $destination 'Multifora.exe')) { throw 'Uninstall left the executable' }
    foreach ($file in $expectedFiles) {
        if (Test-Path -LiteralPath (Join-Path $destination $file.RelativePath)) {
            throw "Uninstall left a packaged file: $($file.RelativePath)"
        }
    }
    Assert-Preserved
    foreach ($home in @($script:smokeProfiles)) {
        $settings = Join-Path $home 'AppData\Roaming\Multifora\multifora_settings.json'
        if (-not (Test-Path -LiteralPath $settings -PathType Leaf)) {
            throw 'Uninstall removed or damaged the user profile.'
        }
    }
}
try {
    Install-Package
    if ($Signed) {
        $uninstaller = @(Get-ChildItem -LiteralPath $destination -Filter 'unins*.exe')
        if ($uninstaller.Count -ne 1) { throw 'Ожидается один подписанный деинсталлятор.' }
        $signature = Get-AuthenticodeSignature -LiteralPath $uninstaller[0].FullName
        if ($signature.Status -ne 'Valid' -or
            $signature.SignerCertificate.GetCertHashString([Security.Cryptography.HashAlgorithmName]::SHA256) -ne $env:MULTIFORA_PUBLISHER_SHA256) {
            throw 'Подпись деинсталлятора не соответствует сертификату издателя.'
        }
    }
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

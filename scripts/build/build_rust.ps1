param(
    [switch]$Offline
)

$ErrorActionPreference = 'Stop'
$repository = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../..')).ProviderPath
$target = Join-Path $repository 'build/rust-target'
$distribution = Join-Path $repository 'dist/Multifora-Rust'

Push-Location -LiteralPath $repository
try {
    $buildArgs = @('build', '--locked', '--release', '--target-dir', $target)
    if ($Offline) { $buildArgs += '--offline' }
    & cargo @buildArgs
    if ($LASTEXITCODE -ne 0) { throw 'Сборка Cargo завершилась ошибкой.' }

    $engines = Join-Path $distribution 'engines'
    $assets = Join-Path $distribution 'assets'
    New-Item -ItemType Directory -Force -Path $engines, $assets | Out-Null
    $executable = Join-Path $distribution 'Multifora.exe'
    Copy-Item -LiteralPath (Join-Path $target 'release/multifora.exe') -Destination $executable -Force
    Copy-Item -LiteralPath 'engines/releases.json' -Destination $engines -Force
    Copy-Item -LiteralPath 'assets/icon.ico' -Destination $assets -Force
    Copy-Item -LiteralPath 'LICENSE' -Destination $distribution -Force
    Copy-Item -LiteralPath 'licenses' -Destination $distribution -Recurse -Force

    $smoke = Start-Process -FilePath $executable -ArgumentList '--smoke-test' -WindowStyle Hidden -Wait -PassThru
    if ($smoke.ExitCode -ne 0) {
        throw "Проверка запуска Rust-сборки завершилась с кодом $($smoke.ExitCode)."
    }
    Write-Output $executable
}
finally {
    Pop-Location
}

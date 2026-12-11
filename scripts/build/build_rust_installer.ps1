param(
    [switch]$Offline,
    [switch]$BundleEngines
)

$ErrorActionPreference = 'Stop'
$repository = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../..')).ProviderPath
$compiler = @(
    (Join-Path $env:LOCALAPPDATA 'Programs/Inno Setup 6/ISCC.exe'),
    (Join-Path $env:ProgramFiles 'Inno Setup 6/ISCC.exe'),
    (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6/ISCC.exe'),
    (Get-Command ISCC.exe -ErrorAction SilentlyContinue).Source
) | Where-Object { $_ -and (Test-Path -LiteralPath $_ -PathType Leaf) } | Select-Object -First 1
if (-not $compiler) { throw 'Inno Setup 6 is required.' }

Push-Location -LiteralPath $repository
try {
    & (Join-Path $PSScriptRoot 'build_rust.ps1') -Offline:$Offline
    $metadataArgs = @('metadata', '--format-version', '1', '--no-deps', '--locked')
    if ($Offline) { $metadataArgs += '--offline' }
    $metadata = & cargo @metadataArgs
    if ($LASTEXITCODE -ne 0) { throw 'Could not read the Cargo package version.' }
    $version = (($metadata | ConvertFrom-Json).packages | Where-Object name -eq 'multifora').version
    $compilerArgs = @('/Qp', "/DMyAppVersion=$version")
    if ($BundleEngines) {
        $engineBundle = Join-Path $repository 'build/rust-installer-engines'
        $application = Join-Path $repository 'dist/Multifora-Rust/Multifora.exe'
        $arguments = '--bundle-engines "{0}"' -f $engineBundle
        $engineProcess = Start-Process -FilePath $application -ArgumentList $arguments -WorkingDirectory $repository -WindowStyle Hidden -Wait -PassThru
        if ($engineProcess.ExitCode -ne 0) { throw 'Could not assemble the ArtCraft engine bundle.' }
        $compilerArgs += "/DRustEngineBundle=$engineBundle"
    }
    & $compiler @compilerArgs (Join-Path $PSScriptRoot 'installer.iss')
    if ($LASTEXITCODE -ne 0) { throw 'Inno Setup compilation failed.' }
    $installer = Join-Path $repository "dist/installer/Multifora-Setup-$version.exe"
    $hash = (Get-FileHash -LiteralPath $installer -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $(Split-Path -Leaf $installer)" | Set-Content -Encoding ascii ([IO.Path]::ChangeExtension($installer, 'sha256'))
    $silentInstaller = Join-Path $repository "dist/installer/Multifora-Silent-Install-$version.bat"
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'build_installer.bat') -Destination $silentInstaller -Force
    Write-Output $installer
}
finally {
    Pop-Location
}

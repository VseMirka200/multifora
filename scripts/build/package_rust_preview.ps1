param(
    [string]$InnoCompiler,
    [ValidateSet('preview','production')][string]$Channel = 'preview'
)

$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '../..')
try {
    $production = $Channel -eq 'production'
    $output = if ($production) { 'dist/rust-release' } else { 'dist/rust-migration' }
    $bundle = "$output/Multifora"
    $exe = "$bundle/Multifora.exe"
    if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
        throw 'Build the Windows EXE with scripts/build/build_rust_app.ps1 first.'
    }
    if ((Get-Content -LiteralPath "$bundle/rust-release-channel.txt" -Raw).Trim() -ne $Channel) {
        throw 'Маркер канала не совпадает с запрошенным пакетом.'
    }
    if (-not $InnoCompiler) {
        $InnoCompiler = @("${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:ProgramFiles\Inno Setup 6\ISCC.exe") |
            Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
        if (-not $InnoCompiler) { $InnoCompiler = (Get-Command ISCC.exe -ErrorAction Stop).Source }
    }
    $metadata = cargo metadata --locked --no-deps --format-version 1
    if ($LASTEXITCODE -ne 0) { throw 'Could not read Cargo metadata.' }
    $version = ($metadata | ConvertFrom-Json).packages |
        Where-Object name -eq 'multifora-app' | Select-Object -ExpandProperty version
    if (-not $version) { throw 'Could not read the multifora-app version.' }

    $innoArgs = @('/Qp', "/DMyAppVersion=$version")
    $stem = if ($production) { 'Multifora-Rust-Manual' } else { 'Multifora-Rust-Preview' }
    $installer = "$output/installer/$stem-Setup-$version.exe"
    if ($production) {
        if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Нужна стабильная версия X.Y.Z.' }
        $innoArgs += '/DProduction'
    }
    & (Resolve-Path -LiteralPath $InnoCompiler).Path @innoArgs scripts/build/rust_installer.iss
    if ($LASTEXITCODE -ne 0) { throw 'Inno Setup failed.' }

    $zip = "$output/$stem-Win64.zip"
    Compress-Archive -LiteralPath $bundle -DestinationPath $zip -Force
    foreach ($path in $exe, $zip, $installer) {
        $file = Get-Item -LiteralPath $path
        $hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        "$hash  $($file.Name)" | Set-Content -Encoding ascii -LiteralPath ($file.FullName + '.sha256')
    }
} finally {
    Pop-Location
}

param([string]$InnoCompiler)

$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '../..')
try {
    if (-not (Test-Path -LiteralPath 'dist/rust-migration/Multifora/Multifora.exe' -PathType Leaf)) {
        throw 'Build the Windows EXE with scripts/build/build_rust_app.ps1 first.'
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

    & (Resolve-Path -LiteralPath $InnoCompiler).Path /Qp "/DMyAppVersion=$version" scripts/build/rust_installer.iss
    if ($LASTEXITCODE -ne 0) { throw 'Inno Setup failed.' }

    $zip = 'dist/rust-migration/Multifora-Rust-Preview-Win64.zip'
    Compress-Archive -Path 'dist/rust-migration/Multifora' -DestinationPath $zip -Force
    foreach ($path in "dist/rust-migration/Multifora/Multifora.exe", $zip, "dist/rust-migration/installer/Multifora-Rust-Preview-Setup-$version.exe") {
        $file = Get-Item -LiteralPath $path
        $hash = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        "$hash  $($file.Name)" | Set-Content -Encoding ascii -LiteralPath ($file.FullName + '.sha256')
    }
} finally {
    Pop-Location
}

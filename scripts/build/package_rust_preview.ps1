param(
    [string]$InnoCompiler,
    [ValidateSet('preview','production')][string]$Channel = 'preview',
    [string]$SigningThumbprint,
    [string]$SignTool
)

$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '../..')
try {
    $production = $Channel -eq 'production'
    $signed = -not [string]::IsNullOrWhiteSpace($SigningThumbprint)
    if ($SignTool -and -not $signed) {
        throw 'Для подписания нужен отпечаток сертификата в хранилище Windows.'
    }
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
    $stem = if ($production) {
        if ($signed) { 'Multifora-Rust' } else { 'Multifora-Rust-Manual' }
    } else {
        if ($signed) { 'Multifora-Rust-Preview-Signed' } else { 'Multifora-Rust-Preview' }
    }
    $installer = "$output/installer/Multifora-Setup-$version.exe"
    if ($production) {
        if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Нужна стабильная версия X.Y.Z.' }
        $innoArgs += '/DProduction'
    }
    if ($signed) {
        $innoArgs += '/DSignedPackage'
        if ($env:MULTIFORA_PUBLISHER_SHA256 -notmatch '^[0-9a-fA-F]{64}$' -or $SigningThumbprint -notmatch '^[0-9a-fA-F]{40}$') {
            throw 'Для подписанного пакета нужны SHA-256 издателя и отпечаток сертификата в хранилище Windows.'
        }
        if (-not $SignTool) {
            $SignTool = Get-ChildItem -Path "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" -File |
                Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
        }
        $signer = (Resolve-Path -LiteralPath $SignTool).Path
        $certificate = Get-Item -LiteralPath "Cert:\CurrentUser\My\$SigningThumbprint"
        $pin = $certificate.GetCertHashString([Security.Cryptography.HashAlgorithmName]::SHA256)
        if ($pin -ne $env:MULTIFORA_PUBLISHER_SHA256 -or -not $certificate.HasPrivateKey) {
            throw 'Сертификат подписания не соответствует издателю сборки.'
        }
        $signArgs = @('sign','/sha1',$SigningThumbprint,'/fd','SHA256','/tr','http://timestamp.digicert.com','/td','SHA256')
        & $signer @signArgs $exe
        if ($LASTEXITCODE -ne 0) { throw 'Не удалось подписать приложение.' }
        $innoArgs += ('-smultifora=$q' + $signer + '$q ' + ($signArgs -join ' ') + ' $f')
    }
    # Sidecar входит в состав и установщика, и Portable ZIP.
    $exeHash = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant()
    "$exeHash  $(Split-Path -Leaf $exe)" | Set-Content -Encoding ascii -LiteralPath "$exe.sha256"

    & (Resolve-Path -LiteralPath $InnoCompiler).Path @innoArgs scripts/build/rust_installer.iss
    if ($LASTEXITCODE -ne 0) { throw 'Inno Setup failed.' }

    if ($signed) {
        foreach ($path in $exe, $installer) {
            & $signer verify /pa /tw $path
            if ($LASTEXITCODE -ne 0) { throw "Подпись не прошла проверку: $path" }
            $signature = Get-AuthenticodeSignature -LiteralPath $path
            if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.GetCertHashString([Security.Cryptography.HashAlgorithmName]::SHA256) -ne $pin) {
                throw "Неожиданный издатель: $path"
            }
        }
        cargo run --release --locked -p multifora-platform --example verify_update_signature -- $installer $Channel
        if ($LASTEXITCODE -ne 0) { throw 'Проверка установщика механизмом автообновления завершилась ошибкой.' }
    }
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

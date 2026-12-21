# Нативная сборка Windows включает ресурсы интерфейса в EXE.
param(
    [ValidateSet('preview','production')][string]$Channel = 'preview',
    [switch]$ManualInstall
)

$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '../..')
if (-not $IsWindows) { throw 'Run with PowerShell 7 on Windows.' }
if ($ManualInstall -and $Channel -ne 'production') { throw 'Режим ручной установки предназначен для стабильного канала.' }
if ($Channel -eq 'production' -and -not $ManualInstall -and $env:MULTIFORA_PUBLISHER_SHA256 -notmatch '^[0-9a-fA-F]{64}$') {
    throw 'Для стабильной сборки нужен SHA-256 сертификата издателя.'
}
cargo build --locked --release --target x86_64-pc-windows-msvc -p multifora-app --bin Multifora
if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed' }
$output = if ($Channel -eq 'production') { 'dist/rust-release' } else { 'dist/rust-migration' }
$root = (Get-Location).Path
$bundle = [IO.Path]::GetFullPath((Join-Path $root "$output/Multifora"))
foreach ($directory in @((Join-Path $root 'dist'), (Join-Path $root $output), $bundle)) {
    if ((Test-Path -LiteralPath $directory) -and ((Get-Item -LiteralPath $directory).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Каталог сборки является точкой повторной обработки: $directory"
    }
}
if (Test-Path -LiteralPath $bundle) {
    $resolved = (Resolve-Path -LiteralPath $bundle).Path
    if ($resolved -ne $bundle -or -not $resolved.StartsWith($root + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
        throw "Каталог сборки находится вне рабочего дерева: $resolved"
    }
    Remove-Item -LiteralPath $resolved -Recurse -Force
}
New-Item -ItemType Directory -Path $bundle | Out-Null
Copy-Item -LiteralPath 'target/x86_64-pc-windows-msvc/release/Multifora.exe' -Destination $bundle
$Channel | Set-Content -LiteralPath (Join-Path $bundle 'rust-release-channel.txt') -Encoding ascii
Copy-Item -LiteralPath 'licenses' -Destination $bundle -Recurse
Copy-Item -LiteralPath 'LICENSE' -Destination (Join-Path $bundle 'licenses/LICENSE')
New-Item -ItemType Directory -Path (Join-Path $bundle 'engines') | Out-Null
Copy-Item -LiteralPath 'engines/releases.json' -Destination (Join-Path $bundle 'engines/releases.json')
$unexpected = @(Get-ChildItem -LiteralPath $bundle -Recurse -File | Where-Object {
    $_.Extension -in '.py','.pyc','.pyd' -or $_.Name -match '^(python.*|Qt[56].*|PySide.*|shiboken.*)\.dll$'
})
if ($unexpected.Count) { throw "Python or Qt runtime found in Rust bundle: $($unexpected.FullName -join ', ')" }
Write-Host "Rust bundle: $bundle"

# Build a standalone Rust migration artifact, never overwrite the existing Python dist.
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '../..')
cargo build --locked --release -p multifora-app --bin Multifora
if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed' }
$bundle = Join-Path (Get-Location) 'dist/rust-migration/Multifora'
if (Test-Path -LiteralPath $bundle) { Remove-Item -LiteralPath $bundle -Recurse -Force }
New-Item -ItemType Directory -Path $bundle | Out-Null
Copy-Item -LiteralPath 'target/release/Multifora.exe' -Destination $bundle
'preview' | Set-Content -LiteralPath (Join-Path $bundle 'rust-release-channel.txt') -Encoding ascii
Copy-Item -LiteralPath 'assets' -Destination $bundle -Recurse
Copy-Item -LiteralPath 'licenses' -Destination $bundle -Recurse
Copy-Item -LiteralPath 'LICENSE' -Destination (Join-Path $bundle 'licenses/LICENSE')
New-Item -ItemType Directory -Path (Join-Path $bundle 'engines') | Out-Null
Copy-Item -LiteralPath 'engines/releases.json' -Destination (Join-Path $bundle 'engines/releases.json')
$unexpected = @(Get-ChildItem -LiteralPath $bundle -Recurse -File | Where-Object { $_.Extension -in '.py','.pyc','.pyd' -or $_.Name -match '^(python.*|Qt[56].*|PySide.*|shiboken.*)\.dll })
if ($unexpected.Count) { throw "Python or Qt runtime found in Rust bundle: $($unexpected.FullName -join ', ')" }
Write-Host "Rust bundle: $bundle"
 })
if ($unexpected.Count) { throw "Python runtime found in Rust bundle: $($unexpected.FullName -join ', ')" }
Write-Host "Rust bundle: $bundle"

# Run side-by-side captures on the same Windows machine and DPI.
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '../..')
$root = Join-Path (Get-Location) 'dist/visual-parity'
if (Test-Path -LiteralPath $root) { throw 'Use a fresh dist/visual-parity directory' }
New-Item -ItemType Directory -Path $root | Out-Null
$fixtures = Join-Path $root 'fixtures'
New-Item -ItemType Directory -Path $fixtures | Out-Null
Set-Content -LiteralPath (Join-Path $fixtures 'file2.txt') -Value 'Multifora visual fixture' -Encoding utf8
Set-Content -LiteralPath (Join-Path $fixtures 'file10.txt') -Value 'Multifora second visual fixture' -Encoding utf8
$fixtureFiles = @(Get-ChildItem -LiteralPath $fixtures -File | Sort-Object Name | ForEach-Object FullName)
$exe = (Resolve-Path 'dist/rust-migration/Multifora/Multifora.exe').Path
$cases = @('rename','rename-filled','convert','compress','merge','settings-general','settings-queue','settings-windows','settings-engines','help')
foreach ($theme in @('dark','light')) {
    foreach ($case in $cases) {
        $folder = Join-Path $root "$theme-$case"
        New-Item -ItemType Directory -Path $folder | Out-Null
        $qtOutput = Join-Path $folder 'python'
        $rustOutput = Join-Path $folder 'rust'
        $paths = @()
        if ($case -eq 'rename-filled') { $paths = $fixtureFiles }
        python scripts/visual/capture_python.py --profile (Join-Path $folder 'qt-profile') --output $qtOutput --theme $theme --scenario $case @paths
        if ($LASTEXITCODE -ne 0) { throw "Qt capture failed: $theme/$case" }
        $arguments = @('--migration-visual-test', (Join-Path $folder 'rust-profile'), $rustOutput, $case, $theme) + $paths
        $quoted = @($arguments | ForEach-Object { '"' + $_ + '"' })
        $process = Start-Process -FilePath $exe -ArgumentList $quoted -PassThru
        if (-not $process.WaitForExit(90000)) {
            Stop-Process -Id $process.Id -Force
            throw "Rust capture timed out: $theme/$case"
        }
        if ($process.ExitCode -ne 0 -or -not (Test-Path -LiteralPath (Join-Path $rustOutput 'window.png'))) { throw "Rust capture failed: $theme/$case" }
        python scripts/visual/compare.py $qtOutput $rustOutput (Join-Path $folder 'comparison')
        if ($LASTEXITCODE -ne 0) { throw "Comparison failed: $theme/$case" }
    }
}

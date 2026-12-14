# Run side-by-side captures on the same Windows machine and DPI.
param(
    [string]$Python = 'python',
    [string]$OutputRoot,
    [string]$Executable = 'dist/rust-migration/Multifora/Multifora.exe',
    [string[]]$Cases = @('rename','rename-filled','convert','compress','merge','settings-general','settings-queue','settings-windows','settings-engines','help','about','operation-log')
)

$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '../..')
. ./scripts/build/test_rust_gui.ps1
if (-not $OutputRoot) { $OutputRoot = 'dist/visual-parity/' + [guid]::NewGuid() }
$root = (New-Item -ItemType Directory -Path $OutputRoot).FullName
$failed = @()
$fixtures = Join-Path $root 'fixtures'
New-Item -ItemType Directory -Path $fixtures | Out-Null
Set-Content -LiteralPath (Join-Path $fixtures 'file2.txt') -Value 'Multifora visual fixture' -Encoding utf8
Set-Content -LiteralPath (Join-Path $fixtures 'file10.txt') -Value 'Multifora second visual fixture' -Encoding utf8
$fixtureFiles = @(Get-ChildItem -LiteralPath $fixtures -File | Sort-Object Name | ForEach-Object FullName)
$exe = (Resolve-Path -LiteralPath $Executable).Path
foreach ($theme in @('dark','light')) {
    foreach ($case in $cases) {
        $folder = Join-Path $root "$theme-$case"
        New-Item -ItemType Directory -Path $folder | Out-Null
        $qtOutput = Join-Path $folder 'python'
        $rustOutput = Join-Path $folder 'rust'
        $paths = @()
        if ($case -eq 'rename-filled') { $paths = $fixtureFiles }
        try {
            & $Python scripts/visual/capture_python.py --profile (Join-Path $folder 'qt-profile') --output $qtOutput --theme $theme --scenario $case @paths
            if ($LASTEXITCODE -ne 0) { throw "Qt capture exited with $LASTEXITCODE" }
            Invoke-RustGuiTest $exe (Join-Path $folder 'rust-profile') -CaptureArguments (@($rustOutput, $case, $theme) + $paths)
            $captureError = Join-Path $rustOutput 'capture-error.txt'
            if (Test-Path -LiteralPath $captureError) { throw (Get-Content -LiteralPath $captureError -Raw) }
            & $Python scripts/visual/compare.py $qtOutput $rustOutput (Join-Path $folder 'comparison')
            if ($LASTEXITCODE -ne 0) { throw "Comparison exited with $LASTEXITCODE" }
        } catch {
            $failed += "$theme/$case"
            $_.ToString() | Set-Content -LiteralPath (Join-Path $folder 'capture-error.txt') -Encoding utf8
            Write-Warning "$theme/${case}: $_"
        }
    }
}
Write-Host "Visual results: $root"
if ($failed.Count) { throw "Failed visual scenarios: $($failed -join ', ')" }

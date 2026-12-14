param([string]$Executable = 'dist/rust-migration/Multifora/Multifora.exe')
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $Executable).Path
$dumpbin = (Get-Command dumpbin.exe -ErrorAction SilentlyContinue).Source
if (-not $dumpbin) {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
    $dumpbin = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -find 'VC\Tools\MSVC\**\bin\Hostx64\x64\dumpbin.exe' | Select-Object -First 1
    if ($LASTEXITCODE -ne 0 -or -not $dumpbin) { throw 'Visual Studio dumpbin.exe was not found.' }
}
$dependencies = & $dumpbin /DEPENDENTS $exe
if ($LASTEXITCODE -ne 0) { throw 'dumpbin failed' }
$dependencies | Set-Content -LiteralPath (Join-Path (Split-Path -Parent (Split-Path -Parent $exe)) 'native-imports.txt') -Encoding utf8
if ($dependencies -match '^\s*(python\S*|Qt[56]\S*|PySide\S*|shiboken\S*)\.dll\s*$') { throw 'Python or Qt imported by Rust executable.' }
$dependencies | Write-Host

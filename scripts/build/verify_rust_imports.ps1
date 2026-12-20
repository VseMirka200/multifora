param([string]$Executable = 'dist/rust-migration/Multifora/Multifora.exe')
$ErrorActionPreference = 'Stop'

$exe = (Resolve-Path -LiteralPath $Executable).Path

# dumpbin входит в набор инструментов сборки MSVC C++.
# В среде Windows на GitHub Actions его каталог обычно отсутствует в PATH.
$dumpbin = (Get-Command dumpbin.exe -ErrorAction SilentlyContinue).Source
if (-not $dumpbin) {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
    if (-not (Test-Path -LiteralPath $vswhere)) {
        throw "Visual Studio locator was not found: $vswhere"
    }

    $installationPath = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if ($LASTEXITCODE -ne 0 -or -not $installationPath) {
        throw 'Visual Studio C++ build tools were not found by vswhere.'
    }

    $msvcTools = Join-Path $installationPath 'VC/Tools/MSVC'
    if (-not (Test-Path -LiteralPath $msvcTools)) {
        throw "MSVC tool directory was not found: $msvcTools"
    }

    # Шаблоны vswhere -find зависят от структуры установки Visual Studio.
    # Сначала определяем каталог инструментов, затем ищем версию для среды x64.
    $dumpbin = Get-ChildItem -LiteralPath $msvcTools -Filter dumpbin.exe -File -Recurse |
        Where-Object { $_.FullName -match '[\\/]bin[\\/]Hostx64[\\/]x64[\\/]dumpbin\.exe$' } |
        Sort-Object FullName -Descending |
        Select-Object -First 1 -ExpandProperty FullName

    if (-not $dumpbin) {
        throw "MSVC dumpbin.exe was not found under: $msvcTools"
    }
}

$dependencies = & $dumpbin /DEPENDENTS $exe
if ($LASTEXITCODE -ne 0) { throw "dumpbin failed for $exe" }

$outputDirectory = Split-Path -Parent (Split-Path -Parent $exe)
$dependencies | Set-Content -LiteralPath (Join-Path $outputDirectory 'native-imports.txt') -Encoding utf8

if ($dependencies -match '^\s*(python\S*|Qt[56]\S*|PySide\S*|shiboken\S*)\.dll\s*$') {
    throw 'Python or Qt imported by Rust executable.'
}

$dependencies | Write-Host

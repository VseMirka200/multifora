param([Parameter(Mandatory)][string]$Destination)

$ErrorActionPreference = 'Stop'
$package = 'mesa3d-26.2.5-release-msvc.7z'
$url = "https://github.com/pal1000/mesa-dist-win/releases/download/26.2.5/$package"
$expectedHash = '997123ef4ce8896204ab912d5b54f19372c487ff9835bcefafa2fca23b8953c2'
$root = (New-Item -ItemType Directory -Path $Destination).FullName
$archive = Join-Path $root $package
curl.exe --fail --location --silent --show-error --retry 2 --connect-timeout 15 --max-time 180 --output $archive $url
if ($LASTEXITCODE -ne 0) { throw 'Mesa download failed.' }
if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ine $expectedHash) {
    throw 'Unexpected Mesa archive SHA-256.'
}
$extractor = (Get-Command 7z.exe -ErrorAction SilentlyContinue).Source
if (-not $extractor) { $extractor = Join-Path $env:ProgramFiles '7-Zip/7z.exe' }
$output = Join-Path $root 'mesa'
& $extractor x $archive "-o$output" '-y' | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'Could not extract Mesa.' }
$renderer = Join-Path $output 'x64'
foreach ($file in 'opengl32.dll','libgallium_wgl.dll') {
    if (-not (Test-Path -LiteralPath (Join-Path $renderer $file) -PathType Leaf)) {
        throw "Missing Mesa renderer file: $file"
    }
}
$renderer

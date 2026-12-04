param(
  [Parameter(Mandatory = $true)][string]$ApplicationPath,
  [switch]$Installed
)

function Assert-SameFile($source, $target) {
  if (-not (Test-Path -LiteralPath $target -PathType Leaf)) { throw "Missing file: $target" }
  if ((Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $target).Hash) {
    throw "File differs from the source: $target"
  }
}

$sourceRoot = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$applicationRoot = (Resolve-Path -LiteralPath $ApplicationPath).Path
$internal = Join-Path $applicationRoot '_internal'

if (-not (Test-Path -LiteralPath (Join-Path $applicationRoot 'Multifora.exe') -PathType Leaf)) {
  throw 'Multifora.exe is missing from the application bundle.'
}

foreach ($file in @('assets/icon.ico', 'engines/releases.json', 'licenses/Multifora-and-ArtCraft.txt')) {
  Assert-SameFile (Join-Path $sourceRoot $file) (Join-Path $internal $file)
}
Assert-SameFile (Join-Path $sourceRoot 'LICENSE') (Join-Path $internal 'licenses/LICENSE')

foreach ($directory in @('assets/ui', 'licenses/craft')) {
  $sourceDirectory = Join-Path $sourceRoot $directory
  foreach ($file in Get-ChildItem -LiteralPath $sourceDirectory -Recurse -File) {
    $relative = $file.FullName.Substring($sourceRoot.Length + 1)
    Assert-SameFile $file.FullName (Join-Path $internal $relative)
  }
}
foreach ($directory in @('design', 'assets/overview')) {
  if (Test-Path -LiteralPath (Join-Path $internal $directory)) {
    throw "The application bundle includes design references: $directory"
  }
}
if (-not $Installed -and (Test-Path -LiteralPath (Join-Path $internal 'engines/bundled'))) {
  throw 'The portable bundle includes engines intended for the installer.'
}

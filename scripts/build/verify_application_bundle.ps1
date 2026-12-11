param(
  [Parameter(Mandatory = $true)][string]$ApplicationPath,
  [switch]$Installed
)

. (Join-Path $PSScriptRoot 'assert_same_file.ps1')

$ErrorActionPreference = 'Stop'
$sourceRoot = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$applicationRoot = (Resolve-Path -LiteralPath $ApplicationPath).Path

if (-not (Test-Path -LiteralPath (Join-Path $applicationRoot 'Multifora.exe') -PathType Leaf)) {
  throw 'Multifora.exe is missing from the package.'
}

foreach ($file in @('assets/icon.ico', 'engines/releases.json', 'licenses/Multifora-and-ArtCraft.txt')) {
  Assert-SameFile (Join-Path $sourceRoot $file) (Join-Path $applicationRoot $file)
}
Assert-SameFile (Join-Path $sourceRoot 'LICENSE') (Join-Path $applicationRoot 'LICENSE')

foreach ($directory in @('licenses/craft')) {
  $sourceDirectory = Join-Path $sourceRoot $directory
  foreach ($file in Get-ChildItem -LiteralPath $sourceDirectory -Recurse -File) {
    $relative = $file.FullName.Substring($sourceRoot.Length + 1)
    Assert-SameFile $file.FullName (Join-Path $applicationRoot $relative)
  }
}
foreach ($directory in @('_internal', 'design', 'assets/overview')) {
  if (Test-Path -LiteralPath (Join-Path $applicationRoot $directory)) {
    throw "Unexpected directory in application package: $directory"
  }
}
if (-not $Installed -and (Test-Path -LiteralPath (Join-Path $applicationRoot 'engines/bundled'))) {
  throw 'The portable package unexpectedly contains bundled engines.'
}
if (-not $Installed) {
  $legacy = Get-ChildItem -LiteralPath $applicationRoot -Recurse -File |
    Where-Object { $_.Name -match '(?i)\.(py|pyc|pyd)$|^python.*\.(exe|dll|zip)$' }
  if ($legacy) { throw "Legacy runtime files in the portable package: $($legacy.Name -join ', ')" }
}

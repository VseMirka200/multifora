$version = $env:RELEASE_TAG.TrimStart('v')
$installer = (Resolve-Path "dist/installer/Multifora-Setup-$version.exe").Path
$bundle = (Resolve-Path "dist/Multifora").Path
$installed = Join-Path $env:RUNNER_TEMP "Multifora-install-check"
$log = Join-Path $env:RUNNER_TEMP "Multifora-install-check.log"
$arguments = @(
  '/VERYSILENT', '/SUPPRESSMSGBOXES', '/SP-', '/NORESTART', '/NOICONS',
  ('/DIR="{0}"' -f $installed), ('/LOG="{0}"' -f $log)
)
$setup = Start-Process -FilePath $installer -ArgumentList $arguments -Wait -PassThru -WindowStyle Hidden
if ($setup.ExitCode -ne 0) {
  if (Test-Path -LiteralPath $log) { Get-Content -LiteralPath $log -Tail 80 }
  throw "Установщик завершился с кодом $($setup.ExitCode)."
}

function Assert-SameFile($source, $target) {
  if (-not (Test-Path -LiteralPath $target -PathType Leaf)) { throw "Файл отсутствует — $target" }
  if ((Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $target).Hash) {
    throw "Содержимое файла отличается от сборки — $target"
  }
}

$assets = (Resolve-Path assets).Path
foreach ($file in Get-ChildItem -LiteralPath $assets -Recurse -File) {
  $relative = [IO.Path]::GetRelativePath($assets, $file.FullName)
  Assert-SameFile $file.FullName (Join-Path "$installed/_internal/assets" $relative)
}
Assert-SameFile 'engines/releases.json' "$installed/_internal/engines/releases.json"
Assert-SameFile 'LICENSE' "$installed/_internal/licenses/LICENSE"
Assert-SameFile 'licenses/Multifora-and-ArtCraft.txt' "$installed/_internal/licenses/Multifora-and-ArtCraft.txt"
$craftLicenses = (Resolve-Path 'licenses/craft').Path
foreach ($file in Get-ChildItem -LiteralPath $craftLicenses -Recurse -File) {
  $relative = [IO.Path]::GetRelativePath($craftLicenses, $file.FullName)
  Assert-SameFile $file.FullName (Join-Path "$installed/_internal/licenses/craft" $relative)
}
foreach ($file in Get-ChildItem -LiteralPath $bundle -Recurse -File) {
  $relative = [IO.Path]::GetRelativePath($bundle, $file.FullName)
  Assert-SameFile $file.FullName (Join-Path $installed $relative)
}

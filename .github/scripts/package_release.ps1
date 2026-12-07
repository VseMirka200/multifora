$version = $env:RELEASE_TAG
$archive = "dist/Multifora-$version-windows-x64.zip"
Compress-Archive -Path dist/Multifora/* -DestinationPath $archive -Force

$hash = (Get-FileHash -Algorithm SHA256 $archive).Hash.ToLowerInvariant()
"$hash  $(Split-Path $archive -Leaf)" | Set-Content -Encoding ascii "dist/Multifora-$version-windows-x64.sha256"

$installers = @(Get-ChildItem -Path dist/installer -Filter "Multifora-Setup-*.exe")
if ($installers.Count -ne 1) {
  throw "Ожидался один установщик, найдено: $($installers.Count)."
}
$installer = $installers[0]
$installerChecksum = [System.IO.Path]::ChangeExtension($installer.FullName, ".sha256")
$installerHash = (Get-FileHash -Algorithm SHA256 $installer.FullName).Hash.ToLowerInvariant()
"$installerHash  $($installer.Name)" | Set-Content -Encoding ascii $installerChecksum

$silentInstallers = @(Get-ChildItem -Path dist/installer -Filter "Multifora-Silent-Install-*.bat")
if ($silentInstallers.Count -ne 1) {
  throw "Ожидался один скрипт тихой установки, найдено $($silentInstallers.Count)."
}
$silentInstaller = $silentInstallers[0]
$silentInstallerChecksum = [System.IO.Path]::ChangeExtension($silentInstaller.FullName, ".sha256")
$silentInstallerHash = (Get-FileHash -Algorithm SHA256 $silentInstaller.FullName).Hash.ToLowerInvariant()
"$silentInstallerHash  $($silentInstaller.Name)" | Set-Content -Encoding ascii $silentInstallerChecksum

$previousTag = (& git describe --tags --abbrev=0 --match 'v[0-9]*.[0-9]*.[0-9]*' --exclude $version HEAD 2>$null)
if ($LASTEXITCODE -ne 0) { $previousTag = $null }
$range = if ($previousTag) { "$previousTag..HEAD" } else { "HEAD" }
$changes = @(git -c i18n.logOutputEncoding=UTF-8 log $range --pretty=format:"- %s (%h)")
if ($LASTEXITCODE -ne 0) { throw "Не удалось составить список изменений для выпуска $version." }
$releaseAssets = @(
  "## Файлы для Windows"
  ""
  ('- **Установщик** `{0}` — устанавливает приложение в Windows.' -f $installer.Name)
  ('- **Тихая установка** `{0}` — положите рядом с установщиком и запустите.' -f $silentInstaller.Name)
  ('- **Портативная версия** `{0}` — запускается из распакованной папки.' -f (Split-Path $archive -Leaf))
)
if (-not $changes) { $changes = @("- Технический релиз") }
$changesSince = if ($previousTag) { $previousTag } else { 'начала истории' }
@(
  "# Изменения $version"
  ""
  $releaseAssets
  ""
    "Изменения после ${changesSince}:"
  ""
  $changes
) | Set-Content -Encoding utf8 dist/CHANGELOG.md

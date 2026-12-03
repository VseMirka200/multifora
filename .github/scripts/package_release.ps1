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
  throw "Expected one silent-install script, found: $($silentInstallers.Count)."
}
$silentInstaller = $silentInstallers[0]
$silentInstallerChecksum = [System.IO.Path]::ChangeExtension($silentInstaller.FullName, ".sha256")
$silentInstallerHash = (Get-FileHash -Algorithm SHA256 $silentInstaller.FullName).Hash.ToLowerInvariant()
"$silentInstallerHash  $($silentInstaller.Name)" | Set-Content -Encoding ascii $silentInstallerChecksum

$previousTag = (& git describe --tags --abbrev=0 HEAD^ 2>$null)
if ($LASTEXITCODE -ne 0) { $previousTag = $null }
$range = if ($previousTag) { "$previousTag..HEAD" } else { "HEAD" }
$changes = @(git log $range --pretty=format:"- %s (%h)" --no-merges)
$releaseAssets = @(
  "## Файлы для Windows"
  ""
  "- **Установщик** `Multifora-Setup-$($version.TrimStart('v')).exe` — устанавливает приложение в Windows."
  "- **Тихая установка** `Multifora-Silent-Install-$($version.TrimStart('v')).bat` — положите рядом с установщиком и запустите; появится только системный запрос прав администратора."
  "- **Портативная версия** `Multifora-$version-windows-x64.zip` — запускается из распакованной папки без установки."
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

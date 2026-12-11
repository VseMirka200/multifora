$version = $env:RELEASE_TAG
$archive = "dist/Multifora-$version-windows-x64.zip"
Compress-Archive -Path dist/Multifora-Rust/* -DestinationPath $archive -Force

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
$releaseIntro = @("# Изменения $version")
if ($version -eq 'v2.0.0') {
  $releaseIntro = @'
# Глобальное обновление Мультифоры 2.0

Мультифора получила масштабное обновление: переработаны интерфейс, механизмы обработки файлов и основные рабочие сценарии. В приложении появились специализированные движки ArtCraft для документов, PDF, презентаций, таблиц и изображений.

## Новые движки обработки
- **WordCraft** — текстовые документы.
- **PdfCraft** — PDF, объединение, экспорт страниц и сжатие.
- **DeckCraft** — презентации и экспорт слайдов.
- **GridCraft** — электронные таблицы, включая XLSM.
- **PhotoCraft** — растровые изображения.

Необходимые движки загружаются при первом запуске соответствующей операции и затем используются из локального кеша.

## Обновлённый интерфейс
- Переработаны панели переименования, конвертации, сжатия и объединения.
- Улучшены светлая и тёмная темы, элементы управления, фильтры и визуальные состояния.
- Добавлена колонка «В работу» с массовым выбором файлов.
- Обновлены настройки, справка, журнал операций и отображение результатов.
- Во всех диалогах подтверждения: Enter — подтвердить, Esc — отменить, в том числе при очистке списка.

## Новые возможности
- Экспорт страниц документов и PDF, а также слайдов презентаций в PNG.
- Объединение PDF и DOCX в PDF, предпросмотр и изменение порядка страниц, объединение DOCX в редактируемый документ.
- Поддержка четырёх профилей сжатия PDF и сжатие JPEG, PNG, WebP и TIFF.
- Сводка результатов с размерами файлов, подробностями ошибок и возможностью повторить поддерживаемые операции.
- Улучшено управление очередью, шаблонами переименования и отменой операций.

## Стабильность и установка
- Обновлена архитектура приложения и обработка ошибок.
- Улучшены проверки сборки, установщика и целостности файлов.
- Доступны установщик Windows x64, портативная версия и сценарий тихой установки.
'@
}
@(
  $releaseIntro
  ""
  $releaseAssets
  ""
    "Изменения после ${changesSince}:"
  ""
  $changes
) | Set-Content -Encoding utf8 dist/CHANGELOG.md

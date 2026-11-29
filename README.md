# Multifora — пакетная обработка файлов в Windows

Multifora работает в Windows x64 и переименовывает, конвертирует, объединяет и сжимает файлы. Для обработки документов, изображений, презентаций и таблиц приложение использует шесть движков ArtCraft.

[Руководство пользователя](docs/USAGE.md) · [Форматы конвертации](docs/USAGE.md#форматы-конвертации) · [Поддержка](docs/SUPPORT.md) · [Участие в разработке](docs/CONTRIBUTING.md) · [Журнал изменений](docs/CHANGELOG.md)

## Установка

Для переносной версии скачайте ZIP Windows x64 из нужного релиза или из артефактов сборки. Распакуйте архив целиком, сохраните папку `_internal` рядом с `Multifora.exe` и запустите EXE. Для проверки загруженного ZIP сравните его хеш с опубликованным `.sha256`, если он предоставлен. [Релизы Multifora](https://github.com/VseMirka200/multifora/releases) · [Сборка portable-версии](#облачная-сборка)

```powershell
Get-FileHash -Algorithm SHA256 .\Multifora-Craft-Portable-Win64.zip
```

При первой конвертации, объединении или сжатии нужен интернет для загрузки недостающих движков. Для работы без сети их можно [установить заранее](#локальные-движки). Переименование доступно без движков.

## Облачная сборка

`craft-portable.yml` собирает приложение через PyInstaller при отправке изменений в `craft-portable` и при ручном запуске. `windows-build.yml` использует ту же сборку для запросов на слияние в `main`. Артефакт `Multifora-Craft-Portable-Win64` содержит ZIP приложения с манифестом движков и отдельный файл SHA-256. [Сценарий portable-сборки](.github/workflows/craft-portable.yml) · [Сценарий сборки для Windows](.github/workflows/windows-build.yml)

## Локальный запуск исходников

Запустите `start_multifora.bat` в Windows с Python 3.15 x64. Батник при необходимости создаёт `.venv` и устанавливает пакеты из `requirements/runtime.txt`. Из уже настроенной `.venv` можно запустить приложение напрямую командой `.\.venv\Scripts\python.exe multifora_start.py`.

## Локальные движки

Для работы без сети или для предпросмотра страниц при первом объединении заранее установите нужные CLI. Команда ниже устанавливает PdfCraft и WordCraft для работы с PDF и DOCX. Запустите её из корня исходного проекта.

```powershell
.\scripts\INSTALL_ENGINES.bat pdfcraft wordcraft
```

Multifora повторно использует распакованные движки из `engines/<имя движка>/` и пользовательского кеша `%LOCALAPPDATA%\Multifora\engines`. При первой загрузке приложение скачивает целиком только нужные Windows ZIP из манифеста и сохраняет CLI, ресурсы и лицензии. Например, DOCX → PDF использует WordCraft, а для PDF → WebP нужны PdfCraft и PhotoCraft. [Манифест движков](engines/releases.json)

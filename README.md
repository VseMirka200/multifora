# Multifora — пакетная обработка файлов в Windows

Multifora переименовывает, конвертирует, объединяет и сжимает файлы в Windows x64. Документы, изображения, презентации и таблицы обрабатываются локально с помощью движков ArtCraft.

[Скачать](https://github.com/VseMirka200/multifora/releases/latest) · [Руководство пользователя](docs/user/usage.md) · [Форматы конвертации](docs/user/usage.md#форматы-конвертации) · [Поддержка](docs/user/support.md) · [Журнал изменений](docs/project/changelog.md)

## Установка

Скачайте нужный файл со страницы выбранного выпуска. [Все релизы Multifora](https://github.com/VseMirka200/multifora/releases)

| Файл | Как запустить |
| --- | --- |
| `Multifora-Setup-<версия>.exe` | Запустите установщик. Он добавит ярлык в меню «Пуск» и предложит создать ярлык на рабочем столе. |
| `Multifora-v<версия>-windows-x64.zip` | Распакуйте архив целиком и запустите `Multifora.exe` из папки с `_internal`. |
| `Multifora-Silent-Install-<версия>.bat` | Положите батник рядом с установщиком той же версии и запустите. Windows может запросить права администратора. |

Если к скачанному файлу приложена контрольная сумма, сравните её с результатом `Get-FileHash`. Подставьте имя своего файла.

```powershell
Get-FileHash -Algorithm SHA256 .\Multifora-Craft-Portable-Win64.zip
```

При первой конвертации, объединении или сжатии нужен интернет для загрузки недостающих движков. Для работы без сети их можно [установить заранее](#локальные-движки). Переименование доступно без движков.

## Облачная сборка

- **Переносная сборка.** Запускается вручную и при отправке изменений в `craft-portable`. Для Pull Request в `main` её вызывает Windows workflow. Артефакт `Multifora-Craft-Portable-Win64` содержит ZIP и файл SHA-256. [Переносная сборка](.github/workflows/craft-portable.yml) · [Сборка для Pull Request](.github/workflows/windows-build.yml)
- **Релиз.** Запускается по тегу `v*`. CI проверяет тег и версию приложения, тестирует и собирает программу, проверяет установленную сборку и публикует файлы с контрольными суммами. [Workflow релиза](.github/workflows/release.yml) · [Порядок выпуска](docs/development/contributing.md#выпуск-версии)

## Локальный запуск исходников

В Windows с Python 3.15 x64 запустите из корня репозитория:

```powershell
.\start_multifora.bat
```

Батник создаёт `.venv` и устанавливает зависимости запуска при необходимости. Из готовой `.venv` приложение также запускается командой `.\.venv\Scripts\python.exe multifora_start.py`.

## Локальная сборка

Подготовьте `.venv` с зависимостями сборки. Для упаковки установщика нужен Inno Setup 6. [Настройка окружения](docs/development/contributing.md#установка-и-запуск-из-исходников)

| Команда PowerShell | Результат |
| --- | --- |
| `.\scripts\build_installer.bat --app-only` | Программа в `dist/Multifora/`. |
| `.\scripts\build_installer.bat` | Программа и установщик с батником тихой установки в `dist/installer/`. |
| `.\scripts\build_installer.bat --skip-app-build` | Установщик и батник тихой установки из готовой сборки в `dist/Multifora/`. |

## Локальные движки

Дважды щёлкните `scripts\INSTALL_ENGINES.bat`, чтобы установить все шесть движков. Та же команда в PowerShell запускается без аргументов:

```powershell
.\scripts\INSTALL_ENGINES.bat
```

Для установки отдельных движков укажите их имена. Например, для работы с PDF и DOCX:

```powershell
.\scripts\INSTALL_ENGINES.bat pdfcraft wordcraft
```

В приложении откройте **Настройки → Движки**. Раздел показывает состояние установок. Нажмите **«Проверить обновления»**, чтобы получить версии из официальных репозиториев ArtCraft, затем выберите **«Установить»** или **«Обновить»** рядом с нужным движком.

Multifora использует движки из `engines/<имя движка>/` и пользовательского кеша `%LOCALAPPDATA%\Multifora\engines`. Версии, установленные через настройки, получают приоритет. При первой операции без установленного движка приложение скачивает пакет из манифеста и сохраняет CLI, ресурсы и лицензионные файлы. Например, DOCX → PDF использует WordCraft, а для PDF → WebP нужны PdfCraft и PhotoCraft. [Манифест движков](engines/releases.json)

## Лицензии

Multifora распространяется по лицензии [MIT](LICENSE). Сведения о лицензиях и авторстве ArtCraft приведены на странице установщика и в файле `_internal/licenses/Multifora-and-ArtCraft.txt` в Windows-сборке. Оригинальные уведомления ArtCraft и атрибуция ресурсов хранятся рядом с загруженным CLI. [Лицензии и авторство](licenses/Multifora-and-ArtCraft.txt)

## Документация

| Раздел | Материалы |
| --- | --- |
| Пользователям | [Руководство](docs/user/usage.md) и [решение проблем](docs/user/support.md). |
| Разработчикам | [Участие в разработке](docs/development/contributing.md), [структура репозитория](docs/development/contributing.md#организация-исходного-кода) и [стандарт кодирования](docs/development/coding-standard.md). |
| Проект | [Журнал изменений](docs/project/changelog.md), [кодекс поведения](docs/project/code-of-conduct.md) и [политика безопасности](docs/project/security.md). |
| Исходники сайта | [Главная страница](docs/index.html), [HTML-руководство](docs/guide/index.html) и [справочные страницы](docs/reference/). |

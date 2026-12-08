<p align="center">
  <img src="assets/icon.ico" width="100" height="100" alt="Мультифора">
</p>

<h1 align="center">Мультифора · Multifora</h1>

<p align="center">
  Пакетное переименование, конвертация, объединение и сжатие файлов в Windows.
</p>

<p align="center">
  <a href="https://github.com/VseMirka200/multifora/releases"><img alt="Скачать" src="https://img.shields.io/badge/Скачать-GitHub%20Releases-2563EB?style=for-the-badge&amp;logo=github&amp;logoColor=white"></a>
  <a href="https://vsemirka200.github.io/multifora/"><img alt="Документация" src="https://img.shields.io/badge/Документация-MkDocs-334155?style=for-the-badge"></a>
  <a href="https://dalink.to/vsemirka200"><img alt="Поддержать проект" src="https://img.shields.io/badge/Поддержать-DonationAlerts-F57C00?style=for-the-badge"></a>
</p>

<p align="center">
  <img alt="Windows x64" src="https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-0078D4">
  <img alt="Python 3.15" src="https://img.shields.io/badge/Python-3.15-3776AB">
  <img alt="PySide6" src="https://img.shields.io/badge/GUI-PySide6-41CD52">
  <a href="LICENSE"><img alt="Лицензия MIT" src="https://img.shields.io/badge/License-MIT-blue"></a>
</p>

<p align="center">
  <a href="https://github.com/VseMirka200/multifora/actions/workflows/ci.yml"><img alt="Проверка качества" src="https://github.com/VseMirka200/multifora/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <a href="https://github.com/VseMirka200/multifora/actions/workflows/security.yml"><img alt="Проверка безопасности" src="https://github.com/VseMirka200/multifora/actions/workflows/security.yml/badge.svg?branch=main"></a>
  <a href="https://github.com/VseMirka200/multifora/actions/workflows/docs.yml"><img alt="Сборка документации" src="https://github.com/VseMirka200/multifora/actions/workflows/docs.yml/badge.svg?branch=main"></a>
</p>

Мультифора помогает обрабатывать большие наборы файлов в одном окне. Операции выполняются локально на компьютере: ваши документы и изображения не отправляются на внешние серверы. Для конвертации, объединения и сжатия используются CLI-движки ArtCraft; переименование не требует дополнительных движков.

> **Стабильные версии:** готовые установщики и переносимые сборки доступны на странице [последнего выпуска](https://github.com/VseMirka200/multifora/releases/latest). Все версии и контрольные суммы — в [архиве выпусков](https://github.com/VseMirka200/multifora/releases). Также доступен запуск из исходников.

## Возможности

| Операция | Что можно сделать |
| --- | --- |
| [Переименование](docs/guide/rename.md) | Добавлять, удалять и заменять текст, менять регистр, добавлять даты и нумерацию; использовать собственные маски и сохранённые шаблоны с импортом и экспортом JSON. |
| [Конвертация](docs/guide/conversion.md) | Преобразовывать документы, PDF, таблицы, презентации и изображения; например, DOCX → PDF, XLSX → CSV, PPTX → PNG и HEIC → JPG. |
| [Объединение](docs/guide/optimize.md#объединение-документов) | Объединять PDF и DOCX в PDF, выбирать и переставлять страницы в предпросмотре; объединять целые DOCX в редактируемый DOCX. |
| [Сжатие](docs/guide/optimize.md#сжатие-файлов) | Сжимать PDF и изображения, выбирать профиль или качество, сравнивать размеры до и после обработки. |

Дополнительно:

- Общая очередь файлов с перетаскиванием, поиском, фильтрами, сортировкой и отметками «В работу».
- Предпросмотр будущих имён и проверка конфликтов при переименовании.
- Выбор места сохранения результатов, подтверждение замены исходников.
- Отмена операции, сводка результатов, подробности ошибок и повтор поддерживаемых ошибок.
- Светлая, тёмная и системная темы; ярлыки и интеграция с контекстным меню Проводника Windows.

<p align="center">
  <img src="docs/assets/screenshots/rename.png" alt="Главное окно: предварительный просмотр пакетного переименования" width="900">
</p>

[Посмотреть GIF-инструкции на сайте документации](https://vsemirka200.github.io/multifora/guide/quick-start/) · [Открыть руководство в GitHub](docs/guide/quick-start.md)

## Установка

**Системные требования:** Windows 10 или 11, x64. Для готовой Windows-сборки отдельная установка Python не нужна.

Откройте [страницу выпусков](https://github.com/VseMirka200/multifora/releases) и выберите нужный файл. Если готовой сборки пока нет, воспользуйтесь [инструкцией по запуску из исходников](#локальный-запуск-исходников).

| Файл выпуска | Как использовать |
| --- | --- |
| `Multifora-Setup-<версия>.exe` | Обычная установка. Запустите установщик, подтвердите запрос прав администратора и следуйте инструкциям. |
| `Multifora-v<версия>-windows-x64.zip` | Переносимая версия. Распакуйте весь архив в постоянную папку, запустите `Multifora.exe` рядом с каталогом `_internal`. |
| `Multifora-Silent-Install-<версия>.bat` | Тихая установка. Поместите батник рядом с установщиком той же версии и запустите; Windows может запросить права администратора. |
| `.sha256` | Контрольная сумма соответствующего файла выпуска. |

Не запускайте переносимую версию прямо из архива. Для проверки загруженного установщика выполните в PowerShell команду, подставив фактическое имя файла:

```powershell
Get-FileHash -Algorithm SHA256 ".\Multifora-Setup-2.0.0.exe"
```

Сравните полученный хеш с файлом `.sha256` того же выпуска. Имя файла зависит от выбранной версии.

### Обновление

На вкладке **«Справка»** нажмите **«Проверить обновления»**. Готовая Windows-сборка при согласии на обновление скачивает установщик, проверяет SHA-256 и запускает установку. Также можно установить новую версию вручную поверх существующей или распаковать новый переносимый архив в отдельную папку. Перед обновлением завершите все операции.

[Подробная инструкция по установке](docs/guide/install.md) · [Запуск из исходников](#локальный-запуск-исходников)

## Быстрый старт

1. Добавьте файлы или папки перетаскиванием, через кнопки добавления либо контекстное меню Проводника.
2. Выберите вкладку нужной операции: переименование, конвертация, объединение или сжатие.
3. Отметьте нужные файлы в колонке **«В работу»**, настройте параметры и проверьте предпросмотр.
4. Нажмите кнопку запуска под очередью, подтвердите операцию и проверьте результат.

Если отметок нет, обрабатываются все подходящие файлы текущего видимого списка с учётом поиска и фильтров. Скрытые отметки сохраняются; если все отмеченные файлы скрыты, остальные не обрабатываются.

> **Совет:** сначала обработайте 2–3 копии файлов. Проверяйте новые имена, содержимое, размеры и папку результата, особенно перед заменой исходников.

## Форматы конвертации

| Движок | Входные форматы | Выходные форматы |
| --- | --- | --- |
| WordCraft | DOC, DOCX, ODT, RTF, HTML, MD, TXT | DOCX, ODT, RTF, HTML, MD, TXT, PDF, PNG |
| PdfCraft | PDF | DOCX, TXT, PNG, JPG/JPEG, TIFF, WebP, BMP |
| DeckCraft | PPT, PPTX | PPTX, PDF, PNG, JPG/JPEG |
| GridCraft | XLS, XLSX, XLSM, ODS, CSV, TSV, HTML | XLSX, CSV, TSV, HTML, PDF |
| PhotoCraft | JPG/JPEG, PNG, WebP, BMP, TIFF, GIF, HEIC/HEIF | JPG/JPEG, PNG, WebP, BMP, TIFF, GIF, PDF |

В интерфейсе доступны только совместимые пары исходного и целевого форматов. PDF → DOCX выполняет локальный PdfCraft: текст остаётся редактируемым, а второй проход переносит семейства шрифтов, размеры, цвета, жирность и курсив. Для текстовых PDF без таблиц и встроенных изображений восстанавливаются абзацы, переносы строк, отступы, выравнивание и геометрия страниц. Таблицы и изображения сохраняются базовым экспортом; их сложная вёрстка может отличаться. Сканы без текстового слоя сначала требуют OCR. Для PDF → WebP/BMP также используется PhotoCraft. PNG из Word, PDF и презентаций может сохраняться по страницам или слайдам; JPG/JPEG из презентации — только первый слайд. При преобразовании GIF анимация может потеряться, а при XLSM → XLSX макросы не сохраняются.

[Подробный список форматов](docs/user/usage.md#форматы-конвертации) · [Реестр маршрутов](app/domain/craft_routes.py)

## Локальные движки

| Движок | Назначение |
| --- | --- |
| [PdfCraft](https://github.com/storytold/pdfcraft) | Экспорт PDF в DOCX, страниц и текста, объединение и сжатие PDF. |
| [WordCraft](https://github.com/storytold/wordcraft) | Конвертация текстовых документов, объединение DOCX. |
| [DeckCraft](https://github.com/storytold/deckcraft) | Конвертация презентаций. |
| [GridCraft](https://github.com/storytold/gridcraft) | Конвертация таблиц. |
| [PhotoCraft](https://github.com/storytold/photocraft) | Конвертация и сжатие изображений. |

Установщик включает все пять движков. Переносимая версия и запуск из исходников загружают недостающие CLI из официальных релизов. После установки движков файловые операции доступны без интернета.

В разделе **«Настройки → Движки»** можно проверить установленные версии, установить или обновить движок, включить автоматическое обновление. Для ручной установки из исходников выполните:

```powershell
.\scripts\engines\install.bat
# Или только выбранные движки:
.\scripts\engines\install.bat pdfcraft wordcraft
```

[Манифест движков](engines/releases.json) фиксирует версии, размеры и SHA-256 архивов. Загруженные CLI и их лицензионные файлы сохраняются в пользовательском кеше `%LOCALAPPDATA%\Multifora\engines`.

## Документация

**[Открыть сайт документации →](https://vsemirka200.github.io/multifora/)**

Сайт автоматически генерируется MkDocs Material из тех же Markdown-файлов, которые доступны в репозитории. В нём есть русскоязычный поиск, навигация, светлая и тёмная темы и восемь оригинальных GIF-инструкций.

| Раздел | Содержание |
| --- | --- |
| [Начало работы](docs/guide/README.md) | Оглавление, установка и обзор операций. |
| [Полное руководство](docs/guide/quick-start.md) | Пошаговые инструкции с GIF-анимациями. |
| [Справочник пользователя](docs/user/usage.md) | Очередь, сочетания клавиш, параметры операций и форматы. |
| [Настройки](docs/reference/settings.md) | Темы, очередь, ярлыки, Проводник и движки. |
| [Устранение неполадок](docs/user/troubleshooting.md) | Причины ошибок и способы их решения. |
| [Журнал изменений](docs/project/changelog.md) | Изменения в разработке и опубликованные выпуски. |

## Разработка

Мультифора написана на Python и PySide6. Код приложения и CLI-движки отделены от интерфейса; документация и автоматические проверки хранятся в этом же репозитории.

### Локальный запуск исходников

Понадобятся **Windows x64, Python 3.15 x64 и Git**. Выполните в PowerShell:

```powershell
git clone https://github.com/VseMirka200/multifora.git
cd multifora
.\start_multifora.bat
```

Стартовый скрипт создаёт `.venv` и при необходимости устанавливает зависимости запуска. Для полноценной разработки и тестов:

```powershell
.\.venv\Scripts\python.exe -m pip install -r requirements.txt
.\.venv\Scripts\python.exe -m pip check
.\.venv\Scripts\python.exe -m ruff check .
$env:QT_QPA_PLATFORM = "offscreen"
.\.venv\Scripts\python.exe -m pytest -q
```

### Локальная сборка

Для упаковки приложения используется PyInstaller, для установщика — Inno Setup 6.

| Команда | Результат |
| --- | --- |
| `.\scripts\build\build_app.bat` | Переносимая сборка в `dist/Multifora/`. |
| `.\scripts\build\build_installer.bat` | Установщик и батник тихой установки в `dist/installer/`. |
| `.\scripts\build\build_installer.bat --build-app` | Сборка приложения и установщика за один запуск. |

### Локальный просмотр документации

Используйте отдельное окружение с Python 3.12:

```powershell
py -3.12 -m venv .venv-docs
.\.venv-docs\Scripts\python.exe -m pip install -r requirements/docs.txt
.\.venv-docs\Scripts\python.exe -m mkdocs serve
```

Откройте [http://127.0.0.1:8000](http://127.0.0.1:8000). Для строгой проверки сборки выполните `python -m mkdocs build --strict` в окружении документации. Сгенерированный каталог `site/` не коммитится.

### Сборка на GitHub

| Процесс | Назначение |
| --- | --- |
| [Проверка качества](.github/workflows/ci.yml) | Установка зависимостей, Ruff и тесты в Windows. |
| [Проверка безопасности](.github/workflows/security.yml) | Аудит зависимостей и CodeQL. |
| [Проверка зависимостей](.github/workflows/dependency-review.yml) | Проверка изменений зависимостей в PR. |
| [Сборка портативной версии для Windows](.github/workflows/windows-build.yml) | Сборка и проверка ZIP с контрольной суммой. Запускается вручную и для запросов на слияние с изменениями вне документации. |
| [Выпуск](.github/workflows/release.yml) | После отправки изменений в `main` собирает и проверяет установщик, публикует новую версию с описанием и контрольными суммами. |
| [Документация](.github/workflows/docs.yml) | Строгая сборка MkDocs и проверка всех GIF на PR; публикация GitHub Pages из `main`. |

### Структура репозитория

| Каталог | Назначение |
| --- | --- |
| [app/](app/) | Интерфейс, бизнес-логика, рабочие потоки, настройки и интеграции. |
| [assets/](assets/) | Ресурсы интерфейса и значки для программы. |
| [design/](design/) | Макеты интерфейса. |
| [docs/](docs/) | Исходники Markdown-документации и изображения. |
| [engines/](engines/) | Манифест закреплённых выпусков ArtCraft. |
| [requirements/](requirements/) | Зависимости приложения, разработки, сборки и документации. |
| [scripts/](scripts/) | Сборочные сценарии в `build/`, установка и подготовка движков в `engines/`. |
| [tests/](tests/) | Проверки интерфейса, файловых операций, интеграций и выпуска. |
| [.github/](.github/) | Workflow и шаблон Pull Request. |

[Архитектура](docs/architecture.md) · [Участие в разработке](docs/development/contributing.md) · [Стандарт кодирования](docs/development/coding-standard.md) · [Конфигурация MkDocs](mkdocs.yml)

## Документы проекта

| Документ | GitHub | Сайт документации |
| --- | --- | --- |
| Кодекс поведения (Code of conduct) | [Открыть](.github/CODE_OF_CONDUCT.md) | [Открыть](https://vsemirka200.github.io/multifora/project/code-of-conduct/) |
| Участие в разработке (Contributing) | [Открыть](.github/CONTRIBUTING.md) | [Открыть](https://vsemirka200.github.io/multifora/development/contributing/) |
| Лицензия MIT | [Оригинал LICENSE](LICENSE) | [Лицензия и авторство](https://vsemirka200.github.io/multifora/project/license/) |
| Политика безопасности (Security) | [Открыть](.github/SECURITY.md) | [Открыть](https://vsemirka200.github.io/multifora/project/security/) |

## Обратная связь

- Ошибки, идеи и вопросы можно отправить через [Яндекс Форму](https://forms.yandex.ru/u/6b14fb6828697b3a35ce6c2a/).
- Уязвимости сообщайте конфиденциально согласно [политике безопасности](docs/project/security.md).
- При участии в проекте соблюдайте [кодекс поведения](docs/project/code-of-conduct.md).

## Поддержать проект

Мультифора — проект с открытым исходным кодом. Вы можете помочь его развитию: сообщать об ошибках, предлагать улучшения, тестировать новые версии, исправлять документацию или код.

<p>
  <a href="https://dalink.to/vsemirka200"><img alt="Поддержать проект на DonationAlerts" src="https://img.shields.io/badge/DonationAlerts-Поддержать%20проект-F57C00?style=for-the-badge"></a>
</p>

Поддержка добровольная. [Как участвовать в разработке](docs/development/contributing.md).

## Лицензия и авторство

Мультифора © 2026 VseMirka200 распространяется по [лицензии MIT](LICENSE). CLI разработаны командой ArtCraft и авторами соответствующих движков; код движков доступен по MIT или Apache License 2.0 по выбору получателя. Шрифты, значки, словари и другие сторонние ресурсы сохраняют собственные лицензии.

Оригинальные уведомления сохраняются рядом с загруженными CLI. Приложение восстанавливает недостающие файлы из комплекта или тега установленной версии, включая BSD-3-Clause для шрифтов Foxit из PdfCraft. Сведения об авторстве доступны в окне **«О программе»** и в установщике.

[Лицензии и авторство](licenses/Multifora-and-ArtCraft.txt)

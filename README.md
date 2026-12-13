<p align="center">
  <img src="assets/icon.ico" width="100" height="100" alt="Мультифора">
</p>

<h1 align="center">Мультифора · Multifora</h1>

<p align="center">
  Пакетное переименование, конвертация, объединение и сжатие файлов в Windows.
</p>

<p align="center">
  <a href="https://github.com/VseMirka200/multifora/releases"><img alt="Скачать" src="https://img.shields.io/badge/Скачать-GitHub%20Releases-2563EB?style=for-the-badge&amp;logo=github&amp;logoColor=white"></a>
  <a href="https://vsemirka200.github.io/multifora/"><img alt="Документация" src="https://img.shields.io/badge/Документация-HTML-334155?style=for-the-badge"></a>
  <a href="https://dalink.to/vsemirka200"><img alt="Поддержать проект" src="https://img.shields.io/badge/Поддержать-DonationAlerts-F57C00?style=for-the-badge"></a>
</p>

<p align="center">
  <img alt="Windows x64" src="https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-0078D4">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-stable-CE422B">
  <img alt="Win32" src="https://img.shields.io/badge/GUI-Win32-2563EB">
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
| [Переименование](docs/guide/rename.md) | Добавлять, удалять и заменять текст, менять регистр, добавлять даты и нумерацию, сохранять маски в профиле. |
| [Конвертация](docs/guide/conversion.md) | Преобразовывать документы, PDF, таблицы, презентации и изображения; например, DOCX → PDF, XLSX → CSV, PPTX → PNG и HEIC → JPG. |
| [Объединение](docs/guide/optimize.md#объединение-документов) | Объединять PDF и DOCX в PDF, задавать порядок страниц и объединять целые DOCX в редактируемый DOCX. |
| [Сжатие](docs/guide/optimize.md#сжатие-файлов) | Сжимать PDF и изображения, выбирать профиль или качество, сравнивать размеры до и после обработки. |

Дополнительно:

- Общая очередь файлов с перетаскиванием, поиском, фильтрацией по типу, выделением и изменением порядка.
- Предпросмотр будущих имён и проверка конфликтов при переименовании.
- Выбор места сохранения результатов, подтверждение замены исходников.
- Отмена операции, журнал результатов и повтор конвертации.
- Светлая, тёмная и системная темы. Ярлыки и интеграция с контекстным меню Проводника Windows.

<p align="center">
  <img src="docs/assets/screenshots/rename.png" alt="Главное окно предыдущего выпуска" width="900">
</p>

[Посмотреть GIF-инструкции на сайте документации](https://vsemirka200.github.io/multifora/guide/quick-start/) · [Открыть руководство в GitHub](docs/guide/quick-start.md)

## Установка

**Системные требования:** Windows 10 или 11, x64.

Откройте [страницу выпусков](https://github.com/VseMirka200/multifora/releases) и выберите нужный файл. Если готовой сборки пока нет, воспользуйтесь [инструкцией по запуску из исходников](#локальный-запуск-исходников).

| Файл выпуска | Как использовать |
| --- | --- |
| `Multifora-Setup-<версия>.exe` | Обычная установка. Запустите установщик, подтвердите запрос прав администратора и следуйте инструкциям. |
| `Multifora-v<версия>-windows-x64.zip` | Переносимая версия. Распакуйте весь архив в постоянную папку и запустите `Multifora.exe`. |
| `Multifora-Silent-Install-<версия>.bat` | Тихая установка. Поместите батник рядом с установщиком той же версии и запустите; Windows может запросить права администратора. |
| `.sha256` | Контрольная сумма соответствующего файла выпуска. |

Не запускайте переносимую версию прямо из архива. Для проверки загруженного установщика выполните в PowerShell команду, подставив фактическое имя файла:

```powershell
Get-FileHash -Algorithm SHA256 ".\Multifora-Setup-2.0.0.exe"
```

Сравните полученный хеш с файлом `.sha256` того же выпуска. Имя файла зависит от выбранной версии.

### Обновление

Откройте **«Обновления → Проверить обновления»**. Установленная версия может скачать и проверить установщик, затем запустить его после подтверждения. Переносимая версия предлагает открыть страницу выпуска. Новый переносимый архив распакуйте в отдельную папку.

[Подробная инструкция по установке](docs/guide/install.md) · [Запуск из исходников](#локальный-запуск-исходников)

## Быстрый старт

1. Добавьте файлы кнопкой **«Добавить файлы»**, перетащите их в окно или воспользуйтесь командой Проводника.
2. Выберите вкладку операции, затем настройте её параметры.
3. Выделите нужные файлы. При пустом выделении программа берёт файлы, видимые после фильтрации.
4. Нажмите кнопку запуска под очередью, подтвердите операцию и проверьте результат.

> **Совет:** сначала обработайте 2–3 копии файлов. Проверяйте новые имена, содержимое, размеры и папку результата, особенно перед заменой исходников.

## Форматы конвертации

| Движок | Входные форматы | Выходные форматы |
| --- | --- | --- |
| WordCraft | DOC, DOCX, ODT, RTF, HTML, MD, TXT | DOCX, ODT, RTF, HTML, MD, TXT, PDF, PNG |
| PdfCraft | PDF | DOCX, TXT, PNG, JPG/JPEG, TIFF, WebP, BMP |
| DeckCraft | PPT, PPTX | PPTX, PDF, PNG, JPG/JPEG |
| GridCraft | XLS, XLSX, XLSM, ODS, CSV, TSV, HTML | XLSX, CSV, TSV, HTML, PDF |
| PhotoCraft | JPG/JPEG, PNG, WebP, BMP, TIFF, GIF, HEIC/HEIF | JPG/JPEG, PNG, WebP, BMP, TIFF, GIF, PDF |
| VectorCraft | SVG | SVGZ, AI, EPS, DXF, EMF, WMF, PDF, PNG, JPG/JPEG, WebP, BMP, TIFF, GIF |
| VectorCraft | SVGZ, AI, EPS, DXF, EMF, WMF, PDF | SVG (из многостраничного PDF — по страницам) |

Программа применяет выбранный маршрут к совместимым файлам. Для PDF → WebP/BMP также используется PhotoCraft. PNG из Word, PDF и презентаций может сохраняться по страницам или слайдам. DeckCraft экспортирует в JPG/JPEG первый слайд. При преобразовании GIF анимация может потеряться, а при XLSM → XLSX макросы не сохраняются.

[Подробный список форматов](docs/user/usage.md#форматы-конвертации) · [Реестр маршрутов](src/formats.rs)

## Локальные движки

| Движок | Назначение |
| --- | --- |
| [PdfCraft](https://github.com/storytold/pdfcraft) | Экспорт страниц и текста, объединение и сжатие PDF. |
| [WordCraft](https://github.com/storytold/wordcraft) | Конвертация текстовых документов, объединение DOCX. |
| [DeckCraft](https://github.com/storytold/deckcraft) | Конвертация презентаций. |
| [GridCraft](https://github.com/storytold/gridcraft) | Конвертация таблиц. |
| [PhotoCraft](https://github.com/storytold/photocraft) | Конвертация и сжатие изображений. |
| [VectorCraft](https://github.com/storytold/vectorcraft) | Конвертация SVG и экспорт PDF в SVG. |

Установщик включает все движки. Переносимая версия и запуск из исходников загружают недостающие CLI из официальных релизов. После установки движков файловые операции доступны без интернета.

В разделе **«Настройки → Движки»** можно проверить и установить отсутствующие CLI. Для ручной установки из исходников выполните:

```powershell
.\scripts\engines\install.bat
# Или только выбранные движки:
.\scripts\engines\install.bat pdfcraft
```

[Манифест движков](engines/releases.json) фиксирует версии, размеры и SHA-256 архивов. Загруженные CLI и их лицензионные файлы сохраняются в пользовательском кеше `%LOCALAPPDATA%\Multifora\engines`.

## Документация

**[Открыть сайт документации →](https://vsemirka200.github.io/multifora/)**

Сайт собирается Rust-утилитой из файлов Markdown в репозитории. Он сохраняет адреса разделов, навигацию и GIF-инструкции.

| Раздел | Содержание |
| --- | --- |
| [Начало работы](docs/guide/README.md) | Оглавление, установка и обзор операций. |
| [Полное руководство](docs/guide/quick-start.md) | Пошаговые инструкции с GIF-анимациями. |
| [Справочник пользователя](docs/user/usage.md) | Очередь, сочетания клавиш, параметры операций и форматы. |
| [Настройки](docs/reference/settings.md) | Темы, очередь, ярлыки, Проводник и движки. |
| [Устранение неполадок](docs/user/troubleshooting.md) | Причины ошибок и способы их решения. |
| [Журнал изменений](docs/project/changelog.md) | Изменения в разработке и опубликованные выпуски. |

## Разработка

Понадобятся Windows x64, Rust stable для `x86_64-pc-windows-msvc` и инструменты сборки MSVC.

### Локальный запуск исходников

```powershell
cargo run --locked --bin multifora
```

Команда `.\start_multifora.bat` запускает тот же бинарный файл через Cargo.

### Локальная сборка

| Команда | Результат |
| --- | --- |
| `.\scripts\build\build_rust.ps1` | Портативное приложение в `dist/Multifora-Rust/` и проверка запуска окна. |
| `.\scripts\build\build_rust_installer.ps1 -BundleEngines` | Установщик Inno Setup 6 с ArtCraft, контрольная сумма и сценарий тихой установки в `dist/installer/`. |
| `cargo test --locked --all-features` | Регрессионные тесты. |
| `cargo run --locked --features docs --bin multifora-docs -- build/site` | Сайт документации с проверкой ссылок. |

### Обязательные проверки перед слиянием

```powershell
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace --release
```

Матрица маршрутов из исходной Python-версии проверяется тестом
`routes_match_python_baseline` (5120 сочетаний). Для проверки реальных
движков на Windows выполните:

```powershell
cargo run --locked --release --bin multifora -- --bundle-engines engines/bundled
cargo test --locked --test rust_operations -- --ignored
```

Полная эквивалентность интерфейса, профиля и установщика требует отдельных
проверок в Windows; прохождение модульных тестов само по себе её не доказывает.

### Сборка на GitHub

| Процесс | Назначение |
| --- | --- |
| [Проверка качества](.github/workflows/ci.yml) | Форматирование, Clippy, тесты и запуск в Windows. |
| [Проверка безопасности](.github/workflows/security.yml) | Аудит Cargo-зависимостей и CodeQL. |
| [Сборка портативной версии](.github/workflows/windows-build.yml) | Портативный ZIP и SHA-256. |
| [Выпуск](.github/workflows/release.yml) | Сборка, проверка установки и публикация артефактов. |
| [Документация](.github/workflows/docs.yml) | Проверка ссылок и публикация GitHub Pages из `main`. |

### Структура репозитория

| Каталог | Назначение |
| --- | --- |
| [src/](src/) | Интерфейс, обработка файлов, интеграции и генератор сайта. |
| [assets/](assets/) | Ресурсы и значок приложения. |
| [docs/](docs/) | Исходники сайта и изображения. |
| [engines/](engines/) | Манифест ArtCraft. |
| [scripts/](scripts/) | Сценарии сборки и установки движков. |
| [tests/](tests/) | Регрессионные тесты операций и проверки ArtCraft. |

[Архитектура](docs/architecture.md) · [Участие в разработке](docs/development/contributing.md) · [Состояние перехода](docs/development/rust-migration.md)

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

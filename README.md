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
  <img alt="Rust" src="https://img.shields.io/badge/Rust-stable-000000">
  <img alt="egui" src="https://img.shields.io/badge/GUI-egui-2563EB">
  <a href="LICENSE"><img alt="Лицензия MIT" src="https://img.shields.io/badge/License-MIT-blue"></a>
</p>

<p align="center">
  <a href="https://github.com/VseMirka200/multifora/actions/workflows/rust-migration.yml"><img alt="Проверка качества" src="https://github.com/VseMirka200/multifora/actions/workflows/rust-migration.yml/badge.svg?branch=rust-migration"></a>
  <a href="https://github.com/VseMirka200/multifora/actions/workflows/security.yml"><img alt="Проверка безопасности" src="https://github.com/VseMirka200/multifora/actions/workflows/security.yml/badge.svg?branch=rust-migration"></a>
  <a href="https://github.com/VseMirka200/multifora/actions/workflows/docs.yml"><img alt="Сборка документации" src="https://github.com/VseMirka200/multifora/actions/workflows/docs.yml/badge.svg?branch=rust-migration"></a>
</p>

Мультифора помогает обрабатывать большие наборы файлов в одном окне. Операции выполняются локально на компьютере: ваши документы и изображения не отправляются на внешние серверы. Для конвертации, объединения и сжатия используются CLI-движки ArtCraft; переименование не требует дополнительных движков.

> **Rust Preview:** сборки этой ветки доступны в [GitHub Actions](https://github.com/VseMirka200/multifora/actions/workflows/rust-migration.yml), не являются стабильным выпуском. Прежняя реализация находится в [архивной ветке](https://github.com/VseMirka200/multifora/tree/archive/python-qt-before-rust-cleanup).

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

Windows 10/11 x64. Python, Qt и отдельный Visual C++ Redistributable для приложения не требуются. Скачайте артефакты успешного Rust CI: Multifora-Rust-Preview-Setup-<версия>.exe или Multifora-Rust-Preview-Win64.zip. Распакуйте весь ZIP; EXE должен находиться рядом с engines/ и licenses/. Сверьте Get-FileHash -Algorithm SHA256 с соответствующим .sha256.

### Обновление

У Preview отдельная идентичность установщика и канал обновления. Проверка версии и SHA-256 реализована, но сквозной переход со старого установленного приложения и полный автоматический откат пока не подтверждены. Не устанавливайте Preview поверх старой версии вручную. См. [сборку и защиту профиля](docs/development/rust-preview.md).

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
| VectorCraft | SVG | SVGZ, AI, EPS, DXF, EMF, WMF, PDF, PNG, JPG/JPEG, WebP, BMP, TIFF, GIF |
| VectorCraft | SVGZ, AI, EPS, DXF, EMF, WMF, PDF | SVG (из многостраничного PDF — по страницам) |

В интерфейсе доступны только совместимые пары исходного и целевого форматов. Для PDF → WebP/BMP также используется PhotoCraft. PNG из Word, PDF и презентаций может сохраняться по страницам или слайдам; JPG/JPEG из презентации — только первый слайд. При преобразовании GIF анимация может потеряться, а при XLSM → XLSX макросы не сохраняются.

[Подробный список форматов](docs/user/usage.md#форматы-конвертации) · [Реестр форматов и маршрутов](crates/multifora-core/src/formats.rs)

## Локальные движки

| Движок | Назначение |
| --- | --- |
| [PdfCraft](https://github.com/storytold/pdfcraft) | Экспорт страниц и текста, объединение и сжатие PDF. |
| [WordCraft](https://github.com/storytold/wordcraft) | Конвертация текстовых документов, объединение DOCX. |
| [DeckCraft](https://github.com/storytold/deckcraft) | Конвертация презентаций. |
| [GridCraft](https://github.com/storytold/gridcraft) | Конвертация таблиц. |
| [PhotoCraft](https://github.com/storytold/photocraft) | Конвертация и сжатие изображений. |
| [VectorCraft](https://github.com/storytold/vectorcraft) | Конвертация SVG и экспорт PDF в SVG. |

Недостающие официальные CLI скачиваются приложением по закреплённому манифесту. Настройки движков доступны в разделе «Настройки → Движки». После установки CLI обработка работает без интернета.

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

Cargo Workspace: multifora-core (правила и контракты), multifora-platform (файловые операции, Windows, движки, профиль, обновления), multifora-app (контроллер и eframe/egui).

### Локальный запуск исходников

Windows x64, Rust stable, MSVC Build Tools, Git и PowerShell 7.

```powershell
git clone --branch rust-migration https://github.com/VseMirka200/multifora.git
cd multifora
rustup component add rustfmt clippy
cargo run --locked -p multifora-app --bin Multifora
```

### Проверки

```powershell
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --release --locked
```

### Локальная сборка

Для установщика — Inno Setup 6, для проверки DLL-импортов — MSVC dumpbin.

```powershell
./scripts/build/build_rust_app.ps1
./scripts/build/verify_rust_imports.ps1
./scripts/build/package_rust_preview.ps1
```

Артефакты находятся в dist/rust-migration/. GUI, установка и ArtCraft проверяются отдельными Windows-процессами CI. Не публикуйте стабильный выпуск без разрешения.

### Локальный просмотр документации

Markdown доступен без генератора. Отдельная сборка сайта: `docker run --rm -v "${PWD}:/docs" squidfunk/mkdocs-material:9.7.7 build --strict`. Генератор сайта не является зависимостью приложения.

### Сборка на GitHub

[Rust CI](.github/workflows/rust-migration.yml) · [ArtCraft](.github/workflows/rust-artcraft-smoke.yml) · [Windows package](.github/workflows/rust-windows-package.yml) · [Cargo audit](.github/workflows/security.yml).

### Структура репозитория

| Путь | Назначение |
| --- | --- |
| crates/ | Три Rust-crate, интеграционные и модульные тесты |
| assets/, design/ | Исходные ресурсы и принятый дизайн |
| docs/, licenses/ | Документация, лицензии |
| engines/ | Манифест официальных CLI |
| scripts/build/ | Сборка, упаковка, Windows smoke |
| .github/ | CI и правила участия |

[Архитектура](docs/architecture.md) · [Участие](docs/development/contributing.md) · [Стандарт кодирования](docs/development/coding-standard.md) · [Статус](docs/development/cleanup-status.md)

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

<!-- markdownlint-configure-file { "MD041": { "allow_preamble": true } } -->
<!-- markdownlint-disable MD033 -->
<p align="center">
  <img src="docs/assets/multifora-icon.png" width="112" alt="Иконка Мультифоры">
</p>

<h1 align="center">Мультифора</h1>

<p align="center">
  <strong>Пакетная обработка документов и изображений</strong><br>
  Переименовывайте, конвертируйте, объединяйте и сжимайте файлы в одном окне.
</p>

<p align="center">
  <a href="https://github.com/VseMirka200/multifora/releases/latest"><img src="https://img.shields.io/badge/%D0%A1%D0%BA%D0%B0%D1%87%D0%B0%D1%82%D1%8C%20%D1%81%D1%82%D0%B0%D0%B1%D0%B8%D0%BB%D1%8C%D0%BD%D1%83%D1%8E%20%D0%B2%D0%B5%D1%80%D1%81%D0%B8%D1%8E-2458C6?style=for-the-badge&amp;logo=github&amp;logoColor=white" alt="Скачать стабильную версию"></a>
  <a href="https://vsemirka200.github.io/multifora/"><img src="https://img.shields.io/badge/%D0%A0%D1%83%D0%BA%D0%BE%D0%B2%D0%BE%D0%B4%D1%81%D1%82%D0%B2%D0%BE-17665C?style=for-the-badge&amp;logo=readthedocs&amp;logoColor=white" alt="Открыть руководство"></a>
  <a href="docs/guide/quick-start.md"><img src="https://img.shields.io/badge/%D0%91%D1%8B%D1%81%D1%82%D1%80%D1%8B%D0%B9%20%D1%81%D1%82%D0%B0%D1%80%D1%82-53469D?style=for-the-badge" alt="Открыть быстрый старт"></a>
</p>

<p align="center">Windows 10 и 11 · x64 · MIT</p>
<!-- markdownlint-enable MD033 -->

![Окно Мультифоры с очередью файлов и предпросмотром новых имён](docs/assets/screenshots/rename.png)

## Возможности

| Операция | Что можно сделать |
| --- | --- |
| [Переименование](docs/guide/rename.md) | Добавить нумерацию, префикс или дату, заменить текст, изменить регистр или применить шаблон. Новые имена и конфликты видны до запуска. |
| [Конвертация](docs/guide/conversion.md) | Преобразовать документы, PDF, таблицы, презентации и изображения. Доступные форматы отображаются в интерфейсе. |
| [Объединение](docs/guide/optimize.md#объединить-документы) | Собрать страницы PDF и DOCX в один PDF или объединить документы DOCX в редактируемый файл. |
| [Сжатие](docs/guide/optimize.md#уменьшить-размер-файла) | Уменьшить размер PDF и поддерживаемых изображений. Примерный размер результата появляется в очереди. |

Переименование выполняет сама Мультифора. Для конвертации, объединения и сжатия она использует [движки ArtCraft](engines/releases.json). Файлы обрабатываются локально. Интернет нужен для загрузки движков и проверки выпусков на GitHub.

## Установка

[Скачайте Мультифору для Windows 10 или 11 (x64)](https://github.com/VseMirka200/multifora/releases/latest). В разделе **Assets** выберите установщик `.exe` с `Setup` в имени или переносимый ZIP для Windows x64. Для запуска переносимой версии полностью распакуйте архив и откройте `Multifora.exe`.

Скриншот показывает интерфейс версии 3.x. В выпусках 2.x интерфейс отличается.

[Инструкция по установке](docs/guide/install.md) · [Все выпуски на GitHub](https://github.com/VseMirka200/multifora/releases)

## Первая обработка

1. Перетащите файлы или папки в окно.
2. Выберите операцию и проверьте параметры или предпросмотр.
3. Отметьте файлы флажками **«В работу»** и запустите обработку. Если отметок нет, Мультифора обработает все подходящие строки, видимые с учётом поиска и фильтров.

[Очередь и клавиши](docs/user/usage.md) · [Настройки](docs/reference/settings.md) · [Устранение неполадок](docs/user/troubleshooting.md)

## Сборка из исходников

Понадобятся Rust **1.95 или новее** и Visual Studio Build Tools с компонентами C++ для MSVC x64.

```powershell
git clone https://github.com/VseMirka200/multifora.git
cd multifora
rustup toolchain install stable --profile minimal --component rustfmt --component clippy
cargo +stable run --locked -p multifora-app --bin Multifora
```

| Компонент | Назначение |
| --- | --- |
| [`multifora-core`](crates/multifora-core/README.md) | Правила обработки, форматы и шаблоны |
| [`multifora-platform`](crates/multifora-platform/README.md) | Файловые операции, профиль, журнал, движки и интеграция с Windows |
| [`multifora-app`](crates/multifora-app/README.md) | Интерфейс eframe/egui, очередь и предпросмотр |

[Архитектура](docs/architecture.md) · [Проверки перед PR](docs/development/contributing.md#проверки) · [Windows-сборка](docs/development/rust-preview.md) · [GitHub Actions](.github/workflows/README.md) · [Журнал изменений](docs/project/changelog.md)

## Обратная связь и лицензия

[Сообщить об ошибке или предложить улучшение](docs/user/feedback.md) · [Сообщить об уязвимости конфиденциально](docs/project/security.md) · [Поддержать проект](https://dalink.to/vsemirka200)

Код Мультифоры распространяется по [лицензии MIT](LICENSE). Условия для движков и сторонних компонентов описаны в [каталоге лицензий](licenses/README.md).

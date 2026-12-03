# Архитектура Multifora

Multifora — настольное приложение Windows x64 на Python 3.15 и PySide6. Переименование выполняется средствами Python. Конвертация, объединение и сжатие используют локальные CLI ArtCraft.

## Карта кода

| Каталог | Назначение модулей |
| --- | --- |
| [`app/`](https://github.com/VseMirka200/multifora/tree/main/app) | `main` настраивает Qt и журналирование, передаёт аргументы работающему экземпляру или открывает главное окно. |
| [`app/config/`](https://github.com/VseMirka200/multifora/tree/main/app/config) | `app_identity` задаёт версию, имена и ссылки. `settings_values` нормализует значения и поддерживает прежние поля настроек. |
| [`app/domain/`](https://github.com/VseMirka200/multifora/tree/main/app/domain) | `file_models` описывает метаданные и снимки файлов. `operation_requests` и `operation_result` задают контракты операций. `conversion_formats`, `file_types` и `craft_routes` определяют расширения, классификацию и доступные операции. `rename_templates` преобразует текст и даты для шаблонов. |
| [`app/services/`](https://github.com/VseMirka200/multifora/tree/main/app/services) | `rename_plan` рассчитывает итоговые пути для предпросмотра и выполнения. `rename_validation` проверяет имена и коллизии. `rename_transaction` выполняет пакетное переименование и откат. |
| [`app/infrastructure/`](https://github.com/VseMirka200/multifora/tree/main/app/infrastructure) | `filesystem` нормализует пути, подбирает имена и публикует результаты. `assets` определяет расположение ресурсов и точки повторного запуска. `app_data` и `runtime_logging` обслуживают локальный профиль и журнал. `settings_storage` читает, мигрирует и записывает JSON. `app_ipc` обслуживает запуск единственного экземпляра, токен и очередь, а `ipc_server` принимает пути через Qt Local Socket. `app_icons` загружает иконки и готовит ICO для Windows. |
| [`app/integrations/`](https://github.com/VseMirka200/multifora/tree/main/app/integrations) | `craft_bridge` находит CLI и преобразует операции в команды. `craft_install` проверяет архивы и устанавливает CLI, `craft_releases` ищет выпуски движков. `update_checker` ищет выпуски Multifora, `auto_updater` проверяет и загружает установщик. |
| [`app/workers/`](https://github.com/VseMirka200/multifora/tree/main/app/workers) | `factory` выбирает обработчик по типу запроса. `operation_worker` задаёт жизненный цикл и сигналы операции, `common` содержит общие функции прогресса и ошибок. `rename_worker` и `craft_worker` выполняют файловые операции, `file_metadata_worker` собирает метаданные очереди. |
| [`app/infrastructure/windows/`](https://github.com/VseMirka200/multifora/tree/main/app/infrastructure/windows) | Регистрирует команды Проводника и создаёт ярлыки. Панель настроек отображает результаты этих действий. |
| [`app/ui/operations/`](https://github.com/VseMirka200/multifora/tree/main/app/ui/operations) | Пакеты `rename`, `conversion`, `compression` и `merge` содержат параметры, предпросмотр и запуск соответствующих операций. Общие модули управляют рабочим потоком, вкладками, прогрессом и результатами. |
| [`app/ui/queue/`](https://github.com/VseMirka200/multifora/tree/main/app/ui/queue) | Таблица, поиск и фильтрация, контекстные действия и выбор рабочего набора файлов. |
| [`app/ui/settings/`](https://github.com/VseMirka200/multifora/tree/main/app/ui/settings) | Страницы настроек, привязка интерфейса к сохранённым данным и управление обновлениями приложения и движков. |
| [`app/ui/theme/`](https://github.com/VseMirka200/multifora/tree/main/app/ui/theme) | Палитра, типографика, иконки и стили приложения. |
| [`app/ui/widgets/`](https://github.com/VseMirka200/multifora/tree/main/app/ui/widgets) | Общие кнопки, поля, меню, диалоги и поле выбора папки. `workspace` содержит зону перетаскивания и сводку очереди. |
| [`app/ui/`](https://github.com/VseMirka200/multifora/tree/main/app/ui) | `ui_main` собирает главное окно. `ribbon` и `support_page` отвечают за навигацию и справку. В `mixins` остаются жизненный цикл окна и журналирование. |
| [`tests/`](https://github.com/VseMirka200/multifora/tree/main/tests) | Проверки Qt, IPC, настроек, файловых транзакций, маршрутов Craft, обновлений и правил выпуска. `conftest.py` обрабатывает отложенное удаление объектов Qt. |
| [`scripts/`](https://github.com/VseMirka200/multifora/tree/main/scripts), [`.github/`](https://github.com/VseMirka200/multifora/tree/main/.github) | Установка Craft CLI, упаковка PyInstaller и Inno Setup, проверки CI и выпуск. |
| [`assets/`](https://github.com/VseMirka200/multifora/tree/main/assets), [`engines/`](https://github.com/VseMirka200/multifora/tree/main/engines), [`docs/`](README.md) | Ресурсы приложения, закреплённые выпуски Craft, документация в Markdown. |

## Направление зависимостей

- Модель таблицы хранит флажки. [Выбор рабочего набора](https://github.com/VseMirka200/multifora/blob/main/app/ui/queue/selection.py) учитывает отметки и видимые строки и возвращает число скрытых отметок для сводки.
- `app/domain/merge.py` определяет форматы результата и фиксирует порядок документов и страниц. `app/services/craft_operations.py` выполняет файловые операции через адаптер Craft, а рабочий поток Qt передаёт прогресс, предупреждения и результаты.
- `app/ui/widgets/workspace.py` содержит зону добавления файлов и сводку очереди. `app/ui/settings/updates.py` управляет фоновой проверкой и установкой обновлений отдельно от построения страниц настроек.

1. `main` связывает графический интерфейс и инфраструктуру запуска.
2. `ui` формирует типизированный запрос и запускает обработчик через `workers`. Результат и прогресс возвращаются сигналами Qt. Интерфейс использует общие правила форматов и предпросмотра.
3. `workers` используют контракты `domain`, сценарии `services`, файловую инфраструктуру и адаптеры Craft.
4. `services` используют файловую инфраструктуру для проверки и изменения путей. Адаптеры `integrations` используют конфигурацию и расположение ресурсов.
5. `domain` и `config` используют стандартную библиотеку. Работа с внешними процессами, сетью, Qt и сохранением настроек размещена за их пределами. `FileItem` читает метаданные пути по существующему контракту. Снимок `OperationFile` передаётся в рабочий поток.

Прежние импорты `core.*`, `app.core.*` и `app.ui.ui_components` поддерживаются для совместимости. В новом коде используйте пути из таблицы. Основные тесты используют актуальные модули. Отдельная проверка подтверждает совместимость экспортируемых имён.

## Запуск, ресурсы и проверка

- `start_multifora.bat` и `Multifora.spec` используют `multifora_start.py`. Из корня репозитория доступен `python -m app.main`. Ярлыки и меню Проводника при таком запуске ссылаются на корневой скрипт.
- `python -m scripts.install_engines --help` показывает интерфейс установки движков. В рабочем дереве используются корневые `assets/` и `engines/`. Собранное приложение читает их из каталога PyInstaller `_internal`.
- В `assets/ui/` хранятся иконки интерфейса, стрелки прокрутки и миниатюры тем. Исходный логотип приложения находится в `assets/icon.ico`, на этот путь также ссылаются ярлыки Windows. Макеты из `assets/overview/` хранятся в репозитории отдельно от ресурсов сборки.
- Версию для релиза и установщика определяет `APP_VERSION` в `app/config/app_identity.py`. Настройки, журналы и IPC используют профиль Windows. Зависимости закреплены в `requirements/`, а Ruff и pytest настроены в `pyproject.toml`. При необходимости `MULTIFORA_VERSION` задаётся в окружении процесса для проверки обновлений.
- Проект запускается из рабочего дерева и собирается через PyInstaller. Зависимости, настройки Ruff и pytest и исключения `.gitignore` подходят для этой схемы. Приложение читает значения окружения напрямую, поэтому пример файла `.env` не требуется. Mypy в текущий набор проверок не входит.
- Для проверки используйте `python -m ruff check .`, `python -m pytest -q` с `QT_QPA_PLATFORM=offscreen` и сборку через `python -m PyInstaller Multifora.spec`. Используйте копии исходных файлов для ручной проверки операций.


## Состояние операций и сборка

- Конвертация и сжатие используют общее поле выбора папки. Предпросмотр, запуск и запись настроек читают одни значения. Прежние ключи JSON сохраняются.
- Переименование читает поля по общей схеме шаблона. Правила формирования имени принимают те же параметры, которые записываются при сохранении шаблона.
- Рабочий поток отдельно передаёт результат операции и сигнал завершения потока. Интерфейс обновляет кнопки и завершает отложенное закрытие по сигналу завершения.
- Локальная и автоматическая переносимые сборки запускают [общий сценарий сборки](https://github.com/VseMirka200/multifora/blob/main/scripts/build_app.bat). [Проверка состава](https://github.com/VseMirka200/multifora/blob/main/scripts/verify_application_bundle.ps1) сверяет иконку, ресурсы, лицензии и манифест. Установщик дополнительно включает пять закреплённых движков и проверяется в изолированном профиле.

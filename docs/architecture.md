# Архитектура Multifora

Мультифора — настольное приложение для 64-разрядной Windows. Окно написано на Python 3.15 с PySide6. Переименование выполняет сама программа. Для конвертации, объединения и сжатия она запускает локальные инструменты ArtCraft.

## Карта кода

| Каталог | Назначение модулей |
| --- | --- |
| [`app/`](https://github.com/VseMirka200/multifora/tree/main/app) | `main` настраивает Qt и журналирование, передаёт аргументы работающему экземпляру или открывает главное окно. |
| [`app/config/`](https://github.com/VseMirka200/multifora/tree/main/app/config) | `app_identity` задаёт версию, имена и ссылки. `settings_values` нормализует значения и поддерживает прежние поля настроек. |
| [`app/domain/`](https://github.com/VseMirka200/multifora/tree/main/app/domain) | `file_models` описывает метаданные и снимки файлов. `operation_requests` и `operation_result` задают контракты операций. `conversion_formats`, `file_types` и `craft_routes` определяют расширения, классификацию и доступные операции. `rename_templates` преобразует текст и даты для шаблонов. |
| [`app/services/`](https://github.com/VseMirka200/multifora/tree/main/app/services) | `rename_plan` рассчитывает итоговые пути для предпросмотра и выполнения. `rename_validation` проверяет имена и коллизии. `rename_transaction` выполняет пакетное переименование и откат. |
| [`app/infrastructure/`](https://github.com/VseMirka200/multifora/tree/main/app/infrastructure) | `filesystem` нормализует пути, подбирает имена и публикует результаты. `assets` определяет расположение ресурсов и точки повторного запуска. `app_data` и `runtime_logging` обслуживают локальный профиль и журнал. `settings_storage` читает, мигрирует и записывает JSON. `app_ipc` обслуживает запуск единственного экземпляра, токен и очередь, а `ipc_server` принимает пути через Qt Local Socket. `app_icons` загружает иконки и готовит ICO для Windows. |
| [`app/integrations/craft/`](https://github.com/VseMirka200/multifora/tree/main/app/integrations/craft) | `bridge` находит CLI и преобразует операции в команды. `pdf_docx` восстанавливает символьные стили, `pdf_docx_layout` перестраивает текстовые страницы по геометрии PDF. `install` проверяет архивы и устанавливает CLI, `releases` ищет выпуски движков. |
| [`app/integrations/updates/`](https://github.com/VseMirka200/multifora/tree/main/app/integrations/updates) | `checker` ищет выпуски Мультифоры. `installer` загружает и проверяет установщик. |
| [`app/workers/`](https://github.com/VseMirka200/multifora/tree/main/app/workers) | `factory` выбирает рабочий поток для задачи. `operation_worker` отвечает за отмену, сбор ошибок и передачу результата. `rename_worker` переименовывает файлы, `craft_worker` запускает Craft, а `file_metadata_worker` читает сведения о файлах в очереди. |
| [`app/infrastructure/windows/`](https://github.com/VseMirka200/multifora/tree/main/app/infrastructure/windows) | Регистрирует команды Проводника и создаёт ярлыки. Панель настроек отображает результаты этих действий. |
| [`app/ui/operations/`](https://github.com/VseMirka200/multifora/tree/main/app/ui/operations) | Пакеты `rename`, `conversion`, `compression` и `merge` содержат параметры, предпросмотр и запуск соответствующих операций. Общие модули управляют рабочим потоком, вкладками, прогрессом и результатами. |
| [`app/ui/queue/`](https://github.com/VseMirka200/multifora/tree/main/app/ui/queue) | Таблица, поиск и фильтры, выбор рабочего набора файлов и команды для выбранных строк. |
| [`app/ui/settings/`](https://github.com/VseMirka200/multifora/tree/main/app/ui/settings) | Страницы настроек, привязка интерфейса к сохранённым данным и управление обновлениями приложения и движков. |
| [`app/ui/theme/`](https://github.com/VseMirka200/multifora/tree/main/app/ui/theme) | Палитра, типографика, иконки и стили приложения. |
| [`app/ui/widgets/`](https://github.com/VseMirka200/multifora/tree/main/app/ui/widgets) | Общие кнопки, поля, меню, диалоги и поле выбора папки. `workspace` содержит зону перетаскивания и сводку очереди. |
| [`app/ui/window/`](https://github.com/VseMirka200/multifora/tree/main/app/ui/window) | Главное окно и его жизненный цикл, навигация, справка и журнал операций. |
| [`app/diagnostics/`](https://github.com/VseMirka200/multifora/tree/main/app/diagnostics) | Сценарий проверки установленной сборки. |
| [`tests/`](https://github.com/VseMirka200/multifora/tree/main/tests) | `ui` проверяет интерфейс, `operations` — файловые операции, `integrations` — системные и внешние интеграции, `project` — структуру проекта и выпуск. Общая настройка Qt находится в `conftest.py`. |
| [`scripts/`](https://github.com/VseMirka200/multifora/tree/main/scripts), [`.github/`](https://github.com/VseMirka200/multifora/tree/main/.github) | `scripts/engines` устанавливает Craft CLI и готовит комплект движков для установщика. `scripts/build` хранит настройки и сценарии сборки. В `.github` находятся workflow и сценарии CI. |
| [`assets/`](https://github.com/VseMirka200/multifora/tree/main/assets), [`engines/`](https://github.com/VseMirka200/multifora/tree/main/engines), [`docs/`](README.md), [`design/`](https://github.com/VseMirka200/multifora/tree/main/design) | Ресурсы приложения, манифест Craft, документация и макеты интерфейса соответственно. |

## Что происходит после нажатия кнопки запуска

1. Окно собирает выбранные параметры и определяет, какие файлы попадут в работу. Если есть отметки, берёт видимые отмеченные строки. Если отметок нет, берёт все видимые строки. Скрытые фильтром отметки учитываются в сводке очереди.
2. Окно передаёт файлы и параметры в фоновый поток. Имена, размеры и другие данные исходников для задачи собраны в `OperationFile`, поэтому рабочему потоку не нужно обращаться к таблице.
3. Фоновая задача переименовывает файлы или запускает нужный движок Craft. Сложные случаи, например обмен именами между файлами, обрабатываются в `app/services/`.
4. Поток отправляет результат сигналом `result_ready`. Окно обновляет очередь и журнал. Сигнал Qt `finished` сообщает, что поток уже остановился. После этого окно снова проверяет доступность кнопок запуска и может завершить отложенное закрытие.

Правила форматов, имён и объединения находятся в `app/domain/`. Значения настроек разбираются в `app/config/`. Qt, сеть, внешние программы и запись настроек обслуживают отдельные модули из таблицы.

Прежние импорты `core.*`, `app.core.*` и `app.ui.ui_components` поддерживаются для совместимости. В новом коде используйте пути из таблицы. Основные тесты используют актуальные модули. Отдельная проверка подтверждает совместимость экспортируемых имён.

## Запуск, ресурсы и проверка

- `start_multifora.bat` и `scripts/build/Multifora.spec` используют `multifora_start.py`. Из корня репозитория доступен `python -m app.main`. Ярлыки и меню Проводника при таком запуске ссылаются на корневой скрипт.
- `python -m scripts.engines.install --help` показывает интерфейс установки движков. В рабочем дереве используются корневые `assets/` и `engines/`. Собранное приложение читает их из каталога PyInstaller `_internal`.
- В `assets/ui/` хранятся иконки интерфейса, стрелки прокрутки и миниатюры тем. Исходный логотип приложения находится в `assets/icon.ico`, на этот путь также ссылаются ярлыки Windows. Макеты из `design/` хранятся в репозитории отдельно от ресурсов сборки.
- `APP_VERSION` в `app/config/app_identity.py` задаёт версию локальной сборки и минимальную версию автоматического выпуска. GitHub Actions записывает выбранную версию в сборку приложения и установщика. Настройки, журналы и IPC используют профиль Windows. Зависимости закреплены в `requirements/`, а Ruff и pytest настроены в `pyproject.toml`. При необходимости `MULTIFORA_VERSION` задаётся в окружении процесса для проверки обновлений.
- Проект запускается из рабочего дерева и собирается через PyInstaller. Зависимости, настройки Ruff и pytest и исключения `.gitignore` подходят для этой схемы. Приложение читает значения окружения напрямую, поэтому пример файла `.env` не требуется. Mypy в текущий набор проверок не входит.
- Для проверки используйте `python -m ruff check .`, `python -m pytest -q` с `QT_QPA_PLATFORM=offscreen` и сборку через `python -m PyInstaller scripts/build/Multifora.spec`. Используйте копии исходных файлов для ручной проверки операций.


## Состояние операций и сборка

- Конвертация и сжатие берут названия способов сохранения из `app/ui/widgets/output_folder.py`. Предпросмотр, запуск и настройки используют один и тот же выбранный режим и путь. Прежние ключи JSON сохраняются.
- Переименование берёт параметры из той же схемы, по которой сохраняются шаблоны. Предпросмотр и обработка используют один расчёт новых имён.
- Журнал содержит действия пользователя, итог файловых операций и технические сообщения. Например, при сбое связи с GitHub окно показывает короткое объяснение, а причина ошибки остаётся в журнале.
- Локальная и автоматическая переносимые сборки запускают [общий сценарий сборки](https://github.com/VseMirka200/multifora/blob/main/scripts/build/build_app.bat). [Проверка состава](https://github.com/VseMirka200/multifora/blob/main/scripts/build/verify_application_bundle.ps1) сверяет иконку, ресурсы, лицензии и манифест. Установщик дополнительно включает пять закреплённых движков и проверяется в изолированном профиле.

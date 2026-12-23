# Графический интерфейс

| Где смотреть | Что менять |
| --- | --- |
| [mod.rs](mod.rs), [frame.rs](frame.rs), [workspace.rs](workspace.rs) и [layout.rs](layout.rs) | Состояние окна, порядок обработки кадра, компоновку основной области и панели. |
| [shortcuts.rs](shortcuts.rs) | Клавиатурные команды основной области, очереди и результатов. |
| [queue/](queue/README.md) и [explorer_import.rs](explorer_import.rs) | Таблицу, поиск, фильтры, выделение и группировку путей из Проводника. |
| [parameters.rs](parameters.rs) и [operation.rs](operation.rs) | Параметры, подготовку запуска и подтверждение операций. |
| [dialogs.rs](dialogs.rs), [windows.rs](windows.rs) и [progress.rs](progress.rs) | Диалоги, дополнительные окна и ход обработки. |
| [rename/](rename/mod.rs) и [pages/](pages/mod.rs) | Редактор переименования, библиотеку шаблонов, предпросмотр новых имён и сетку страниц объединения. |
| [settings.rs](settings.rs), [support.rs](support.rs) и [results.rs](results.rs) | Настройки, справка с ручной проверкой обновлений и результаты. |
| [theme/](theme/README.md) и [motion.rs](motion.rs) | Общие элементы оформления и анимацию переходов. |

[Макеты и значки](../../../../assets/ui/README.md) лежат в ресурсах приложения. Тесты взаимодействия находятся в [tests.rs](tests.rs) и рядом с соответствующими панелями.

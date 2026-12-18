# Адаптер ArtCraft

| Файлы | Назначение |
| --- | --- |
| [locator.rs](locator.rs), [releases.rs](releases.rs), [install.rs](install.rs) | Поиск движка, выбор официального выпуска, проверка и установка архива. |
| [bridge.rs](bridge.rs), [process.rs](process.rs) | Формирование аргументов CLI, запуск, чтение вывода и отмена. |
| [operations.rs](operations.rs), [frames.rs](frames.rs) | Обработка пользовательских запросов и чтение признаков кадров или страниц. |

Закреплённые версии находятся в [манифесте движков](../../../../engines/README.md). При изменении маршрута или команды проверьте [контракты адаптера](../../tests/craft_bridge.rs) и [пример запуска официального CLI](../../examples/README.md).

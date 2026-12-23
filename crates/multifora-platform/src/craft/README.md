# Адаптер ArtCraft

| Файлы | Назначение |
| --- | --- |
| [locator.rs](locator.rs), [releases.rs](releases.rs), [install/](install/mod.rs) | Поиск движка, выбор официального выпуска, загрузка и установка движка. Правила распаковки находятся в [archive.rs](install/archive.rs). |
| [bridge.rs](bridge.rs), [process.rs](process.rs) | Формирование аргументов CLI, запуск, чтение вывода и отмена. |
| [operations.rs](operations.rs) | Координация пакета, прогресс и учёт результатов. |
| [conversion.rs](operations/conversion.rs), [compression.rs](operations/compression.rs), [merge.rs](operations/merge.rs) | Конвертация и экспорт страниц, сжатие, объединение PDF и DOCX. |
| [frames.rs](frames.rs) | Чтение признаков нескольких кадров или страниц. |

Закреплённые версии находятся в [манифесте движков](../../../../engines/README.md). При изменении маршрута или команды проверьте [контракты адаптера](../../tests/craft_bridge.rs) и [пример запуска официального CLI](../../examples/README.md).

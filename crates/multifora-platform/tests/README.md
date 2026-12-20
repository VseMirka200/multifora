# Платформенные тесты

| Файлы | Что проверяют |
| --- | --- |
| [filesystem_parity.rs](filesystem_parity.rs) и [path_parity.rs](path_parity.rs) | Коллизии, перестановки, отмену и правила сравнения путей. |
| [metadata_parity.rs](metadata_parity.rs) | Типы и снимки файлов, заголовки изображений и даты. |
| [journal_parity.rs](journal_parity.rs) | Совместимость и экспорт журнала. |
| [worker_parity.rs](worker_parity.rs) | Сканирование очереди и жизненный цикл задач. |
| [craft_bridge.rs](craft_bridge.rs) | Аргументы CLI, публикацию результата, отмену и повторную обработку. |

[Файлы для тестов](fixtures/README.md) читаются как образцы. Операции записи и удаления используют временные копии.

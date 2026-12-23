# multifora-platform

Платформенный пакет выполняет операции для контроллера и реализует системные части контрактов из [multifora-core](../multifora-core/README.md).

| Где смотреть | Что там находится |
| --- | --- |
| [filesystem/](src/filesystem/README.md) | Пути, метаданные и публикация результатов без перезаписи. |
| [profile/](src/profile/README.md) | Хранилище настроек, миграция, резервные копии и журнал. |
| [ipc/](src/ipc/README.md) и [shell/](src/shell/README.md) | Один экземпляр приложения и интеграция с Windows. |
| [worker/](src/worker/README.md) | Фоновые задачи чтения метаданных и выполнения операций. |
| [craft/](src/craft/README.md) | Установка, поиск и запуск CLI ArtCraft. |
| [updates/](src/updates/mod.rs) | Проверка тегов опубликованных выпусков и подготовка подписанного установщика. |

[Тесты](tests/README.md) проверяют операции на временных файлах и профилях. Для проверки официального CLI есть [пример ArtCraft](examples/README.md).

```powershell
cargo test -p multifora-platform --locked
```

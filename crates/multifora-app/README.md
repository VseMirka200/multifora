# multifora-app

Библиотека описывает состояние приложения, а бинарный файл `Multifora` запускает интерфейс eframe/egui. [main.rs](src/main.rs) создаёт приложение, принимает пути запуска и подключает механизм одного экземпляра.

| Где смотреть | Что там находится |
| --- | --- |
| [desktop/](src/desktop/README.md) | Окно приложения, панели, команды пользователя и диалоги. |
| [controller/](src/controller/README.md) | Импорт, подготовка запросов, фоновые операции и сохранение состояния. |
| [queue/](src/queue/README.md) | Строки очереди, фильтрация, сортировка и команды над файлами. |
| [preview/](src/preview/README.md) | Данные предпросмотра переименования, объединения и путей вывода. |
| [engine_settings.rs](src/engine_settings.rs) | Управление проверкой и установкой движков из настроек. |
| [tests/](tests/README.md) | Интеграционные тесты библиотеки приложения. |

```powershell
cargo run --locked -p multifora-app --bin Multifora
cargo test -p multifora-app --locked
```

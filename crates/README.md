# Пакеты Rust

| Пакет | За что отвечает |
| --- | --- |
| [multifora-core](multifora-core/README.md) | Форматы, контракты и правила файловых операций. |
| [multifora-platform](multifora-platform/README.md) | Файловая система, профиль, Windows и запуск ArtCraft. |
| [multifora-app](multifora-app/README.md) | Контроллер, очередь, предпросмотр и интерфейс. |

`multifora-core` используется обоими пакетами. `multifora-app` вызывает системные операции через `multifora-platform`. Версия и минимальная версия Rust заданы в общем [Cargo.toml](../Cargo.toml).

[Архитектура репозитория](../docs/architecture.md) · [Порядок проверок](../AGENTS.md)

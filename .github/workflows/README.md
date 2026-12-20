# Рабочие процессы GitHub Actions

| Файл | Что выполняет |
| --- | --- |
| [rust-migration.yml](rust-migration.yml) | Проверяет workspace на Windows и Linux, включая тесты, Rustdoc и сборку. |
| [rust-windows-package.yml](rust-windows-package.yml) | Собирает Windows Preview, проверяет запуск и упаковку. |
| [rust-artcraft-smoke.yml](rust-artcraft-smoke.yml) | Проверяет работу официальных бинарных файлов ArtCraft. |
| [rust-performance.yml](rust-performance.yml) | Сравнивает текущую и базовую Windows-сборки. |
| [docs.yml](docs.yml) | Собирает сайт Material for MkDocs, проверяет ресурсы и публикует документацию. |
| [security.yml](security.yml) и [dependency-review.yml](dependency-review.yml) | Проверяют безопасность и изменения зависимостей. |

Скрипты, которые запускают эти процессы, перечислены в [scripts/README.md](../../scripts/README.md).

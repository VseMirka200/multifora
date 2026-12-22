# Рабочие процессы GitHub Actions

| Файл | Что выполняет |
| --- | --- |
| [rust-migration.yml](rust-migration.yml) | Проверяет Rust в Windows и Linux при push и pull request в `main`. Для релизных PR проверяет ArtCraft и пакет для ручной установки. |
| [rust-windows-package.yml](rust-windows-package.yml) | По ручному запуску проверяет и сохраняет пакет Windows Preview в артефакте с SHA коммита в имени. |
| [rust-artcraft-smoke.yml](rust-artcraft-smoke.yml) | Проверяет шесть официальных ArtCraft CLI при изменениях движков, связанных crates, лицензий или конфигурации Cargo. |
| [rust-performance.yml](rust-performance.yml) | По ручному запуску сравнивает текущую и базовую Windows-сборки. |
| [docs.yml](docs.yml) | Собирает сайт Material for MkDocs, проверяет ресурсы и публикует документацию. |
| [security.yml](security.yml) и [dependency-review.yml](dependency-review.yml) | `cargo deny` проверяет зависимости для Windows и Linux. CodeQL анализирует Rust при push и pull request в `main`, по расписанию и при ручном запуске. Проверка изменений зависимостей запускается в pull request в `main`. |
| [workflow-lint.yml](workflow-lint.yml) | Проверяет YAML, выражения и структуру workflow через actionlint при изменениях в `.github/workflows/`. |
| [rust-stable-package.yml](rust-stable-package.yml) | При push в `main` создаёт стабильный выпуск для новой версии workspace после проверок Rust, ArtCraft, безопасности и установщика. Ручной запуск готовит артефакты на существующем теге. |

Для проверки конкретного запуска сопоставьте SHA коммита с SHA в GitHub Actions. Скрипты перечислены в [scripts/README.md](../../scripts/README.md).

Правила ветки `main` требуют статусы «Проверка качества в Windows», «Аудит зависимостей» и «Анализ CodeQL для Rust».

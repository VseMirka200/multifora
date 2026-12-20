# Рабочие процессы GitHub Actions

| Файл | Что выполняет |
| --- | --- |
| [rust-migration.yml](rust-migration.yml) | Проверяет Rust в Windows и Linux при push и pull request в `main`. После успешных проверок каждого push в `main` упаковывает Windows Preview и публикует его в GitHub Releases с тегом, описанием и файлами SHA-256. |
| [rust-windows-package.yml](rust-windows-package.yml) | Проверяет запуск, установку и удаление Windows Preview. Сохраняет переносимый ZIP, установщик и их контрольные суммы в артефакте с SHA коммита в имени. |
| [rust-artcraft-smoke.yml](rust-artcraft-smoke.yml) | Проверяет шесть официальных ArtCraft CLI при изменениях движков, связанных crates, лицензий или конфигурации Cargo. |
| [rust-performance.yml](rust-performance.yml) | По ручному запуску сравнивает текущую и базовую Windows-сборки. |
| [docs.yml](docs.yml) | Собирает сайт Material for MkDocs, проверяет ресурсы и публикует документацию. |
| [security.yml](security.yml) и [dependency-review.yml](dependency-review.yml) | `cargo deny` проверяет зависимости для Windows и Linux, CodeQL анализирует Rust при push и pull request в `main`, а также по расписанию. Проверка изменений зависимостей запускается в pull request в `main`. |
| [workflow-lint.yml](workflow-lint.yml) | Проверяет YAML, выражения и структуру workflow через actionlint при изменениях в `.github/workflows/`. |
| [rust-stable-package.yml](rust-stable-package.yml) | Вручную собирает подписанный стабильный пакет на теге версии после проверок Rust, ArtCraft и безопасности. |

Для проверки конкретного запуска сопоставьте SHA коммита с SHA в GitHub Actions. Скрипты перечислены в [scripts/README.md](../../scripts/README.md).

Для ручной установки автоматического Preview откройте выпуск с тегом вида `v3.0.0-preview.<полный SHA>` и скачайте установщик Windows x64. Повторный запуск для опубликованного SHA сохраняет уже выпущенный пакет. Такие сборки отмечены как предварительные. Для встроенного обновления Preview используется отдельный тег вида `vX.Y.Z-preview`.

Правила ветки `main` требуют статусы «Проверка качества в Windows», «Аудит зависимостей» и «Анализ CodeQL для Python». Последнее имя закреплено на GitHub, а задача анализирует Rust.

# Windows сборка, профиль и обновления

Multifora — нативное Rust-приложение для Windows x64. Для компиляции нужны Rust stable 1.95 или новее и MSVC Build Tools с инструментами C++ для x64. Скрипты запускаются в PowerShell 7. Для упаковки установщика и переносимого ZIP через скрипт нужен Inno Setup 6.

## Проверка и сборка

```powershell
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --release --locked
./scripts/build/build_rust_app.ps1
./scripts/build/verify_rust_imports.ps1
./scripts/build/package_rust_preview.ps1
```

## Состав Preview-пакета и движки ArtCraft

В каталоге `dist/rust-migration/` находятся `Multifora/Multifora.exe`, переносимый `Multifora-Rust-Preview-Win64.zip` и установщик `installer/Multifora-Rust-Preview-Setup-<версия>.exe`. Рядом с каждым из трёх файлов записывается контрольная сумма `.sha256`. ZIP содержит EXE, маркер канала `rust-release-channel.txt`, манифест `engines/releases.json` и каталог `licenses/`.

Шесть ArtCraft CLI устанавливаются отдельно. При первой операции приложение скачивает нужный движок из официального релиза, проверяет размер и SHA-256 и сохраняет его в `%LOCALAPPDATA%\Multifora\engines`. После загрузки движок можно использовать без сети.

## Профиль пользователя

Профиль находится в `%APPDATA%\Multifora`. Приложение сохраняет первоначальный снимок поддерживаемых файлов профиля в `rust-initial-profile-backup`. Снимок публикуется только после записи всех файлов и маркера завершения.

Перед обновлением создаётся отдельный снимок в `rust-update-backups`; первоначальный снимок не перезаписывается. В снимки входят настройки и журнал операций, включая поддерживаемые прежние расположения этих данных. Установщик не должен удалять пользовательский профиль или кеши движков.

Для ручного восстановления закройте Multifora, сохраните копию текущего профиля, проверьте маркер завершённого снимка и восстановите только нужные файлы. Не заменяйте весь каталог профиля вслепую: в нём могут находиться более новые пользовательские данные.

## Обновления и восстановление

Канал обновлений проверяет версию, разрешённый HTTPS-источник, размер загружаемого файла и SHA-256 установщика. Перед запросом Windows UAC приложение проверяет цепочку Authenticode и сравнивает SHA-256 сертификата подписанта с отпечатком издателя, заданным при сборке. Сборка без отпечатка не запускает установщик автоматически. Rust Preview и стабильный выпуск имеют отдельные каталоги и идентификаторы установки.

Снимок перед обновлением сохраняет данные профиля. Для восстановления приложения потребуется предыдущий установщик. Проверка запуска после обновления и автоматический откат файлов установки пока отсутствуют.

## Подготовка стабильного пакета

Запустите [сборку стабильного пакета Windows](https://github.com/VseMirka200/multifora/actions/workflows/rust-stable-package.yml) на теге `vX.Y.Z`, совпадающем с версией workspace. Сборка проверяет исходники и шесть ArtCraft CLI на этом коммите, запуск приложения, установку и удаление. После успешных проверок приложите к обычному релизу файлы из артефакта `Multifora-Stable-Manual-Windows-x64`. В нём находятся установщик `Multifora-Rust-Manual-Setup-X.Y.Z.exe`, переносимый ZIP и их контрольные суммы. Имена файлов оставляют этот пакет доступным для ручной установки и исключают его из автоматической установки обновлений.

Перед публикацией нужны проверки на чистых Windows 10 и 11 и пробный переход со старой установки с существующим профилем. Сохраните исправный предыдущий установщик, копию профиля и подтвердите ручное восстановление. Выпуск с неверным каналом или отсутствующим архивом для восстановления отложите.

## Проверки Windows

При push в `main` GitHub Actions запускает проверки Rust в Windows и Linux, аудит зависимостей и CodeQL. После успешных проверок Rust CI собирает и тестирует Windows Preview. Переносимый ZIP, установщик и их контрольные суммы сохраняются в артефакте `Multifora-Rust-Preview-Win64-<SHA>`. Результаты отдельных запусков приведены в [статусе перехода](cleanup-status.md#проверки-и-публикация).

После успешной упаковки GitHub Actions публикует предварительный выпуск `vX.Y.Z-preview.<полный SHA>` с Windows-установщиком, переносимым ZIP и контрольными суммами. Описание содержит заголовок коммита и ссылки на исходники и запуск CI. Автоматические сборки с SHA в теге предназначены для ручной установки. [Релизы проекта](https://github.com/VseMirka200/multifora/releases).

- [Rust CI](https://github.com/VseMirka200/multifora/actions/workflows/rust-migration.yml)
- [ArtCraft CLI smoke](https://github.com/VseMirka200/multifora/actions/workflows/rust-artcraft-smoke.yml)
- [Windows packaging](https://github.com/VseMirka200/multifora/actions/workflows/rust-windows-package.yml)
- [Cargo security audit](https://github.com/VseMirka200/multifora/actions/workflows/security.yml)

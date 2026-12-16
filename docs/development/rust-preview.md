# Windows сборка, профиль и обновления

Multifora — нативное Rust-приложение для Windows x64. Для сборки нужны Rust stable 1.95 или новее, MSVC Build Tools, PowerShell 7 и Inno Setup 6.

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

Portable ZIP содержит EXE, манифест `engines/releases.json` и каталог `licenses/`. Сами CLI-движки в пакет не входят: приложение скачивает нужный движок из официального релиза при первой операции, проверяет размер и SHA-256 и сохраняет его в `%LOCALAPPDATA%\\Multifora\\engines`. Проверяйте SHA-256 собранного архива или установщика перед запуском.

## Состав Preview-пакета и движки ArtCraft

Скрипт сборки помещает в пакет только приложение, манифест релизов ArtCraft и лицензии. ZIP и установщик не содержат сами шесть CLI-движков, поэтому для первой операции с конкретным форматом может понадобиться доступ к GitHub. После загрузки движок хранится в кеше и может использоваться без сети.

## Профиль пользователя

Профиль находится в `%APPDATA%\Multifora`. Приложение сохраняет первоначальный снимок поддерживаемых файлов профиля в `rust-initial-profile-backup`. Снимок публикуется только после записи всех файлов и маркера завершения.

Перед обновлением создаётся отдельный снимок в `rust-update-backups`; первоначальный снимок не перезаписывается. В снимки входят настройки и журнал операций, включая поддерживаемые прежние расположения этих данных. Установщик не должен удалять пользовательский профиль или кеши движков.

Для ручного восстановления закройте Multifora, сохраните копию текущего профиля, проверьте маркер завершённого снимка и восстановите только нужные файлы. Не заменяйте весь каталог профиля вслепую: в нём могут находиться более новые пользовательские данные.

## Обновления и восстановление

Канал обновлений проверяет версию, разрешённый HTTPS-источник, размер загружаемого файла и SHA-256 установщика. Установка выполняется через Windows UAC. Rust Preview имеет отдельную идентичность установщика и каталог установки; не устанавливайте его вручную поверх другой установки.

Снимок профиля перед обновлением реализован. Автоматическая проверка успешного запуска новой версии, резервирование всех файлов предыдущей установки и автоматический откат бинарников при неудачном обновлении ещё не подтверждены. До завершения этих проверок не считайте обновление транзакционным и сохраняйте резервную копию установки.

## Проверки Windows

Windows CI проверяет компиляцию, тесты, нативные DLL imports, запуск GUI, Portable ZIP, установку и повторную установку. Результат относится только к проверенному коммиту:

- [Rust CI](https://github.com/VseMirka200/multifora/actions/workflows/rust-migration.yml)
- [ArtCraft CLI smoke](https://github.com/VseMirka200/multifora/actions/workflows/rust-artcraft-smoke.yml)
- [Windows packaging](https://github.com/VseMirka200/multifora/actions/workflows/rust-windows-package.yml)
- [Cargo security audit](https://github.com/VseMirka200/multifora/actions/workflows/security.yml)

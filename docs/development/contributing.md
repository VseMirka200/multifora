# Участие в разработке

Перед участием ознакомьтесь с [Кодексом поведения](../project/code-of-conduct.md) и [политикой безопасности](../project/security.md). В Pull Request опишите изменения, причину и проверки. Для правок в окне приложите снимки соответствующих сценариев.

## Установка и запуск из исходников

Понадобятся Windows x64, Git, Rust stable для `x86_64-pc-windows-msvc` и инструменты MSVC. Команды выполняются из корня репозитория в PowerShell.

```powershell
rustup component add rustfmt clippy
cargo run --locked --bin multifora
```

`start_multifora.bat` запускает ту же команду Cargo. Версии ArtCraft указаны в `engines/releases.json`. [Архитектура](../architecture.md)

## Проверка изменений

```powershell
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-features
```

В отдельном прогоне используйте локальные ArtCraft CLI и временные файлы.

```powershell
cargo test --locked --test rust_operations -- --ignored
```

При правках файловых операций проверяйте повреждённые или недоступные файлы, коллизии, кириллицу в путях и отмену. При правках упаковки проверяйте установку, запуск и удаление в отдельной Windows-среде. [Стандарт кодирования](coding-standard.md)

## Документация

```powershell
cargo run --locked --features docs --bin multifora-docs -- build/site
```

Сборка проверяет относительные ссылки и якоря. Для локального просмотра откройте `build/site/index.html`. При изменении поведения обновите [руководство пользователя](../user/usage.md).

## Выпуск версии

```powershell
.\scripts\build\build_rust.ps1
.\scripts\build\build_rust_installer.ps1 -BundleEngines
```

Для установщика требуется Inno Setup 6. Портативное приложение появляется в `dist/Multifora-Rust/`, установщик и сценарий тихой установки — в `dist/installer/`. Версия Cargo служит минимальной версией автоматического выпуска. При выпуске по тегу он должен совпадать с версией `Cargo.toml`. CI проверяет принадлежность коммита к `main`, проверяет установленную сборку и публикует файлы с SHA-256. [Процесс выпуска](https://github.com/VseMirka200/multifora/blob/main/.github/workflows/release.yml)

## Лицензия

Проект распространяется по [лицензии MIT](../project/license.md). При добавлении кода и ресурсов сохраняйте применимые лицензионные уведомления.

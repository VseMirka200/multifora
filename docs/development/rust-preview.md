# Rust Preview — сборка и защита профиля

Внешний вид принят; сравнение пикселей с Qt прекращено. Историческая ветка: [archive/python-qt-before-rust-cleanup](https://github.com/VseMirka200/multifora/tree/archive/python-qt-before-rust-cleanup).

Сборка на Windows x64: Rust stable, MSVC Build Tools, PowerShell 7, Inno Setup 6.

```powershell
cargo fmt --all
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --release --locked
./scripts/build/build_rust_app.ps1
./scripts/build/verify_rust_imports.ps1
./scripts/build/package_rust_preview.ps1
```

Готовое приложение использует EXE, engines/releases.json и licenses; исходные SVG и ICO встроены в EXE. Отдельный EXE необходимо хранить рядом с ресурсами поставки. Portable ZIP не устанавливает Python/Qt.

Перед первым открытием профиля Rust сохраняет исходные байты настроек и журнала в %USERPROFILE%/AppData/Roaming/Multifora/rust-initial-profile-backup. Маркер complete появляется только после записи файлов. Не переименовывайте или удаляйте эту папку без отдельной копии.

Для ручного восстановления закройте обе версии, сохраните копию текущего профиля, затем восстановите нужные файлы из снимка. Не заменяйте настройки вслепую: settings-current.json соответствует прежнему основному multifora_settings.json; остальные settings-legacy-* соответствуют трём прежним путям. journal-current.txt и journal-legacy.txt соответствуют logs и lods. Полный автоматический откат установки и обновление поверх старого установленного приложения пока не подтверждены. Preview сохраняет отдельную идентичность установщика. Статус RC не присваивается.

Матрица GitHub Actions проверяет Rust, запуск распакованного ZIP, установку/повторную установку и native DLL imports. Проверки должны пройти для конкретного коммита.

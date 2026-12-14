# Участие в разработке

[На главную](../README.md) · [Архитектура](../architecture.md) · [Стандарт кодирования](coding-standard.md)

## Установка и запуск из исходников

Windows x64, Rust stable, MSVC Build Tools, Git и PowerShell 7. Для установщика — Inno Setup 6.

```powershell
git clone --branch rust-migration https://github.com/VseMirka200/multifora.git
cd multifora
rustup component add rustfmt clippy
cargo run --locked -p multifora-app --bin Multifora
```

## Проверки

```powershell
cargo fmt --all
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --release --locked
```

ArtCraft smoke и Windows-пакетирование описаны в [инструкции](rust-preview.md). Чтобы проверить изменения сайта, установите mdBook командой `cargo install mdbook --version 0.5.4 --locked` и запустите `mdbook build` из корня репозитория.

## Подготовка Pull Request

Сохраняйте локальные правки, добавляйте регрессионные тесты, проверяйте файловые операции на копиях. Указывайте реальные проверки и ограничения. Принятый дизайн и стабильный выпуск не меняйте без отдельного разрешения.

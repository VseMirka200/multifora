# Участие в разработке

[На главную](../README.md) · [Архитектура](../architecture.md) · [Стандарт кодирования](coding-standard.md)

## Установка и запуск из исходников

Windows x64, Rust stable, MSVC Build Tools, Git и PowerShell 7. Для установщика — Inno Setup 6.

```powershell
git clone https://github.com/VseMirka200/multifora.git
cd multifora
rustup toolchain install stable --profile minimal --component rustfmt --component clippy
cargo run --locked -p multifora-app --bin Multifora
```

## Проверки

```powershell
cargo fmt --all
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
$env:RUSTDOCFLAGS = '-D warnings'
cargo doc --workspace --no-deps --locked
cargo build --workspace --release --locked
```

ArtCraft smoke и Windows-пакетирование описаны в [инструкции](rust-preview.md).

## Сайт документации

Редактируйте исходники в `docs/`. Оглавление задаётся в `docs/SUMMARY.md`, адрес сайта и перенаправления — в `book.toml`. Между страницами используйте относительные ссылки на `.md`, чтобы они работали и в GitHub, и после сборки.

Установите `mdBook` и соберите сайт из корня репозитория.

```powershell
cargo install mdbook --version 0.5.4 --locked
mdbook build
```

Готовый сайт находится в `site/`. Для предпросмотра в браузере запустите `mdbook serve --open`. Поиск, темы, копирование примеров и навигацию по заголовкам предоставляет mdBook. Стили карточек и ссылок находятся в `docs/multifora.css`. Сборка документации проверяется в GitHub Actions, а публикация на GitHub Pages выполняется из `main`. [Процесс сборки и публикации](https://github.com/VseMirka200/multifora/actions/workflows/docs.yml).

## Подготовка Pull Request

Сохраняйте локальные правки, добавляйте регрессионные тесты, проверяйте файловые операции на копиях. Указывайте реальные проверки и ограничения. Принятый дизайн и стабильный выпуск не меняйте без отдельного разрешения.

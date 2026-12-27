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
cargo build --workspace --release --locked
```

Справочник API можно собрать отдельно командой `cargo doc --workspace --no-deps --locked`. В CI предупреждения rustdoc считаются ошибками.

CI запускает тесты в Windows и Linux с `--no-fail-fast`, чтобы собрать результаты всех тестовых целей. При разборе сбоя сверяйте SHA запуска с проверяемым коммитом. [Rust CI](https://github.com/VseMirka200/multifora/actions/workflows/rust-migration.yml) · [Проверка движков и упаковка Windows](rust-preview.md#проверки-windows).

## Сайт документации

Редактируйте страницы в `docs/`. Адрес сайта, тема и меню задаются в `mkdocs.yml`. Между страницами используйте относительные ссылки на `.md`, чтобы они работали и в GitHub, и после сборки.

Установите зависимости в окружение Python и соберите сайт из корня репозитория.

```powershell
python -m pip install -r requirements-docs.txt
python -m mkdocs build --strict
./scripts/checks/docs/verify_docs_links.ps1
```

Откройте `site/index.html` прямо в браузере. Проверка ссылок охватывает страницы, якоря, изображения и перенаправления. Если сайт собран через `--site-dir`, передайте тот же каталог проверке через `-Site`. Для предпросмотра с автоматическим обновлением запустите `python -m mkdocs serve` и откройте `http://127.0.0.1:8000/multifora/`. GitHub Actions проверяет локальную сборку и версию для GitHub Pages и публикует сайт из `main`. [Процесс сборки и публикации](https://github.com/VseMirka200/multifora/actions/workflows/docs.yml).

Критические исправления и обновления безопасности Material for MkDocs выпускаются до 5 мая 2027 года. При переходе на другой генератор проверьте сборку для GitHub Pages, открытие локальных HTML-файлов, поиск и перенаправления со старых адресов. [Объявление разработчиков Material for MkDocs](https://github.com/squidfunk/mkdocs-material/issues/8523).

## Подготовка Pull Request

Сохраняйте локальные правки, добавляйте регрессионные тесты, проверяйте файловые операции на копиях. Указывайте реальные проверки и ограничения. Принятый дизайн и стабильный выпуск не меняйте без отдельного разрешения.

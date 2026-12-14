# AGENTS.md — Multifora

Нативное приложение Rust Windows x64. Workspace: multifora-core (правила), multifora-platform (операции и системные интеграции), multifora-app (GUI eframe/egui и контроллер).

Проверяй git status, сохраняй пользовательские изменения, не изменяй main и не публикуй релиз без разрешения. Дизайн принят; не меняй GUI-фреймворк, не сравнивай пиксели. Сохраняй профиль, неизвестные поля JSON, журнал, IPC и Windows-интеграции. Файловые операции проверяй на копиях. Используй существующие транзакции и публикацию без перезаписи.

cargo fmt --all; cargo check --workspace --all-targets --locked; cargo clippy --workspace --all-targets --locked -- -D warnings; cargo test --workspace --locked; cargo build --workspace --release --locked.

См. docs/architecture.md, docs/development/rust-preview.md и docs/development/cleanup-status.md. Архив: archive/python-qt-before-rust-cleanup. RC только после полного проверочного цикла.

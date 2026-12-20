# Сборка и упаковка Windows

| Файл | Действие |
| --- | --- |
| [build_rust_app.ps1](build_rust_app.ps1) | Собирает Windows x64 EXE и подготавливает `dist/rust-migration/Multifora/` с ресурсами. |
| [verify_rust_imports.ps1](verify_rust_imports.ps1) | Проверяет зависимости EXE через `dumpbin`. Принимает `-Executable`, если проверяется отдельный файл. |
| [package_rust_preview.ps1](package_rust_preview.ps1) | Собирает установщик и portable ZIP с контрольными суммами SHA-256. Для нестандартного расположения Inno Setup доступен `-InnoCompiler`. |
| [rust_installer.iss](rust_installer.iss) | Определяет состав, ярлыки и настройки пакета Windows Preview. |

Запускайте скрипты сверху вниз. Версия установщика берётся из Cargo. Инструменты сборки, профиль и порядок проверок описаны в [руководстве по Windows-сборке](../../docs/development/rust-preview.md).

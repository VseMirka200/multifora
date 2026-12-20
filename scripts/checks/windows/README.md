# Проверки Windows

- [test_rust_gui.ps1](test_rust_gui.ps1) определяет `Invoke-RustGuiTest`. Функция запускает EXE в режиме проверки с новым профилем и проверяет маркер штатного закрытия окна.
- [prepare_test_opengl.ps1](prepare_test_opengl.ps1) подготавливает программный OpenGL для CI. Путь к библиотекам передаётся через `MULTIFORA_TEST_OPENGL_DIR`.
- [test_rust_installer.ps1](test_rust_installer.ps1) проверяет установку, запуск, удаление и повторную установку в изолированных каталогах. По умолчанию используется Preview. Для стабильного установщика передайте `-Channel production`.

Порядок запуска для EXE, ZIP и установщика задан в [rust-windows-package.yml](../../../.github/workflows/rust-windows-package.yml).

# multifora-core

Ядро задаёт правила, которыми пользуются и интерфейс, и исполнитель. Работа с файлами, системные вызовы и запуск CLI находятся в [multifora-platform](../multifora-platform/README.md).

- [files/](src/files/README.md) содержит модель файла, реестр форматов и сортировку.
- [operations/](src/operations/README.md) содержит контракты обработки и план объединения.
- [rename/](src/rename/README.md) содержит правила, коллизии и маски переименования.
- [queue.rs](src/queue.rs) задаёт отбор отмеченных и видимых строк.
- [settings.rs](src/settings.rs) нормализует значения профиля, а [unicode.rs](src/unicode.rs) задаёт регистронезависимое сравнение.

[Тесты и контрольные наборы](tests/README.md) проверяют текущие правила и совместимость.

```powershell
cargo test -p multifora-core --locked
```

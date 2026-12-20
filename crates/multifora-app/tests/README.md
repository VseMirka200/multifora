# Интеграционные тесты приложения

- [controller.rs](controller.rs) проверяет импорт, запуск операции, сохранение профиля и отмену переименования.
- [queue_model.rs](queue_model.rs) проверяет видимые и скрытые строки, порядок, фильтры и применение результатов к очереди.

```powershell
cargo test -p multifora-app --tests --locked
```

Проверки элементов интерфейса находятся в [desktop/](../src/desktop/README.md).

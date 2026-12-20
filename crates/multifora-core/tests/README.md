# Тесты ядра

- `domain_parity.rs` и `operation_contracts.rs` проверяют правила выбора, форматы, имена и контракты операций.
- `format_snapshot.rs`, `settings_snapshot.rs`, `template_snapshot.rs` и `casefold_snapshot.rs` сверяют результаты с контрольными значениями.
- `settings_parity.rs` и `template_parity.rs` проверяют совместимость сохранённых настроек и шаблонов.

Контрольные входы описаны в [fixtures/](fixtures/README.md).

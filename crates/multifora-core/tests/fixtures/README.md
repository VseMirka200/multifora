# Контрольные входы ядра

| Файл | Тест |
| --- | --- |
| [settings-inputs.jsonl](settings-inputs.jsonl) | [settings_snapshot.rs](../settings_snapshot.rs) |
| [template-inputs.jsonl](template-inputs.jsonl) | [template_snapshot.rs](../template_snapshot.rs) |
| [unicode-15.1-ranges.bin](unicode-15.1-ranges.bin) | [casefold_snapshot.rs](../casefold_snapshot.rs) |

JSONL содержит одну проверку на строку. Бинарный набор задаёт контрольные данные для свёртки регистра Unicode 15.1. При изменении ожидаемых результатов сохраняйте случаи, которые покрывают чтение прежних данных.

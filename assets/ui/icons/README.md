# Значки интерфейса

SVG встроены в приложение при сборке. Соответствие между действием, файлом и вариантом оформления задаёт перечисление `Icon` в [icons.rs](../../../crates/multifora-app/src/desktop/theme/icons.rs).

| Вариант | Где применяется | Пример |
| --- | --- | --- |
| [light/](light/) | Обычный значок в светлой теме. | [Переименование](light/rename.svg) |
| [dark/](dark/) | Обычный значок в тёмной теме. | [Переименование](dark/rename.svg) |
| [light-accent/](light-accent/) | Акцентный вариант для светлой темы. | [Очередь](light-accent/queue.svg) |
| [dark-accent/](dark-accent/) | Акцентный вариант для тёмной темы. | [Очередь](dark-accent/queue.svg) |
| [on-color/](on-color/) | Белый вариант для цветного фона. | [Добавить файл](on-color/add-file.svg) |
| [ink/](ink/) | Тёмный передний план основной кнопки в тёмной теме. | [Добавить файл](ink/add-file.svg) |

При добавлении значка используйте одно имя в каталогах вариантов. За основу можно взять `viewBox="0 0 24 24"` и геометрию соседнего SVG. Добавьте обычные варианты для двух тем и варианты, которые использует соответствующая кнопка. Затем добавьте имя в `Icon` и сопоставление в `Icon::source`.

Проверка загрузки SVG в обычном и высоком DPI находится рядом с [кодом темы](../../../crates/multifora-app/src/desktop/theme/mod.rs).

```powershell
cargo test -p multifora-app --bin Multifora --locked bundled_icons_load_at_control_and_high_dpi_sizes
```

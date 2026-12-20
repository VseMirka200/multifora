# Файлы и форматы

[mod.rs](mod.rs) содержит снимки записей очереди и естественную сортировку имён с учётом чисел. [formats.rs](formats.rs) содержит реестр форматов и экспортирует правила [классификации файлов](formats/classification.rs) и [маршрутизации ArtCraft](formats/routing.rs).

При добавлении расширения проверьте фильтрацию, допустимые пары конвертации и назначение движка. Реестр сверяют [format_snapshot.rs](../../tests/format_snapshot.rs) и [domain_parity.rs](../../tests/domain_parity.rs).

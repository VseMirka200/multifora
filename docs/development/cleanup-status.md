# Статус перехода на Rust

Архив: [852aa18388a46c510dc4d4dc74ca5dd1f167eada](https://github.com/VseMirka200/multifora/tree/archive/python-qt-before-rust-cleanup), включая прежние FEATURE_PARITY.md и MIGRATION_PROGRESS.md. Дизайн принят, сравнение пикселей прекращено.

Native regression snapshots: 5396 строк реестра (FNV-1a cc42bd786ea5e0ae; SHA-256 adf9c1d54a07e6c60c73a28081ca24c131e18e681bb8a35dfbbd9f734e1ac4c3), 239 шаблонов, 22 нормализации настроек, 287346 назначенных скаляров Unicode 15.1. Контрольные значения получены из архивных модулей с совпадающими Git blob SHA. FNV используется для регрессии, не для безопасности. Тесты JPEG, PNG, GIF, BMP, WebP используют реальные файлы; TIFF-случай прежнего дифференциального теста остаётся в архиве. Существующие семантические Rust-тесты сохранены.

Предыдущий [ArtCraft smoke](https://github.com/VseMirka200/multifora/actions/runs/49229724805) проверял шесть CLI на 3d2872c2; после удаления нужно подтвердить новый CI. Полная матрица GUI, чистая физическая Windows, переход поверх установленной старой версии, сквозной опубликованный апдейт и полный автоматический откат пока не подтверждены. Архивные измерения 198 мс и 140,4 МиБ не заменяют новых замеров. RC не присваивается автоматически.

После удаления Python/Qt: [Rust CI](https://github.com/VseMirka200/multifora/actions/runs/49232580568) — Windows 94 теста (2 ignored), Linux 89 (1 ignored), cargo check и release build успешны. Замечания fmt/Clippy исправляются отдельными коммитами. [ArtCraft](https://github.com/VseMirka200/multifora/actions/runs/49232580471): 6/6. [Cargo audit](https://github.com/VseMirka200/multifora/actions/runs/49232580491): 8 advisories (quick-xml 0.30.0, zip 2.6.1) и 9 предупреждений; не отключены. Требуется совместимое обновление и повторная проверка перед выпуском.

Перед обновлением установленного приложения профиль сохраняется отдельно в rust-update-backups, а установщик запускается через Windows UAC. Исходный миграционный снимок не заменяется. Это не полноценный автоматический откат бинарников; он пока не реализован и не проверен.

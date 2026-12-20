# Статус перехода на Rust

Исходные материалы миграции сохранены в [коммите 852aa183](https://github.com/VseMirka200/multifora/tree/852aa18388a46c510dc4d4dc74ca5dd1f167eada), включая FEATURE_PARITY.md и MIGRATION_PROGRESS.md. Дизайн принят, сравнение пикселей прекращено.

Регрессионные снимки охватывают 5396 строк реестра форматов (FNV-1a `cc42bd786ea5e0ae`, SHA-256 `adf9c1d54a07e6c60c73a28081ca24c131e18e681bb8a35dfbbd9f734e1ac4c3`), 239 шаблонов, 22 случая нормализации настроек и 287346 назначенных скалярных значений Unicode 15.1. Контрольные значения получены из архивных модулей с совпадающими Git blob SHA. FNV служит контрольной суммой в регрессионном тесте. Тесты JPEG, PNG, GIF, BMP и WebP используют реальные файлы. Случай TIFF из прежнего дифференциального теста хранится в архиве.

## Проверки и публикация

Список выпусков обновляется на странице [GitHub Releases](https://github.com/VseMirka200/multifora/releases). Автоматическая сборка Windows Preview запускается после успешных проверок Rust при push в `main`. На SHA `f2f25fc16551f7c719d1f3b1b93f882ffe29aea2` в `main` успешно прошла [сборка документации](https://github.com/VseMirka200/multifora/actions/runs/49751898502). Для подписанной стабильной сборки требуется окружение `production-signing`.

Проверка шести ArtCraft CLI прошла на SHA `3d2872c273acb5e57fbbc686102929d62de86f28`. [Запуск ArtCraft smoke](https://github.com/VseMirka200/multifora/actions/runs/49229724805).

На SHA `bdb4675fa8db4c47d9c83a1ce86004815f528610` прошла проверка ArtCraft, а общие проверки Rust и безопасности завершились с ошибкой. Для оценки готовности используйте итоги запусков для проверяемого SHA. [Rust CI](https://github.com/VseMirka200/multifora/actions/runs/49232580568) · [ArtCraft](https://github.com/VseMirka200/multifora/actions/runs/49232580471) · [Аудит зависимостей](https://github.com/VseMirka200/multifora/actions/runs/49232580491).

Для статуса RC остаются проверки интерфейса на чистых Windows 10 и 11, установка поверх прежнего выпуска с профилем и полный проход обновления через опубликованный релиз. Архивные измерения на прежней сборке составили 198 мс и 140,4 МиБ.

Локальный аудит `Cargo.lock` по снимку RustSec от 19 декабря 2026 года выявил три предупреждения для зависимостей цепочки `zbus` в Linux. В графе Windows x64 этих пакетов нет. [zbus_names](https://rustsec.org/advisories/RUSTSEC-2026-0371.html) · [zvariant](https://rustsec.org/advisories/RUSTSEC-2026-0370.html) · [zvariant_derive](https://rustsec.org/advisories/RUSTSEC-2026-0372.html).

Перед обновлением установленного приложения профиль сохраняется отдельно в `rust-update-backups`, а установщик запускается через Windows UAC. Исходный миграционный снимок сохраняется. Восстановление файлов приложения выполняется вручную.

Перед запуском установщика Multifora повторно сверяет его размер и SHA‑256, проверяет Authenticode и сопоставляет сертификат подписанта с отпечатком издателя, заданным при сборке. Workflow стабильного пакета требует настроить сертификат и завершить проверку подписанного пакета на runner. Порядок подготовки описан в [инструкции по Windows-сборке](rust-preview.md#подготовка-стабильного-пакета).

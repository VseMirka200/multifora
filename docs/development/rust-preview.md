# Windows сборка, профиль и обновления

Multifora — нативное Rust-приложение для Windows x64. Для компиляции нужны Rust stable 1.95 или новее и MSVC Build Tools с инструментами C++ для x64. Скрипты запускаются в PowerShell 7. Для упаковки установщика и переносимого ZIP через скрипт нужен Inno Setup 6.

## Проверка и сборка

```powershell
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --release --locked
./scripts/build/build_rust_app.ps1
./scripts/build/verify_rust_imports.ps1
./scripts/build/package_rust_preview.ps1
```

## Состав Preview-пакета и движки ArtCraft

В каталоге `dist/rust-migration/` находятся `Multifora/Multifora.exe`, переносимый `Multifora-Rust-Preview-Win64.zip` и установщик `installer/Multifora-Rust-Preview-Setup-<версия>.exe`. Рядом с каждым из трёх файлов записывается контрольная сумма `.sha256`. ZIP содержит EXE, маркер канала `rust-release-channel.txt`, манифест `engines/releases.json` и каталог `licenses/`.

Шесть ArtCraft CLI устанавливаются отдельно. При первой операции приложение скачивает нужный движок из официального релиза, проверяет размер и SHA-256 и сохраняет его в `%LOCALAPPDATA%\Multifora\engines`. После загрузки движок можно использовать без сети.

## Профиль пользователя

Профиль находится в `%APPDATA%\Multifora`. Приложение сохраняет первоначальный снимок поддерживаемых файлов профиля в `rust-initial-profile-backup`. Снимок публикуется только после записи всех файлов и маркера завершения.

Перед запуском установщика из приложения создаётся снимок профиля в `rust-update-backups`. Перед ручным обновлением копию профиля можно сохранить самостоятельно. Установщик сохраняет пользовательский профиль и кеши движков.

Для ручного восстановления закройте Multifora, сохраните копию текущего профиля, проверьте маркер завершённого снимка и восстановите только нужные файлы. Не заменяйте весь каталог профиля вслепую: в нём могут находиться более новые пользовательские данные.

## Обновления и восстановление

Приложение сверяет версию с официальным репозиторием GitHub по HTTPS. В установленной сборке с настроенным сертификатом в справке доступна кнопка **Установить обновление**, если в новом выпуске есть подписанный установщик нужного канала и файл `.sha256`. Перед запуском Multifora сверяет SHA-256, проверяет Authenticode средствами Windows и сравнивает SHA-256 сертификата подписанта с отпечатком издателя, заданным при сборке. Канал и версия в подписанном файле должны совпасть с выбранным выпуском. После подтверждения Windows приложение закрывается для установки.

В справке также доступна ссылка на выпуск для ручного обновления, в том числе для переносимых сборок. Rust Preview и стабильный выпуск имеют отдельные каталоги и идентификаторы установки.\n\nProduction 3.0.0 использует новый AppId Inno Setup и каталог `%ProgramFiles%\\Multifora-Rust`, поэтому устанавливается рядом с Python-версией 2.0.2, а не заменяет её. Обе версии используют `%APPDATA%\\Multifora`; не запускайте их одновременно. Сохраняйте 2.0.2 для отката, пока не проверены 3.0.0 и процедура восстановления. Удаляйте старую версию только после успешной проверки новой.

Для ручного восстановления приложения используйте установщик предыдущей версии и сохранённую копию профиля.

## Подготовка стабильного пакета

Запустите [сборку стабильного пакета Windows](https://github.com/VseMirka200/multifora/actions/workflows/rust-stable-package.yml) на теге `vX.Y.Z`, совпадающем с версией workspace. Сборка проверяет исходники и шесть ArtCraft CLI на этом коммите, запуск приложения, установку и удаление.

- Для подписанного выпуска включите `sign_release`. В окружении GitHub `production-signing` настройте переменную `MULTIFORA_PUBLISHER_SHA256` с SHA-256 DER-сертификата издателя и секреты `MULTIFORA_SIGNING_PFX_BASE64` и `MULTIFORA_SIGNING_PFX_PASSWORD`. Для этого режима нужен доверенный Windows сертификат подписания кода с ключом, который можно импортировать на Windows runner. Артефакт `Multifora-Stable-Windows-x64` содержит подписанный установщик `Multifora-Rust-Setup-X.Y.Z.exe`, переносимый ZIP и их SHA-256. Приложите к релизу установщик и одноимённый файл `.exe.sha256`, чтобы их подхватило приложение.
- Обычная сборка формирует артефакт `Multifora-Stable-Manual-Windows-x64` с установщиком `Multifora-Rust-Manual-Setup-X.Y.Z.exe`, переносимым ZIP и их контрольными суммами.

Если ключ доступен через локальное хранилище `Cert:\CurrentUser\My`, задайте `MULTIFORA_PUBLISHER_SHA256` перед сборкой и упаковкой. Запустите `build_rust_app.ps1 -Channel production`, затем `package_rust_preview.ps1 -Channel production -SigningThumbprint <отпечаток SHA-1>`. SHA-1 здесь выбирает сертификат в хранилище Windows, а подпись и отметка времени используют SHA-256. Для подписанного Preview выберите канал `preview` в обеих командах и приложите к предварительному выпуску файлы `Multifora-Rust-Preview-Signed-Setup-X.Y.Z.exe` и `.exe.sha256`.

Первую сборку с настроенным сертификатом устанавливают вручную. При смене сертификата существующая сборка продолжает доверять отпечатку, с которым её собрали. Для перехода установите выпуск с новым отпечатком вручную.

Перед публикацией нужны проверки на чистых Windows 10 и 11 и пробный переход со старой установки с существующим профилем. Сохраните исправный предыдущий установщик, копию профиля и подтвердите ручное восстановление. Выпуск с неверным каналом или отсутствующим архивом для восстановления отложите.

## Проверки Windows

При push в `main` GitHub Actions запускает проверки Rust в Windows и Linux, аудит зависимостей и CodeQL. После успешных проверок Rust CI собирает и тестирует Windows Preview. Переносимый ZIP, установщик и их контрольные суммы сохраняются в артефакте `Multifora-Rust-Preview-Win64-<SHA>`. Результаты отдельных запусков приведены в [статусе перехода](cleanup-status.md#проверки-и-публикация).

После успешной упаковки GitHub Actions публикует предварительный выпуск `vX.Y.Z-preview.<полный SHA>` с Windows-установщиком, переносимым ZIP и контрольными суммами. Описание содержит заголовок коммита и ссылки на исходники и запуск CI. Автоматические сборки с SHA в теге предназначены для ручной установки. [Релизы проекта](https://github.com/VseMirka200/multifora/releases).

- [Rust CI](https://github.com/VseMirka200/multifora/actions/workflows/rust-migration.yml)
- [ArtCraft CLI smoke](https://github.com/VseMirka200/multifora/actions/workflows/rust-artcraft-smoke.yml)
- [Windows packaging](https://github.com/VseMirka200/multifora/actions/workflows/rust-windows-package.yml)
- [Cargo security audit](https://github.com/VseMirka200/multifora/actions/workflows/security.yml)

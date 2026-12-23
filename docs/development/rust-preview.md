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

В каталоге `dist/rust-migration/` находятся `Multifora/Multifora.exe`, переносимый `Multifora-Rust-Preview-Win64.zip` и установщик `installer/Multifora-Setup-<версия>.exe`. Рядом с каждым из трёх файлов записывается контрольная сумма `.sha256`. ZIP содержит EXE, маркер канала `rust-release-channel.txt`, манифест `engines/releases.json` и каталог `licenses/`.

Шесть ArtCraft CLI устанавливаются отдельно. При первой операции приложение скачивает нужный движок из официального релиза, проверяет размер и SHA-256 и сохраняет его в `%LOCALAPPDATA%\Multifora\engines`. После загрузки движок можно использовать без сети.

## Профиль пользователя

Профиль находится в `%APPDATA%\Multifora`. Приложение сохраняет первоначальный снимок поддерживаемых файлов профиля в `rust-initial-profile-backup`. Снимок публикуется только после записи всех файлов и маркера завершения.

Перед установкой новой версии можно сохранить копию профиля. Установщик сохраняет пользовательский профиль и кеши движков.

Для ручного восстановления закройте Multifora, сохраните копию текущего профиля, проверьте маркер завершённого снимка и восстановите только нужные файлы. Не заменяйте весь каталог профиля вслепую: в нём могут находиться более новые пользовательские данные.

## Обновления и восстановление

В разделе **Справка → Проверить обновления** приложение сравнивает текущую версию с тегом опубликованного выпуска своего канала. Установленная сборка с настроенным издателем показывает **Обновить**, если в выпуске есть подходящий подписанный установщик и контрольная сумма. После скачивания Multifora проверяет пакет, сохраняет снимок профиля в `rust-update-backups` и запускает установщик Windows.

Установщик использует каталог предыдущей установки. Rust Preview и стабильный выпуск имеют отдельные каталоги и идентификаторы установки. Для переносимой версии и выпусков без подходящего пакета используйте [ручную установку](../guide/install.md).

Production 3.0.0 использует новый AppId Inno Setup и каталог `%ProgramFiles%\Multifora-Rust`, поэтому устанавливается рядом с Python-версией 2.0.2, а не заменяет её. Обе версии используют `%APPDATA%\Multifora`; не запускайте их одновременно. Сохраняйте 2.0.2 для отката, пока не проверены 3.0.0 и процедура восстановления. Удаляйте старую версию только после успешной проверки новой.

Для ручного восстановления приложения используйте установщик предыдущей версии и сохранённую копию профиля.

## Локальная подпись Preview через SignTool

На тестовой Windows установите Windows SDK с SignTool и Inno Setup 6. Создайте в PowerShell 7 сертификат с закрытым ключом в хранилище текущего пользователя. Регистрация для этого не нужна.

```powershell
$cert = New-SelfSignedCertificate `
    -Subject 'CN=Multifora Preview Test Signing' `
    -Type CodeSigningCert `
    -CertStoreLocation 'Cert:\CurrentUser\My' `
    -KeyExportPolicy NonExportable `
    -HashAlgorithm SHA256
Export-Certificate -Cert $cert -FilePath "$env:TEMP\Multifora-Preview-Test.cer"
```

Для проверки Authenticode импортируйте экспортированный `.cer` в доверенные корневые центры сертификации текущего пользователя на тестовой Windows. Закрытый ключ остаётся в личном хранилище. Скрипт сборки не меняет параметры доверия Windows.

```powershell
Import-Certificate -FilePath "$env:TEMP\Multifora-Preview-Test.cer" `
    -CertStoreLocation 'Cert:\CurrentUser\Root'
./scripts/build/build_signed_rust_preview.ps1 -SigningThumbprint $cert.Thumbprint
```

Скрипт вычисляет SHA-256 сертификата для проверки издателя при обновлении и упаковке. Для подписи используется SignTool с отметкой времени DigiCert, поэтому при упаковке нужен доступ к серверу отметок времени. В `dist/rust-migration/` появятся подписанный Preview-установщик и переносимый ZIP с подписанным EXE. Контрольные суммы `.sha256` записываются после подписания. На других ПК Windows потребуется отдельно настроить доверие к тестовому сертификату.

## Подготовка стабильного пакета

Обновите версию workspace в `Cargo.toml` и `Cargo.lock` и завершите проверки на чистых Windows до слияния в `main`. При push в `main` [сборка стабильного пакета Windows](https://github.com/VseMirka200/multifora/actions/workflows/rust-stable-package.yml) проверяет исходники, шесть ArtCraft CLI, запуск, установку и удаление. После успешных проверок GitHub Actions создаёт тег `vX.Y.Z` и публикует установщик, Portable ZIP и их контрольные суммы. Если версия уже закреплена тегом за другим коммитом, публикация пропускается. Ручной запуск на существующем теге собирает артефакты для проверки.

- Для подписанной автоматической сборки задайте переменную репозитория `MULTIFORA_SIGN_STABLE_RELEASE=true`. При ручном запуске используйте `sign_release`. В окружении GitHub `production-signing` настройте переменную `MULTIFORA_PUBLISHER_SHA256` с SHA-256 DER-сертификата издателя и секреты `MULTIFORA_SIGNING_PFX_BASE64` и `MULTIFORA_SIGNING_PFX_PASSWORD`. Для этого режима нужен доверенный Windows сертификат подписания кода с ключом, который можно импортировать на Windows runner. Артефакт `Multifora-Stable-Windows-x64` содержит подписанный установщик `Multifora-Setup-X.Y.Z.exe`, переносимый ZIP и их SHA-256.
- Обычная сборка формирует артефакт `Multifora-Stable-Manual-Windows-x64` с установщиком `Multifora-Setup-X.Y.Z.exe`, переносимым ZIP и их контрольными суммами.

Если ключ доступен через локальное хранилище `Cert:\CurrentUser\My`, задайте `MULTIFORA_PUBLISHER_SHA256` перед сборкой и упаковкой. Запустите `build_rust_app.ps1 -Channel production`, затем `package_rust_preview.ps1 -Channel production -SigningThumbprint <отпечаток SHA-1>`. SHA-1 здесь выбирает сертификат в хранилище Windows, а подпись и отметка времени используют SHA-256. Для подписанного Preview выберите канал `preview` в обеих командах и приложите к предварительному выпуску установщик `Multifora-Setup-X.Y.Z.exe`, архив `Multifora-Rust-Preview-Signed-Win64.zip` и их контрольные суммы. По имени архива приложение определяет, доступен ли подписанный пакет для обновления.

Перед публикацией нужны проверки на чистых Windows 10 и 11 и пробный переход со старой установки с существующим профилем. Сохраните исправный предыдущий установщик, копию профиля и подтвердите ручное восстановление. Выпуск с неверным каналом или отсутствующим архивом для восстановления отложите.

## Проверки Windows

При push в `main` GitHub Actions запускает проверки Rust в Windows и Linux, аудит зависимостей и CodeQL. Пакет Windows Preview можно собрать вручную с помощью workflow Windows packaging. Результаты отдельных запусков приведены в [статусе перехода](cleanup-status.md#проверки-и-публикация).

- [Rust CI](https://github.com/VseMirka200/multifora/actions/workflows/rust-migration.yml)
- [ArtCraft CLI smoke](https://github.com/VseMirka200/multifora/actions/workflows/rust-artcraft-smoke.yml)
- [Windows packaging](https://github.com/VseMirka200/multifora/actions/workflows/rust-windows-package.yml)
- [Cargo security audit](https://github.com/VseMirka200/multifora/actions/workflows/security.yml)

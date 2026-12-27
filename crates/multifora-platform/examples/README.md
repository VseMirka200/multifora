# Проверка официального ArtCraft CLI

[artcraft_smoke.rs](artcraft_smoke.rs) принимает идентификатор одного движка, сверяет версию CLI с манифестом и выполняет пробную операцию на временных файлах в Windows x64.

```powershell
cargo run --release --locked -p multifora-platform --example artcraft_smoke -- pdfcraft
```

Поддерживаются `pdfcraft`, `wordcraft`, `deckcraft`, `gridcraft`, `photocraft` и `vectorcraft`. Если нужный CLI недоступен локально, пример загружает закреплённый выпуск из [манифеста движков](../../../engines/releases.json) и проверяет его тем же [установщиком](../src/craft/README.md), что и приложение. Проверку всех движков запускает [rust-artcraft-smoke.yml](../../../.github/workflows/rust-artcraft-smoke.yml).

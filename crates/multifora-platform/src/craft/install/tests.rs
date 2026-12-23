use super::*;
use std::io::Cursor;

fn test_release(bytes: &[u8]) -> EngineRelease {
    EngineRelease {
        url: "https://github.com/storytold/pdfcraft/releases/download/v1.2.3/pdfcraft-1.2.3-windows-x64-portable.zip".into(),
        size: bytes.len() as u64,
        sha256: hex::encode(Sha256::digest(bytes)),
    }
}

// Проверяет точный размер и контрольную сумму загрузки, а также обработку отмены.
#[test]
fn download_checks_exact_size_digest_and_cancellation() {
    let bytes = b"official bytes";
    let mut release = test_release(bytes);
    let mut out = Vec::new();
    let cancel = Cancellation::default();
    download_from(
        Cursor::new(bytes),
        &mut out,
        &release,
        &cancel,
        &mut |_| {},
        Engine::PdfCraft,
    )
    .unwrap();
    assert_eq!(out, bytes);
    release.sha256 = "0".repeat(64);
    assert!(download_from(
        Cursor::new(bytes),
        Vec::new(),
        &release,
        &cancel,
        &mut |_| {},
        Engine::PdfCraft
    )
    .is_err());
    let release = test_release(bytes);
    assert!(download_from(
        Cursor::new(b"too short"),
        Vec::new(),
        &release,
        &cancel,
        &mut |_| {},
        Engine::PdfCraft
    )
    .is_err());
    cancel.cancel();
    assert_eq!(
        download_from(
            Cursor::new(bytes),
            Vec::new(),
            &release,
            &cancel,
            &mut |_| {},
            Engine::PdfCraft
        )
        .unwrap_err()
        .kind(),
        io::ErrorKind::Interrupted
    );
}

// Проверяет включение лицензий, на которые ссылаются материалы пакета.
#[test]
fn licenses_follow_references() {
    assert_eq!(
        extra_licenses(Engine::PdfCraft, &format!("See ASSETS.md and {FOXIT}")),
        vec!["ASSETS.md", FOXIT]
    );
    assert!(extra_licenses(Engine::PhotoCraft, "directory/ASSETS.md and x-ASSETS.md").is_empty());
}

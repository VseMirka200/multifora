use super::*;
use std::{
    io::{BufRead, BufReader, Cursor},
    net::TcpListener,
};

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

// Проверяет повтор после временного сбоя GitHub и немедленный возврат постоянной ошибки.
#[test]
fn retries_unavailable_license_but_returns_not_found() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/ATTRIBUTION.md", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        for (status, body) in [
            ("503 Service Unavailable", ""),
            ("200 OK", "Attribution"),
            ("404 Not Found", ""),
        ] {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap() > 0 && line != "\r\n" {
                line.clear();
            }
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    let client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let cancel = Cancellation::default();
    let body = license_response(&client, &url, &cancel)
        .unwrap()
        .text()
        .unwrap();
    assert_eq!(body, "Attribution");
    let error = license_response(&client, &url, &cancel).unwrap_err();
    let status = error
        .get_ref()
        .and_then(|error| error.downcast_ref::<reqwest::Error>())
        .and_then(reqwest::Error::status);
    assert_eq!(status, Some(StatusCode::NOT_FOUND));
    server.join().unwrap();
}

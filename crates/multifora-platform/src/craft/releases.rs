//! Поиск стабильных выпусков через GitHub с паузой при превышении лимита запросов.
use super::{install::http_client, EngineRelease};
use crate::version::version_key;
use crate::worker::Cancellation;
use multifora_core::formats::Engine;
use reqwest::blocking::Client;
use serde_json::Value;
use std::{
    io::{self, Read},
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const RELEASE_BODY_LIMIT: u64 = 4 * 1024 * 1024;
const RELEASE_TIMEOUT: Duration = Duration::from_secs(20);

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}
fn parse_release(engine: Engine, value: &Value) -> io::Result<EngineRelease> {
    let tag = value["tag_name"]
        .as_str()
        .ok_or_else(|| invalid("Отсутствует тег"))?;
    let version = tag
        .strip_prefix('v')
        .filter(|v| version_key(v).is_some())
        .ok_or_else(|| invalid("Выпуск не является стабильным"))?;
    if value["draft"].as_bool() != Some(false) || value["prerelease"].as_bool() != Some(false) {
        return Err(invalid("Выпуск не является стабильным"));
    }
    let id = engine.id();
    let name = format!("{id}-{version}-windows-x64-portable.zip");
    let asset = value["assets"]
        .as_array()
        .and_then(|assets| {
            assets
                .iter()
                .find(|asset| asset["name"].as_str() == Some(&name))
        })
        .ok_or_else(|| invalid("В выпуске нет переносимого ZIP для Windows x64"))?;
    let url = format!("https://github.com/storytold/{id}/releases/download/{tag}/{name}");
    let size = asset["size"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or_else(|| invalid("Неверный размер архива"))?;
    let sha256 = asset["digest"]
        .as_str()
        .and_then(|s| s.strip_prefix("sha256:"))
        .filter(|s| {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
        .ok_or_else(|| invalid("GitHub не предоставил SHA-256 архива"))?;
    if asset["browser_download_url"].as_str() != Some(&url) {
        return Err(invalid("Неверный URL архива"));
    }
    Ok(EngineRelease {
        url,
        size,
        sha256: sha256.into(),
    })
}

static RETRY_AT: Mutex<u64> = Mutex::new(0);
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn rate_limit() -> io::Error {
    io::Error::new(
        io::ErrorKind::WouldBlock,
        "GitHub временно ограничил проверку обновлений движков. Повторите попытку позже.",
    )
}

pub fn fetch_latest_release(engine: Engine, cancel: &Cancellation) -> io::Result<EngineRelease> {
    cancel.checkpoint()?;
    let client = http_client()?;
    let url = format!(
        "https://api.github.com/repos/storytold/{}/releases/latest",
        engine.id()
    );
    fetch_release_with_retry(&client, &url, engine, cancel)
}

fn fetch_release_with_retry(
    client: &Client,
    url: &str,
    engine: Engine,
    cancel: &Cancellation,
) -> io::Result<EngineRelease> {
    match fetch_release(client, url, engine, cancel) {
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::TimedOut
                    | io::ErrorKind::ConnectionAborted
                    | io::ErrorKind::UnexpectedEof
            ) =>
        {
            fetch_release(client, url, engine, cancel)
        }
        result => result,
    }
}

fn fetch_release(
    client: &Client,
    url: &str,
    engine: Engine,
    cancel: &Cancellation,
) -> io::Result<EngineRelease> {
    cancel.checkpoint()?;
    let mut retry = RETRY_AT
        .lock()
        .map_err(|_| io::Error::other("Release lock poisoned"))?;
    if now() < *retry {
        return Err(rate_limit());
    }
    let response = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .timeout(RELEASE_TIMEOUT)
        .send()
        .map_err(|error| {
            if error.is_timeout() {
                io::Error::new(io::ErrorKind::TimedOut, "GitHub не ответил вовремя.")
            } else if error.is_connect() || error.is_request() {
                io::Error::new(
                    io::ErrorKind::ConnectionAborted,
                    "Не удалось связаться с GitHub.",
                )
            } else {
                io::Error::other(format!("Ошибка запроса к GitHub: {error}"))
            }
        })?;
    cancel.checkpoint()?;
    let code = response.status().as_u16();
    if code == 403 || code == 429 {
        let headers = response.headers();
        let number = |key: &str| {
            headers
                .get(key)
                .and_then(|s| s.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
        };
        let remaining_zero = number("X-RateLimit-Remaining") == Some(0);
        let delay = number("Retry-After");
        let reset = number("X-RateLimit-Reset");
        let body = std::io::read_to_string(std::io::Read::take(response, 4096)).unwrap_or_default();
        if code == 429
            || remaining_zero
            || delay.is_some()
            || body.to_ascii_lowercase().contains("rate limit")
        {
            let t = now();
            let deadline = delay
                .map(|n| t.saturating_add(n))
                .unwrap_or(t)
                .max(if remaining_zero {
                    reset.unwrap_or(t)
                } else {
                    t
                });
            *retry = if deadline > t { deadline } else { t + 60 };
            return Err(rate_limit());
        }
        return Err(io::Error::other(format!("GitHub вернул ошибку {code}")));
    }
    if !response.status().is_success() {
        let kind = if response.status().is_server_error() {
            io::ErrorKind::ConnectionAborted
        } else {
            io::ErrorKind::Other
        };
        return Err(io::Error::new(kind, format!("GitHub вернул ошибку {code}")));
    }
    let body = read_release_body(response)?;
    cancel.checkpoint()?;
    let value = serde_json::from_slice(&body).map_err(|error| {
        if error.is_eof() {
            io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "GitHub прислал неполный ответ.",
            )
        } else {
            invalid("GitHub вернул некорректные данные о выпуске.")
        }
    })?;
    parse_release(engine, &value)
}

fn read_release_body(input: impl Read) -> io::Result<Vec<u8>> {
    let mut body = Vec::new();
    input
        .take(RELEASE_BODY_LIMIT + 1)
        .read_to_end(&mut body)
        .map_err(|_| {
            io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "Не удалось дочитать ответ GitHub.",
            )
        })?;
    if body.len() as u64 > RELEASE_BODY_LIMIT {
        return Err(invalid("Ответ GitHub превышает допустимый размер."));
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        thread,
    };

    fn pdf_release() -> Value {
        json!({"tag_name":"v1.2.3","draft":false,"prerelease":false,"assets":[{
            "name":"pdfcraft-1.2.3-windows-x64-portable.zip","size":10,"digest":format!("sha256:{}","a".repeat(64)),
            "browser_download_url":"https://github.com/storytold/pdfcraft/releases/download/v1.2.3/pdfcraft-1.2.3-windows-x64-portable.zip"
        }]})
    }

    // Проверяет принятие только стабильного официального релиза с контрольной суммой.
    #[test]
    fn only_stable_official_release_with_digest_is_accepted() {
        let mut value = pdf_release();
        assert_eq!(parse_release(Engine::PdfCraft, &value).unwrap().size, 10);
        value["prerelease"] = json!(true);
        assert!(parse_release(Engine::PdfCraft, &value).is_err());
        value["prerelease"] = json!(false);
        value["assets"][0]["digest"] = json!(null);
        assert!(parse_release(Engine::PdfCraft, &value).is_err());
    }

    // Проверяет повтор запроса после обрыва ответа с данными релиза.
    #[test]
    fn retries_an_interrupted_release_response() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/releases/latest", listener.local_addr().unwrap());
        let mut release = pdf_release();
        release["body"] = json!("x".repeat(200_000));
        let body = serde_json::to_string(&release).unwrap();
        let server = thread::spawn(move || {
            for reply in [&body[..1], &body] {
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
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
                    body.len()
                )
                .unwrap();
            }
        });
        let client = Client::builder().no_proxy().build().unwrap();
        let release =
            fetch_release_with_retry(&client, &url, Engine::PdfCraft, &Cancellation::default())
                .unwrap();
        server.join().unwrap();
        assert_eq!(release.size, 10);
    }
}

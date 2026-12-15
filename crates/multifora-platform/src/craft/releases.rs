//! Поиск стабильных выпусков через GitHub с паузой при превышении лимита запросов.
use super::{install::http_client, EngineRelease};
use crate::version::version_key;
use crate::worker::Cancellation;
use multifora_core::formats::Engine;
use serde_json::Value;
use std::{
    io,
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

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
    let mut retry = RETRY_AT
        .lock()
        .map_err(|_| io::Error::other("Release lock poisoned"))?;
    if now() < *retry {
        return Err(rate_limit());
    }
    let response = http_client()?
        .get(format!(
            "https://api.github.com/repos/storytold/{}/releases/latest",
            engine.id()
        ))
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(8))
        .send()
        .map_err(io::Error::other)?;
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
    let response = response.error_for_status().map_err(io::Error::other)?;
    let value: Value = serde_json::from_reader(std::io::Read::take(response, 4 * 1024 * 1024))
        .map_err(io::Error::other)?;
    cancel.checkpoint()?;
    parse_release(engine, &value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_stable_official_release_with_digest_is_accepted() {
        let mut value = json!({"tag_name":"v1.2.3","draft":false,"prerelease":false,"assets":[{
            "name":"pdfcraft-1.2.3-windows-x64-portable.zip","size":10,"digest":format!("sha256:{}","a".repeat(64)),
            "browser_download_url":"https://github.com/storytold/pdfcraft/releases/download/v1.2.3/pdfcraft-1.2.3-windows-x64-portable.zip"
        }]});
        assert_eq!(parse_release(Engine::PdfCraft, &value).unwrap().size, 10);
        value["prerelease"] = json!(true);
        assert!(parse_release(Engine::PdfCraft, &value).is_err());
        value["prerelease"] = json!(false);
        value["assets"][0]["digest"] = json!(null);
        assert!(parse_release(Engine::PdfCraft, &value).is_err());
    }
}

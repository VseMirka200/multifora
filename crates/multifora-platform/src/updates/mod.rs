//! Поиск официальных выпусков и подготовка подписанных обновлений.

mod authenticode;
mod installer;

use std::{cmp::Ordering, fs, io, path::Path, time::Duration};

use reqwest::{blocking::Client, Url};
use serde_json::Value;

use crate::{version::version_key, worker::Cancellation};

pub use installer::{prepare, verify_release_installer, PreparedInstaller};

/// Показывает, настроена ли в сборке проверка издателя автообновлений.
pub fn publisher_configured() -> bool {
    authenticode::configured()
}

const REPO: &str = "VseMirka200/multifora";
const API: &str = "https://api.github.com/repos/VseMirka200/multifora";
const DOWNLOAD: &str = "https://github.com/VseMirka200/multifora/releases/download";
const INSTALLER_PREFIX: &str = "Multifora-Setup";
const MAX_INSTALLER: u64 = 750 * 1024 * 1024;
const MAX_CHECKSUM: u64 = 4096;

/// Канал установленной сборки и соответствующих выпусков.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Preview,
    Production,
}

impl Channel {
    pub fn from_executable(executable: &Path) -> Option<Self> {
        let folder = executable.parent()?;
        let marker = fs::read_to_string(folder.join("rust-release-channel.txt")).ok()?;
        match marker.trim() {
            "preview" => Some(Self::Preview),
            "production" => Some(Self::Production),
            _ => None,
        }
    }
    pub fn installed(executable: &Path) -> Option<Self> {
        if !cfg!(windows) {
            return None;
        }
        let channel = Self::from_executable(executable)?;
        let folder = executable.parent()?;
        let installed = fs::read_dir(folder)
            .ok()?
            .filter_map(Result::ok)
            .any(|entry| {
                let path = entry.path();
                let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
                name.len() == 12
                    && name.starts_with("unins")
                    && name.ends_with(".exe")
                    && name.as_bytes()[5..8].iter().all(u8::is_ascii_digit)
                    && path.is_file()
                    && path.with_extension("dat").is_file()
            });
        installed.then_some(channel)
    }

    fn legacy_installer_prefix(self) -> &'static str {
        match self {
            Self::Preview => "Multifora-Rust-Preview-Signed-Setup",
            Self::Production => "Multifora-Rust-Setup",
        }
    }

    fn signed_portable_name(self) -> &'static str {
        match self {
            Self::Preview => "Multifora-Rust-Preview-Signed-Win64.zip",
            Self::Production => "Multifora-Rust-Win64.zip",
        }
    }

    fn installer_revision(self) -> u64 {
        match self {
            Self::Production => 1,
            Self::Preview => 2,
        }
    }
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct Asset {
    name: String,
    url: String,
    size: u64,
}
/// Результат проверки публикаций и данные подходящего пакета обновления.
#[derive(Debug, Clone)]
pub struct UpdateCheck {
    pub current: String,
    pub latest: String,
    pub comparison: Option<Ordering>,
    pub release_url: Option<String>,
    version: Option<[u64; 3]>,
    channel: Channel,
    assets: Option<(Asset, Asset)>,
}
fn asset(release: &Value, tag: &str, name: String, limit: u64) -> io::Result<Asset> {
    let value = release["assets"]
        .as_array()
        .and_then(|items| {
            items
                .iter()
                .find(|item| item["name"].as_str() == Some(&name))
        })
        .ok_or_else(|| invalid(format!("В выпуске нет {name}")))?;
    let url = format!("{DOWNLOAD}/{tag}/{name}");
    if value["browser_download_url"].as_str() != Some(&url) {
        return Err(invalid("Неофициальный URL файла обновления"));
    }
    let size = value["size"]
        .as_u64()
        .filter(|n| *n > 0 && *n <= limit)
        .ok_or_else(|| invalid("Некорректный размер файла обновления"))?;
    Ok(Asset { name, url, size })
}
impl UpdateCheck {
    pub fn installer_available(&self) -> bool {
        self.comparison == Some(Ordering::Less) && self.assets.is_some()
    }

    fn no_release(current: &str, channel: Channel) -> Self {
        Self {
            current: current.into(),
            latest: current.into(),
            comparison: None,
            release_url: None,
            version: None,
            channel,
            assets: None,
        }
    }
}

fn release_version(release: &Value, channel: Channel) -> Option<(&str, &str, [u64; 3])> {
    let preview = channel == Channel::Preview;
    if release["draft"].as_bool() != Some(false) || release["prerelease"].as_bool() != Some(preview)
    {
        return None;
    }
    let tag = release["tag_name"].as_str()?;
    let version = tag.strip_prefix('v')?;
    let version = if preview {
        if let Some(version) = version.strip_suffix("-preview") {
            version
        } else {
            let (version, commit) = version.split_once("-preview.")?;
            if commit.len() != 40 || !commit.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return None;
            }
            version
        }
    } else {
        version
    };
    Some((tag, version, version_key(version)?))
}

fn release_check(response: &Value, current: &str, channel: Channel) -> io::Result<UpdateCheck> {
    let release = match channel {
        Channel::Production => Some((
            response,
            release_version(response, channel)
                .ok_or_else(|| invalid("Некорректный стабильный выпуск GitHub"))?,
        )),
        Channel::Preview => response
            .as_array()
            .ok_or_else(|| invalid("Некорректный список выпусков GitHub"))?
            .iter()
            .rev()
            .filter_map(|release| Some((release, release_version(release, channel)?)))
            .max_by_key(|(_, (_, _, version))| *version),
    };
    let Some((release, (tag, version, key))) = release else {
        return Ok(UpdateCheck::no_release(current, channel));
    };
    let installer_assets = |prefix| {
        let installer = format!("{prefix}-{version}.exe");
        let checksum = format!("{installer}.sha256");
        asset(release, tag, installer, MAX_INSTALLER)
            .ok()
            .zip(asset(release, tag, checksum, MAX_CHECKSUM).ok())
    };
    // Установщики для ручной установки и для обновления теперь имеют одно имя.
    // Переносимый ZIP сохраняет имя подписанного пакета.
    let assets = asset(
        release,
        tag,
        channel.signed_portable_name().into(),
        MAX_INSTALLER,
    )
    .ok()
    .and_then(|_| installer_assets(INSTALLER_PREFIX))
    .or_else(|| installer_assets(channel.legacy_installer_prefix()));
    Ok(UpdateCheck {
        current: current.into(),
        latest: tag.into(),
        comparison: version_key(current).map(|current| current.cmp(&key)),
        release_url: Some(format!("https://github.com/{REPO}/releases/tag/{tag}")),
        version: Some(key),
        channel,
        assets,
    })
}

fn approved(url: &Url, metadata: bool) -> bool {
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port_or_known_default() != Some(443)
    {
        return false;
    }
    match url.host_str() {
        Some("api.github.com") if metadata => url.path().starts_with(&format!("/repos/{REPO}/")),
        Some("github.com") if !metadata => url
            .path()
            .starts_with(&format!("/{REPO}/releases/download/")),
        Some("release-assets.githubusercontent.com" | "objects.githubusercontent.com")
            if !metadata =>
        {
            true
        }
        _ => false,
    }
}
fn client(metadata: bool) -> io::Result<Client> {
    Client::builder()
        .user_agent("Multifora-updater")
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(if metadata { 12 } else { 900 }))
        .redirect(reqwest::redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() >= 8 || !approved(attempt.url(), metadata) {
                attempt.error("Untrusted update redirect")
            } else {
                attempt.follow()
            }
        }))
        .build()
        .map_err(io::Error::other)
}
/// Ищет опубликованную версию для канала и сравнивает её с установленной.
pub fn check(current: &str, channel: Channel, cancel: &Cancellation) -> io::Result<UpdateCheck> {
    cancel.checkpoint()?;
    let client = client(true)?;
    let endpoint = match channel {
        Channel::Preview => "releases?per_page=30",
        Channel::Production => "releases/latest",
    };
    let response = client
        .get(format!("{API}/{endpoint}"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(io::Error::other)?;
    cancel.checkpoint()?;
    if channel == Channel::Production && response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(UpdateCheck::no_release(current, channel));
    }
    let response = response.error_for_status().map_err(io::Error::other)?;
    let response = serde_json::from_reader(std::io::Read::take(response, 4 * 1024 * 1024))
        .map_err(io::Error::other)?;
    cancel.checkpoint()?;
    release_check(&response, current, channel)
}

#[cfg(test)]
mod tests;

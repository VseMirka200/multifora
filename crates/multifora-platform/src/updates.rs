//! Проверка опубликованных выпусков приложения в официальном репозитории GitHub.
use std::{cmp::Ordering, fs, io, path::Path, time::Duration};

use reqwest::{blocking::Client, redirect::Policy, Url};
use serde_json::Value;

use crate::{version::version_key, worker::Cancellation};

const REPO: &str = "VseMirka200/multifora";
const API: &str = "https://api.github.com/repos/VseMirka200/multifora";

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
}

#[derive(Debug)]
pub struct UpdateCheck {
    pub current: String,
    pub latest: String,
    pub comparison: Option<Ordering>,
    pub release_url: Option<String>,
}

fn release_version(release: &Value, channel: Channel) -> Option<(&str, [u64; 3])> {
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
    Some((tag, version_key(version)?))
}

fn release_check(response: &Value, current: &str, channel: Channel) -> io::Result<UpdateCheck> {
    let release = match channel {
        Channel::Production => Some(release_version(response, channel).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "Некорректный стабильный выпуск GitHub",
            )
        })?),
        Channel::Preview => response
            .as_array()
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Некорректный список выпусков GitHub",
                )
            })?
            .iter()
            .rev()
            .filter_map(|release| release_version(release, channel))
            .max_by_key(|(_, version)| *version),
    };
    let (latest, comparison, release_url) = match release {
        Some((tag, version)) => (
            tag,
            version_key(current).map(|current| current.cmp(&version)),
            Some(format!("https://github.com/{REPO}/releases/tag/{tag}")),
        ),
        None => (current, Some(Ordering::Equal), None),
    };
    Ok(UpdateCheck {
        current: current.into(),
        latest: latest.into(),
        comparison,
        release_url,
    })
}

fn approved(url: &Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port_or_known_default() == Some(443)
        && url.host_str() == Some("api.github.com")
        && url.path().starts_with(&format!("/repos/{REPO}/"))
}

pub fn check(current: &str, channel: Channel, cancel: &Cancellation) -> io::Result<UpdateCheck> {
    cancel.checkpoint()?;
    let client = Client::builder()
        .user_agent("Multifora-updater")
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(12))
        .redirect(Policy::custom(|attempt| {
            if attempt.previous().len() >= 8 || !approved(attempt.url()) {
                attempt.error("Untrusted update redirect")
            } else {
                attempt.follow()
            }
        }))
        .build()
        .map_err(io::Error::other)?;
    let endpoint = match channel {
        Channel::Preview => "releases?per_page=30",
        Channel::Production => "releases/latest",
    };
    let response = client
        .get(format!("{API}/{endpoint}"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(io::Error::other)?;
    let response = serde_json::from_reader(std::io::Read::take(response, 4 * 1024 * 1024))
        .map_err(io::Error::other)?;
    cancel.checkpoint()?;
    release_check(&response, current, channel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn stable_release_offers_official_page_without_installer_assets() {
        let release = json!({
            "tag_name": "v3.1.0", "draft": false, "prerelease": false,
            "html_url": "https://example.org/other"
        });
        let update = release_check(&release, "3.0.0", Channel::Production).unwrap();
        assert_eq!(update.comparison, Some(Ordering::Less));
        assert_eq!(
            update.release_url.as_deref(),
            Some("https://github.com/VseMirka200/multifora/releases/tag/v3.1.0")
        );
        assert!(release_check(&release, "3.0.0", Channel::Preview).is_err());
    }

    #[test]
    fn preview_selects_newest_published_version_and_accepts_commit_suffix() {
        let tag = format!("v3.1.0-preview.{}", "a".repeat(40));
        let releases = json!([
            {"tag_name": "v4.0.0-preview", "draft": true, "prerelease": true},
            {"tag_name": "v5.0.0-preview.bad", "draft": false, "prerelease": true},
            {"tag_name": "v4.1.0", "draft": false, "prerelease": false},
            {"tag_name": tag, "draft": false, "prerelease": true},
            {"tag_name": "v3.1.0-preview", "draft": false, "prerelease": true}
        ]);
        let update = release_check(&releases, "3.0.0", Channel::Preview).unwrap();
        assert_eq!(update.latest, tag);
        assert_eq!(update.comparison, Some(Ordering::Less));
    }

    #[test]
    fn metadata_redirects_stay_in_the_official_api() {
        for url in [
            "https://api.github.com/repos/VseMirka200/multifora-malicious/releases",
            "https://github.com/VseMirka200/multifora/releases",
            "http://api.github.com/repos/VseMirka200/multifora/releases",
        ] {
            assert!(!approved(&Url::parse(url).unwrap()));
        }
        assert!(approved(&Url::parse(&format!("{API}/releases")).unwrap()));
    }
}

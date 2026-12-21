//! Официальные выпуски приложения и подготовка обновлений с проверкой контрольной суммы.
//! Пакеты для Rust имеют собственные имена в обоих каналах обновления.
use std::{
    cmp::Ordering,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use digest_io::IoWrapper;
use reqwest::{
    blocking::{Client, Response},
    Url,
};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::{filesystem::ScratchDir, version::version_key, worker::Cancellation};

mod authenticode;

/// Показывает, настроена ли в сборке проверка издателя автообновлений.
pub fn publisher_configured() -> bool {
    authenticode::configured()
}

/// Проверяет подпись, канал и версию пакета перед публикацией.
pub fn verify_release_installer(path: &Path, channel: Channel, version: &str) -> io::Result<()> {
    let version = version_key(version).ok_or_else(|| invalid("Некорректная версия установщика"))?;
    verify_signed_installer(path, &locked_installer(path)?, channel, version)
}

const REPO: &str = "VseMirka200/multifora";
const API: &str = "https://api.github.com/repos/VseMirka200/multifora";
const DOWNLOAD: &str = "https://github.com/VseMirka200/multifora/releases/download";
const MAX_INSTALLER: u64 = 750 * 1024 * 1024;
const MAX_CHECKSUM: u64 = 4096;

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

    fn names(self, version: &str) -> (String, String) {
        match self {
            Self::Preview => (
                format!("Multifora-Rust-Preview-Signed-Setup-{version}.exe"),
                format!("Multifora-Rust-Preview-Signed-Setup-{version}.exe.sha256"),
            ),
            Self::Production => (
                format!("Multifora-Rust-Setup-{version}.exe"),
                format!("Multifora-Rust-Setup-{version}.exe.sha256"),
            ),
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
            release_version(response, channel).ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Некорректный стабильный выпуск GitHub",
                )
            })?,
        )),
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
            .filter_map(|release| Some((release, release_version(release, channel)?)))
            .max_by_key(|(_, (_, _, version))| *version),
    };
    let (latest, comparison, release_url, version, assets) = match release {
        Some((release, (tag, version, key))) => {
            let comparison = version_key(current).map(|current| current.cmp(&key));
            let (installer, checksum) = channel.names(version);
            let assets = asset(release, tag, installer, MAX_INSTALLER)
                .ok()
                .zip(asset(release, tag, checksum, MAX_CHECKSUM).ok());
            (
                tag,
                comparison,
                Some(format!("https://github.com/{REPO}/releases/tag/{tag}")),
                Some(key),
                assets,
            )
        }
        None => (current, Some(Ordering::Equal), None, None, None),
    };
    Ok(UpdateCheck {
        current: current.into(),
        latest: latest.into(),
        comparison,
        release_url,
        version,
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
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(io::Error::other)?;
    let response = serde_json::from_reader(std::io::Read::take(response, 4 * 1024 * 1024))
        .map_err(io::Error::other)?;
    cancel.checkpoint()?;
    release_check(&response, current, channel)
}

fn open_asset(client: &Client, asset: &Asset) -> io::Result<Response> {
    let url = Url::parse(&asset.url).map_err(io::Error::other)?;
    if !approved(&url, false) {
        return Err(invalid("Недопустимый URL обновления"));
    }
    client
        .get(url)
        .send()
        .and_then(Response::error_for_status)
        .map_err(io::Error::other)
}

fn write_asset(
    mut source: impl Read,
    asset: &Asset,
    target: &Path,
    cancel: &Cancellation,
    status: &mut dyn FnMut(String),
) -> io::Result<String> {
    let mut file = File::create_new(target)?;
    let mut buffer = vec![0u8; asset.size.min(128 * 1024) as usize];
    let mut hash = Sha256::new();
    let mut total = 0u64;
    let mut next_percent = 0;
    loop {
        cancel.checkpoint()?;
        let count = source.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        total = total
            .checked_add(count as u64)
            .ok_or_else(|| invalid("Переполнение размера"))?;
        if total > asset.size {
            return Err(invalid("Превышен размер файла выпуска"));
        }
        hash.update(&buffer[..count]);
        file.write_all(&buffer[..count])?;
        let percent = 100 * total / asset.size;
        if percent >= next_percent {
            status(format!("Загрузка {}: {percent}%", asset.name));
            next_percent = percent + 5;
        }
    }
    if total != asset.size {
        return Err(invalid("Размер загруженного файла не совпадает"));
    }
    file.sync_all()?;
    Ok(hex::encode(hash.finalize()))
}
fn verify_checksum(text: &str, name: &str, digest: &str) -> io::Result<()> {
    let parts = text.split_whitespace().collect::<Vec<_>>();
    if parts.len() != 2
        || parts[0].len() != 64
        || !parts[0].bytes().all(|b| b.is_ascii_hexdigit())
        || parts[1] != name
    {
        return Err(invalid("Некорректное имя или формат контрольной суммы"));
    }
    if !parts[0].eq_ignore_ascii_case(digest) {
        return Err(invalid("Контрольная сумма установщика не совпадает"));
    }
    Ok(())
}

pub struct PreparedInstaller {
    scratch: ScratchDir,
    path: PathBuf,
    channel: Channel,
    version: [u64; 3],
    size: u64,
    digest: String,
}

fn locked_installer(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
        options.share_mode(FILE_SHARE_READ);
    }
    options.open(path)
}

fn verify_signed_installer(
    path: &Path,
    file: &File,
    channel: Channel,
    [major, minor, patch]: [u64; 3],
) -> io::Result<()> {
    authenticode::verify(path, file)?;
    let expected = [major, minor, patch, channel.installer_revision()];
    if authenticode::installer_version(path)? != expected {
        return Err(invalid("Подписанный установщик другого канала или версии"));
    }
    Ok(())
}

impl PreparedInstaller {
    fn verified_file(&self) -> io::Result<File> {
        let mut file = locked_installer(&self.path)?;
        if file.metadata()?.len() != self.size {
            return Err(invalid("Размер подготовленного установщика изменился"));
        }
        let mut hash = IoWrapper(Sha256::new());
        let copied = io::copy(&mut (&mut file).take(self.size + 1), &mut hash)?;
        if copied != self.size || hex::encode(hash.0.finalize()) != self.digest {
            return Err(invalid("Подготовленный установщик изменился"));
        }
        use std::io::Seek;
        file.rewind()?;
        Ok(file)
    }

    pub fn launch(
        self,
        executable: &Path,
        backup_profile: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<String> {
        if Channel::installed(executable) != Some(self.channel)
            || version_key(env!("CARGO_PKG_VERSION")).is_none_or(|current| self.version <= current)
        {
            return Err(invalid(
                "Нельзя установить обновление: канал или версия изменились",
            ));
        }
        let name = self
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let verified = self.verified_file()?;
        verify_signed_installer(&self.path, &verified, self.channel, self.version)?;
        backup_profile()?;
        launch_native_installer(&self.path)?;
        drop(verified);
        // После успешного запуска установщик должен оставаться доступным при выходе Multifora.
        // При ошибке запуска ScratchDir удалит временные файлы.
        std::mem::forget(self.scratch);
        Ok(name)
    }
}
#[cfg(windows)]
fn launch_native_installer(path: &Path) -> io::Result<()> {
    crate::shell::launch_installer_elevated(path)
}

#[cfg(not(windows))]
fn launch_native_installer(_path: &Path) -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "Windows only"))
}

pub fn prepare(
    expected: &UpdateCheck,
    executable: &Path,
    cancel: &Cancellation,
    status: &mut dyn FnMut(String),
) -> io::Result<PreparedInstaller> {
    if !publisher_configured() {
        return Err(invalid(
            "В этой сборке не настроен сертификат издателя обновлений",
        ));
    }
    if Channel::installed(executable) != Some(expected.channel) {
        return Err(invalid(
            "Обновление доступно только установленной версии того же канала",
        ));
    }
    let actual = check(&expected.current, expected.channel, cancel)?;
    if actual.latest != expected.latest || actual.comparison != Some(Ordering::Less) {
        return Err(invalid("Версия изменилась. Проверьте обновления ещё раз."));
    }
    let client = client(false)?;
    let staging = std::env::temp_dir().join("Multifora").join("updates");
    clean_old_installers(&staging);
    stage(actual, &staging, cancel, status, |asset| {
        open_asset(&client, asset)
    })
}

fn clean_old_installers(staging: &Path) {
    const AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
    let Ok(directories) = fs::read_dir(staging) else {
        return;
    };
    for folder in directories.flatten() {
        let Ok(kind) = folder.file_type() else {
            continue;
        };
        if !kind.is_dir()
            || !folder
                .file_name()
                .to_string_lossy()
                .starts_with(".__multifora_")
        {
            continue;
        }
        let Ok(metadata) = folder.metadata() else {
            continue;
        };
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                continue;
            }
        }
        if !metadata
            .modified()
            .ok()
            .and_then(|time| time.elapsed().ok())
            .is_some_and(|age| age >= AGE)
        {
            continue;
        }
        let Ok(files) = fs::read_dir(folder.path()) else {
            continue;
        };
        for file in files.flatten() {
            let name = file.file_name();
            let name = name.to_string_lossy();
            let installer = name.strip_suffix(".sha256").unwrap_or(&name);
            let known = [Channel::Preview, Channel::Production]
                .into_iter()
                .any(|channel| {
                    let expected = channel.names("VERSION").0;
                    let Some((prefix, suffix)) = expected.split_once("VERSION") else {
                        return false;
                    };
                    installer
                        .strip_prefix(prefix)
                        .and_then(|name| name.strip_suffix(suffix))
                        .and_then(crate::version::version_key)
                        .is_some()
                });
            if known && file.file_type().is_ok_and(|kind| kind.is_file()) {
                let _ = fs::remove_file(file.path());
            }
        }
        let _ = fs::remove_dir(folder.path());
    }
}

fn stage<R: Read>(
    release: UpdateCheck,
    temporary_parent: &Path,
    cancel: &Cancellation,
    status: &mut dyn FnMut(String),
    mut open: impl FnMut(&Asset) -> io::Result<R>,
) -> io::Result<PreparedInstaller> {
    let (installer, checksum) = release
        .assets
        .ok_or_else(|| invalid("Нет установщика того же канала с контрольной суммой"))?;
    cancel.checkpoint()?;
    let scratch = ScratchDir::new(temporary_parent)?;
    let path = scratch.path().join(&installer.name);
    let checksum_path = scratch.path().join(&checksum.name);
    write_asset(open(&checksum)?, &checksum, &checksum_path, cancel, status)?;
    cancel.checkpoint()?;
    let digest = write_asset(open(&installer)?, &installer, &path, cancel, status)?;
    verify_checksum(
        &fs::read_to_string(checksum_path)?,
        &installer.name,
        &digest,
    )?;
    cancel.checkpoint()?;
    Ok(PreparedInstaller {
        scratch,
        path,
        channel: release.channel,
        version: release
            .version
            .ok_or_else(|| invalid("Нет версии обновления"))?,
        size: installer.size,
        digest,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn stable_release_requires_signed_package_names_for_in_app_updates() {
        let tag = "v3.1.0";
        let release_asset = |name| json!({"name": name, "size": 100, "browser_download_url": format!("{DOWNLOAD}/{tag}/{name}")});
        let mut release = json!({
            "tag_name": "v3.1.0", "draft": false, "prerelease": false,
            "html_url": "https://example.org/other",
            "assets": [
                release_asset("Multifora-Rust-Manual-Setup-3.1.0.exe"),
                release_asset("Multifora-Rust-Manual-Setup-3.1.0.exe.sha256")
            ]
        });
        let update = release_check(&release, "3.0.0", Channel::Production).unwrap();
        assert_eq!(update.comparison, Some(Ordering::Less));
        assert!(!update.installer_available());
        assert_eq!(
            update.release_url.as_deref(),
            Some("https://github.com/VseMirka200/multifora/releases/tag/v3.1.0")
        );
        assert!(release_check(&release, "3.0.0", Channel::Preview).is_err());
        release["assets"] = json!([release_asset("Multifora-Rust-Setup-3.1.0.exe")]);
        assert!(!release_check(&release, "3.0.0", Channel::Production)
            .unwrap()
            .installer_available());
        release["assets"]
            .as_array_mut()
            .unwrap()
            .push(release_asset("Multifora-Rust-Setup-3.1.0.exe.sha256"));
        assert!(release_check(&release, "3.0.0", Channel::Production)
            .unwrap()
            .installer_available());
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
            assert!(!approved(&Url::parse(url).unwrap(), true));
        }
        assert!(approved(
            &Url::parse(&format!("{API}/releases")).unwrap(),
            true
        ));
    }
    #[test]
    fn stages_only_complete_verified_preview_downloads_and_cleans_failed_attempts() {
        let sandbox = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let payload = b"fixture";
        let tag = format!("v2.0.3-preview.{}", "a".repeat(40));
        let (installer, checksum) = Channel::Preview.names("2.0.3");
        let checksum_data = format!("{}  {installer}\n", hex::encode(Sha256::digest(payload)));
        let release = json!({"tag_name":tag,"draft":false,"prerelease":true,"assets":[
            {"name":installer,"size":payload.len(),"browser_download_url":format!("{DOWNLOAD}/{tag}/{installer}")},
            {"name":checksum,"size":checksum_data.len(),"browser_download_url":format!("{DOWNLOAD}/{tag}/{checksum}")}
        ]});
        let check = release_check(&json!([release]), "2.0.2", Channel::Preview).unwrap();
        for (bytes, result) in [
            (payload.as_slice(), None),
            (b"corrupt".as_slice(), Some(io::ErrorKind::InvalidData)),
            (b"short".as_slice(), Some(io::ErrorKind::InvalidData)),
            (b"too long".as_slice(), Some(io::ErrorKind::InvalidData)),
        ] {
            let attempt = stage(
                check.clone(),
                sandbox.path(),
                &Cancellation::default(),
                &mut |_| {},
                |asset| {
                    Ok(io::Cursor::new(if asset.name == installer {
                        bytes
                    } else {
                        checksum_data.as_bytes()
                    }))
                },
            );
            match result {
                None => {
                    let prepared = attempt.ok().unwrap();
                    assert_eq!(fs::read(&prepared.path).unwrap(), payload);
                    assert!(prepared.verified_file().is_ok());
                    fs::write(&prepared.path, b"corrupt").unwrap();
                    assert_eq!(
                        prepared.verified_file().unwrap_err().kind(),
                        io::ErrorKind::InvalidData
                    );
                    drop(prepared);
                }
                Some(kind) => assert_eq!(attempt.err().unwrap().kind(), kind),
            }
            assert_eq!(fs::read_dir(sandbox.path()).unwrap().count(), 0);
        }

        let cancel = Cancellation::default();
        let cancelled = stage(
            check.clone(),
            sandbox.path(),
            &cancel,
            &mut |_| cancel.cancel(),
            |_| Ok(io::Cursor::new(checksum_data.as_bytes())),
        );
        assert_eq!(cancelled.err().unwrap().kind(), io::ErrorKind::Interrupted);
        let offline = stage(
            check,
            sandbox.path(),
            &Cancellation::default(),
            &mut |_| {},
            |asset| {
                if asset.name == installer {
                    return Err(io::Error::from(io::ErrorKind::NotConnected));
                }
                Ok(io::Cursor::new(checksum_data.as_bytes()))
            },
        );
        assert_eq!(offline.err().unwrap().kind(), io::ErrorKind::NotConnected);
        assert_eq!(fs::read_dir(sandbox.path()).unwrap().count(), 0);
    }
}

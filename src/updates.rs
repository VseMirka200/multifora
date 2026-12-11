use crate::craft::process;
use crate::storage::{Scratch, checkpoint};
use ring::digest::{Context, SHA256};
use serde_json::Value;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

const REPO: &str = "https://github.com/VseMirka200/multifora";
const API: &str = "https://api.github.com/repos/VseMirka200/multifora/releases/latest";
const MAX_INSTALLER: u64 = 4 * 1024 * 1024 * 1024;
const MAX_CHECKSUM: u64 = 4096;

struct Asset {
    name: String,
    url: String,
    size: u64,
}

pub struct Release {
    tag: String,
    assets: Option<(Asset, Asset)>,
}

impl Release {
    pub fn tag(&self) -> &str {
        &self.tag
    }

    pub fn page(&self) -> String {
        format!("{REPO}/releases/tag/{}", self.tag)
    }

    pub fn can_install(&self, executable: &Path) -> bool {
        self.assets.is_some()
            && executable.parent().is_some_and(|parent| {
                fs::read_dir(parent)
                    .ok()
                    .into_iter()
                    .flatten()
                    .flatten()
                    .any(|entry| {
                        let path = entry.path();
                        let name = path
                            .file_stem()
                            .and_then(|stem| stem.to_str())
                            .unwrap_or_default();
                        name.strip_prefix("unins").is_some_and(|number| {
                            number.len() == 3 && number.bytes().all(|b| b.is_ascii_digit())
                        }) && path
                            .extension()
                            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
                            && path.is_file()
                            && path.with_extension("dat").is_file()
                    })
            })
    }
}

pub struct Installer {
    path: PathBuf,
    workspace: Scratch,
}

impl Installer {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn keep(self) {
        self.workspace.keep();
    }
}

pub fn check(
    current: &str,
    workspace: &Path,
    cancelled: &impl Fn() -> bool,
) -> io::Result<Option<Release>> {
    let workspace = Scratch::new(workspace)?;
    let response = workspace.path().join("release.json");
    download(API, &response, 2 * 1024 * 1024, |url| url == API, cancelled)?;
    let data: Value = serde_json::from_reader(File::open(response)?)?;
    parse_release(&data, current)
}

pub fn prepare_installer(
    release: &Release,
    current: &str,
    executable: &Path,
    workspace: &Path,
    cancelled: &impl Fn() -> bool,
) -> io::Result<Installer> {
    if !release.can_install(executable) || !newer(&release.tag, current)? {
        return Err(io::Error::other(
            "Автоматическое обновление недоступно для этой сборки",
        ));
    }
    let (binary, checksum) = release.assets.as_ref().expect("доступность проверена");
    let workspace = Scratch::new(workspace)?;
    let checksum_path = workspace.path().join(&checksum.name);
    let path = workspace.path().join(&binary.name);
    fetch_asset(checksum, &checksum_path, cancelled)?;
    let expected = checksum_for(&fs::read_to_string(checksum_path)?, &binary.name)?;
    fetch_asset(binary, &path, cancelled)?;
    verify(&path, &expected, cancelled)?;
    checkpoint(cancelled)?;
    Ok(Installer { path, workspace })
}

fn parse_release(data: &Value, current: &str) -> io::Result<Option<Release>> {
    let tag = data["tag_name"]
        .as_str()
        .filter(|tag| tag.starts_with('v'))
        .ok_or_else(|| io::Error::other("Некорректный тег последнего выпуска"))?;
    if data["draft"].as_bool() != Some(false) || data["prerelease"].as_bool() != Some(false) {
        return Err(io::Error::other(
            "Последний выпуск не подтверждён как стабильный",
        ));
    }
    if !newer(tag, current)? {
        return Ok(None);
    }
    let stem = format!("Multifora-Setup-{}", &tag[1..]);
    let assets = data["assets"].as_array().and_then(|assets| {
        Some((
            asset(assets, tag, &format!("{stem}.exe"), MAX_INSTALLER)?,
            asset(assets, tag, &format!("{stem}.sha256"), MAX_CHECKSUM)?,
        ))
    });
    Ok(Some(Release {
        tag: tag.to_owned(),
        assets,
    }))
}

fn asset(assets: &[Value], tag: &str, name: &str, limit: u64) -> Option<Asset> {
    let mut matching = assets
        .iter()
        .filter(|item| item["name"].as_str() == Some(name));
    let candidate = matching.next()?;
    let url = format!("{REPO}/releases/download/{tag}/{name}");
    let size = candidate["size"].as_u64()?;
    if matching.next().is_some()
        || candidate["browser_download_url"].as_str()? != url
        || !(1..=limit).contains(&size)
    {
        return None;
    }
    Some(Asset {
        name: name.to_owned(),
        url,
        size,
    })
}

fn newer(tag: &str, current: &str) -> io::Result<bool> {
    let version = |version: &str| {
        let components: Vec<_> = version
            .strip_prefix('v')
            .unwrap_or(version)
            .split('.')
            .collect();
        let parts = components
            .into_iter()
            .map(|value| {
                if !value.bytes().all(|byte| byte.is_ascii_digit())
                    || (value.len() > 1 && value.starts_with('0'))
                {
                    return None;
                }
                value.parse::<u32>().ok()
            })
            .collect::<Option<Vec<_>>>()?;
        <[u32; 3]>::try_from(parts).ok()
    };
    match (version(tag), version(current)) {
        (Some(latest), Some(current)) => Ok(latest > current),
        _ => Err(io::Error::other("Некорректная версия выпуска")),
    }
}

fn fetch_asset(asset: &Asset, destination: &Path, cancelled: &impl Fn() -> bool) -> io::Result<()> {
    download(
        &asset.url,
        destination,
        asset.size,
        |url| {
            url == asset.url
                || url.starts_with("https://release-assets.githubusercontent.com/")
                || url.starts_with("https://objects.githubusercontent.com/")
        },
        cancelled,
    )?;
    if fs::metadata(destination)?.len() != asset.size {
        return Err(io::Error::other(format!(
            "Размер «{}» расходится с данными выпуска",
            asset.name
        )));
    }
    Ok(())
}

fn download(
    url: &str,
    destination: &Path,
    limit: u64,
    approved: impl Fn(&str) -> bool,
    cancelled: &impl Fn() -> bool,
) -> io::Result<()> {
    #[cfg(windows)]
    let curl = PathBuf::from(
        std::env::var_os("SystemRoot")
            .ok_or_else(|| io::Error::other("Не найдена папка Windows"))?,
    )
    .join("System32/curl.exe");
    #[cfg(not(windows))]
    let curl = PathBuf::from("curl");
    let mut url = url.to_owned();
    for _ in 0..=5 {
        checkpoint(cancelled)?;
        if !approved(&url) {
            return Err(io::Error::other("Адрес загрузки обновления не разрешён"));
        }
        let mut args = [
            "--disable",
            "--silent",
            "--show-error",
            "--proto",
            "=https",
            "--connect-timeout",
            "10",
            "--max-time",
            "600",
            "--user-agent",
            "multifora-updater",
            "--write-out",
            "%{http_code}\n%{redirect_url}",
            "--max-filesize",
        ]
        .into_iter()
        .map(OsString::from)
        .collect::<Vec<_>>();
        args.extend([
            OsString::from(limit.to_string()),
            OsString::from("--output"),
            destination.as_os_str().to_owned(),
            OsString::from("--"),
            OsString::from(&url),
        ]);
        let report = process::run(&curl, &args, cancelled)?;
        let response = String::from_utf8_lossy(&report.stdout);
        let (code, location) = response
            .split_once('\n')
            .ok_or_else(|| io::Error::other("Не удалось прочитать ответ GitHub"))?;
        if code == "200" {
            if fs::metadata(destination)?.len() <= limit {
                return Ok(());
            }
            return Err(io::Error::other("Ответ GitHub превышает допустимый размер"));
        }
        if !matches!(code, "301" | "302" | "303" | "307" | "308") {
            return Err(io::Error::other(format!("GitHub вернул HTTP {code}")));
        }
        url = location.trim().to_owned();
    }
    Err(io::Error::other(
        "Слишком много перенаправлений при загрузке",
    ))
}

fn checksum_for(checksum: &str, name: &str) -> io::Result<String> {
    let parts: Vec<_> = checksum.split_whitespace().collect();
    match parts.as_slice() {
        [sha, file]
            if *file == name
                && sha.len() == 64
                && sha.bytes().all(|byte| byte.is_ascii_hexdigit()) =>
        {
            Ok(sha.to_ascii_lowercase())
        }
        _ => Err(io::Error::other(
            "Контрольная сумма установщика имеет неверный формат или имя файла",
        )),
    }
}

fn verify(path: &Path, expected: &str, cancelled: &impl Fn() -> bool) -> io::Result<()> {
    let mut file = File::open(path)?;
    let mut digest = Context::new(&SHA256);
    let mut buffer = vec![0; 1024 * 1024];
    loop {
        checkpoint(cancelled)?;
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    let actual: String = digest
        .finish()
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if actual != expected {
        return Err(io::Error::other(
            "Контрольная сумма установщика не совпадает",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn release_requires_a_newer_version_and_exact_release_assets() {
        let setup = "Multifora-Setup-2.0.10.exe";
        let checksum = "Multifora-Setup-2.0.10.sha256";
        let mut data = json!({
            "tag_name": "v2.0.10", "draft": false, "prerelease": false,
            "assets": [
                {"name": setup, "size": 20, "browser_download_url": format!("{REPO}/releases/download/v2.0.10/{setup}")},
                {"name": checksum, "size": 100, "browser_download_url": format!("{REPO}/releases/download/v2.0.10/{checksum}")},
            ]
        });
        assert!(
            parse_release(&data, "2.0.9")
                .unwrap()
                .unwrap()
                .assets
                .is_some()
        );
        assert!(parse_release(&data, "2.0.10").unwrap().is_none());
        data["assets"][0]["browser_download_url"] = json!("https://example.test/installer.exe");
        assert!(
            parse_release(&data, "2.0.9")
                .unwrap()
                .unwrap()
                .assets
                .is_none()
        );
        assert!(checksum_for(&format!("{}  other.exe", "a".repeat(64)), setup).is_err());
    }
}

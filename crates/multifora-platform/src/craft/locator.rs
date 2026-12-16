//! Поиск комплектных, обновлённых, отладочных и кешированных движков.
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
};

use multifora_core::formats::Engine;
use serde_json::Value;

use crate::version::version_key;

pub const ENGINES: [Engine; 6] = [
    Engine::PdfCraft,
    Engine::WordCraft,
    Engine::DeckCraft,
    Engine::GridCraft,
    Engine::PhotoCraft,
    Engine::VectorCraft,
];

const BUNDLE_KEY_LENGTH: usize = 24;

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

/// Адрес официального архива, ожидаемый размер и контрольная сумма SHA-256.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineRelease {
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

impl EngineRelease {
    /// Извлекает версию из официального URL архива указанного движка.
    pub fn version(&self, engine: Engine) -> Option<&str> {
        let id = engine.id();
        let prefix = format!("https://github.com/storytold/{id}/releases/download/v");
        let (version, file) = self.url.strip_prefix(&prefix)?.split_once('/')?;
        version_key(version)?;
        (file == format!("{id}-{version}-windows-x64-portable.zip")).then_some(version)
    }

    /// Проверяет, доступен ли выпуск новее установленной версии.
    ///
    /// Отсутствующая или нераспознанная установленная версия считается более ранней.
    pub fn is_newer_than(&self, engine: Engine, installed: Option<&str>) -> bool {
        self.version(engine)
            .and_then(version_key)
            .is_some_and(|latest| {
                installed
                    .and_then(version_key)
                    .is_none_or(|key| latest > key)
            })
    }

    fn from_json(value: &Value, engine: Engine) -> io::Result<Self> {
        let release = Self {
            url: value["url"]
                .as_str()
                .ok_or_else(|| invalid("release URL missing"))?
                .to_owned(),
            size: value["size"]
                .as_u64()
                .filter(|n| *n > 0)
                .ok_or_else(|| invalid("release size invalid"))?,
            sha256: value["sha256"]
                .as_str()
                .filter(|s| {
                    s.len() == 64
                        && s.bytes()
                            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                })
                .ok_or_else(|| invalid("release SHA-256 invalid"))?
                .to_owned(),
        };
        if release.version(engine).is_none() {
            return Err(invalid(format!(
                "{}: неофициальный URL архива",
                engine.id()
            )));
        }
        Ok(release)
    }
}

pub fn find_cli(directory: &Path, engine: Engine) -> io::Result<Option<PathBuf>> {
    let mut pending = vec![directory.to_owned()];
    let name = format!("{}-cli.exe", engine.id());
    let mut found = None;
    while let Some(folder) = pending.pop() {
        let children = match fs::read_dir(&folder) {
            Ok(children) => children,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        for entry in children {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_dir() {
                pending.push(entry.path());
            } else if kind.is_file() && entry.file_name().eq_ignore_ascii_case(&name) {
                if found.is_some() {
                    return Err(invalid(format!(
                        "{}: найдено несколько копий CLI в {}.",
                        engine.id(),
                        directory.display()
                    )));
                }
                found = Some(fs::canonicalize(entry.path())?);
            }
        }
    }
    Ok(found)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installation {
    pub cli: PathBuf,
    pub version: Option<String>,
}

#[derive(Debug, Clone)]
pub struct EngineLocator {
    pub root: PathBuf,
    pub cache_root: PathBuf,
    releases: HashMap<Engine, EngineRelease>,
}

impl EngineLocator {
    pub fn new(root: PathBuf, cache_root: PathBuf) -> io::Result<Self> {
        let content = fs::read(root.join("releases.json"))?;
        let data: Value =
            serde_json::from_slice(&content).map_err(|error| invalid(error.to_string()))?;
        let releases = ENGINES
            .into_iter()
            .map(|engine| {
                EngineRelease::from_json(&data[engine.id()], engine)
                    .map(|release| (engine, release))
            })
            .collect::<io::Result<_>>()?;
        Ok(Self {
            root,
            cache_root,
            releases,
        })
    }

    pub fn release(&self, engine: Engine) -> &EngineRelease {
        &self.releases[&engine]
    }

    pub fn cached_directory(&self, engine: Engine) -> PathBuf {
        self.cache_root
            .join(engine.id())
            .join(&self.release(engine).sha256)
    }

    pub fn installation(&self, engine: Engine) -> io::Result<Option<Installation>> {
        let id = engine.id();
        let release = self.release(engine);
        let version = release.version(engine).expect("validated manifest");
        let bundled = find_cli(
            &self
                .root
                .join("bundled")
                .join(id)
                .join(&release.sha256[..BUNDLE_KEY_LENGTH]),
            engine,
        )?;
        let bundled_version = bundled.as_ref().and_then(|_| version_key(version));
        let updates = self.cache_root.join(id).join("releases");
        let mut versions = Vec::new();
        match fs::read_dir(updates) {
            Ok(entries) => {
                for entry in entries {
                    let entry = entry?;
                    if !entry.file_type()?.is_dir() {
                        continue;
                    }
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if let Some(key) = version_key(&name) {
                        versions.push((key, name, entry.path()));
                    }
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        versions.sort_by_key(|entry| std::cmp::Reverse(entry.0));
        for (key, name, path) in versions {
            if bundled_version.is_some_and(|bundled| key <= bundled) {
                break;
            }
            if let Some(cli) = find_cli(&path, engine)? {
                return Ok(Some(Installation {
                    cli,
                    version: Some(name),
                }));
            }
        }
        if let Some(cli) = bundled {
            return Ok(Some(Installation {
                cli,
                version: Some(version.into()),
            }));
        }
        if let Some(cli) = find_cli(&self.root.join(id), engine)? {
            return Ok(Some(Installation { cli, version: None }));
        }
        Ok(
            find_cli(&self.cached_directory(engine), engine)?.map(|cli| Installation {
                cli,
                version: Some(version.into()),
            }),
        )
    }

    pub fn require(&self, engine: Engine) -> io::Result<Installation> {
        self.installation(engine)?.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("{}: CLI не установлен.", engine.id()),
            )
        })
    }
}

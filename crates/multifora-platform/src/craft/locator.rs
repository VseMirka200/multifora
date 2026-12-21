//! Поиск комплектных, обновлённых, отладочных и кешированных движков.
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use digest_io::IoWrapper;
use multifora_core::formats::Engine;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::{filesystem::AtomicOutput, metadata::file_stamp, version::version_key};

pub const ENGINES: [Engine; 6] = [
    Engine::PdfCraft,
    Engine::WordCraft,
    Engine::DeckCraft,
    Engine::GridCraft,
    Engine::PhotoCraft,
    Engine::VectorCraft,
];

const BUNDLE_KEY_LENGTH: usize = 24;
const INSTALL_RECORD: &str = "multifora-install.json";

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn file_digest(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hash = IoWrapper(Sha256::new());
    io::copy(&mut file, &mut hash)?;
    Ok(hex::encode(hash.0.finalize()))
}

pub(super) fn write_install_record(
    root: &Path,
    cli: &Path,
    engine: Engine,
    release: &EngineRelease,
) -> io::Result<()> {
    let output = AtomicOutput::new(&root.join(INSTALL_RECORD))?;
    let mut record = File::create(output.path())?;
    serde_json::to_writer(
        &mut record,
        &json!({
            "engine": engine.id(),
            "version": release.version(engine),
            "archive_sha256": release.sha256,
            "cli_sha256": file_digest(cli)?,
        }),
    )?;
    record.flush()?;
    record.sync_all()?;
    drop(record);
    output.publish(false)
}

#[derive(Debug)]
struct CheckedInstallation {
    cli: multifora_core::merge::FileStamp,
    record: multifora_core::merge::FileStamp,
    archive: String,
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
        let metadata = match fs::symlink_metadata(&folder) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        if metadata.file_type().is_symlink() {
            continue;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 {
                continue;
            }
        }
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
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    if entry.metadata()?.file_attributes() & 0x400 != 0 {
                        continue;
                    }
                }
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
    checked: Arc<Mutex<HashMap<PathBuf, CheckedInstallation>>>,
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
            checked: Arc::default(),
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

    pub(super) fn check_install_record(
        &self,
        directory: &Path,
        cli: &Path,
        engine: Engine,
        version: &str,
        archive: Option<&str>,
    ) -> io::Result<()> {
        let record = directory.join(INSTALL_RECORD);
        let record_stamp = match file_stamp(&record) {
            Ok(stamp) => stamp,
            // Сохраняем совместимость с ранее установленными и локальными сборками CLI.
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        let cli_stamp = file_stamp(cli)?;
        if self
            .checked
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .get(cli)
            .is_some_and(|entry| {
                entry.cli == cli_stamp
                    && entry.record == record_stamp
                    && archive.is_none_or(|archive| archive == entry.archive)
            })
        {
            return Ok(());
        }
        let mut contents = Vec::new();
        File::open(&record)?.take(4097).read_to_end(&mut contents)?;
        if contents.len() > 4096 {
            return Err(invalid("Запись установки CLI слишком велика"));
        }
        let data: Value = serde_json::from_slice(&contents)?;
        let archive_digest = data["archive_sha256"].as_str().filter(|digest| {
            digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit())
        });
        let Some(archive_digest) = archive_digest else {
            return Err(invalid("В записи установки CLI отсутствует хеш архива"));
        };
        if data["engine"].as_str() != Some(engine.id())
            || data["version"].as_str() != Some(version)
            || archive.is_some_and(|expected| expected != archive_digest)
            || data["cli_sha256"].as_str() != Some(&file_digest(cli)?)
            || file_stamp(cli)? != cli_stamp
            || file_stamp(&record)? != record_stamp
        {
            return Err(invalid(format!(
                "Содержимое установки {} изменилось: {}",
                engine.id(),
                cli.display()
            )));
        }
        self.checked
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .insert(
                cli.to_owned(),
                CheckedInstallation {
                    cli: cli_stamp,
                    record: record_stamp,
                    archive: archive_digest.to_owned(),
                },
            );
        Ok(())
    }

    pub fn installation(&self, engine: Engine) -> io::Result<Option<Installation>> {
        let id = engine.id();
        let release = self.release(engine);
        let version = release.version(engine).expect("validated manifest");
        let bundled_directory = self
            .root
            .join("bundled")
            .join(id)
            .join(&release.sha256[..BUNDLE_KEY_LENGTH]);
        let bundled = find_cli(&bundled_directory, engine)?;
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
                self.check_install_record(&path, &cli, engine, &name, None)?;
                return Ok(Some(Installation {
                    cli,
                    version: Some(name),
                }));
            }
        }
        if let Some(cli) = bundled {
            self.check_install_record(
                &bundled_directory,
                &cli,
                engine,
                version,
                Some(&release.sha256),
            )?;
            return Ok(Some(Installation {
                cli,
                version: Some(version.into()),
            }));
        }
        if let Some(cli) = find_cli(&self.root.join(id), engine)? {
            return Ok(Some(Installation { cli, version: None }));
        }
        let directory = self.cached_directory(engine);
        let Some(cli) = find_cli(&directory, engine)? else {
            return Ok(None);
        };
        self.check_install_record(&directory, &cli, engine, version, Some(&release.sha256))?;
        Ok(Some(Installation {
            cli,
            version: Some(version.into()),
        }))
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

#[cfg(test)]
mod tests {
    use super::*;

    // Проверяет выявление изменённого исполняемого файла CLI в проверенной установке.
    #[test]
    fn verified_installation_detects_changed_cli() {
        let temp = crate::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
        let root = temp.path().join("engines");
        fs::create_dir(&root).unwrap();
        fs::write(
            root.join("releases.json"),
            include_bytes!("../../../../engines/releases.json"),
        )
        .unwrap();
        let locator = EngineLocator::new(root, temp.path().join("cache")).unwrap();
        let engine = Engine::PdfCraft;
        let cache = locator.cached_directory(engine);
        fs::create_dir_all(&cache).unwrap();
        let cli = cache.join("pdfcraft-cli.exe");
        fs::write(&cli, b"official fixture").unwrap();
        write_install_record(&cache, &cli, engine, locator.release(engine)).unwrap();
        assert_eq!(
            locator.require(engine).unwrap().cli,
            fs::canonicalize(&cli).unwrap()
        );
        fs::write(cli, b"changed file fixture").unwrap();
        assert_eq!(
            locator.require(engine).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}

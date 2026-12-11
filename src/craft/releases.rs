use super::{Engine, os, process};
use crate::storage::{Scratch, checkpoint, move_new};
use ring::digest::{Context, SHA256};
use serde_json::Value;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

const MANIFEST: &str = include_str!("../../engines/releases.json");
const FOXIT: &str = "licenses/pdf-backend/hayro-interpret/assets/LICENSE_FOXIT";

#[derive(Clone, Debug)]
pub struct Craft {
    root: PathBuf,
    cache: PathBuf,
}

struct Release {
    url: String,
    sha: String,
    size: u64,
    version: String,
}

impl Craft {
    pub fn new(root: PathBuf, cache: PathBuf) -> Self {
        Self { root, cache }
    }

    pub fn application() -> io::Result<Self> {
        let exe = std::env::current_exe()?;
        let directory = exe
            .parent()
            .ok_or_else(|| io::Error::other("Не найдена папка приложения"))?;
        let root = [directory.join("engines"), PathBuf::from("engines")]
            .into_iter()
            .find(|path| path.join("releases.json").is_file())
            .unwrap_or_else(|| directory.join("engines"));
        let local = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("USERPROFILE")
                    .map(|path| PathBuf::from(path).join("AppData/Local"))
            })
            .ok_or_else(|| io::Error::other("Не найдена папка LOCALAPPDATA"))?;
        Ok(Self::new(
            std::path::absolute(root)?,
            local.join("Multifora/engines"),
        ))
    }

    fn release(&self, engine: Engine) -> io::Result<Release> {
        let manifest = match fs::read_to_string(self.root.join("releases.json")) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => MANIFEST.to_owned(),
            Err(error) => return Err(error),
        };
        let data: Value = serde_json::from_str(&manifest)?;
        let name = engine.name();
        let entry = &data[name];
        let url = entry["url"]
            .as_str()
            .ok_or_else(|| io::Error::other("В манифесте отсутствует URL выпуска"))?;
        let sha = entry["sha256"]
            .as_str()
            .ok_or_else(|| io::Error::other("В манифесте отсутствует SHA-256"))?;
        let size = entry["size"]
            .as_u64()
            .filter(|&size| size > 0)
            .ok_or_else(|| io::Error::other("Неверный размер архива"))?;
        if sha.len() != 64 || !sha.bytes().all(|ch| ch.is_ascii_hexdigit()) {
            return Err(io::Error::other(format!("{name}: неверный SHA-256")));
        }
        let prefix = format!("https://github.com/storytold/{name}/releases/download/v");
        let (version, file) = url
            .strip_prefix(&prefix)
            .and_then(|url| url.split_once('/'))
            .ok_or_else(|| io::Error::other(format!("{name}: неверный URL выпуска")))?;
        if version_key(version).is_none()
            || file != format!("{name}-{version}-windows-x64-portable.zip")
        {
            return Err(io::Error::other(format!("{name}: неверный URL выпуска")));
        }
        Ok(Release {
            url: url.to_owned(),
            sha: sha.to_ascii_lowercase(),
            size,
            version: version.to_owned(),
        })
    }

    pub fn installed(&self, engine: Engine) -> io::Result<Option<PathBuf>> {
        let release = self.release(engine)?;
        let name = engine.name();
        let bundled = find_cli(
            &self
                .root
                .join("bundled")
                .join(name)
                .join(&release.sha[..24]),
            engine,
        )?;
        let cache = self.cache.join(name);
        let mut updates = Vec::new();
        match fs::read_dir(cache.join("releases")) {
            Ok(entries) => {
                for entry in entries {
                    let entry = entry?;
                    if let Some(version) = entry.file_name().to_str().and_then(version_key)
                        && entry.file_type()?.is_dir()
                    {
                        updates.push((version, entry.path()));
                    }
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        updates.sort_by_key(|(version, _)| std::cmp::Reverse(*version));
        for (version, directory) in updates {
            if bundled.is_some() && Some(version) <= version_key(&release.version) {
                break;
            }
            if let Some(cli) = find_cli(&directory, engine)? {
                return Ok(Some(cli));
            }
        }
        if bundled.is_some() {
            return Ok(bundled);
        }
        if let Some(cli) = find_cli(&self.root.join(name), engine)? {
            return Ok(Some(cli));
        }
        find_cli(&cache.join(&release.sha), engine)
    }

    pub fn ensure(&self, engine: Engine, cancelled: &impl Fn() -> bool) -> io::Result<PathBuf> {
        checkpoint(cancelled)?;
        if let Some(cli) = self.installed(engine)? {
            return Ok(cli);
        }
        let release = self.release(engine)?;
        self.install(
            engine,
            &release,
            &self.cache.join(engine.name()).join(&release.sha),
            cancelled,
        )
    }

    pub fn bundle(&self, directory: &Path, cancelled: &impl Fn() -> bool) -> io::Result<()> {
        let directory = std::path::absolute(directory)?;
        for engine in Engine::ALL {
            let release = self.release(engine)?;
            let destination = directory.join(engine.name()).join(&release.sha[..24]);
            self.install(engine, &release, &destination, cancelled)?;
        }
        Ok(())
    }

    fn install(
        &self,
        engine: Engine,
        release: &Release,
        destination: &Path,
        cancelled: &impl Fn() -> bool,
    ) -> io::Result<PathBuf> {
        checkpoint(cancelled)?;
        if let Some(cli) = find_cli(destination, engine)? {
            return Ok(cli);
        }
        let parent = destination
            .parent()
            .ok_or_else(|| io::Error::other("Отсутствует папка кеша"))?;
        fs::create_dir_all(parent)?;
        let temporary = Scratch::new(parent)?;
        let archive = temporary.path().join("package.zip");
        download(&release.url, &archive, release.size, cancelled)?;
        let mut file = File::open(&archive)?;
        let mut digest = Context::new(&SHA256);
        let mut buffer = vec![0; 1024 * 1024];
        let mut size = 0;
        loop {
            checkpoint(cancelled)?;
            let length = file.read(&mut buffer)?;
            if length == 0 {
                break;
            }
            size += length as u64;
            if size > release.size {
                return Err(io::Error::other("Архив превышает размер из манифеста"));
            }
            digest.update(&buffer[..length]);
        }
        let hash: String = digest
            .finish()
            .as_ref()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        if size != release.size || hash != release.sha {
            return Err(io::Error::other(format!(
                "{}: размер или SHA-256 архива не совпадает с манифестом",
                engine.name()
            )));
        }
        let content = temporary.path().join("package");
        fs::create_dir(&content)?;
        extract(engine, &archive, &content, cancelled)?;
        let cli = find_cli(&content, engine)?.ok_or_else(|| {
            io::Error::other(format!("{}: в архиве отсутствует CLI", engine.name()))
        })?;
        self.complete_licenses(engine, &release.version, cli.parent().unwrap(), cancelled)?;
        let relative = cli
            .strip_prefix(&content)
            .map_err(io::Error::other)?
            .to_owned();
        checkpoint(cancelled)?;
        match fs::rename(&content, destination) {
            Ok(()) => Ok(destination.join(relative)),
            Err(error) => find_cli(destination, engine)?.ok_or(error),
        }
    }

    fn complete_licenses(
        &self,
        engine: Engine,
        version: &str,
        directory: &Path,
        cancelled: &impl Fn() -> bool,
    ) -> io::Result<()> {
        for license in ["LICENSE-MIT", "LICENSE-APACHE", "NOTICE"] {
            if !fs::metadata(directory.join(license))
                .is_ok_and(|meta| meta.is_file() && meta.len() > 0)
            {
                return Err(io::Error::other(format!(
                    "{}: в архиве отсутствует {license}",
                    engine.name()
                )));
            }
        }
        self.license(engine, version, directory, "ATTRIBUTION.md", cancelled)?;
        let documents = fs::read_to_string(directory.join("NOTICE"))?
            + &fs::read_to_string(directory.join("ATTRIBUTION.md"))?;
        if documents.contains("ASSETS.md") {
            self.license(engine, version, directory, "ASSETS.md", cancelled)?;
        }
        if engine == Engine::Pdf && documents.contains(FOXIT) {
            self.license(engine, version, directory, FOXIT, cancelled)?;
        }
        Ok(())
    }

    fn license(
        &self,
        engine: Engine,
        version: &str,
        directory: &Path,
        name: &str,
        cancelled: &impl Fn() -> bool,
    ) -> io::Result<()> {
        let target = directory.join(name);
        if fs::metadata(&target).is_ok_and(|meta| meta.is_file() && meta.len() > 0) {
            return Ok(());
        }
        let reference = self
            .root
            .join("../licenses/craft")
            .join(engine.name())
            .join(version)
            .join(name);
        let parent = target.parent().unwrap();
        fs::create_dir_all(parent)?;
        let scratch = Scratch::new(parent)?;
        let candidate = scratch.path().join("license");
        if reference.is_file() {
            fs::copy(reference, &candidate)?;
        } else {
            let url = format!(
                "https://raw.githubusercontent.com/storytold/{}/v{version}/{name}",
                engine.name()
            );
            download(&url, &candidate, 1024 * 1024, cancelled)?;
        }
        if fs::read_to_string(&candidate)?.trim().is_empty() {
            return Err(io::Error::other(format!(
                "{}: получен пустой {name}",
                engine.name()
            )));
        }
        checkpoint(cancelled)?;
        move_new(&candidate, &target)
    }
}

fn version_key(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.');
    let mut key = [0; 3];
    for number in &mut key {
        let part = parts.next()?;
        if !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        *number = part.parse().ok()?;
    }
    parts.next().is_none().then_some(key)
}

fn find_cli(directory: &Path, engine: Engine) -> io::Result<Option<PathBuf>> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let name = format!("{}-cli.exe", engine.name());
    let mut found = None;
    for entry in entries {
        let entry = entry?;
        let kind = entry.file_type()?;
        let candidate = if kind.is_dir() {
            find_cli(&entry.path(), engine)?
        } else if kind.is_file() && entry.file_name().eq_ignore_ascii_case(&name) {
            Some(entry.path())
        } else {
            None
        };
        if let Some(candidate) = candidate
            && found.replace(candidate).is_some()
        {
            return Err(io::Error::other(format!(
                "{}: найдено несколько копий CLI в {}",
                engine.name(),
                directory.display()
            )));
        }
    }
    found.map(std::path::absolute).transpose()
}

fn download(
    url: &str,
    destination: &Path,
    max_size: u64,
    cancelled: &impl Fn() -> bool,
) -> io::Result<()> {
    #[cfg(windows)]
    let curl = PathBuf::from(
        std::env::var_os("SystemRoot")
            .ok_or_else(|| io::Error::other("Не задана папка Windows"))?,
    )
    .join("System32/curl.exe");
    #[cfg(not(windows))]
    let curl = PathBuf::from("curl");
    let args = [
        os("--disable"),
        os("--fail"),
        os("--silent"),
        os("--show-error"),
        os("--location"),
        os("--proto"),
        os("=https"),
        os("--proto-redir"),
        os("=https"),
        os("--max-filesize"),
        os(max_size.to_string()),
        os("--connect-timeout"),
        os("30"),
        os("--output"),
        os(destination),
        os("--"),
        os(url),
    ];
    process::run(&curl, &args, cancelled)?;
    Ok(())
}

fn extract(
    engine: Engine,
    archive: &Path,
    directory: &Path,
    cancelled: &impl Fn() -> bool,
) -> io::Result<()> {
    let mut archive = zip::ZipArchive::new(File::open(archive)?)?;
    let editor = format!("{}.exe", engine.name());
    let mut buffer = vec![0; 1024 * 1024];
    for index in 0..archive.len() {
        checkpoint(cancelled)?;
        let mut entry = archive.by_index(index)?;
        let name = entry
            .enclosed_name()
            .ok_or_else(|| io::Error::other("Архив содержит небезопасный путь"))?;
        for component in name.components() {
            let std::path::Component::Normal(component) = component else {
                return Err(io::Error::other("Архив содержит небезопасный путь"));
            };
            let component = component
                .to_str()
                .ok_or_else(|| io::Error::other("Некорректное имя в архиве"))?;
            crate::rename::validate_name(component)?;
        }
        if entry.is_symlink() {
            return Err(io::Error::other("Архив содержит символическую ссылку"));
        }
        if name
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(&editor))
        {
            continue;
        }
        let destination = directory.join(name);
        if entry.is_dir() {
            fs::create_dir_all(&destination)?;
        } else {
            fs::create_dir_all(destination.parent().unwrap())?;
            let mut file = File::create_new(&destination)?;
            loop {
                checkpoint(cancelled)?;
                let count = entry.read(&mut buffer)?;
                if count == 0 {
                    break;
                }
                file.write_all(&buffer[..count])?;
            }
        }
    }
    Ok(())
}

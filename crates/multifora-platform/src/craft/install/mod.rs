//! Установка закреплённых версий ArtCraft из проверенных архивов по требованию.
mod archive;

use super::invalid_data;
use super::{
    execute_cli, find_cli, locator::write_install_record, CliOutput, CraftRunner, EngineLocator,
    EngineRelease, Installation,
};
use crate::version::version_key;
use crate::{
    filesystem::{move_without_overwriting, ScratchDir},
    worker::Cancellation,
};
use archive::extract_archive;
use multifora_core::formats::Engine;
use reqwest::{
    blocking::{Client, Response},
    StatusCode,
};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    ffi::OsString,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock, TryLockError},
    thread,
    time::Duration,
};

const CORE_LICENSES: [&str; 3] = ["LICENSE-MIT", "LICENSE-APACHE", "NOTICE"];
const FOXIT: &str = "licenses/pdf-backend/hayro-interpret/assets/LICENSE_FOXIT";
const LICENSE_LIMIT: u64 = 1024 * 1024;

pub(super) fn http_client() -> io::Result<Client> {
    Client::builder()
        .user_agent("Multifora")
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(900))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let url = attempt.url();
            if attempt.previous().len() >= 8
                || url.scheme() != "https"
                || !matches!(
                    url.host_str(),
                    Some(
                        "github.com"
                            | "api.github.com"
                            | "raw.githubusercontent.com"
                            | "release-assets.githubusercontent.com"
                            | "objects.githubusercontent.com"
                            | "github-releases.githubusercontent.com"
                    )
                )
            {
                attempt.error("Untrusted release redirect")
            } else {
                attempt.follow()
            }
        }))
        .build()
        .map_err(io::Error::other)
}

fn response(client: &Client, url: &str) -> reqwest::Result<Response> {
    client.get(url).send().and_then(Response::error_for_status)
}

fn license_response(client: &Client, url: &str, cancel: &Cancellation) -> io::Result<Response> {
    for seconds in [1, 2, 4] {
        cancel.checkpoint()?;
        match response(client, url) {
            Err(error)
                if matches!(
                    error.status(),
                    Some(
                        StatusCode::BAD_GATEWAY
                            | StatusCode::SERVICE_UNAVAILABLE
                            | StatusCode::GATEWAY_TIMEOUT
                    )
                ) => {}
            result => return result.map_err(io::Error::other),
        }
        // Проверяем отмену каждые 100 мс во время ожидания повторного запроса.
        for _ in 0..seconds * 10 {
            cancel.checkpoint()?;
            thread::sleep(Duration::from_millis(100));
        }
    }
    cancel.checkpoint()?;
    response(client, url).map_err(io::Error::other)
}

fn validate_release(engine: Engine, release: &EngineRelease) -> io::Result<&str> {
    if release.size == 0
        || release.sha256.len() != 64
        || !release
            .sha256
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(invalid_data("Некорректный размер или SHA-256 архива"));
    }
    release
        .version(engine)
        .ok_or_else(|| invalid_data("Неверный адрес официального выпуска"))
}

fn download_from(
    mut input: impl Read,
    mut output: impl Write,
    release: &EngineRelease,
    cancel: &Cancellation,
    status: &mut dyn FnMut(String),
    engine: Engine,
) -> io::Result<()> {
    let mut buffer = vec![0; 1024 * 1024];
    let mut hash = Sha256::new();
    let mut received = 0u64;
    let mut next_percent = 10;
    status(format!(
        "Загрузка {} ({:.0} МиБ)",
        engine.id(),
        release.size as f64 / 1048576.0
    ));
    loop {
        cancel.checkpoint()?;
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        received = received
            .checked_add(n as u64)
            .ok_or_else(|| invalid_data("Размер архива превышен"))?;
        if received > release.size {
            return Err(invalid_data("Размер архива превышает манифест"));
        }
        output.write_all(&buffer[..n])?;
        hash.update(&buffer[..n]);
        let percent = (u128::from(received) * 100 / u128::from(release.size)) as u64;
        if percent >= next_percent {
            status(format!("Загрузка {}: {percent}%", engine.id()));
            next_percent = percent + 10;
        }
    }
    cancel.checkpoint()?;
    if received != release.size || hex::encode(hash.finalize()) != release.sha256 {
        return Err(invalid_data(
            "Размер или контрольная сумма архива не совпали с манифестом",
        ));
    }
    output.flush()
}

// На всех ОС действуют правила имён Windows. Запрещены имена устройств, потоки,
// лишние разделители, компоненты с точкой и коллизии после свёртки регистра.
fn has_license(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file() && m.len() > 0)
}
fn extra_licenses(engine: Engine, documents: &str) -> Vec<&'static str> {
    let mut files = Vec::new();
    if documents.match_indices("ASSETS.md").any(|(i, _)| {
        let before = documents[..i].chars().next_back();
        let after = documents[i + "ASSETS.md".len()..].chars().next();
        !before.is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '/' | '.' | '-'))
            && !after.is_some_and(|c| c.is_alphanumeric() || c == '_')
    }) {
        files.push("ASSETS.md");
    }
    if engine == Engine::PdfCraft && documents.contains(FOXIT) {
        files.push(FOXIT);
    }
    files
}

/// Устанавливает движки в профиль и восстанавливает недостающие файлы.
pub struct EngineInstaller {
    pub locator: EngineLocator,
    pub licenses: PathBuf,
    client: Client,
}

impl EngineInstaller {
    pub fn new(locator: EngineLocator, licenses: PathBuf) -> io::Result<Self> {
        Ok(Self {
            locator,
            licenses,
            client: http_client()?,
        })
    }

    fn restore_license(
        &self,
        dir: &Path,
        engine: Engine,
        version: &str,
        name: &str,
        cancel: &Cancellation,
    ) -> io::Result<String> {
        let target = dir.join(name);
        if has_license(&target) {
            return fs::read_to_string(target);
        }
        cancel.checkpoint()?;
        let reference = self.licenses.join(engine.id()).join(version).join(name);
        let mut bytes = Vec::new();
        if reference.is_file() {
            File::open(reference)?
                .take(LICENSE_LIMIT + 1)
                .read_to_end(&mut bytes)?;
        } else {
            let url = format!(
                "https://raw.githubusercontent.com/storytold/{}/v{version}/{name}",
                engine.id()
            );
            license_response(&self.client, &url, cancel)?
                .take(LICENSE_LIMIT + 1)
                .read_to_end(&mut bytes)?;
        }
        if bytes.len() as u64 > LICENSE_LIMIT || bytes.iter().all(u8::is_ascii_whitespace) {
            return Err(invalid_data(format!(
                "Не удалось получить {name} из v{version}"
            )));
        }
        let text = String::from_utf8(bytes).map_err(io::Error::other)?;
        cancel.checkpoint()?;
        if !has_license(&target) {
            fs::create_dir_all(target.parent().expect("license directory"))?;
            let scratch = ScratchDir::new(target.parent().expect("license directory"))?;
            let staged = scratch.path().join("license");
            let mut file = File::create(&staged)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            drop(file);
            cancel.checkpoint()?;
            if !has_license(&target) {
                fs::rename(&staged, &target)?;
            }
        }
        Ok(text)
    }

    fn complete_licenses(
        &self,
        cli: &Path,
        engine: Engine,
        version: &str,
        repair: bool,
        cancel: &Cancellation,
    ) -> io::Result<()> {
        let dir = cli
            .parent()
            .ok_or_else(|| invalid_data("CLI directory missing"))?;
        for name in CORE_LICENSES {
            if !has_license(&dir.join(name)) {
                if !repair {
                    return Err(invalid_data(format!(
                        "В официальном архиве отсутствует {name}"
                    )));
                }
                self.restore_license(dir, engine, version, name, cancel)?;
            }
        }
        let notice = fs::read_to_string(dir.join("NOTICE"))?;
        let attribution = self.restore_license(dir, engine, version, "ATTRIBUTION.md", cancel)?;
        for name in extra_licenses(engine, &format!("{notice}\n{attribution}")) {
            self.restore_license(dir, engine, version, name, cancel)?;
        }
        Ok(())
    }

    pub fn inspect(
        &self,
        engine: Engine,
        cancel: &Cancellation,
    ) -> io::Result<Option<Installation>> {
        let Some(mut found) = self.locator.installation(engine)? else {
            return Ok(None);
        };
        if found.version.is_none() {
            if let Ok(output) = execute_cli(
                &found.cli,
                &[OsString::from("--version")],
                Duration::from_secs(5),
                cancel,
            ) {
                let prefix = format!("{}-cli", engine.id());
                found.version = format!("{}\n{}", output.stdout, output.stderr)
                    .lines()
                    .find_map(|line| {
                        let mut parts = line.split_whitespace();
                        if parts.next() != Some(prefix.as_str()) {
                            return None;
                        }
                        let version = parts.next()?;
                        version_key(version).map(|_| version.to_owned())
                    });
            }
        }
        cancel.checkpoint()?;
        Ok(Some(found))
    }

    fn repair(
        &self,
        engine: Engine,
        found: &Installation,
        cancel: &Cancellation,
        status: &mut dyn FnMut(String),
    ) -> io::Result<()> {
        if let Some(version) = &found.version {
            if let Err(error) = self.complete_licenses(&found.cli, engine, version, true, cancel) {
                cancel.checkpoint()?;
                status(format!(
                    "Не удалось восстановить лицензионные файлы {}: {error}",
                    engine.id()
                ));
            }
        }
        Ok(())
    }

    pub fn ensure(
        &self,
        engine: Engine,
        cancel: &Cancellation,
        status: &mut dyn FnMut(String),
    ) -> io::Result<PathBuf> {
        if let Some(found) = self.inspect(engine, cancel)? {
            self.repair(engine, &found, cancel, status)?;
            return Ok(found.cli);
        }
        self.install(
            engine,
            self.locator.release(engine),
            &self.locator.cached_directory(engine),
            cancel,
            status,
        )
    }

    pub fn install_release(
        &self,
        engine: Engine,
        release: &EngineRelease,
        cancel: &Cancellation,
        status: &mut dyn FnMut(String),
    ) -> io::Result<PathBuf> {
        let version = validate_release(engine, release)?;
        if let Some(found) = self.inspect(engine, cancel)? {
            if found
                .version
                .as_deref()
                .and_then(version_key)
                .is_some_and(|key| Some(key) >= version_key(version))
            {
                self.repair(engine, &found, cancel, status)?;
                return Ok(found.cli);
            }
        }
        let dest = self
            .locator
            .cache_root
            .join(engine.id())
            .join("releases")
            .join(version);
        self.install(engine, release, &dest, cancel, status)
    }

    fn install(
        &self,
        engine: Engine,
        release: &EngineRelease,
        dest: &Path,
        cancel: &Cancellation,
        status: &mut dyn FnMut(String),
    ) -> io::Result<PathBuf> {
        static LOCKS: OnceLock<HashMap<Engine, Mutex<()>>> = OnceLock::new();
        let locks = LOCKS.get_or_init(|| {
            super::ENGINES
                .into_iter()
                .map(|engine| (engine, Mutex::new(())))
                .collect()
        });
        let _guard = loop {
            cancel.checkpoint()?;
            match locks[&engine].try_lock() {
                Ok(guard) => break guard,
                Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(100)),
                Err(TryLockError::Poisoned(_)) => {
                    return Err(io::Error::other("Engine install lock poisoned"))
                }
            }
        };
        let version = validate_release(engine, release)?;
        if let Some(cli) = find_cli(dest, engine)? {
            self.locator.check_install_record(
                dest,
                &cli,
                engine,
                version,
                Some(&release.sha256),
            )?;
            self.complete_licenses(&cli, engine, version, true, cancel)?;
            return Ok(cli);
        }
        let parent = dest
            .parent()
            .ok_or_else(|| invalid_data("Нет каталога установки"))?;
        fs::create_dir_all(parent)?;
        let scratch = ScratchDir::new(parent)?;
        let archive = scratch.path().join("package.zip");
        let content = scratch.path().join("package");
        let mut file = File::create(&archive)?;
        download_from(
            response(&self.client, &release.url).map_err(io::Error::other)?,
            &mut file,
            release,
            cancel,
            status,
            engine,
        )?;
        file.sync_all()?;
        drop(file);
        fs::create_dir(&content)?;
        status(format!("Распаковка {}", engine.id()));
        extract_archive(File::open(&archive)?, &content, engine, cancel)?;
        let cli =
            find_cli(&content, engine)?.ok_or_else(|| invalid_data("В пакете отсутствует CLI"))?;
        self.complete_licenses(&cli, engine, version, false, cancel)?;
        write_install_record(&content, &cli, engine, release)?;
        let canonical_content = fs::canonicalize(&content)?;
        let relative = cli
            .strip_prefix(canonical_content)
            .map_err(io::Error::other)?;
        cancel.checkpoint()?;
        if let Err(error) = move_without_overwriting(&content, dest) {
            if let Some(cli) = find_cli(dest, engine)? {
                self.locator.check_install_record(
                    dest,
                    &cli,
                    engine,
                    version,
                    Some(&release.sha256),
                )?;
                self.complete_licenses(&cli, engine, version, true, cancel)?;
                return Ok(cli);
            }
            return Err(error);
        }
        fs::canonicalize(dest.join(relative))
    }
}

/// Кеширует результат подготовки движка на время пакета, включая ошибки установки.
/// Это позволяет не загружать один архив повторно для каждого файла.
pub struct InstallingRunner {
    pub installer: EngineInstaller,
    prepared: HashMap<Engine, Result<PathBuf, (io::ErrorKind, String)>>,
    status: Box<dyn FnMut(String) + Send>,
}
impl InstallingRunner {
    pub fn new(installer: EngineInstaller, status: impl FnMut(String) + Send + 'static) -> Self {
        Self {
            installer,
            prepared: HashMap::new(),
            status: Box::new(status),
        }
    }
}
impl CraftRunner for InstallingRunner {
    fn run(
        &mut self,
        engine: Engine,
        args: &[OsString],
        timeout: Duration,
        cancel: &Cancellation,
    ) -> io::Result<CliOutput> {
        cancel.checkpoint()?;
        let path = self.prepared.entry(engine).or_insert_with(|| {
            (self.status)(format!("Подготовка движка {}", engine.id()));
            self.installer
                .ensure(engine, cancel, &mut self.status)
                .map_err(|e| (e.kind(), e.to_string()))
        });
        let path = path
            .as_ref()
            .map_err(|(kind, message)| io::Error::new(*kind, message.clone()))?;
        execute_cli(path, args, timeout, cancel)
    }
}

#[cfg(test)]
mod tests;

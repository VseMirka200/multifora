//! Установка закреплённых версий ArtCraft из проверенных архивов по требованию.
use super::{
    execute_cli, find_cli, locator::write_install_record, CliOutput, CraftRunner, EngineLocator,
    EngineRelease, Installation,
};
use crate::version::version_key;
use crate::{
    filesystem::{move_without_overwriting, ScratchDir},
    worker::Cancellation,
};
use multifora_core::{formats::Engine, unicode::casefold};
use reqwest::blocking::{Client, Response};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock, TryLockError},
    thread,
    time::Duration,
};
use zip::ZipArchive;

const CORE_LICENSES: [&str; 3] = ["LICENSE-MIT", "LICENSE-APACHE", "NOTICE"];
const FOXIT: &str = "licenses/pdf-backend/hayro-interpret/assets/LICENSE_FOXIT";
const LICENSE_LIMIT: u64 = 1024 * 1024;
const EXPANDED_LIMIT: u64 = 16 * 1024 * 1024 * 1024;
const ENTRY_LIMIT: usize = 100_000;

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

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

fn response(client: &Client, url: &str) -> io::Result<Response> {
    client
        .get(url)
        .send()
        .and_then(Response::error_for_status)
        .map_err(io::Error::other)
}

fn validate_release(engine: Engine, release: &EngineRelease) -> io::Result<&str> {
    if release.size == 0
        || release.sha256.len() != 64
        || !release
            .sha256
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(invalid("Некорректный размер или SHA-256 архива"));
    }
    release
        .version(engine)
        .ok_or_else(|| invalid("Неверный адрес официального выпуска"))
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
            .ok_or_else(|| invalid("Размер архива превышен"))?;
        if received > release.size {
            return Err(invalid("Размер архива превышает манифест"));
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
    if received != release.size || format!("{:x}", hash.finalize()) != release.sha256 {
        return Err(invalid(
            "Размер или контрольная сумма архива не совпали с манифестом",
        ));
    }
    output.flush()
}

// На всех ОС действуют правила имён Windows. Запрещены имена устройств, потоки,
// лишние разделители, компоненты с точкой и коллизии после свёртки регистра.
fn archive_path(name: &str) -> io::Result<PathBuf> {
    let name = name.strip_suffix('/').unwrap_or(name);
    let mut path = PathBuf::new();
    if name.is_empty() || name.contains('\\') {
        return Err(invalid("Недопустимый путь ZIP"));
    }
    for part in name.split('/') {
        let device = part
            .split('.')
            .next()
            .unwrap_or("")
            .trim_end_matches(' ')
            .to_ascii_uppercase();
        let reserved = matches!(
            device.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) || device
            .strip_prefix("COM")
            .or_else(|| device.strip_prefix("LPT"))
            .is_some_and(|s| {
                matches!(
                    s,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            });
        if part.is_empty()
            || part == "."
            || part == ".."
            || part.ends_with(['.', ' '])
            || reserved
            || part
                .chars()
                .any(|c| c.is_control() || matches!(c, ':' | '<' | '>' | '"' | '|' | '?' | '*'))
        {
            return Err(invalid(format!("Небезопасный путь ZIP: {name}")));
        }
        path.push(part);
    }
    Ok(path)
}

fn extract_archive(
    input: File,
    root: &Path,
    engine: Engine,
    cancel: &Cancellation,
) -> io::Result<()> {
    let mut archive = ZipArchive::new(input).map_err(io::Error::other)?;
    if archive.len() > ENTRY_LIMIT {
        return Err(invalid("Слишком много записей ZIP"));
    }
    let mut names = HashSet::new();
    let mut expanded = 0u64;
    let skip = format!("{}.exe", engine.id());
    let mut buffer = vec![0; 64 * 1024];
    for index in 0..archive.len() {
        cancel.checkpoint()?;
        let mut member = archive.by_index(index).map_err(io::Error::other)?;
        // Перед проверкой пути отклоняем имена с некорректным UTF-8.
        let member_name = member.name().map_err(io::Error::other)?;
        let relative = archive_path(member_name.as_ref())?;
        if member
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err(invalid("Символическая ссылка в ZIP запрещена"));
        }
        if relative
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case(&skip))
        {
            continue;
        }
        let key = casefold(&relative.to_string_lossy().replace('\\', "/"));
        if !names.insert(key) {
            return Err(invalid("Повторяющийся путь в ZIP"));
        }
        let target = root.join(relative);
        if member.is_dir() {
            fs::create_dir_all(&target)?;
            continue;
        }
        expanded = expanded
            .checked_add(member.size())
            .ok_or_else(|| invalid("Размер ZIP превышен"))?;
        if expanded > EXPANDED_LIMIT {
            return Err(invalid("Распакованный архив слишком велик"));
        }
        fs::create_dir_all(target.parent().expect("archive root"))?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(target)?;
        let mut written = 0u64;
        loop {
            cancel.checkpoint()?;
            let n = member.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            written += n as u64;
            if written > member.size() {
                return Err(invalid("Неверный размер записи ZIP"));
            }
            file.write_all(&buffer[..n])?;
        }
        if written != member.size() {
            return Err(invalid("Неверный размер записи ZIP"));
        }
    }
    Ok(())
}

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
            response(&self.client, &url)?
                .take(LICENSE_LIMIT + 1)
                .read_to_end(&mut bytes)?;
        }
        if bytes.len() as u64 > LICENSE_LIMIT || bytes.iter().all(u8::is_ascii_whitespace) {
            return Err(invalid(format!("Не удалось получить {name} из v{version}")));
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
            .ok_or_else(|| invalid("CLI directory missing"))?;
        for name in CORE_LICENSES {
            if !has_license(&dir.join(name)) {
                if !repair {
                    return Err(invalid(format!("В официальном архиве отсутствует {name}")));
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
            .ok_or_else(|| invalid("Нет каталога установки"))?;
        fs::create_dir_all(parent)?;
        let scratch = ScratchDir::new(parent)?;
        let archive = scratch.path().join("package.zip");
        let content = scratch.path().join("package");
        let mut file = File::create(&archive)?;
        download_from(
            response(&self.client, &release.url)?,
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
        let cli = find_cli(&content, engine)?.ok_or_else(|| invalid("В пакете отсутствует CLI"))?;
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
mod tests {
    use super::*;
    use std::io::Cursor;
    use zip::{write::SimpleFileOptions, ZipWriter};

    fn test_release(bytes: &[u8]) -> EngineRelease {
        EngineRelease {
            url: "https://github.com/storytold/pdfcraft/releases/download/v1.2.3/pdfcraft-1.2.3-windows-x64-portable.zip".into(),
            size: bytes.len() as u64,
            sha256: format!("{:x}", Sha256::digest(bytes)),
        }
    }

    // Проверяет точный размер и контрольную сумму загрузки, а также обработку отмены.
    #[test]
    fn download_checks_exact_size_digest_and_cancellation() {
        let bytes = b"official bytes";
        let mut release = test_release(bytes);
        let mut out = Vec::new();
        let cancel = Cancellation::default();
        download_from(
            Cursor::new(bytes),
            &mut out,
            &release,
            &cancel,
            &mut |_| {},
            Engine::PdfCraft,
        )
        .unwrap();
        assert_eq!(out, bytes);
        release.sha256 = "0".repeat(64);
        assert!(download_from(
            Cursor::new(bytes),
            Vec::new(),
            &release,
            &cancel,
            &mut |_| {},
            Engine::PdfCraft
        )
        .is_err());
        let release = test_release(bytes);
        assert!(download_from(
            Cursor::new(b"too short"),
            Vec::new(),
            &release,
            &cancel,
            &mut |_| {},
            Engine::PdfCraft
        )
        .is_err());
        cancel.cancel();
        assert_eq!(
            download_from(
                Cursor::new(bytes),
                Vec::new(),
                &release,
                &cancel,
                &mut |_| {},
                Engine::PdfCraft
            )
            .unwrap_err()
            .kind(),
            io::ErrorKind::Interrupted
        );
    }

    fn zip(dir: &Path, entries: &[(&str, &[u8])]) -> File {
        let path = dir.join("package.zip");
        let mut zip = ZipWriter::new(File::create(&path).unwrap());
        for (name, bytes) in entries {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
        File::open(path).unwrap()
    }

    // Проверяет исключение GUI из архива и отклонение недопустимых путей и псевдонимов.
    #[test]
    fn archive_filters_gui_and_rejects_traversal_and_aliases() {
        let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let root = dir.path().join("package");
        fs::create_dir(&root).unwrap();
        let cancel = Cancellation::default();
        let archive = zip(
            dir.path(),
            &[
                ("nested/pdfcraft-cli.exe", b"cli"),
                ("nested/PdfCraft.exe", b"gui"),
                ("nested/NOTICE", b"notice"),
            ],
        );
        extract_archive(archive, &root, Engine::PdfCraft, &cancel).unwrap();
        assert_eq!(
            fs::read(root.join("nested/pdfcraft-cli.exe")).unwrap(),
            b"cli"
        );
        assert!(!root.join("nested/PdfCraft.exe").exists());
        for unsafe_path in [
            "../escape",
            "/absolute",
            "C:/file",
            "folder/../escape",
            "folder/CON.txt",
            "foo:stream",
            "foo\\bar",
            "a./b",
            "folder/LPT1",
        ] {
            assert!(archive_path(unsafe_path).is_err(), "{unsafe_path}");
        }
        let archive = zip(dir.path(), &[("case.txt", b"a"), ("CASE.txt", b"b")]);
        assert!(extract_archive(archive, &root, Engine::PdfCraft, &cancel).is_err());
        let archive = zip(dir.path(), &[("../escape", b"bad")]);
        assert!(extract_archive(archive, &root, Engine::PdfCraft, &cancel).is_err());
        assert!(!dir.path().join("escape").exists());
    }

    // Проверяет включение лицензий, на которые ссылаются материалы пакета.
    #[test]
    fn licenses_follow_references() {
        assert_eq!(
            extra_licenses(Engine::PdfCraft, &format!("See ASSETS.md and {FOXIT}")),
            vec!["ASSETS.md", FOXIT]
        );
        assert!(
            extra_licenses(Engine::PhotoCraft, "directory/ASSETS.md and x-ASSETS.md").is_empty()
        );
    }
}

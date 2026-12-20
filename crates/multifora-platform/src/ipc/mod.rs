//! Протокол одного экземпляра с поддержкой клиентов, завершающих сообщение отключением.
use crate::{
    filesystem::{move_without_overwriting, ScratchDir},
    paths::absolute_path,
    profile::Profile,
};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    ffi::{OsStr, OsString},
    fs::{self, File},
    io::{self, Read, Write},
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{ensure_token, send_files_to_running_instance, Instance, LocalFileServer};

const MAX_PAYLOAD: usize = 1024 * 1024;

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}
fn valid_token(token: &str) -> bool {
    token.len() == 32 && token.bytes().all(|b| b.is_ascii_hexdigit())
}
fn token_path(profile: &Profile) -> PathBuf {
    profile.directory().join("ipc_token.txt")
}
pub fn load_token(profile: &Profile) -> io::Result<Option<String>> {
    let file = match File::open(token_path(profile)) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut token = String::new();
    file.take(256).read_to_string(&mut token)?;
    let token = token.trim();
    Ok(valid_token(token).then(|| token.to_owned()))
}
pub fn delete_token(profile: &Profile) -> io::Result<()> {
    match fs::remove_file(token_path(profile)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}
pub fn server_name(profile: &Profile, token: Option<&str>) -> String {
    let home = format!(
        "{:x}",
        Sha256::digest(profile.home().to_string_lossy().as_bytes())
    );
    match token {
        Some(token) => {
            let suffix = format!("{:x}", Sha256::digest(token.as_bytes()));
            format!("Multifora_IPC_{}_{}", &home[..12], &suffix[..24])
        }
        None => format!("Multifora_IPC_{}", &home[..12]),
    }
}

fn normalize_candidate(candidate: &OsStr) -> PathBuf {
    if let Some(text) = candidate.to_str() {
        let text = text.trim_matches(['"', '\'']);
        if text.starts_with("file://") {
            if let Ok(url) = reqwest::Url::parse(text) {
                if let Ok(path) = url.to_file_path() {
                    return path;
                }
            }
        }
        return PathBuf::from(text);
    }
    PathBuf::from(candidate)
}

fn split_quoted(argument: &str) -> Option<Vec<OsString>> {
    // В строке запуска могут быть несколько путей в кавычках.
    // Обратные косые черты сохраняются, как в прежнем разборе Windows.
    let mut result = Vec::new();
    let mut part = String::new();
    let mut quote = None;
    for ch in argument.chars() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => part.push(ch),
            None if matches!(ch, '\'' | '"') => quote = Some(ch),
            None if ch.is_whitespace() => {
                if !part.is_empty() {
                    result.push(OsString::from(std::mem::take(&mut part)));
                }
            }
            None => part.push(ch),
        }
    }
    if quote.is_some() {
        return None;
    }
    if !part.is_empty() {
        result.push(part.into());
    }
    Some(result)
}

pub fn collect_startup_files(args: &[OsString], excluded: &[PathBuf]) -> Vec<PathBuf> {
    let args = args
        .iter()
        .filter(|arg| {
            let text = arg.to_string_lossy();
            !text.is_empty() && !text.starts_with('-') && !(cfg!(windows) && text.starts_with('/'))
        })
        .collect::<Vec<_>>();
    let excluded = excluded
        .iter()
        .filter_map(|p| absolute_path(p).ok())
        .collect::<HashSet<_>>();
    let collect = |args: Vec<&OsStr>| {
        let mut seen = HashSet::new();
        args.into_iter()
            .filter_map(|arg| {
                let path = normalize_candidate(arg);
                if path.as_os_str().is_empty() || !path.exists() {
                    return None;
                }
                let key = absolute_path(&path).ok()?;
                if excluded.contains(&key) || !seen.insert(key) {
                    return None;
                }
                Some(path)
            })
            .collect::<Vec<_>>()
    };
    let paths = collect(args.iter().map(|arg| arg.as_os_str()).collect());
    if !paths.is_empty() {
        return paths;
    }
    let mut split = Vec::new();
    for arg in args {
        let Some(parts) = arg.to_str().and_then(split_quoted) else {
            return paths;
        };
        split.extend(parts);
    }
    collect(split.iter().map(|arg| arg.as_os_str()).collect())
}

/// Кодирует токен и пути в формате межпроцессного обмена.
pub fn encode_payload(token: &str, paths: &[PathBuf]) -> io::Result<Vec<u8>> {
    if !valid_token(token) {
        return Err(invalid("Неверный IPC-токен"));
    }
    let mut payload = format!("TOKEN:{token}\n");
    for path in paths {
        let text = path
            .to_str()
            .ok_or_else(|| invalid("IPC требует путь Unicode"))?;
        if text.is_empty() {
            continue;
        }
        if text.contains(['\n', '\r', '\0']) {
            return Err(invalid("Недопустимый путь IPC"));
        }
        payload.push_str("ADD_FILE:");
        payload.push_str(text);
        payload.push('\n');
        if payload.len() > MAX_PAYLOAD {
            return Err(invalid("IPC: превышен лимит данных"));
        }
    }
    Ok(payload.into_bytes())
}

pub fn decode_payload(token: &str, payload: &[u8]) -> io::Result<Vec<PathBuf>> {
    decode_paths(token, payload, true)
}

fn decode_paths(token: &str, payload: &[u8], check_exists: bool) -> io::Result<Vec<PathBuf>> {
    if payload.len() > MAX_PAYLOAD {
        return Err(invalid("IPC: превышен лимит данных"));
    }
    let text = String::from_utf8_lossy(payload);
    let mut lines = text.lines();
    let supplied = lines
        .next()
        .and_then(|line| line.strip_prefix("TOKEN:"))
        .unwrap_or("");
    // Сравниваем все байты токена.
    let diff = token
        .as_bytes()
        .iter()
        .zip(supplied.as_bytes())
        .fold(0u8, |diff, (a, b)| diff | (a ^ b));
    if !valid_token(token) || supplied.len() != token.len() || diff != 0 {
        return Err(invalid("IPC: неверный токен"));
    }
    Ok(lines
        .filter_map(|line| line.strip_prefix("ADD_FILE:"))
        .filter_map(|line| {
            let path = normalize_candidate(OsStr::new(line.trim()));
            (!path.as_os_str().is_empty() && (!check_exists || path.exists())).then_some(path)
        })
        .collect())
}

fn queue_dir(profile: &Profile) -> io::Result<PathBuf> {
    let path = profile.directory().join("queue");
    fs::create_dir_all(&path)?;
    Ok(path)
}

/// Публикует файл очереди, если передача путей по каналу недоступна.
pub fn enqueue_files(profile: &Profile, paths: &[PathBuf]) -> io::Result<()> {
    if paths.is_empty() {
        return Ok(());
    }
    let folder = queue_dir(profile)?;
    let scratch = ScratchDir::new(&folder)?;
    let temp = scratch.path().join("queue.txt");
    let mut file = File::create(&temp)?;
    let mut length = 0_usize;
    for path in paths {
        let text = path
            .to_str()
            .ok_or_else(|| invalid("Очередь требует путь Unicode"))?;
        if text.contains(['\n', '\r', '\0']) {
            return Err(invalid("Недопустимый путь очереди"));
        }
        if !text.is_empty() {
            length = length.saturating_add(text.len() + 1);
            if length > MAX_PAYLOAD {
                return Err(invalid("Превышен размер файла очереди"));
            }
            writeln!(file, "{text}")?;
        }
    }
    file.sync_all()?;
    drop(file);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dest = folder.join(format!("queue_{}_{stamp}.txt", std::process::id()));
    move_without_overwriting(&temp, &dest)
}

/// Результат чтения очереди: успешные пути и ошибки отдельных записей.
#[derive(Debug, Default)]
pub struct QueueDrainResult {
    pub paths: Vec<PathBuf>,
    pub errors: Vec<io::Error>,
}

/// Прочитанные записи остаются на диске до подтверждения импорта.
#[derive(Debug, Default)]
pub struct QueuedImport {
    pub paths: Vec<PathBuf>,
    pub errors: Vec<io::Error>,
    records: Vec<PathBuf>,
}

impl QueuedImport {
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    pub fn records(&self) -> &[PathBuf] {
        &self.records
    }

    pub fn acknowledge(self) -> Vec<io::Error> {
        self.records
            .into_iter()
            .filter_map(|path| {
                fs::remove_file(&path)
                    .err()
                    .filter(|error| error.kind() != io::ErrorKind::NotFound)
                    .map(|error| {
                        io::Error::new(error.kind(), format!("{}: {error}", path.display()))
                    })
            })
            .collect()
    }
}

/// Возвращает пути из прочитанных записей очереди на диске.
///
/// Ошибочные записи остаются на диске; остальные записи обрабатываются независимо.
pub fn drain_queued_files(profile: &Profile) -> io::Result<QueueDrainResult> {
    let mut batch = read_queued_files(profile, usize::MAX)?;
    let mut errors = std::mem::take(&mut batch.errors);
    let mut paths = std::mem::take(&mut batch.paths);
    paths.retain(|path| path.exists());
    errors.extend(batch.acknowledge());
    Ok(QueueDrainResult { paths, errors })
}

pub fn read_queued_files(profile: &Profile, max_records: usize) -> io::Result<QueuedImport> {
    read_queued_files_excluding(profile, max_records, &HashSet::new())
}

/// Пропускает отложенные записи до следующего запуска приложения.
pub fn read_queued_files_excluding(
    profile: &Profile,
    max_records: usize,
    deferred: &HashSet<PathBuf>,
) -> io::Result<QueuedImport> {
    let folder = queue_dir(profile)?;
    // Сначала полностью читаем каталог: ошибка перечисления не должна возникнуть
    // после удаления уже обработанных записей.
    let entries = fs::read_dir(folder)?.collect::<io::Result<Vec<_>>>()?;
    let mut queue_files = Vec::new();
    let mut errors = Vec::new();

    for entry in entries {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("queue_") || !name.ends_with(".txt") || deferred.contains(&path) {
            continue;
        }
        match entry.file_type() {
            Ok(file_type) if file_type.is_file() => queue_files.push(path),
            Ok(_) => {}
            Err(error) => errors.push(io::Error::new(
                error.kind(),
                format!("{}: {error}", path.display()),
            )),
        }
    }

    queue_files.sort();
    let mut paths = Vec::new();
    let mut records = Vec::new();
    let mut seen = HashSet::new();

    for path in queue_files {
        if records.len() == max_records {
            break;
        }
        let mut text = String::new();
        let read_result = File::open(&path).and_then(|file| {
            file.take(MAX_PAYLOAD as u64 + 1)
                .read_to_string(&mut text)
                .map(|_| ())
        });
        if let Err(error) = read_result {
            errors.push(io::Error::new(
                error.kind(),
                format!("{}: {error}", path.display()),
            ));
            continue;
        }
        if text.len() > MAX_PAYLOAD {
            errors.push(invalid(format!(
                "{}: Превышен размер файла очереди",
                path.display()
            )));
            continue;
        }
        records.push(path);
        for line in text.lines() {
            let path = normalize_candidate(OsStr::new(line.trim()));
            if !path.as_os_str().is_empty() && seen.insert(path.clone()) {
                paths.push(path);
            }
        }
    }

    Ok(QueuedImport {
        paths,
        errors,
        records,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const TOKEN: &str = "0123456789abcdef0123456789abcdef";

    // Проверяет Unicode, порядок путей и отклонение неверного токена в исходном протоколе IPC.
    #[test]
    fn original_protocol_preserves_unicode_order_and_rejects_bad_token() {
        let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let a = dir.path().join("Документ 1.txt");
        let b = dir.path().join("second.txt");
        fs::write(&a, b"1").unwrap();
        fs::write(&b, b"2").unwrap();
        let payload = encode_payload(TOKEN, &[a.clone(), b.clone()]).unwrap();
        assert_eq!(decode_payload(TOKEN, &payload).unwrap(), vec![a, b]);
        assert!(decode_payload("ffffffffffffffffffffffffffffffff", &payload).is_err());
        assert!(decode_payload(TOKEN, &vec![0; MAX_PAYLOAD + 1]).is_err());
    }
    // Проверяет обработку аргументов запуска и сохранение очереди между запусками.
    #[test]
    fn startup_args_and_persistent_queue() {
        let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let profile = Profile::from_home(dir.path().to_owned());
        let a = dir.path().join("hello world.txt");
        let b = dir.path().join("another.txt");
        fs::write(&a, b"a").unwrap();
        fs::write(&b, b"b").unwrap();
        let args = vec![
            OsString::from("--flag"),
            a.as_os_str().to_owned(),
            a.as_os_str().to_owned(),
        ];
        assert_eq!(collect_startup_files(&args, &[]), vec![a.clone()]);
        let joined = format!("\"{}\" \"{}\"", a.display(), b.display());
        assert_eq!(
            collect_startup_files(&[joined.into()], &[]),
            vec![a.clone(), b.clone()]
        );
        enqueue_files(&profile, &[a.clone(), a.clone(), b.clone()]).unwrap();
        assert_eq!(drain_queued_files(&profile).unwrap().paths, vec![a, b]);
        assert!(drain_queued_files(&profile).unwrap().paths.is_empty());
    }

    // Проверяет сохранение заявки импорта после чтения до подтверждения.
    #[test]
    fn queued_import_survives_read_until_acknowledged() {
        let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let profile = Profile::from_home(dir.path());
        let file = dir.path().join("document.txt");
        fs::write(&file, b"document").unwrap();
        enqueue_files(&profile, std::slice::from_ref(&file)).unwrap();
        let first = read_queued_files(&profile, 1).unwrap();
        assert_eq!(first.paths.as_slice(), std::slice::from_ref(&file));
        drop(first);
        let second = read_queued_files(&profile, 1).unwrap();
        assert_eq!(second.paths, [file]);
        assert!(second.acknowledge().is_empty());
        assert!(read_queued_files(&profile, 1).unwrap().is_empty());
    }

    // Проверяет выдачу корректных путей и сохранение необработанных записей в очереди.
    #[test]
    fn queue_drain_returns_valid_paths_and_keeps_failed_entries() {
        let dir = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let profile = Profile::from_home(dir.path().to_owned());
        let first = dir.path().join("first.txt");
        let last = dir.path().join("last.txt");
        fs::write(&first, b"first").unwrap();
        fs::write(&last, b"last").unwrap();

        let folder = queue_dir(&profile).unwrap();
        let first_queue = folder.join("queue_001.txt");
        let invalid_queue = folder.join("queue_002.txt");
        let oversized_queue = folder.join("queue_003.txt");
        let last_queue = folder.join("queue_004.txt");
        fs::write(&first_queue, format!("{}\n", first.display())).unwrap();
        fs::write(&invalid_queue, [0xff]).unwrap();
        fs::write(&oversized_queue, vec![b'x'; MAX_PAYLOAD + 1]).unwrap();
        fs::write(&last_queue, format!("{}\n", last.display())).unwrap();

        let drained = drain_queued_files(&profile).unwrap();

        assert_eq!(drained.paths, vec![first, last]);
        assert_eq!(drained.errors.len(), 2);
        assert!(drained.errors[0].to_string().contains("queue_002.txt"));
        assert!(drained.errors[1].to_string().contains("queue_003.txt"));
        assert!(!first_queue.exists());
        assert!(invalid_queue.exists());
        assert!(oversized_queue.exists());
        assert!(!last_queue.exists());
    }
}

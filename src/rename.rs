use crate::storage::{checkpoint, move_new, numbered, occupied, path_key};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub mod metadata;
mod template;
pub use template::{Case, Rule, Template};

#[derive(Debug)]
pub struct Entry {
    source: PathBuf,
    destination: PathBuf,
}

impl Entry {
    pub fn source(&self) -> &Path {
        &self.source
    }

    pub fn destination(&self) -> &Path {
        &self.destination
    }

    fn unchanged(&self) -> bool {
        self.source.as_os_str() == self.destination.as_os_str()
    }
}

#[derive(Debug)]
pub struct Outcome {
    pub actual_paths: Vec<PathBuf>,
    pub completed: Vec<bool>,
    pub errors: Vec<(usize, io::Error)>,
    pub cancelled: bool,
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}

pub fn validate_name(name: &str) -> io::Result<()> {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches([' ', '.'])
        .to_uppercase();
    let port = stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"));
    let reason = if name.is_empty() || matches!(name, "." | "..") {
        "пустое или служебное имя"
    } else if name.chars().any(|c| c < ' ' || "<>:\"/\\|?*".contains(c)) {
        "запрещённые символы"
    } else if name.ends_with([' ', '.']) {
        "имя оканчивается пробелом или точкой"
    } else if name.encode_utf16().count() > 255 {
        "имя длиннее 255 единиц UTF-16"
    } else if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || matches!(
        port,
        Some("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")
    ) {
        "имя зарезервировано Windows"
    } else {
        return Ok(());
    };
    Err(invalid(format!("«{name}»: {reason}")))
}

pub fn plan(sources: &[PathBuf], names: &[String]) -> io::Result<Vec<Entry>> {
    if sources.len() != names.len() {
        return Err(invalid("Число файлов и новых имён различается"));
    }
    let sources = sources
        .iter()
        .map(std::path::absolute)
        .collect::<io::Result<Vec<_>>>()?;
    let source_keys = sources
        .iter()
        .map(|p| path_key(p))
        .collect::<io::Result<Vec<_>>>()?;
    if source_keys.iter().collect::<HashSet<_>>().len() != sources.len() {
        return Err(invalid("Один файл добавлен несколько раз"));
    }
    let requested = sources
        .iter()
        .zip(names)
        .map(|(source, name)| {
            validate_name(name)?;
            if source.file_name().is_none() {
                return Err(invalid("Исходный путь не указывает на файл"));
            }
            Ok(source.with_file_name(name))
        })
        .collect::<io::Result<Vec<_>>>()?;
    let target_keys = requested
        .iter()
        .map(|p| path_key(p))
        .collect::<io::Result<Vec<_>>>()?;
    let vacated: HashSet<_> = source_keys
        .iter()
        .zip(&target_keys)
        .filter_map(|(source, target)| (source != target).then_some(source))
        .collect();
    let mut reserved = HashSet::new();
    let mut entries = Vec::with_capacity(sources.len());
    for ((source, source_key), target) in sources.into_iter().zip(&source_keys).zip(requested) {
        let mut candidate = target.clone();
        let mut number = 0;
        loop {
            let key = path_key(&candidate)?;
            if !reserved.contains(&key)
                && (&key == source_key || vacated.contains(&key) || !occupied(&candidate)?)
            {
                reserved.insert(key);
                entries.push(Entry {
                    source,
                    destination: candidate,
                });
                break;
            }
            number += 1;
            if number > 10_000 {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    target.display().to_string(),
                ));
            }
            candidate = numbered(&target, number);
            validate_name(&candidate.file_name().unwrap_or_default().to_string_lossy())?;
        }
    }
    Ok(entries)
}

pub fn execute(
    entries: &[Entry],
    cancelled: impl Fn() -> bool,
    mut progress: impl FnMut(usize),
) -> io::Result<Outcome> {
    let mut result = Outcome {
        actual_paths: entries.iter().map(|entry| entry.source.clone()).collect(),
        completed: vec![false; entries.len()],
        errors: Vec::new(),
        cancelled: false,
    };
    let sources = entries
        .iter()
        .map(|entry| path_key(&entry.source))
        .collect::<io::Result<HashSet<_>>>()?;
    for entry in entries {
        if !entry.unchanged() && sources.contains(&path_key(&entry.destination)?) {
            execute_staged(entries, &cancelled, &mut progress, &mut result);
            return Ok(result);
        }
    }
    for (index, entry) in entries.iter().enumerate() {
        if cancelled() {
            result.cancelled = true;
            break;
        }
        let moved = check_file(&entry.source).and_then(|()| {
            if entry.unchanged() {
                Ok(())
            } else {
                move_new(&entry.source, &entry.destination)
            }
        });
        match moved {
            Ok(()) => {
                result.actual_paths[index] = entry.destination.clone();
                result.completed[index] = true;
            }
            Err(error) => result.errors.push((index, error)),
        }
        progress(index);
    }
    Ok(result)
}

fn check_file(path: &Path) -> io::Result<()> {
    if !fs::metadata(path)?.is_file() {
        return Err(invalid(format!("«{}» не является файлом", path.display())));
    }
    Ok(())
}

fn execute_staged(
    entries: &[Entry],
    cancelled: &impl Fn() -> bool,
    progress: &mut impl FnMut(usize),
    result: &mut Outcome,
) {
    let mut temporary = vec![None; entries.len()];
    let mut placed = Vec::new();
    let mut active = 0;
    let operation = (|| {
        for (index, entry) in entries.iter().enumerate() {
            active = index;
            checkpoint(cancelled)?;
            check_file(&entry.source)?;
            if entry.unchanged() {
                continue;
            }
            let name = format!(".__multifora_{}.tmp", uuid::Uuid::new_v4().simple());
            let path = entry.source.with_file_name(name);
            move_new(&entry.source, &path)?;
            result.actual_paths[index] = path.clone();
            temporary[index] = Some(path);
        }
        for (index, entry) in entries.iter().enumerate() {
            active = index;
            checkpoint(cancelled)?;
            if let Some(path) = &temporary[index] {
                move_new(path, &entry.destination)?;
                result.actual_paths[index] = entry.destination.clone();
                placed.push(index);
            }
            progress(index);
        }
        Ok::<(), io::Error>(())
    })();
    let Err(error) = operation else {
        result.completed.fill(true);
        return;
    };
    if error.kind() == io::ErrorKind::Interrupted && cancelled() {
        result.cancelled = true;
    } else {
        result.errors.push((active, error));
    }
    // Сначала освобождаем конечные имена, которые нужны соседним файлам при откате.
    for index in placed.into_iter().rev() {
        if let Some(path) = &temporary[index] {
            match move_new(&entries[index].destination, path) {
                Ok(()) => result.actual_paths[index] = path.clone(),
                Err(error) => {
                    temporary[index] = None;
                    result.errors.push((index, error));
                }
            }
        }
    }
    for (index, path) in temporary.into_iter().enumerate().rev() {
        if let Some(path) = path {
            match move_new(&path, &entries[index].source) {
                Ok(()) => result.actual_paths[index] = entries[index].source.clone(),
                Err(error) => result.errors.push((index, error)),
            }
        }
    }
}

//! Пакетное переименование с поддержкой отмены и отката.

use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    hash::Hash,
    io::{self, Write},
    path::{Path, PathBuf},
};

use multifora_core::{files::OperationFile, operations::OperationResult};

use crate::{
    filesystem::{lexists, move_checked, temporary_sibling, AtomicOutput, MAX_TEMP_ATTEMPTS},
    metadata::{path_identity, PathIdentity},
    paths::{absolute_path, normalized_path_key},
};

#[derive(Debug, Clone, Default)]
pub struct RenameUndo {
    pub(crate) entries: Vec<RenameChange>,
}

#[derive(Debug, Clone)]
pub(crate) struct RenameChange {
    pub current: OperationFile,
    pub original: PathBuf,
    pub(crate) identity: Option<PathIdentity>,
}

impl RenameUndo {
    pub fn record(
        &mut self,
        source: &OperationFile,
        target: &Path,
        identity: Option<PathIdentity>,
    ) {
        let original = absolute_path(&source.path).unwrap_or_else(|_| source.path.clone());
        if original != target {
            let mut change = RenameChange {
                current: source.clone(),
                original,
                identity,
            };
            change.set_current(target);
            self.entries.push(change);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn apply_result(&mut self, result: &OperationResult) {
        let moved: HashMap<_, _> = result
            .updated_files
            .iter()
            .map(|(source, target)| (source.path.as_path(), target.as_path()))
            .collect();
        self.entries.retain_mut(|entry| {
            if let Some(target) = moved.get(entry.current.path.as_path()) {
                entry.set_current(target);
            }
            entry.current.path != entry.original
        });
    }

    pub(crate) fn check(&self) -> io::Result<()> {
        let folders: HashMap<_, _> = self
            .entries
            .iter()
            .filter(|entry| !entry.current.is_file)
            .map(|entry| Ok((normalized_path_key(&entry.original)?, &entry.current.path)))
            .collect::<io::Result<_>>()?;
        // Если пакет переименовал и файл, и его папку, путь к файлу
        // из результата снова станет доступен после восстановления имени папки.
        let relocate = |path: &Path| -> io::Result<PathBuf> {
            let mut relocated = path.to_owned();
            if !folders.is_empty() {
                for ancestor in path.ancestors().skip(1) {
                    if let Some(folder) = folders.get(&normalized_path_key(ancestor)?) {
                        let suffix: PathBuf = relocated
                            .components()
                            .skip(ancestor.components().count())
                            .collect();
                        relocated = folder.join(suffix);
                    }
                }
            }
            Ok(relocated)
        };
        let sources = self
            .entries
            .iter()
            .map(|entry| relocate(&entry.current.path))
            .collect::<io::Result<Vec<_>>>()?;
        let vacated = sources
            .iter()
            .map(|path| normalized_path_key(path))
            .collect::<io::Result<HashSet<_>>>()?;
        for (entry, path) in self.entries.iter().zip(sources) {
            let current = path_identity(&path).map_err(|error| {
                io::Error::new(error.kind(), format!("{}: {error}", path.display()))
            })?;
            if entry.identity != Some(current) {
                return Err(io::Error::other(format!(
                    "Не удалось подтвердить, что «{}» — исходный файл или папка",
                    path.display()
                )));
            }
            let target = relocate(&entry.original)?;
            if !vacated.contains(&normalized_path_key(&target)?) && lexists(&target)? {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!("Исходное имя уже занято: {}", entry.original.display()),
                ));
            }
        }
        Ok(())
    }
}

impl RenameChange {
    fn set_current(&mut self, target: &Path) {
        self.current.path = target.to_owned();
        if let Some(name) = target.file_name() {
            self.current.name = name.to_owned();
        }
        if let Some(folder) = target.parent() {
            self.current.folder = folder.to_owned();
        }
    }
}

#[derive(Debug, Default)]
pub struct RenameOutcome {
    /// Индекс и фактический путь каждого завершённого или восстановленного элемента.
    pub successes: Vec<(usize, PathBuf)>,
    pub errors: Vec<(usize, io::Error)>,
    pub cancelled: bool,
}

fn temporary_path(source: &Path) -> io::Result<PathBuf> {
    let folder = source.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "rename source has no parent")
    })?;
    for _ in 0..MAX_TEMP_ATTEMPTS {
        let candidate = temporary_sibling(folder);
        if !lexists(&candidate)? {
            return Ok(candidate);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "cannot find a temporary rename path",
    ))
}

pub(crate) fn write_recovery(
    root: &Path,
    sources: &[PathBuf],
    targets: &[PathBuf],
    temporary: &[Option<PathBuf>],
) -> io::Result<PathBuf> {
    fs::create_dir_all(root)?;
    let report = temporary_path(&root.join("report"))?.with_extension("rename.json");
    let output = AtomicOutput::new(&report)?;
    let mut file = File::create(output.path())?;
    let entries = sources
        .iter()
        .zip(targets)
        .zip(temporary)
        .filter_map(|((source, target), temp)| {
            temp.as_ref().map(|temp| {
                serde_json::json!({
                    "source": source.to_string_lossy(),
                    "temporary": temp.to_string_lossy(),
                    "target": target.to_string_lossy(),
                })
            })
        })
        .collect::<Vec<_>>();
    serde_json::to_writer_pretty(&mut file, &entries)?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    drop(file);
    output.publish(false)?;
    Ok(report)
}

/// Находит планы, которые могли остаться после аварийного завершения приложения.
pub fn recovery_reports(root: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut reports = Vec::new();
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_file()
            && entry
                .file_name()
                .to_string_lossy()
                .ends_with(".rename.json")
        {
            reports.push(entry.path());
        }
    }
    reports.sort();
    Ok(reports)
}

/// Независимые переименования сохраняют выполненные изменения при отмене.
/// Если цели пересекаются с освобождаемыми путями, сначала используются временные имена.
/// При прерывании или ошибке выполняется откат. Ключ сравнения совпадает с планировщиком.
/// Операционная система отдельно гарантирует перемещение без перезаписи.
pub fn rename_batch<K: Eq + Hash>(
    sources: &[PathBuf],
    targets: &[PathBuf],
    key: impl Fn(&Path) -> io::Result<K>,
    cancelled: impl FnMut() -> bool,
    on_done: impl FnMut(usize),
) -> io::Result<RenameOutcome> {
    rename_batch_inner(sources, targets, key, None, &[], cancelled, on_done)
}

fn rename_batch_inner<K: Eq + Hash>(
    sources: &[PathBuf],
    targets: &[PathBuf],
    key: impl Fn(&Path) -> io::Result<K>,
    recovery_root: Option<&Path>,
    expected: &[Option<PathIdentity>],
    mut cancelled: impl FnMut() -> bool,
    mut on_done: impl FnMut(usize),
) -> io::Result<RenameOutcome> {
    if sources.len() != targets.len() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Размеры списков файлов и целевых имён различаются",
        ));
    }
    let moves: Vec<_> = sources
        .iter()
        .zip(targets)
        .map(|(source, target)| Ok((key(source)?, key(target)?)))
        .collect::<io::Result<Vec<_>>>()?
        .into_iter()
        .filter(|(source, target)| source != target)
        .collect();
    let vacated: HashSet<_> = moves.iter().map(|(source, _)| source).collect();
    let dependent = moves.iter().any(|(_, target)| vacated.contains(target));
    let identities: Vec<_> = sources
        .iter()
        .enumerate()
        .map(|(index, source)| {
            expected
                .get(index)
                .copied()
                .flatten()
                .map_or_else(|| path_identity(source), Ok)
        })
        .collect();
    let move_entry = |index: usize, source: &Path, target: &Path| {
        let identity = identities[index]
            .as_ref()
            .map_err(|error| io::Error::new(error.kind(), error.to_string()))?;
        move_checked(source, target, *identity)
    };
    let mut outcome = RenameOutcome::default();
    if !dependent {
        for (index, (source, target)) in sources.iter().zip(targets).enumerate() {
            if cancelled() {
                outcome.cancelled = true;
                break;
            }
            match move_entry(index, source, target) {
                Ok(()) => outcome.successes.push((index, target.clone())),
                Err(error) => outcome.errors.push((index, error)),
            }
            on_done(index);
        }
        return Ok(outcome);
    }

    let planned = sources
        .iter()
        .zip(targets)
        .map(|(source, target)| {
            (source != target)
                .then(|| temporary_path(source))
                .transpose()
        })
        .collect::<io::Result<Vec<_>>>()?;
    let recovery = recovery_root
        .map(|root| write_recovery(root, sources, targets, &planned))
        .transpose()?;
    let mut temporary = vec![None; sources.len()];
    let mut placed = Vec::new();
    let mut failure = None;
    for (index, (source, target)) in sources.iter().zip(planned).enumerate() {
        if cancelled() {
            outcome.cancelled = true;
            break;
        }
        let Some(target) = target else {
            continue;
        };
        match move_entry(index, source, &target) {
            Ok(()) => temporary[index] = Some(target),
            Err(error) => {
                failure = Some((index, error));
                break;
            }
        }
    }

    if failure.is_none() && !outcome.cancelled {
        for (index, target) in targets.iter().enumerate() {
            if cancelled() {
                outcome.cancelled = true;
                break;
            }
            if let Some(path) = &temporary[index] {
                match move_entry(index, path, target) {
                    Ok(()) => placed.push(index),
                    Err(error) => {
                        failure = Some((index, error));
                        break;
                    }
                }
            }
            outcome.successes.push((index, target.clone()));
            on_done(index);
        }
    }

    if failure.is_none() && !outcome.cancelled {
        remove_recovery(recovery, &mut outcome);
        return Ok(outcome);
    }
    if let Some(error) = failure {
        outcome.errors.push(error);
    }
    let initial_errors = outcome.errors.len();

    // Сначала освобождаем конечные пути для восстановления исходных имён.
    outcome.successes.clear();
    let mut remaining_targets = HashSet::new();
    for index in placed.into_iter().rev() {
        if let Some(path) = &temporary[index] {
            if let Err(error) = move_entry(index, &targets[index], path) {
                outcome.errors.push((index, error));
                remaining_targets.insert(index);
            }
        }
    }
    for (index, temp) in temporary.iter_mut().enumerate().rev() {
        if let Some(path) = temp {
            match lexists(path) {
                Ok(false) => {}
                Ok(true) => match move_entry(index, path, &sources[index]) {
                    Ok(()) => *temp = None,
                    Err(error) => outcome.errors.push((index, error)),
                },
                Err(error) => outcome.errors.push((index, error)),
            }
        }
    }
    for (index, (target, temp)) in targets.iter().zip(&temporary).enumerate() {
        let actual = if remaining_targets.contains(&index) {
            Some(target)
        } else {
            temp.as_ref()
        };
        if let Some(path) = actual {
            match path_identity(path) {
                Ok(identity) if identities[index].as_ref().ok() == Some(&identity) => {
                    outcome.successes.push((index, path.clone()));
                }
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => outcome.errors.push((index, error)),
            }
        }
    }
    if outcome.successes.is_empty() && outcome.errors.len() == initial_errors {
        remove_recovery(recovery, &mut outcome);
    }
    Ok(outcome)
}

fn remove_recovery(recovery: Option<PathBuf>, outcome: &mut RenameOutcome) {
    if let Some(path) = recovery {
        if let Err(error) = fs::remove_file(&path) {
            outcome.errors.push((
                0,
                io::Error::new(
                    error.kind(),
                    format!(
                        "Не удалось очистить план восстановления {}: {error}",
                        path.display()
                    ),
                ),
            ));
        }
    }
}

/// Проверяет пакет с теми же правилами сравнения путей, что и исполнитель.
pub fn inspect_plan(
    inputs: &[multifora_core::rename_plan::RenameInput],
) -> io::Result<Vec<multifora_core::rename_plan::RenameIssue>> {
    multifora_core::rename_plan::analyze_rename_plan(
        inputs,
        crate::paths::normalized_path_key,
        lexists,
    )
}

/// Разрешает конфликты с учётом свойств путей и состояния файловой системы.
pub fn resolve_plan(
    inputs: &[multifora_core::rename_plan::RenameInput],
) -> Result<Vec<PathBuf>, multifora_core::rename_plan::RenamePlanError> {
    multifora_core::rename_plan::resolve_rename_targets(
        inputs,
        crate::paths::normalized_path_key,
        lexists,
    )
}

/// Вычисляет абсолютные пути до записи, чтобы изменение рабочего каталога
/// не повлияло на уже начатую транзакцию.
pub fn execute_batch(
    sources: &[PathBuf],
    targets: &[PathBuf],
    cancelled: impl FnMut() -> bool,
    on_done: impl FnMut(usize),
) -> io::Result<RenameOutcome> {
    execute_batch_with_recovery(sources, targets, None, cancelled, on_done)
}

pub(crate) fn execute_batch_with_recovery(
    sources: &[PathBuf],
    targets: &[PathBuf],
    recovery_root: Option<&Path>,
    cancelled: impl FnMut() -> bool,
    on_done: impl FnMut(usize),
) -> io::Result<RenameOutcome> {
    execute_batch_checked(sources, targets, recovery_root, &[], cancelled, on_done)
}

pub(crate) fn execute_batch_checked(
    sources: &[PathBuf],
    targets: &[PathBuf],
    recovery_root: Option<&Path>,
    expected: &[Option<PathIdentity>],
    cancelled: impl FnMut() -> bool,
    on_done: impl FnMut(usize),
) -> io::Result<RenameOutcome> {
    let sources = sources
        .iter()
        .map(|p| crate::paths::absolute_path(p))
        .collect::<io::Result<Vec<_>>>()?;
    let targets = targets
        .iter()
        .map(|p| crate::paths::absolute_path(p))
        .collect::<io::Result<Vec<_>>>()?;
    rename_batch_inner(
        &sources,
        &targets,
        crate::paths::normalized_path_key,
        recovery_root,
        expected,
        cancelled,
        on_done,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // Проверяет, что откат сохраняет содержимое целевого пути, заменённое параллельной операцией.
    #[test]
    fn rollback_leaves_a_concurrently_replaced_destination_alone() {
        let scratch = crate::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
        let first = scratch.path().join("first.txt");
        let second = scratch.path().join("second.txt");
        let saved = scratch.path().join("saved.txt");
        fs::write(&first, b"first").unwrap();
        fs::write(&second, b"second").unwrap();
        let recovery = scratch.path().join("recovery");
        let cancel = std::cell::Cell::new(false);
        let result = execute_batch_with_recovery(
            &[first.clone(), second.clone()],
            &[second.clone(), first.clone()],
            Some(&recovery),
            || cancel.get(),
            |_| {
                crate::filesystem::move_without_overwriting(&second, &saved).unwrap();
                fs::write(&second, b"other").unwrap();
                cancel.set(true);
            },
        )
        .unwrap();
        assert!(result.cancelled);
        assert_eq!(fs::read(&second).unwrap(), b"other");
        assert_eq!(fs::read(&saved).unwrap(), b"first");
        assert!(!result
            .successes
            .iter()
            .any(|(index, path)| *index == 0 && path == &second));
        assert_eq!(recovery_reports(&recovery).unwrap().len(), 1);
    }

    // Проверяет сохранение сопоставления путей и исходных байтов при прерывании пакета.
    #[test]
    fn interrupted_batch_leaves_mapping_and_original_bytes() {
        let dir = crate::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
        let first = dir.path().join("first.txt");
        let second = dir.path().join("second.txt");
        let recovery = dir.path().join("recovery");
        fs::write(&first, b"first").unwrap();
        fs::write(&second, b"second").unwrap();
        let interrupted = std::panic::catch_unwind(|| {
            let _ = execute_batch_with_recovery(
                &[first.clone(), second.clone()],
                &[second.clone(), first.clone()],
                Some(&recovery),
                || false,
                |_| panic!("имитация прерывания"),
            );
        });
        assert!(interrupted.is_err());
        let reports = recovery_reports(&recovery).unwrap();
        assert_eq!(reports.len(), 1);
        let plan: serde_json::Value =
            serde_json::from_slice(&fs::read(&reports[0]).unwrap()).unwrap();
        assert_eq!(fs::read(&second).unwrap(), b"first");
        assert_eq!(
            fs::read(plan[1]["temporary"].as_str().unwrap()).unwrap(),
            b"second"
        );
        assert!(!first.exists());
    }
}

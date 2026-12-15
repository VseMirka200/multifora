//! Пакетное переименование с поддержкой отмены и отката.

use std::{
    collections::HashSet,
    hash::Hash,
    io,
    path::{Path, PathBuf},
};

use crate::filesystem::{lexists, move_without_overwriting, temporary_sibling, MAX_TEMP_ATTEMPTS};

#[derive(Debug, Default)]
pub struct RenameOutcome {
    /// Индекс и фактический путь каждого завершённого или восстановленного элемента.
    pub successes: Vec<(usize, PathBuf)>,
    pub errors: Vec<(usize, io::Error)>,
    pub cancelled: bool,
}

fn move_to_temporary(source: &Path) -> io::Result<PathBuf> {
    let folder = source.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "rename source has no parent")
    })?;
    for _ in 0..MAX_TEMP_ATTEMPTS {
        let candidate = temporary_sibling(folder);
        match move_without_overwriting(source, &candidate) {
            Ok(()) => return Ok(candidate),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "cannot find a temporary rename path",
    ))
}

/// Независимые переименования сохраняют выполненные изменения при отмене.
/// Если цели пересекаются с освобождаемыми путями, сначала используются временные имена.
/// При прерывании или ошибке выполняется откат. Ключ сравнения совпадает с планировщиком.
/// Операционная система отдельно гарантирует перемещение без перезаписи.
pub fn rename_batch<K: Eq + Hash>(
    sources: &[PathBuf],
    targets: &[PathBuf],
    key: impl Fn(&Path) -> io::Result<K>,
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
    let mut outcome = RenameOutcome::default();
    if !dependent {
        for (index, (source, target)) in sources.iter().zip(targets).enumerate() {
            if cancelled() {
                outcome.cancelled = true;
                break;
            }
            match move_without_overwriting(source, target) {
                Ok(()) => outcome.successes.push((index, target.clone())),
                Err(error) => outcome.errors.push((index, error)),
            }
            on_done(index);
        }
        return Ok(outcome);
    }

    let mut temporary = vec![None; sources.len()];
    let mut placed = Vec::new();
    let mut failure = None;
    for (index, (source, target)) in sources.iter().zip(targets).enumerate() {
        if cancelled() {
            outcome.cancelled = true;
            break;
        }
        if source == target {
            continue;
        }
        match move_to_temporary(source) {
            Ok(path) => temporary[index] = Some(path),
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
                match move_without_overwriting(path, target) {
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
        return Ok(outcome);
    }
    if let Some(error) = failure {
        outcome.errors.push(error);
    }

    // Сначала освобождаем конечные пути для восстановления исходных имён.
    outcome.successes.clear();
    let mut remaining_targets = HashSet::new();
    for index in placed.into_iter().rev() {
        if let Some(path) = &temporary[index] {
            if let Err(error) = move_without_overwriting(&targets[index], path) {
                outcome.errors.push((index, error));
                remaining_targets.insert(index);
            }
        }
    }
    for (index, temp) in temporary.iter_mut().enumerate().rev() {
        if let Some(path) = temp {
            match lexists(path) {
                Ok(false) => {}
                Ok(true) => match move_without_overwriting(path, &sources[index]) {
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
            match lexists(path) {
                Ok(true) => outcome.successes.push((index, path.clone())),
                Ok(false) => {}
                Err(error) => outcome.errors.push((index, error)),
            }
        }
    }
    Ok(outcome)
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
    let sources = sources
        .iter()
        .map(|p| crate::paths::absolute_path(p))
        .collect::<io::Result<Vec<_>>>()?;
    let targets = targets
        .iter()
        .map(|p| crate::paths::absolute_path(p))
        .collect::<io::Result<Vec<_>>>()?;
    rename_batch(
        &sources,
        &targets,
        crate::paths::normalized_path_key,
        cancelled,
        on_done,
    )
}

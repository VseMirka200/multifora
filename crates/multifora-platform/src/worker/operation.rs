use std::{
    collections::{HashMap, HashSet},
    io,
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
};

use multifora_core::{
    files::OperationFile,
    operations::{OperationIssue, OperationResult, RenameRequest},
    rename::plan::RenameInput,
};

use crate::{
    filesystem::{
        metadata::{path_identity, PathIdentity},
        rename::{execute_batch_checked, resolve_plan, RenameUndo},
    },
    paths::normalized_path_key,
};

use super::{Cancellation, Worker};

#[derive(Debug)]
pub enum OperationEvent {
    Progress(u8),
    Status(String),
    Error(String),
    RenameRecorded(RenameUndo),
    Finished(OperationResult),
}

pub fn issue(
    item: Option<&OperationFile>,
    message: String,
    kind: Option<io::ErrorKind>,
) -> OperationIssue {
    let (explanation, retryable) = match kind {
        Some(io::ErrorKind::PermissionDenied) => (
            Some("Нет доступа к файлу или папке. Проверьте права и закройте открытый файл.".into()),
            Some(true),
        ),
        Some(io::ErrorKind::NotFound) => (
            Some("Файл или папка недоступны по указанному пути.".into()),
            None,
        ),
        Some(io::ErrorKind::TimedOut) => (
            Some("Истекло время ожидания обработки файла.".into()),
            Some(true),
        ),
        _ if message.contains("negative availWidth") => (
            Some("Не удалось разместить таблицу в PDF. Проверьте ширину её ячеек.".into()),
            None,
        ),
        _ => (None, None),
    };
    OperationIssue {
        message,
        path: item.map(|item| item.path.clone()),
        name: item.map(|item| item.name.to_string_lossy().into_owned()),
        explanation,
        retryable,
        page_export: None,
    }
}

fn status_error(item: Option<&OperationFile>, message: &str) -> String {
    match item {
        Some(item) => format!("Ошибка: {}. {message}", item.name.to_string_lossy()),
        None => format!("Ошибка: {message}"),
    }
}

fn rename_error(error: &io::Error) -> String {
    if matches!(error.raw_os_error(), Some(22 | 87)) {
        "Не удалось создать новое имя: путь или имя содержит недопустимый символ. Проверьте шаблон: в имени нельзя использовать \\ / : * ? \" < > |.".into()
    } else {
        format!("Ошибка переименования: {error}")
    }
}

pub fn run_rename(
    request: &RenameRequest,
    files: &[OperationFile],
    cancel: &Cancellation,
    emit: impl FnMut(OperationEvent),
) -> OperationResult {
    run_rename_with_recovery(request, files, cancel, None, emit)
}

pub fn run_rename_with_recovery(
    request: &RenameRequest,
    files: &[OperationFile],
    cancel: &Cancellation,
    recovery_root: Option<&Path>,
    emit: impl FnMut(OperationEvent),
) -> OperationResult {
    run_rename_verified(request, files, &[], cancel, recovery_root, emit)
}

/// Использует идентичность исходников, которую интерфейс зафиксировал при подтверждении.
/// Для остальных исходников получает её перед перемещением.
pub fn run_rename_verified(
    request: &RenameRequest,
    files: &[OperationFile],
    expected: &[Option<PathIdentity>],
    cancel: &Cancellation,
    recovery_root: Option<&Path>,
    mut emit: impl FnMut(OperationEvent),
) -> OperationResult {
    let mut result = OperationResult::default();
    let setup = (|| {
        if files.len() != request.pairs.len()
            || files
                .iter()
                .zip(&request.pairs)
                .any(|(file, pair)| file.path != pair.0)
        {
            return Err("Исходные файлы и запрос переименования не совпадают".to_owned());
        }
        let inputs = files
            .iter()
            .zip(&request.pairs)
            .map(|(file, (_, name))| RenameInput {
                source: file.path.clone(),
                folder: file.folder.clone(),
                requested_name: name.clone(),
            })
            .collect::<Vec<_>>();
        resolve_plan(&inputs).map_err(|error| error.to_string())
    })();
    let targets = match setup {
        Ok(targets) => targets,
        Err(error) => {
            let message = format!("Ошибка плана переименования: {error}");
            emit(OperationEvent::Status(status_error(None, &message)));
            result.errors.push(issue(None, message, None));
            result.cancelled = cancel.is_cancelled();
            return result;
        }
    };
    let moves: Vec<_> = files
        .iter()
        .zip(&targets)
        .enumerate()
        .map(|(index, (file, target))| RenameMove {
            file,
            target,
            identity: expected
                .get(index)
                .copied()
                .flatten()
                .or_else(|| path_identity(&file.path).ok()),
        })
        .collect();
    let identities: HashMap<_, _> = moves
        .iter()
        .map(|entry| (&entry.file.path, entry.identity))
        .collect();
    let result = move_rename_files(moves, cancel, recovery_root, &mut emit);
    let mut undo = RenameUndo::default();
    for (source, target) in &result.updated_files {
        undo.record(
            source,
            target,
            identities.get(&source.path).copied().flatten(),
        );
    }
    if !undo.is_empty() {
        emit(OperationEvent::RenameRecorded(undo));
    }
    result
}

struct RenameMove<'a> {
    file: &'a OperationFile,
    target: &'a PathBuf,
    identity: Option<PathIdentity>,
}

fn move_rename_files(
    mut moves: Vec<RenameMove<'_>>,
    cancel: &Cancellation,
    recovery_root: Option<&Path>,
    emit: impl FnMut(OperationEvent),
) -> OperationResult {
    let label = "Переименование";
    let folders: HashSet<_> = moves
        .iter()
        .map(|entry| entry.file)
        .filter(|file| !file.is_file)
        .filter_map(|file| normalized_path_key(&file.path).ok())
        .collect();
    let nested = !folders.is_empty()
        && moves.iter().any(|entry| {
            entry.file.path.ancestors().skip(1).any(|ancestor| {
                normalized_path_key(ancestor).is_ok_and(|key| folders.contains(&key))
            })
        });
    if !nested {
        return move_files(&moves, cancel, label, recovery_root, emit);
    }

    // Дочерние объекты нужно переместить, пока доступны их исходные родительские пути.
    let depth = |entry: &RenameMove<'_>| entry.file.path.components().count();
    moves.sort_by_key(|entry| std::cmp::Reverse(depth(entry)));
    let groups = moves.chunk_by(|first, second| depth(first) == depth(second));
    move_groups(groups, moves.len(), cancel, label, recovery_root, emit)
}

pub fn run_rename_undo(
    undo: &RenameUndo,
    cancel: &Cancellation,
    emit: impl FnMut(OperationEvent),
) -> OperationResult {
    run_rename_undo_with_recovery(undo, cancel, None, emit)
}

pub fn run_rename_undo_with_recovery(
    undo: &RenameUndo,
    cancel: &Cancellation,
    recovery_root: Option<&Path>,
    emit: impl FnMut(OperationEvent),
) -> OperationResult {
    if let Err(error) = undo.check() {
        return OperationResult {
            errors: vec![issue(None, error.to_string(), Some(error.kind()))],
            ..OperationResult::default()
        };
    }
    let mut moves: Vec<_> = undo
        .entries
        .iter()
        .map(|entry| RenameMove {
            file: &entry.current,
            target: &entry.original,
            identity: entry.identity,
        })
        .collect();
    // При откате сначала восстанавливаются родительские пути, по которым доступны потомки.
    let depth = |entry: &RenameMove<'_>| entry.target.components().count();
    moves.sort_by_key(depth);
    let groups = moves.chunk_by(|first, second| depth(first) == depth(second));
    move_groups(
        groups,
        moves.len(),
        cancel,
        "Откат переименования",
        recovery_root,
        emit,
    )
}

fn move_groups<'a>(
    groups: impl Iterator<Item = &'a [RenameMove<'a>]>,
    total: usize,
    cancel: &Cancellation,
    label: &str,
    recovery_root: Option<&Path>,
    mut emit: impl FnMut(OperationEvent),
) -> OperationResult {
    let mut result = OperationResult::default();
    let mut completed = 0;
    for group in groups {
        let batch = move_files(group, cancel, label, recovery_root, |event| match event {
            OperationEvent::Progress(value) => {
                let progress = (completed * 100 + usize::from(value) * group.len()) / total;
                emit(OperationEvent::Progress(progress as u8));
            }
            event => emit(event),
        });
        completed += group.len();
        result.updated_files.extend(batch.updated_files);
        result.errors.extend(batch.errors);
        result.cancelled = batch.cancelled;
        if result.cancelled || !result.errors.is_empty() {
            break;
        }
    }
    result
}

fn move_files(
    moves: &[RenameMove<'_>],
    cancel: &Cancellation,
    label: &str,
    recovery_root: Option<&Path>,
    mut emit: impl FnMut(OperationEvent),
) -> OperationResult {
    let sources: Vec<_> = moves.iter().map(|entry| entry.file.path.clone()).collect();
    let targets: Vec<_> = moves.iter().map(|entry| entry.target.clone()).collect();
    let identities: Vec<_> = moves.iter().map(|entry| entry.identity).collect();
    let mut result = OperationResult::default();
    match execute_batch_checked(
        &sources,
        &targets,
        recovery_root,
        &identities,
        || cancel.is_cancelled(),
        |index| {
            emit(OperationEvent::Status(format!(
                "{label}: {}",
                moves[index].file.name.to_string_lossy()
            )));
            emit(OperationEvent::Progress(
                ((index + 1) * 100 / moves.len()) as u8,
            ));
        },
    ) {
        Ok(outcome) => {
            for (index, error) in outcome.errors {
                let item = moves.get(index).map(|entry| entry.file);
                let message = rename_error(&error);
                emit(OperationEvent::Status(status_error(item, &message)));
                result.errors.push(issue(item, message, Some(error.kind())));
            }
            for (index, target) in outcome.successes {
                result
                    .updated_files
                    .push((moves[index].file.clone(), target));
            }
            result.cancelled = outcome.cancelled;
        }
        Err(error) => {
            let message = rename_error(&error);
            emit(OperationEvent::Error(message.clone()));
            result.errors.push(issue(None, message, Some(error.kind())));
        }
    }
    result.cancelled |= cancel.is_cancelled();
    if result.cancelled {
        emit(OperationEvent::Status(
            "Операция отменена пользователем".into(),
        ));
    }
    result
}

/// Итоговый результат может быть больше остальных сообщений.
/// Частые статусы могут пропускаться при заполнении буфера.
pub fn start_operation(
    run: impl FnOnce(&Cancellation, &mut dyn FnMut(OperationEvent)) -> OperationResult + Send + 'static,
) -> io::Result<Worker<OperationEvent>> {
    let cancellation = Cancellation::default();
    let cancel = cancellation.clone();
    let (sender, events) = mpsc::sync_channel(256);
    let thread = thread::Builder::new()
        .name("multifora-operation".into())
        .spawn(move || {
            let mut emit = |event| {
                let disconnected = match event {
                    OperationEvent::Progress(_) | OperationEvent::Status(_) => {
                        matches!(
                            sender.try_send(event),
                            Err(mpsc::TrySendError::Disconnected(_))
                        )
                    }
                    _ => sender.send(event).is_err(),
                };
                if disconnected {
                    cancel.cancel();
                }
            };
            let result = run(&cancel, &mut emit);
            let _ = sender.send(OperationEvent::Finished(result));
        })?;
    Ok(Worker {
        events,
        cancellation,
        thread: Some(thread),
    })
}

pub fn start_rename(
    request: RenameRequest,
    files: Vec<OperationFile>,
) -> io::Result<Worker<OperationEvent>> {
    start_operation(move |cancel, emit| run_rename(&request, &files, cancel, emit))
}

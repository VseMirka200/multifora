//! Отменяемое фоновое сканирование очереди и выполнение операций.
//! Владелец фоновой задачи получает сообщения в потоке интерфейса.

use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TrySendError},
        Arc,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use multifora_core::{
    files::{FileItem, OperationFile},
    formats::{extension, known_extensions},
    operations::{OperationIssue, OperationResult, RenameRequest},
    rename_plan::RenameInput,
};

use crate::{
    metadata::{path_identity, read_file_item},
    paths::{normalized_path_key, PathKey},
    rename::{execute_batch, resolve_plan, RenameUndo},
};

#[derive(Debug, Clone, Default)]
pub struct Cancellation(Arc<AtomicBool>);

impl Cancellation {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    pub fn checkpoint(&self) -> io::Result<()> {
        if self.is_cancelled() {
            Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Операция отменена пользователем",
            ))
        } else {
            Ok(())
        }
    }
}

pub struct Worker<E> {
    pub events: Receiver<E>,
    pub cancellation: Cancellation,
    thread: Option<JoinHandle<()>>,
}

impl<E> Worker<E> {
    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    pub fn join(mut self) -> thread::Result<()> {
        self.cancellation.cancel();
        self.thread.take().expect("worker thread").join()
    }
}

impl<E> Drop for Worker<E> {
    fn drop(&mut self) {
        self.cancellation.cancel();
    }
}

fn send_batch<T>(sender: &SyncSender<T>, mut event: T, cancel: &Cancellation) -> bool {
    loop {
        if cancel.is_cancelled() {
            return false;
        }
        match sender.try_send(event) {
            Ok(()) => return true,
            Err(TrySendError::Disconnected(_)) => return false,
            Err(TrySendError::Full(value)) => {
                event = value;
                thread::sleep(Duration::from_millis(5));
            }
        }
    }
}

#[derive(Debug)]
pub enum ScanRequest {
    Paths(Vec<PathBuf>),
    Contents {
        entries: Vec<(PathBuf, bool)>,
        existing: HashSet<PathKey>,
    },
}

#[derive(Debug, Default)]
pub struct ScanReport {
    pub errors: Vec<(PathBuf, String)>,
    pub unsupported_paths: Vec<PathBuf>,
    pub duplicates: usize,
    pub cancelled: bool,
}

#[derive(Debug)]
pub enum ScanEvent {
    Batch(Vec<FileItem>),
    Finished(ScanReport),
}

fn scan_candidates(
    request: ScanRequest,
    cancel: &Cancellation,
    mut emit: impl FnMut(PathBuf, &mut ScanReport) -> bool,
) -> ScanReport {
    let mut report = ScanReport::default();
    match request {
        ScanRequest::Paths(paths) => {
            for path in paths {
                if cancel.is_cancelled() || !emit(path, &mut report) {
                    break;
                }
            }
        }
        ScanRequest::Contents {
            entries,
            mut existing,
        } => {
            let extensions = known_extensions();
            let mut visit = |path: PathBuf, report: &mut ScanReport| {
                let key = match normalized_path_key(&path) {
                    Ok(key) => key,
                    Err(error) => {
                        report.errors.push((path, error.to_string()));
                        return true;
                    }
                };
                if !existing.insert(key) {
                    report.duplicates += 1;
                    return true;
                }
                if !extension(&path)
                    .is_some_and(|ext| extensions.contains(ext.to_lowercase().as_str()))
                {
                    report.unsupported_paths.push(path);
                    return true;
                }
                emit(path, report)
            };
            'entries: for (path, directory) in entries {
                if cancel.is_cancelled() {
                    break;
                }
                if !directory {
                    if !visit(path, &mut report) {
                        break;
                    }
                    continue;
                }
                // Как и os.walk, сначала обходим файлы текущего каталога, затем подкаталоги.
                // В дочерние каталоги по символическим ссылкам не заходим.
                let mut pending = vec![path];
                while let Some(folder) = pending.pop() {
                    if cancel.is_cancelled() {
                        break 'entries;
                    }
                    let Ok(children) = fs::read_dir(&folder) else {
                        // Пропуск недоступных каталогов сохраняет поведение os.walk.
                        continue;
                    };
                    let mut directories = Vec::new();
                    for entry in children.flatten() {
                        if cancel.is_cancelled() {
                            break 'entries;
                        }
                        let path = entry.path();
                        if path.is_dir() {
                            if entry.file_type().is_ok_and(|kind| !kind.is_symlink()) {
                                directories.push(path);
                            }
                        } else if !visit(path, &mut report) {
                            break 'entries;
                        }
                    }
                    pending.extend(directories.into_iter().rev());
                }
            }
        }
    }
    report.cancelled = cancel.is_cancelled();
    report
}

pub fn start_scan(request: ScanRequest, batch_size: usize) -> io::Result<Worker<ScanEvent>> {
    let batch_size = batch_size.max(1);
    let allow_directories = matches!(&request, ScanRequest::Paths(_));
    let cancellation = Cancellation::default();
    let cancel = cancellation.clone();
    let (sender, events) = mpsc::sync_channel(4);
    let thread = thread::Builder::new()
        .name("multifora-metadata".into())
        .spawn(move || {
            let mut batch = Vec::new();
            let mut report = scan_candidates(request, &cancel, |path, report| {
                match read_file_item(&path, allow_directories) {
                    Ok(item) => batch.push(item),
                    Err(error) => report.errors.push((path, error.to_string())),
                }
                batch.len() < batch_size
                    || send_batch(
                        &sender,
                        ScanEvent::Batch(std::mem::take(&mut batch)),
                        &cancel,
                    )
            });
            if !batch.is_empty() && !cancel.is_cancelled() {
                let _ = send_batch(&sender, ScanEvent::Batch(batch), &cancel);
            }
            report.cancelled = cancel.is_cancelled();
            // Если буфер заполнен при отмене, закрытие канала
            // также сообщает потребителю о завершении сканирования.
            if cancel.is_cancelled() {
                let _ = sender.try_send(ScanEvent::Finished(report));
            } else {
                let _ = send_batch(&sender, ScanEvent::Finished(report), &cancel);
            }
        })?;
    Ok(Worker {
        events,
        cancellation,
        thread: Some(thread),
    })
}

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
    let identities: HashMap<_, _> = files
        .iter()
        .zip(&targets)
        .filter(|(file, target)| file.path != **target)
        .take_while(|_| !cancel.is_cancelled())
        .map(|(file, _)| (file.path.as_path(), path_identity(&file.path).ok()))
        .collect();
    let result = move_files(files, &targets, cancel, "Переименование", &mut emit);
    let mut undo = RenameUndo::default();
    for (source, target) in &result.updated_files {
        undo.record(
            source,
            target,
            identities.get(source.path.as_path()).copied().flatten(),
        );
    }
    if !undo.is_empty() {
        emit(OperationEvent::RenameRecorded(undo));
    }
    result
}

pub fn run_rename_undo(
    undo: &RenameUndo,
    cancel: &Cancellation,
    mut emit: impl FnMut(OperationEvent),
) -> OperationResult {
    if let Err(error) = undo.check() {
        return OperationResult {
            errors: vec![issue(None, error.to_string(), Some(error.kind()))],
            ..OperationResult::default()
        };
    }
    let mut entries: Vec<_> = undo.entries.iter().collect();
    let depth = |entry: &&crate::rename::RenameChange| entry.original.components().count();
    entries.sort_by_key(depth);
    let mut result = OperationResult::default();
    let mut completed = 0;
    for group in entries.chunk_by(|first, second| depth(first) == depth(second)) {
        let files: Vec<_> = group.iter().map(|entry| entry.current.clone()).collect();
        let targets: Vec<_> = group.iter().map(|entry| entry.original.clone()).collect();
        let batch = move_files(
            &files,
            &targets,
            cancel,
            "Откат переименования",
            |event| match event {
                OperationEvent::Progress(value) => emit(OperationEvent::Progress(
                    ((completed * 100 + usize::from(value) * group.len()) / entries.len()) as u8,
                )),
                event => emit(event),
            },
        );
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
    files: &[OperationFile],
    targets: &[PathBuf],
    cancel: &Cancellation,
    label: &str,
    mut emit: impl FnMut(OperationEvent),
) -> OperationResult {
    let sources: Vec<_> = files.iter().map(|file| file.path.clone()).collect();
    let mut result = OperationResult::default();
    match execute_batch(
        &sources,
        targets,
        || cancel.is_cancelled(),
        |index| {
            emit(OperationEvent::Status(format!(
                "{label}: {}",
                files[index].name.to_string_lossy()
            )));
            emit(OperationEvent::Progress(
                ((index + 1) * 100 / files.len()) as u8,
            ));
        },
    ) {
        Ok(outcome) => {
            for (index, error) in outcome.errors {
                let item = files.get(index);
                let message = rename_error(&error);
                emit(OperationEvent::Status(status_error(item, &message)));
                result.errors.push(issue(item, message, Some(error.kind())));
            }
            for (index, target) in outcome.successes {
                result.updated_files.push((files[index].clone(), target));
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
/// Пока исполнитель владеет транзакцией, он не ждёт освобождения буфера.
pub fn start_operation(
    run: impl FnOnce(&Cancellation, &mut dyn FnMut(OperationEvent)) -> OperationResult + Send + 'static,
) -> io::Result<Worker<OperationEvent>> {
    let cancellation = Cancellation::default();
    let cancel = cancellation.clone();
    let (sender, events) = mpsc::channel();
    let thread = thread::Builder::new()
        .name("multifora-operation".into())
        .spawn(move || {
            let mut emit = |event| {
                if sender.send(event).is_err() {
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

use std::{
    collections::HashSet,
    fs, io,
    path::PathBuf,
    sync::mpsc::{self, SyncSender, TrySendError},
    thread,
    time::Duration,
};

use multifora_core::files::{
    formats::{extension, known_extensions},
    FileItem,
};

use crate::filesystem::{
    metadata::read_file_item,
    paths::{normalized_path_key, PathKey},
};

use super::{Cancellation, Worker};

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

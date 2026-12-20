use std::{
    collections::HashSet,
    fs, io,
    path::PathBuf,
    sync::mpsc::{self, SyncSender, TrySendError},
    thread,
    time::Duration,
};

use multifora_core::files::{
    formats::{extension, is_known_extension},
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
    Import {
        paths: Vec<PathBuf>,
        existing: HashSet<PathKey>,
        allow_directories: bool,
        expand_directories: bool,
    },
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
    let request = match request {
        ScanRequest::Import {
            paths,
            existing,
            allow_directories,
            expand_directories,
        } => {
            let entries = paths
                .into_iter()
                .take_while(|_| !cancel.is_cancelled())
                .map(|path| {
                    let directory = path.is_dir();
                    (path, directory)
                });
            if expand_directories {
                ScanRequest::Contents {
                    entries: entries.collect(),
                    existing,
                }
            } else {
                let mut existing = existing;
                for (path, directory) in entries {
                    if directory && !allow_directories {
                        continue;
                    }
                    let key = match normalized_path_key(&path) {
                        Ok(key) => key,
                        Err(error) => {
                            report.errors.push((path, error.to_string()));
                            continue;
                        }
                    };
                    if existing.contains(&key) {
                        report.duplicates += 1;
                        continue;
                    }
                    if !directory && !extension(&path).is_some_and(is_known_extension) {
                        report.unsupported_paths.push(path);
                        continue;
                    }
                    existing.insert(key);
                    if !emit(path, &mut report) {
                        break;
                    }
                }
                report.cancelled = cancel.is_cancelled();
                return report;
            }
        }
        other => other,
    };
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
                if !extension(&path).is_some_and(|ext| {
                    if ext.is_ascii() {
                        is_known_extension(ext)
                    } else {
                        is_known_extension(&ext.to_lowercase())
                    }
                }) {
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
                    let children = match fs::read_dir(&folder) {
                        Ok(children) => children,
                        Err(error) => {
                            report.errors.push((folder, error.to_string()));
                            continue;
                        }
                    };
                    let mut directories = Vec::new();
                    for entry in children {
                        if cancel.is_cancelled() {
                            break 'entries;
                        }
                        let entry = match entry {
                            Ok(entry) => entry,
                            Err(error) => {
                                report.errors.push((folder.clone(), error.to_string()));
                                continue;
                            }
                        };
                        let path = entry.path();
                        match entry.file_type() {
                            Ok(kind) if kind.is_dir() => {
                                #[cfg(windows)]
                                {
                                    use std::os::windows::fs::MetadataExt;
                                    match entry.metadata() {
                                        Ok(metadata) if metadata.file_attributes() & 0x400 != 0 => {
                                            continue
                                        }
                                        Err(error) => {
                                            report.errors.push((path, error.to_string()));
                                            continue;
                                        }
                                        Ok(_) => {}
                                    }
                                }
                                directories.push(path);
                            }
                            Ok(kind) if kind.is_symlink() && path.is_dir() => {}
                            Ok(_) => {
                                if !visit(path, &mut report) {
                                    break 'entries;
                                }
                            }
                            Err(error) => report.errors.push((path, error.to_string())),
                        }
                    }
                    pending.extend(directories.into_iter().rev());
                }
            }
        }
        ScanRequest::Import { .. } => unreachable!("запрос импорта уже разобран"),
    }
    report.cancelled = cancel.is_cancelled();
    report
}

pub fn start_scan(request: ScanRequest, batch_size: usize) -> io::Result<Worker<ScanEvent>> {
    let batch_size = batch_size.max(1);
    let allow_directories = matches!(
        &request,
        ScanRequest::Paths(_)
            | ScanRequest::Import {
                allow_directories: true,
                expand_directories: false,
                ..
            }
    );
    let cancellation = Cancellation::default();
    let cancel = cancellation.clone();
    let (sender, events) = mpsc::sync_channel(4);
    let thread = thread::Builder::new()
        .name("multifora-metadata".into())
        .spawn(move || {
            let capacity = batch_size.min(128);
            let mut batch = Vec::with_capacity(capacity);
            let mut report = scan_candidates(request, &cancel, |path, report| {
                match read_file_item(&path, allow_directories) {
                    Ok(item) => batch.push(item),
                    Err(error) => report.errors.push((path, error.to_string())),
                }
                batch.len() < batch_size
                    || send_batch(
                        &sender,
                        ScanEvent::Batch(std::mem::replace(
                            &mut batch,
                            Vec::with_capacity(capacity),
                        )),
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

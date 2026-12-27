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
        ScanRequest::Import {
            paths,
            mut existing,
            allow_directories,
            expand_directories,
        } => {
            let explicit: HashSet<_> = if expand_directories {
                paths
                    .iter()
                    .take_while(|_| !cancel.is_cancelled())
                    .filter(|path| !extension(path).is_some_and(is_known_extension))
                    .filter_map(|path| normalized_path_key(path).ok())
                    .collect()
            } else {
                HashSet::new()
            };
            let mut visited_folders = HashSet::new();
            let mut visit = |path: PathBuf, filter_extension: bool, report: &mut ScanReport| {
                let key = match normalized_path_key(&path) {
                    Ok(key) => key,
                    Err(error) => {
                        report.errors.push((path, error.to_string()));
                        return true;
                    }
                };
                if existing.contains(&key) {
                    report.duplicates += 1;
                    return true;
                }
                if filter_extension
                    && !extension(&path).is_some_and(is_known_extension)
                    && !explicit.contains(&key)
                {
                    report.unsupported_paths.push(path);
                    return true;
                }
                existing.insert(key);
                emit(path, report)
            };
            'entries: for path in paths {
                if cancel.is_cancelled() {
                    break;
                }
                if !path.is_dir() {
                    if !visit(path, false, &mut report) {
                        break;
                    }
                    continue;
                }
                if !expand_directories {
                    if allow_directories && !visit(path, false, &mut report) {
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
                    if allow_directories && !visit(folder.clone(), false, &mut report) {
                        break 'entries;
                    }
                    match normalized_path_key(&folder) {
                        Ok(key) => {
                            if !visited_folders.insert(key) {
                                continue;
                            }
                        }
                        Err(error) => {
                            report.errors.push((folder, error.to_string()));
                            continue;
                        }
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
                                if !visit(path, true, &mut report) {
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

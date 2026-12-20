//! Координация пакета ArtCraft, прогресс и учёт результатов.

mod compression;
pub use compression::measure_compression;
mod conversion;
mod merge;

use super::{CraftBridge, CraftResult, CraftRunner};
use crate::{
    filesystem::lexists,
    metadata::{file_stamp, read_file_item},
    worker::{issue, run_rename, start_operation, Cancellation, OperationEvent, Worker},
};
use multifora_core::{
    files::OperationFile,
    merge::FileStamp,
    operations::{OperationRequest, OperationResult, PageExportProgress},
};
use std::{
    collections::{HashMap, HashSet},
    io,
    path::{Path, PathBuf},
};

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}
fn name(item: &OperationFile) -> io::Result<&str> {
    item.name
        .to_str()
        .ok_or_else(|| invalid("Имя файла не является корректной строкой Unicode"))
}
fn unique(path: PathBuf) -> io::Result<PathBuf> {
    if !lexists(&path)? {
        return Ok(path);
    }
    let base = path
        .file_stem()
        .ok_or_else(|| invalid("Имя результата отсутствует"))?;
    for index in 1_u64.. {
        let mut next = base.to_owned();
        next.push(format!("_{index}"));
        if let Some(ext) = path.extension() {
            next.push(".");
            next.push(ext);
        }
        let candidate = path.with_file_name(next);
        if !lexists(&candidate)? {
            return Ok(candidate);
        }
    }
    unreachable!()
}
fn unchanged(path: &Path, stamp: FileStamp) -> io::Result<()> {
    if file_stamp(path)? != stamp {
        return Err(invalid("Исходник изменился во время обработки"));
    }
    Ok(())
}

struct Operations<'a, R> {
    bridge: &'a mut CraftBridge<R>,
    cancel: &'a Cancellation,
    emit: &'a mut dyn FnMut(OperationEvent),
    result: OperationResult,
    pages: HashMap<PathBuf, PageExportProgress>,
    source_revisions: &'a HashMap<PathBuf, FileStamp>,
    recovery_root: Option<&'a Path>,
}

impl<R: CraftRunner> Operations<'_, R> {
    fn status(&mut self, message: impl Into<String>) {
        (self.emit)(OperationEvent::Status(message.into()));
    }
    fn progress(&mut self, value: usize) {
        (self.emit)(OperationEvent::Progress(value.min(100) as u8));
    }
    fn warning(&mut self, item: Option<&OperationFile>, message: String) {
        self.result.warnings.push(issue(item, message, None));
    }
    fn warnings(&mut self, item: Option<&OperationFile>, result: CraftResult) {
        for message in result.warnings {
            self.warning(item, message);
        }
    }
    fn add(&mut self, path: &Path) -> io::Result<()> {
        self.result.new_files.push(read_file_item(path, false)?);
        Ok(())
    }
    fn report_error(&mut self, item: Option<&OperationFile>, err: io::Error) {
        let mut error = issue(item, err.to_string(), Some(err.kind()));
        if let Some(export) = item.and_then(|i| self.pages.get(&i.path)) {
            error.retryable = Some(true);
            error.page_export = Some(export.clone());
        }
        self.status(format!("Ошибка: {}", error.message));
        self.result.errors.push(error);
    }
}

/// Выполняет типизированный запрос. Исполнитель выбирает двоичные файлы ArtCraft.
/// В тестах его можно заменить для проверки последовательности команд.
pub fn run_craft<R: CraftRunner>(
    bridge: &mut CraftBridge<R>,
    request: &OperationRequest,
    files: &[OperationFile],
    cancel: &Cancellation,
    emit: &mut dyn FnMut(OperationEvent),
) -> OperationResult {
    run_craft_with_source_revisions(bridge, request, files, &HashMap::new(), cancel, emit)
}

/// Перед обработкой каждого исходника сверяет его состояние с утверждённым запросом.
pub fn run_craft_with_source_revisions<R: CraftRunner>(
    bridge: &mut CraftBridge<R>,
    request: &OperationRequest,
    files: &[OperationFile],
    source_revisions: &HashMap<PathBuf, FileStamp>,
    cancel: &Cancellation,
    emit: &mut dyn FnMut(OperationEvent),
) -> OperationResult {
    run_craft_with_recovery(bridge, request, files, source_revisions, None, cancel, emit)
}

/// Записывает план восстановления перед заменой исходного файла.
pub fn run_craft_with_recovery<R: CraftRunner>(
    bridge: &mut CraftBridge<R>,
    request: &OperationRequest,
    files: &[OperationFile],
    source_revisions: &HashMap<PathBuf, FileStamp>,
    recovery_root: Option<&Path>,
    cancel: &Cancellation,
    emit: &mut dyn FnMut(OperationEvent),
) -> OperationResult {
    if let OperationRequest::Rename(request) = request {
        return run_rename(request, files, cancel, emit);
    }
    let pages = if let OperationRequest::Convert(req) = request {
        req.page_exports
            .iter()
            .map(|p| (p.source.clone(), p.clone()))
            .collect()
    } else {
        HashMap::new()
    };
    let mut ops = Operations {
        bridge,
        cancel,
        emit,
        result: OperationResult::default(),
        pages,
        source_revisions,
        recovery_root,
    };
    match request {
        OperationRequest::Merge(req) => match ops.merge(req, files) {
            Ok(()) => {
                let sources: HashSet<_> =
                    req.page_order.iter().map(|&(source, _)| source).collect();
                ops.result.completed_inputs.extend(
                    files
                        .iter()
                        .enumerate()
                        .filter(|(index, _)| sources.is_empty() || sources.contains(index))
                        .map(|(_, file)| file.path.clone()),
                );
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => ops.report_error(None, error),
        },
        OperationRequest::Convert(_) | OperationRequest::Compress(_) => {
            if matches!(request, OperationRequest::Convert(_)) {
                ops.status(format!("Получено файлов: {}", files.len()));
                ops.status("Проверка форматов и маршрутов конвертации");
            }
            for (i, item) in files.iter().enumerate() {
                if cancel.is_cancelled() {
                    break;
                }
                ops.status(format!(
                    "{}/{}: {}",
                    i + 1,
                    files.len(),
                    item.name.to_string_lossy()
                ));
                let work = match request {
                    OperationRequest::Convert(req) => ops.convert(item, req),
                    OperationRequest::Compress(req) => ops.compress(item, req),
                    _ => unreachable!(),
                };
                match work {
                    Ok(()) => ops.result.completed_inputs.push(item.path.clone()),
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => break,
                    Err(error) => ops.report_error(Some(item), error),
                }
                ops.progress((i + 1) * 100 / files.len());
                if matches!(request,OperationRequest::Convert(req) if req.sample) {
                    break;
                }
            }
        }
        OperationRequest::Rename(_) => unreachable!(),
    }
    ops.result.cancelled = cancel.is_cancelled();
    ops.result
}

pub fn start_craft<R: CraftRunner + Send + 'static>(
    mut bridge: CraftBridge<R>,
    request: OperationRequest,
    files: Vec<OperationFile>,
) -> io::Result<Worker<OperationEvent>> {
    start_operation(move |cancel, emit| run_craft(&mut bridge, &request, &files, cancel, emit))
}

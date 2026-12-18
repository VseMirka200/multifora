use std::{
    collections::HashSet,
    io,
    sync::mpsc::{self, Receiver, TryRecvError},
};

use multifora_core::{
    files::{
        formats::{route_for_path, supports_merge, Category, CompressionKind, Format},
        OperationFile,
    },
    operations::{
        merge::{plan_merge, MergePlan, PageIndex},
        CompressionRequest, ConversionOutputMode, ConversionRequest, ImageOutputMode,
        OperationRequest, OperationResult, Outcome,
    },
    queue::QueueId,
};
use multifora_platform::{
    craft::{run_craft, CraftBridge, InstallingRunner},
    filesystem::{
        metadata::{file_stamp, read_file_item},
        paths::normalized_path_key,
    },
    worker::{issue, run_rename, run_rename_undo, start_operation, OperationEvent, Worker},
};
use serde_json::Value;

use super::{invalid, Controller};

pub(super) struct ActiveOperation {
    pub(super) worker: Worker<OperationEvent>,
    preparation_status: Receiver<String>,
    request: Option<OperationRequest>,
    errors: Vec<String>,
}

pub struct PreparedOperation {
    pub request: OperationRequest,
    pub files: Vec<OperationFile>,
    pub hidden_checked: usize,
}

impl PreparedOperation {
    pub fn changes_sources(&self) -> bool {
        match &self.request {
            OperationRequest::Rename(_) => true,
            OperationRequest::Compress(req) => match req.compression_type {
                CompressionKind::Pdf => req.replace_pdf,
                CompressionKind::Image => req.image_output_mode == ImageOutputMode::Replace,
            },
            _ => false,
        }
    }
}

impl Controller {
    /// Проверяет запрос конвертации и фиксирует выбранные файлы.
    pub fn prepare_conversion(&self, req: ConversionRequest) -> io::Result<PreparedOperation> {
        if req.output_mode == ConversionOutputMode::Ask {
            return Err(invalid("Выберите способ сохранения результатов"));
        }
        if req.output_mode == ConversionOutputMode::Custom && req.output_dir.as_os_str().is_empty()
        {
            return Err(invalid("Выберите папку сохранения"));
        }
        let (ids, hidden_checked) = self.queue.selected_ids(true, true);
        let files = ids
            .into_iter()
            .filter_map(|id| self.queue.row(id))
            .filter(|row| {
                req.source_format
                    .is_none_or(|format| format.matches_path(&row.item.path))
                    && route_for_path(&row.item.path, req.target_format, Some(req.conversion_type))
                        .is_some()
            })
            .map(|row| OperationFile::from(&row.item))
            .collect::<Vec<_>>();
        if files.is_empty() {
            return Err(invalid("Нет подходящих файлов для конвертации"));
        }
        Ok(PreparedOperation {
            request: OperationRequest::Convert(req),
            files,
            hidden_checked,
        })
    }

    /// Проверяет запрос сжатия и фиксирует выбранные файлы.
    pub fn prepare_compression(&self, req: CompressionRequest) -> io::Result<PreparedOperation> {
        if req.compression_type == CompressionKind::Image
            && req.image_output_mode == ImageOutputMode::Custom
            && req.image_output_dir.as_os_str().is_empty()
        {
            return Err(invalid("Выберите папку сохранения"));
        }
        let (ids, hidden_checked) = self.queue.selected_ids(true, true);
        let files = ids
            .into_iter()
            .filter_map(|id| self.queue.row(id))
            .filter(|row| req.compression_type.supports(&row.item.path))
            .map(|row| OperationFile::from(&row.item))
            .collect::<Vec<_>>();
        if files.is_empty() {
            return Err(invalid("Нет подходящих файлов для сжатия"));
        }
        Ok(PreparedOperation {
            request: OperationRequest::Compress(req),
            files,
            hidden_checked,
        })
    }

    pub fn merge_plan(
        &self,
        order: &[PageIndex],
    ) -> io::Result<(MergePlan, Vec<OperationFile>, usize)> {
        let (ids, hidden_checked) = self.queue.selected_ids(true, true);
        let files = ids
            .into_iter()
            .filter_map(|id| self.queue.row(id))
            .filter(|row| supports_merge(&row.item.path))
            .map(|row| OperationFile::from(&row.item))
            .collect::<Vec<_>>();
        let paths = files
            .iter()
            .map(|file| file.path.clone())
            .collect::<Vec<_>>();
        let stamps = paths
            .iter()
            .map(|path| file_stamp(path))
            .collect::<io::Result<Vec<_>>>()?;
        let plan = plan_merge(&paths, order, &stamps)
            .ok_or_else(|| invalid("Выберите не менее двух документов PDF или DOCX"))?;
        Ok((plan, files, hidden_checked))
    }

    pub fn compatible_targets(&self, category: Category, source: Option<Format>) -> Vec<Format> {
        if let Some(source) = source {
            return category.compatible_targets(source);
        }
        let files = self.queue.selected_files(false, true);
        category
            .targets()
            .iter()
            .copied()
            .filter(|target| {
                if files.is_empty() {
                    return true;
                }
                files
                    .iter()
                    .any(|file| route_for_path(&file.path, *target, Some(category)).is_some())
            })
            .collect()
    }

    /// Запускает операцию после того, как интерфейс подтвердил неизменяемый запрос.
    pub fn start(&mut self, prepared: PreparedOperation) -> io::Result<()> {
        if let Some(reason) = self.block_reason() {
            return Err(invalid(reason));
        }
        if prepared.files.is_empty() {
            return Err(invalid("Нет файлов для обработки"));
        }
        let PreparedOperation { request, files, .. } = prepared;
        let worker_request = request.clone();
        let resources = self.resources.clone();
        let (send, preparation_status) = mpsc::channel();
        let worker = start_operation(move |cancel, emit| {
            if let OperationRequest::Rename(request) = &worker_request {
                return run_rename(request, &files, cancel, emit);
            }
            let installer = match resources.installer() {
                Ok(installer) => installer,
                Err(error) => {
                    return OperationResult {
                        errors: vec![issue(None, error.to_string(), Some(error.kind()))],
                        ..OperationResult::default()
                    };
                }
            };
            let runner = InstallingRunner::new(installer, move |status| {
                let _ = send.send(status);
            });
            run_craft(
                &mut CraftBridge::new(runner),
                &worker_request,
                &files,
                cancel,
                emit,
            )
        })?;
        self.status = "Подготовка операции".into();
        self.progress = Some(0);
        self.last_request = Some(request.clone());
        self.last_result = None;
        self.operation = Some(ActiveOperation {
            worker,
            preparation_status,
            request: Some(request),
            errors: Vec::new(),
        });
        Ok(())
    }

    pub fn manual_rename(&mut self, id: QueueId, name: &str) -> io::Result<()> {
        if let Some(reason) = self.block_reason() {
            return Err(invalid(reason));
        }
        let (warnings, undo) =
            crate::queue::commands::manual_rename_recorded(&mut self.queue, id, name)?;
        for warning in warnings {
            self.log(&warning, "WARNING");
        }
        if !undo.is_empty() {
            self.rename_undo = undo;
            self.status = "Переименовано".into();
            self.log(&self.status, "INFO");
        }
        Ok(())
    }

    pub fn can_undo_rename(&self) -> bool {
        !self.busy() && !self.rename_undo.is_empty()
    }

    pub fn undo_rename(&mut self) -> io::Result<()> {
        if let Some(reason) = self.block_reason() {
            return Err(invalid(reason));
        }
        if self.rename_undo.is_empty() {
            return Err(invalid("Нет переименования для отката"));
        }
        let undo = self.rename_undo.clone();
        let (_, preparation_status) = mpsc::channel();
        let worker = start_operation(move |cancel, emit| run_rename_undo(&undo, cancel, emit))?;
        self.status = "Подготовка отката переименования".into();
        self.progress = Some(0);
        self.last_request = None;
        self.last_result = None;
        self.operation = Some(ActiveOperation {
            worker,
            preparation_status,
            request: None,
            errors: Vec::new(),
        });
        Ok(())
    }

    fn finish_operation(&mut self, mut result: OperationResult) {
        let Some(job) = self.operation.take() else {
            return;
        };
        if job.worker.join().is_err() {
            result.errors.push(issue(
                None,
                "Фоновый поток завершился аварийно".into(),
                None,
            ));
        }
        if result.errors.is_empty() {
            result.errors.extend(
                job.errors
                    .iter()
                    .map(|message| issue(None, message.clone(), None)),
            );
        }
        let outcome = result.outcome();
        let (status, level) = match outcome {
            Outcome::Success => ("успешно завершена", "INFO"),
            Outcome::Warning => ("завершена с предупреждениями", "WARNING"),
            Outcome::Partial => ("часть файлов не обработана", "WARNING"),
            Outcome::Failed => ("не выполнена", "ERROR"),
            Outcome::Cancelled => ("отменена", "INFO"),
        };
        let name = match job.request.as_ref() {
            Some(OperationRequest::Rename(_)) => "Переименование",
            Some(OperationRequest::Convert(_)) => "Конвертация",
            Some(OperationRequest::Compress(_)) => "Сжатие",
            Some(OperationRequest::Merge(_)) => "Объединение",
            None => "Откат переименования",
        };
        let summary = format!("Операция «{name}»: {status}. Новых файлов: {}, обновлено: {}, ошибок: {}, предупреждений: {}.",
            result.new_files.len(), result.updated_files.len(), result.errors.len(), result.warnings.len());
        self.log(&summary, level);
        for (issues, level) in [(&result.errors, "ERROR"), (&result.warnings, "WARNING")] {
            for error in issues {
                let name = error.name.as_deref().unwrap_or("");
                if level == "ERROR" && name.is_empty() && job.errors.contains(&error.message) {
                    continue;
                }
                self.log(
                    &if name.is_empty() {
                        error.message.clone()
                    } else {
                        format!("{name}: {}", error.message)
                    },
                    level,
                );
            }
        }
        let undo = job.request.is_none();
        if undo {
            self.rename_undo.apply_result(&result);
        }
        let merge = matches!(&job.request, Some(OperationRequest::Merge(_)));
        let sample = matches!(&job.request, Some(OperationRequest::Convert(req)) if req.sample);
        let clear = outcome == Outcome::Success
            && !merge
            && !sample
            && self.settings.auto_clear_enabled
            && job.request.as_ref().is_some_and(|request| {
                self.settings.auto_clear_by_operation.get(request.kind())
                    == Some(&Value::Bool(true))
            });
        if clear {
            self.queue.clear();
            self.status = "Операция завершена. Список очищен, файлы на диске сохранены.".into();
        } else {
            for message in self.queue.apply_result(&result, !merge) {
                self.log(&message, "WARNING");
            }
            self.status = if undo {
                result.errors.first().map_or_else(
                    || match outcome {
                        Outcome::Success => "Исходные имена восстановлены".into(),
                        _ => summary,
                    },
                    |error| format!("Откат: {}", error.message),
                )
            } else {
                summary
            };
        }
        self.successful_completion_status =
            (outcome == Outcome::Success && !clear && !undo).then(|| self.status.clone());
        self.progress = None;
        self.last_result = Some(result);
        self.last_request = job.request;
    }

    pub(super) fn poll_operation(&mut self) {
        for _ in 0..128 {
            let Some(job) = self.operation.as_mut() else {
                break;
            };
            while let Ok(status) = job.preparation_status.try_recv() {
                self.status = status;
            }
            match job.worker.events.try_recv() {
                Ok(OperationEvent::Progress(value)) => self.progress = Some(value),
                Ok(OperationEvent::Status(value)) => self.status = value,
                Ok(OperationEvent::RenameRecorded(undo)) => self.rename_undo = undo,
                Ok(OperationEvent::Error(message)) => {
                    job.errors.push(message.clone());
                    self.log(&format!("Критическая ошибка операции: {message}"), "ERROR");
                }
                Ok(OperationEvent::Finished(result)) => {
                    self.finish_operation(result);
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.finish_operation(OperationResult {
                        errors: vec![issue(None, "Поток завершился без результата".into(), None)],
                        ..OperationResult::default()
                    });
                    break;
                }
            }
        }
    }

    /// Восстанавливает запрос повторной попытки по последнему результату.
    pub fn retry(&self) -> io::Result<PreparedOperation> {
        let mut request = self
            .last_request
            .clone()
            .ok_or_else(|| invalid("Нет предыдущей операции"))?;
        let result = self
            .last_result
            .as_ref()
            .ok_or_else(|| invalid("Нет результатов операции"))?;
        if matches!(&request, OperationRequest::Merge(_)) {
            return Err(invalid("Повтор объединения недоступен"));
        }
        let mut paths = Vec::new();
        let mut seen = HashSet::new();
        let mut exports = Vec::new();
        for error in &result.errors {
            if error.retryable == Some(false) {
                continue;
            }
            if let Some(path) = &error.path {
                if seen.insert(normalized_path_key(path)?) {
                    paths.push(path.clone());
                }
            }
            if let Some(progress) = &error.page_export {
                exports.push(progress.clone());
            }
        }
        match &mut request {
            OperationRequest::Rename(req) => {
                *req = req.for_retry(&paths);
                paths = req.pairs.iter().map(|(path, _)| path.clone()).collect();
            }
            OperationRequest::Convert(req) => req.page_exports = exports,
            _ => {}
        }
        let files = paths
            .iter()
            .map(|path| read_file_item(path, true).map(|item| OperationFile::from(&item)))
            .collect::<io::Result<Vec<_>>>()?;
        if files.is_empty() {
            return Err(invalid("Нет файлов для повтора"));
        }
        Ok(PreparedOperation {
            request,
            files,
            hidden_checked: 0,
        })
    }
}

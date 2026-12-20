//! Применение итогов к очереди, журналу и следующей попытке.

use super::super::{invalid, Controller};
use super::PreparedOperation;
use multifora_core::{
    files::OperationFile,
    operations::{OperationRequest, OperationResult, Outcome},
};
use multifora_platform::{
    filesystem::{metadata::read_file_item, paths::normalized_path_key},
    worker::issue,
};
use std::{collections::HashSet, io, sync::Arc};

impl Controller {
    pub(super) fn finish_operation(&mut self, mut result: OperationResult) {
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
        let name = match job.request.as_deref() {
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
                if name.is_empty() {
                    self.log(&error.message, level);
                } else {
                    self.log(&format!("{name}: {}", error.message), level);
                }
            }
        }
        let undo = job.request.is_none();
        if undo {
            self.rename_undo.apply_result(&result);
        }
        let merge = matches!(job.request.as_deref(), Some(OperationRequest::Merge(_)));
        let sample =
            matches!(job.request.as_deref(), Some(OperationRequest::Convert(req)) if req.sample);
        let clear = outcome == Outcome::Success
            && !merge
            && !sample
            && self.settings.auto_clear_enabled
            && job
                .request
                .as_ref()
                .is_some_and(|request| self.settings.auto_clear_for(request.kind()));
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
        self.last_request = job.request.map(Arc::unwrap_or_clone);
    }

    /// Восстанавливает запрос повторной попытки по последнему результату.
    pub fn retry(&self) -> io::Result<PreparedOperation> {
        if self.operating() {
            return Err(invalid("Дождитесь завершения текущей операции"));
        }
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

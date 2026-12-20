//! Запуск и опрос фоновых операций, ручное переименование и откат.

use super::super::{invalid, Controller};
use super::{preparation::SourceRevisions, ActiveOperation, ConfirmedOperation, PreparedOperation};
use multifora_core::{
    operations::{OperationRequest, OperationResult},
    queue::QueueId,
};
use multifora_platform::{
    craft::{run_craft_with_recovery, CraftBridge, InstallingRunner},
    worker::{
        issue, run_rename_undo_with_recovery, run_rename_verified, start_operation, OperationEvent,
    },
};
use std::{
    io,
    sync::{
        mpsc::{self, TryRecvError},
        Arc,
    },
};

impl Controller {
    /// Запускает операцию после того, как интерфейс подтвердил неизменяемый запрос.
    pub fn start(&mut self, prepared: PreparedOperation) -> io::Result<()> {
        self.start_confirmed(ConfirmedOperation::capture(prepared)?)
    }

    pub fn start_confirmed(&mut self, confirmed: ConfirmedOperation) -> io::Result<()> {
        let ConfirmedOperation { prepared, sources } = confirmed;
        if let Some(reason) = self.block_reason() {
            return Err(invalid(reason));
        }
        if prepared.files.is_empty() {
            return Err(invalid("Нет файлов для обработки"));
        }
        let PreparedOperation { request, files, .. } = prepared;
        let request = Arc::new(request);
        let worker_request = Arc::clone(&request);
        let resources = self.resources.clone();
        let recovery = self.profile.rename_recovery_directory();
        let (send, preparation_status) = mpsc::sync_channel(32);
        let worker = start_operation(move |cancel, emit| {
            if let Err(error) = sources.verify() {
                return OperationResult {
                    errors: vec![issue(None, error.to_string(), Some(error.kind()))],
                    ..OperationResult::default()
                };
            }
            if let OperationRequest::Rename(request) = worker_request.as_ref() {
                let expected = match sources {
                    SourceRevisions::Rename(revisions) => revisions
                        .into_iter()
                        .map(|(_, identity)| Some(identity))
                        .collect(),
                    _ => Vec::new(),
                };
                return run_rename_verified(
                    request,
                    &files,
                    &expected,
                    cancel,
                    Some(&recovery),
                    emit,
                );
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
                let _ = send.try_send(status);
            });
            let revisions = match sources {
                SourceRevisions::Replace(revisions) => revisions.into_iter().collect(),
                _ => std::collections::HashMap::new(),
            };
            run_craft_with_recovery(
                &mut CraftBridge::new(runner),
                &worker_request,
                &files,
                &revisions,
                Some(&recovery),
                cancel,
                emit,
            )
        })?;
        self.status = "Подготовка операции".into();
        self.progress = Some(0);
        self.last_request = Some(request.as_ref().clone());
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
        let recovery = self.profile.rename_recovery_directory();
        let worker = start_operation(move |cancel, emit| {
            run_rename_undo_with_recovery(&undo, cancel, Some(&recovery), emit)
        })?;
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

    pub(in crate::controller) fn poll_operation(&mut self) {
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
}

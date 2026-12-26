use std::{
    io,
    path::PathBuf,
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
};

use multifora_platform::worker::{start_scan, ScanEvent, ScanReport, ScanRequest, Worker};

use super::Controller;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderMode {
    Folder,
    Contents,
    Tree,
    SkipFolders,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ImportSummary {
    pub added: usize,
    pub duplicates: usize,
    pub unsupported: usize,
    pub unavailable: usize,
    pub cancelled: bool,
}
impl ImportSummary {
    pub fn text(self) -> String {
        format!(
            "Добавлено {} · Уже в очереди {} · Неподдерживаемых {} · Недоступных {}{}",
            self.added,
            self.duplicates,
            self.unsupported,
            self.unavailable,
            if self.cancelled {
                " · Отменено"
            } else {
                ""
            }
        )
    }
}

pub(super) struct ImportJob {
    pub(super) worker: Worker<ScanEvent>,
    summary: ImportSummary,
    receipt: Option<SyncSender<bool>>,
}

impl Controller {
    pub fn import(&mut self, paths: Vec<PathBuf>, mode: FolderMode) -> io::Result<()> {
        if paths.is_empty() {
            return Ok(());
        }
        if self.busy() {
            self.pending_imports.push_back((paths, mode));
            self.status = "Новый набор файлов поставлен в очередь добавления.".into();
            return Ok(());
        }
        self.start_import(paths, mode, None)
    }

    /// Подтверждает заявку только после обработки её фонового отчёта.
    pub fn import_with_receipt(
        &mut self,
        paths: Vec<PathBuf>,
        mode: FolderMode,
    ) -> io::Result<Receiver<bool>> {
        if self.busy() || paths.is_empty() {
            return Err(io::Error::other("Невозможно начать импорт из Проводника"));
        }
        let (receipt, result) = mpsc::sync_channel(1);
        self.start_import(paths, mode, Some(receipt))?;
        Ok(result)
    }

    fn start_import(
        &mut self,
        paths: Vec<PathBuf>,
        mode: FolderMode,
        receipt: Option<SyncSender<bool>>,
    ) -> io::Result<()> {
        let request = ScanRequest::Import {
            paths,
            existing: self.queue.keys().clone(),
            allow_directories: matches!(mode, FolderMode::Folder | FolderMode::Tree),
            expand_directories: matches!(mode, FolderMode::Contents | FolderMode::Tree),
        };
        let worker = start_scan(request, 128)?;
        self.status = "Чтение метаданных файлов".into();
        self.scan = Some(ImportJob {
            worker,
            summary: ImportSummary::default(),
            receipt,
        });
        Ok(())
    }

    fn finish_import(&mut self, report: Option<ScanReport>) {
        let Some(mut job) = self.scan.take() else {
            return;
        };
        let reported = report.is_some();
        if let Some(report) = report {
            job.summary.duplicates += report.duplicates;
            job.summary.unsupported += report.unsupported_paths.len();
            job.summary.unavailable += report.errors.len();
            job.summary.cancelled = report.cancelled;
            for (path, error) in report.errors {
                self.log(
                    &format!("Не удалось добавить {}: {error}", path.display()),
                    "WARNING",
                );
            }
        } else {
            job.summary.cancelled = job.worker.cancellation.is_cancelled();
            if !job.summary.cancelled {
                job.summary.unavailable += 1;
                self.log("Поток чтения метаданных завершился без отчёта", "ERROR");
            }
        }
        let joined = job.worker.join().is_ok();
        if !joined {
            self.log("Ошибка фонового потока чтения", "ERROR");
        }
        self.queue.apply_sort();
        let summary = job.summary.text();
        self.log(&summary, "INFO");
        self.status = if job.summary.duplicates > 0
            || job.summary.unsupported > 0
            || job.summary.unavailable > 0
            || job.summary.cancelled
        {
            summary
        } else {
            String::new()
        };
        self.last_import = Some(job.summary);
        if let Some(receipt) = job.receipt {
            let _ = receipt
                .send(reported && joined && !job.summary.cancelled && job.summary.unavailable == 0);
        }
    }

    pub(super) fn poll_import(&mut self) {
        // Ограничиваем работу за кадр, чтобы большие очереди не блокировали интерфейс.
        for _ in 0..8 {
            let Some(job) = self.scan.as_mut() else {
                break;
            };
            match job.worker.events.try_recv() {
                Ok(ScanEvent::Batch(items)) => {
                    for item in items {
                        match self.queue.append(item) {
                            Ok(Some(_)) => job.summary.added += 1,
                            Ok(None) => job.summary.duplicates += 1,
                            Err(_) => job.summary.unavailable += 1,
                        }
                    }
                    self.status = format!("Прочитаны метаданные: {} файлов", job.summary.added);
                }
                Ok(ScanEvent::Finished(report)) => {
                    self.finish_import(Some(report));
                    break;
                }
                Err(TryRecvError::Disconnected) => {
                    self.finish_import(None);
                    break;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
    }
}

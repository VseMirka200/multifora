use std::{io, path::PathBuf, sync::mpsc::TryRecvError};

use multifora_core::files::formats::{extension, known_extensions};
use multifora_platform::{
    filesystem::paths::normalized_path_key,
    worker::{start_scan, ScanEvent, ScanReport, ScanRequest, Worker},
};

use super::Controller;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderMode {
    Folder,
    Contents,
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
        let mut summary = ImportSummary::default();
        let classified = paths
            .into_iter()
            .map(|path| {
                let directory = path.is_dir();
                (path, directory)
            })
            .collect::<Vec<_>>();
        let mut existing = self.queue.keys().clone();
        let request = if mode == FolderMode::Contents {
            ScanRequest::Contents {
                entries: classified,
                existing,
            }
        } else {
            let extensions = known_extensions();
            let mut candidates = Vec::new();
            for (path, directory) in classified {
                if directory && mode != FolderMode::Folder {
                    continue;
                }
                let key = match normalized_path_key(&path) {
                    Ok(key) => key,
                    Err(error) => {
                        summary.unavailable += 1;
                        self.log(&format!("{}: {error}", path.display()), "WARNING");
                        continue;
                    }
                };
                if existing.contains(&key) {
                    summary.duplicates += 1;
                    continue;
                }
                if !directory
                    && !extension(&path)
                        .is_some_and(|ext| extensions.contains(ext.to_ascii_lowercase().as_str()))
                {
                    summary.unsupported += 1;
                    continue;
                }
                existing.insert(key);
                candidates.push(path);
            }
            if candidates.is_empty() {
                self.status = summary.text();
                self.last_import = Some(summary);
                return Ok(());
            }
            ScanRequest::Paths(candidates)
        };
        let worker = start_scan(request, 128)?;
        self.status = "Чтение метаданных файлов".into();
        self.scan = Some(ImportJob { worker, summary });
        Ok(())
    }

    fn finish_import(&mut self, report: Option<ScanReport>) {
        let Some(mut job) = self.scan.take() else {
            return;
        };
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
        if job.worker.join().is_err() {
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

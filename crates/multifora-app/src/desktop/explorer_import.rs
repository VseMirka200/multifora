use std::{
    collections::HashSet,
    io,
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, Instant},
};

use multifora_core::files::natural_sort_key;
use multifora_platform::ipc::{enqueue_files, read_queued_files_excluding, QueuedImport};

use super::Desktop;

const IMPORT_DELAY: Duration = Duration::from_millis(350);
const QUEUE_POLL_INTERVAL: Duration = Duration::from_millis(500);
const QUEUE_BATCH_RECORDS: usize = 16;

enum QueueIo {
    Read(io::Result<QueuedImport>),
    Acknowledged {
        records: Vec<PathBuf>,
        errors: Vec<io::Error>,
    },
}

#[derive(Default)]
pub(super) struct ExplorerImport {
    paths: Vec<PathBuf>,
    deadline: Option<Instant>,
    queued: Option<QueuedImport>,
    receipt: Option<Receiver<bool>>,
    queue_io: Option<Receiver<QueueIo>>,
    deferred: HashSet<PathBuf>,
}

impl ExplorerImport {
    pub(super) fn extend(&mut self, paths: Vec<PathBuf>, now: Instant) {
        if !paths.is_empty() {
            if self.paths.is_empty() {
                self.paths = paths;
            } else {
                self.paths.extend(paths);
            }
            self.deadline = Some(now + IMPORT_DELAY);
        }
    }

    pub(super) fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    pub(super) fn take_ready(&mut self, now: Instant) -> Vec<PathBuf> {
        if self.deadline.is_none_or(|deadline| now < deadline) {
            return Vec::new();
        }
        let mut paths = self.take_pending();
        if let Some(batch) = &self.queued {
            paths.extend(batch.paths.iter().cloned());
        }
        if paths.len() < 2 {
            return paths;
        }
        let mut order: Vec<_> = (0..paths.len()).collect();
        order.sort_by_cached_key(|&index| {
            let path = &paths[index];
            let name = path.file_name().unwrap_or(path.as_os_str());
            (natural_sort_key(&name.to_string_lossy()), path)
        });
        order
            .into_iter()
            .map(|index| std::mem::take(&mut paths[index]))
            .collect()
    }

    pub(super) fn take_pending(&mut self) -> Vec<PathBuf> {
        self.deadline = None;
        std::mem::take(&mut self.paths)
    }

    pub(super) fn set_receipt(&mut self, receipt: Receiver<bool>) {
        self.receipt = Some(receipt);
    }

    fn receipt_result(&mut self) -> Option<bool> {
        let result = match self.receipt.as_ref()?.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Disconnected) => false,
            Err(TryRecvError::Empty) => return None,
        };
        self.receipt = None;
        Some(result)
    }

    pub(super) fn defer(&mut self) {
        if let Some(batch) = self.queued.take() {
            self.deferred.extend(batch.records().iter().cloned());
        }
    }

    fn acknowledge(&mut self, batch: QueuedImport) -> io::Result<()> {
        let records = batch.records().to_vec();
        self.deferred.extend(records.iter().cloned());
        self.start_io(move || QueueIo::Acknowledged {
            records,
            errors: batch.acknowledge(),
        })
    }

    pub(super) fn acknowledge_queued(&mut self) -> io::Result<()> {
        if let Some(batch) = self.queued.take() {
            self.acknowledge(batch)?;
        }
        Ok(())
    }

    pub(super) fn working(&self) -> bool {
        self.queue_io.is_some()
    }

    fn start_io(&mut self, action: impl FnOnce() -> QueueIo + Send + 'static) -> io::Result<()> {
        let (sender, events) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("multifora-explorer-queue".into())
            .spawn(move || {
                let _ = sender.send(action());
            })?;
        self.queue_io = Some(events);
        Ok(())
    }

    fn poll_io(&mut self) -> Option<QueueIo> {
        let event = match self.queue_io.as_ref()?.try_recv() {
            Ok(event) => event,
            Err(TryRecvError::Disconnected) => {
                QueueIo::Read(Err(io::Error::other("Поток очереди Проводника прерван")))
            }
            Err(TryRecvError::Empty) => return None,
        };
        self.queue_io = None;
        Some(event)
    }
}

impl Desktop {
    pub(super) fn poll_explorer_import(&mut self) {
        let now = Instant::now();
        let mut paths = Vec::new();
        if let Some(server) = &self.server {
            paths.extend(server.files.try_iter().flatten());
            for error in server.errors.try_iter() {
                self.app.log(&error, "WARNING");
            }
        }

        self.explorer_import.extend(paths, now);
        let import = &mut self.explorer_import;
        if let Some(completed) = import.receipt_result() {
            if completed {
                if let Err(error) = import.acknowledge_queued() {
                    self.app.log(&error.to_string(), "WARNING");
                }
            } else {
                import.defer();
                self.app.status = "Импорт прерван. Заявка сохранена для следующего запуска.".into();
                self.app.log(&self.app.status, "WARNING");
            }
        }
        if let Some(event) = import.poll_io() {
            match event {
                QueueIo::Read(Ok(mut batch)) => {
                    for error in batch.errors.drain(..) {
                        self.app.log(&error.to_string(), "WARNING");
                    }
                    if !batch.is_empty() && batch.paths.is_empty() {
                        if let Err(error) = import.acknowledge(batch) {
                            self.app.log(&error.to_string(), "WARNING");
                        }
                    } else if !batch.is_empty() {
                        import.queued = Some(batch);
                        import.deadline.get_or_insert(now + IMPORT_DELAY);
                    }
                }
                QueueIo::Read(Err(error)) => self.app.log(&error.to_string(), "WARNING"),
                QueueIo::Acknowledged { records, errors } => {
                    if errors.is_empty() {
                        for record in records {
                            import.deferred.remove(&record);
                        }
                    } else {
                        for error in errors {
                            self.app.log(&error.to_string(), "WARNING");
                        }
                    }
                }
            }
        }
        if self.dialog.is_some()
            || self.app.busy()
            || self.path_intake.busy()
            || import.receipt.is_some()
            || import.queue_io.is_some()
        {
            return;
        }
        let ready = import.deadline().is_some_and(|at| now >= at);
        if !ready && import.queued.is_none() && now >= self.next_queue_poll {
            self.next_queue_poll = now + QUEUE_POLL_INTERVAL;
            let profile = self.app.profile.clone();
            let deferred = import.deferred.clone();
            if let Err(error) = import.start_io(move || {
                QueueIo::Read(read_queued_files_excluding(
                    &profile,
                    QUEUE_BATCH_RECORDS,
                    &deferred,
                ))
            }) {
                self.app.log(&error.to_string(), "WARNING");
            } else {
                return;
            }
        }
        if ready {
            let paths = import.take_ready(now);
            self.path_intake
                .submit_batch(paths, import.queued.is_some());
        }
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        let mut paths = self.explorer_import.take_pending();
        paths.extend(self.path_intake.take_pending());
        if let Some(batch) = &self.explorer_import.queued {
            let persisted: std::collections::HashSet<_> = batch.paths.iter().collect();
            paths.retain(|path| !persisted.contains(path));
        }
        if let Some(server) = &mut self.server {
            server.stop_persistent();
            paths.extend(server.files.try_iter().flatten());
        }
        if let Err(error) = enqueue_files(&self.app.profile, &paths) {
            self.app.log(&error.to_string(), "WARNING");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Проверяет сохранение только недоставленного пакета импорта до следующего запуска.
    #[test]
    fn disconnected_import_retains_only_its_batch_for_the_next_launch() {
        let scratch =
            multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
        let profile = multifora_platform::profile::Profile::from_home(scratch.path());
        let first = scratch.path().join("first.pdf");
        let second = scratch.path().join("second.pdf");
        enqueue_files(&profile, std::slice::from_ref(&first)).unwrap();
        let mut import = ExplorerImport {
            queued: Some(read_queued_files_excluding(&profile, 1, &HashSet::new()).unwrap()),
            ..Default::default()
        };
        let (sender, receipt) = mpsc::sync_channel(1);
        import.set_receipt(receipt);
        assert_eq!(import.receipt_result(), None);
        drop(sender);
        assert_eq!(import.receipt_result(), Some(false));
        import.defer();
        enqueue_files(&profile, std::slice::from_ref(&second)).unwrap();
        let available = read_queued_files_excluding(&profile, 16, &import.deferred).unwrap();
        assert_eq!(available.paths, [second]);
        assert!(available.acknowledge().is_empty());
        let remaining = read_queued_files_excluding(&profile, 16, &HashSet::new()).unwrap();
        assert_eq!(remaining.paths, [first]);
    }
    // Проверяет передачу одного пути с использованием исходного буфера.
    #[test]
    fn dispatches_a_single_path_using_the_original_buffer() {
        let mut import = ExplorerImport::default();
        let start = Instant::now();
        let paths = vec![PathBuf::from("отчёт.pdf")];
        let allocation = paths.as_ptr();
        import.extend(paths, start);
        assert!(import.take_ready(start).is_empty());

        let ready = import.take_ready(start + IMPORT_DELAY);
        assert_eq!(ready, [PathBuf::from("отчёт.pdf")]);
        assert_eq!(ready.as_ptr(), allocation);
        assert!(import.take_ready(start + IMPORT_DELAY).is_empty());
    }

    // Проверяет общую сортировку путей, переданных при запуске и в последующих сообщениях.
    #[test]
    fn sorts_paths_received_at_startup_and_in_later_messages_as_one_group() {
        let mut import = ExplorerImport::default();
        let start = Instant::now();
        import.extend(vec!["лист10.pdf".into()], start);
        import.extend(vec!["Лист2.pdf".into()], start + Duration::from_millis(100));
        import.extend(vec!["лист1.pdf".into()], start + Duration::from_millis(300));
        assert!(import.take_ready(start + IMPORT_DELAY).is_empty());
        assert_eq!(
            import.take_ready(start + Duration::from_millis(300) + IMPORT_DELAY),
            ["лист1.pdf", "Лист2.pdf", "лист10.pdf"].map(PathBuf::from)
        );
        assert!(import.deadline().is_none());
    }
}

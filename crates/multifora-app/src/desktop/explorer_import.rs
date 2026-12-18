use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use multifora_core::files::natural_sort_key;
use multifora_platform::ipc::{drain_queued_files, enqueue_files};

use super::Desktop;

const IMPORT_DELAY: Duration = Duration::from_millis(350);
const QUEUE_POLL_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Default)]
pub(super) struct ExplorerImport {
    paths: Vec<PathBuf>,
    deadline: Option<Instant>,
}

impl ExplorerImport {
    pub(super) fn extend(&mut self, paths: Vec<PathBuf>, now: Instant) {
        if !paths.is_empty() {
            self.paths.extend(paths);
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
        paths.sort_by_cached_key(|path| {
            let name = path.file_name().unwrap_or(path.as_os_str());
            (natural_sort_key(&name.to_string_lossy()), path.clone())
        });
        paths
    }

    pub(super) fn take_pending(&mut self) -> Vec<PathBuf> {
        self.deadline = None;
        std::mem::take(&mut self.paths)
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

        let ready = self.explorer_import.deadline().is_some_and(|at| now >= at);
        if self.dialog.is_none() && (now >= self.next_queue_poll || ready) {
            self.next_queue_poll = now + QUEUE_POLL_INTERVAL;
            match drain_queued_files(&self.app.profile) {
                Ok(batch) => {
                    paths.extend(batch.paths);
                    for error in batch.errors {
                        self.app.log(&error.to_string(), "WARNING");
                    }
                }
                Err(error) => self.app.log(&error.to_string(), "WARNING"),
            }
        }
        self.explorer_import.extend(paths, now);
        if self.dialog.is_none() {
            let paths = self.explorer_import.take_ready(now);
            self.receive_paths(paths);
        }
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        let mut paths = self.explorer_import.take_pending();
        if let Some(server) = &mut self.server {
            server.close();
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

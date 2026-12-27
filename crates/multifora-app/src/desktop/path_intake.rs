//! Проверка папок, переданных перетаскиванием или из Проводника.

use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        mpsc::{self, Receiver, TryRecvError},
        Arc,
    },
    thread,
};

#[derive(Default)]
pub(super) struct PathIntake {
    pending: VecDeque<(Arc<Vec<PathBuf>>, bool)>,
    probe: Option<Receiver<PathKinds>>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct PathKinds {
    pub(super) folders: bool,
    pub(super) files: bool,
}

impl PathKinds {
    fn inspect(paths: &[PathBuf]) -> Self {
        let mut kinds = Self::default();
        for path in paths {
            if path.is_dir() {
                kinds.folders = true;
            } else {
                kinds.files = true;
            }
            if kinds.folders && kinds.files {
                break;
            }
        }
        kinds
    }
}

impl PathIntake {
    pub(super) fn submit(&mut self, paths: Vec<PathBuf>) {
        self.submit_batch(paths, false);
    }

    pub(super) fn submit_batch(&mut self, paths: Vec<PathBuf>, explorer: bool) {
        if !paths.is_empty() {
            self.pending.push_back((Arc::new(paths), explorer));
        }
    }

    pub(super) fn busy(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Выдаёт очередной проверенный пакет в порядке поступления.
    pub(super) fn poll(&mut self) -> Option<(Vec<PathBuf>, PathKinds, bool)> {
        let (paths, _) = self.pending.front()?;
        let kinds = if let Some(probe) = &self.probe {
            match probe.try_recv() {
                Ok(kinds) => kinds,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => PathKinds::inspect(paths),
            }
        } else {
            let checked = paths.clone();
            let (sender, probe) = mpsc::sync_channel(1);
            if thread::Builder::new()
                .name("multifora-import-paths".into())
                .spawn(move || {
                    let kinds = PathKinds::inspect(&checked);
                    drop(checked);
                    let _ = sender.send(kinds);
                })
                .is_ok()
            {
                self.probe = Some(probe);
                return None;
            }
            PathKinds::inspect(paths)
        };
        self.probe = None;
        self.pending
            .pop_front()
            .map(|(paths, explorer)| (Arc::unwrap_or_clone(paths), kinds, explorer))
    }

    #[cfg(windows)]
    pub(super) fn take_pending(&mut self) -> impl Iterator<Item = PathBuf> {
        std::mem::take(&mut self.pending)
            .into_iter()
            .flat_map(|(paths, _)| Arc::unwrap_or_clone(paths))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use multifora_platform::filesystem::ScratchDir;
    use std::{
        fs,
        time::{Duration, Instant},
    };

    // Проверяет выдачу обработанных пакетов в порядке их отправки.
    #[test]
    fn returns_inspected_batches_in_submission_order() {
        let scratch = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let file = scratch.path().join("отчёт.pdf");
        fs::write(&file, b"example").unwrap();
        let mut intake = PathIntake::default();
        intake.submit(vec![file.clone()]);
        intake.submit_batch(vec![scratch.path().into()], true);

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut batches = Vec::new();
        while intake.busy() && Instant::now() < deadline {
            if let Some(batch) = intake.poll() {
                batches.push(batch);
            } else {
                thread::sleep(Duration::from_millis(1));
            }
        }
        assert_eq!(
            batches,
            [
                (
                    vec![file],
                    PathKinds {
                        folders: false,
                        files: true
                    },
                    false
                ),
                (
                    vec![scratch.path().into()],
                    PathKinds {
                        folders: true,
                        files: false
                    },
                    true
                )
            ]
        );
        assert!(!intake.busy());
    }
}

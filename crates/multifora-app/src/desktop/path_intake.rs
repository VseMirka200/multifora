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
    probe: Option<Receiver<bool>>,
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

    pub(super) fn poll(&mut self) -> Option<(Vec<PathBuf>, bool, bool)> {
        let (paths, _) = self.pending.front()?;
        if let Some(probe) = &self.probe {
            let directories = match probe.try_recv() {
                Ok(directories) => directories,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => paths.iter().any(|path| path.is_dir()),
            };
            self.probe = None;
            return self
                .pending
                .pop_front()
                .map(|(paths, explorer)| (Arc::unwrap_or_clone(paths), directories, explorer));
        }
        let checked = paths.clone();
        let (sender, probe) = mpsc::sync_channel(1);
        if thread::Builder::new()
            .name("multifora-import-paths".into())
            .spawn(move || {
                let directories = checked.iter().any(|path| path.is_dir());
                drop(checked);
                let _ = sender.send(directories);
            })
            .is_ok()
        {
            self.probe = Some(probe);
            return None;
        }
        let directories = paths.iter().any(|path| path.is_dir());
        self.pending
            .pop_front()
            .map(|(paths, explorer)| (Arc::unwrap_or_clone(paths), directories, explorer))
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
                (vec![file], false, false),
                (vec![scratch.path().into()], true, true)
            ]
        );
        assert!(!intake.busy());
    }
}

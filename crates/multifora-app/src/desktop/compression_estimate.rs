//! Фоновая оценка размера с теми же настройками, что и у операции сжатия.

use super::Desktop;
use multifora_app::{
    controller::Resources,
    queue::{Page, Queue},
};
use multifora_core::{
    files::{FileItem, OperationFile},
    formats::CompressionKind,
    operations::CompressionRequest,
    queue::QueueId,
};
use multifora_platform::{
    craft::{measure_compression, CraftBridge, InstallingRunner},
    worker::Cancellation,
};
use std::{
    collections::HashMap,
    io,
    path::PathBuf,
    sync::{
        mpsc::{self, Receiver, TryRecvError},
        Arc,
    },
    thread,
};

type Preset = (CompressionKind, usize);
type Measurement = Result<(u64, u64), String>;
type PendingFile = (QueueId, u64, OperationFile);

struct Entry {
    path: PathBuf,
    queued_size: u64,
    value: Measurement,
}

impl Entry {
    fn matches(&self, item: &FileItem) -> bool {
        self.path == item.path && self.queued_size == item.size
    }
}

#[derive(Default)]
pub(super) struct Estimates {
    preset: Option<Preset>,
    scanned: Option<Arc<[QueueId]>>,
    entries: HashMap<QueueId, Entry>,
    task: Option<Task>,
}

struct Task {
    cancellation: Cancellation,
    events: Receiver<(QueueId, Entry)>,
}

impl Drop for Task {
    fn drop(&mut self) {
        self.cancellation.cancel();
    }
}

impl Desktop {
    pub(super) fn update_compression_estimates(&mut self) {
        if self.app.queue.filter.page != Page::Compress
            || self.settings
            || self.help
            || self.app.busy()
            || self.dialog.is_some()
            || self.closing
        {
            self.compression_estimates.cancel();
            return;
        }

        let preset = (self.compression_kind, self.compression_preset);
        let files = self.compression_estimates.pending(preset, &self.app.queue);
        if !files.is_empty() {
            let request = self.compression();
            if let Err(error) =
                self.compression_estimates
                    .start(self.app.resources.clone(), request, files)
            {
                self.app.status = format!("Не удалось запустить оценку сжатия: {error}");
            }
        }
    }
}

impl Estimates {
    fn pending(&mut self, preset: Preset, queue: &Queue) -> Vec<PendingFile> {
        if self.preset != Some(preset) {
            self.cancel();
            self.preset = Some(preset);
            self.scanned = None;
            self.entries.clear();
        }
        if queue.rows().is_empty() {
            self.cancel();
            self.scanned = None;
            self.entries.clear();
            return Vec::new();
        }
        self.poll();
        if self.busy() {
            return Vec::new();
        }
        let revision = queue.visible_rows(false);
        if self
            .scanned
            .as_ref()
            .is_some_and(|previous| Arc::ptr_eq(previous, &revision))
        {
            return Vec::new();
        }
        self.scanned = Some(revision);
        self.entries
            .retain(|&id, entry| queue.row(id).is_some_and(|row| entry.matches(&row.item)));
        queue
            .rows()
            .iter()
            .filter(|row| {
                row.item.is_file
                    && !self.entries.contains_key(&row.id)
                    && preset.0.supports(&row.item.path)
            })
            .map(|row| (row.id, row.item.size, OperationFile::from(&row.item)))
            .collect()
    }

    fn start(
        &mut self,
        resources: Resources,
        request: CompressionRequest,
        files: Vec<PendingFile>,
    ) -> io::Result<()> {
        let cancellation = Cancellation::default();
        let cancel = cancellation.clone();
        let (sender, events) = mpsc::sync_channel(16);
        thread::Builder::new()
            .name("multifora-compression-estimate".into())
            .spawn(move || {
                let mut bridge = resources
                    .installer()
                    .map(|installer| CraftBridge::new(InstallingRunner::new(installer, |_| {})))
                    .map_err(|error| error.to_string());
                for (id, queued_size, file) in files {
                    if cancel.is_cancelled() {
                        break;
                    }
                    let value = match &mut bridge {
                        Ok(bridge) => measure_compression(bridge, &file, &request, &cancel)
                            .map_err(|error| error.to_string()),
                        Err(error) => Err(error.clone()),
                    };
                    let entry = Entry {
                        path: file.path,
                        queued_size,
                        value,
                    };
                    if cancel.is_cancelled() || sender.send((id, entry)).is_err() {
                        break;
                    }
                }
            })?;
        self.task = Some(Task {
            cancellation,
            events,
        });
        Ok(())
    }

    pub(super) fn busy(&self) -> bool {
        self.task.is_some()
    }

    pub(super) fn cancel(&mut self) {
        if self.task.take().is_some() {
            self.scanned = None;
        }
    }

    fn poll(&mut self) {
        let Some(task) = &self.task else {
            return;
        };
        for _ in 0..32 {
            match task.events.try_recv() {
                Ok((id, entry)) => {
                    self.entries.insert(id, entry);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.task = None;
                    break;
                }
            }
        }
    }

    pub(super) fn measurement_for(
        &self,
        preset: Preset,
        id: QueueId,
        item: &FileItem,
    ) -> Option<&Measurement> {
        let entry = self.entries.get(&id)?;
        (self.preset == Some(preset) && entry.matches(item)).then_some(&entry.value)
    }
}

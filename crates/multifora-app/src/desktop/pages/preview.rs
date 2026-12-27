//! Проверка исходных документов, запрос миниатюр и сверка порядка страниц.
use super::{Pages, SourceProbe};
use eframe::egui;
use multifora_app::{
    controller::Controller,
    merge_preview::{start_visible_preview, PageOrder, PreviewEvent, Source},
};
use multifora_core::{formats::supports_merge, merge::PageIndex, queue::QueueId};
use multifora_platform::{craft::InvalidDocx, metadata::file_stamp};
use std::{
    collections::HashSet,
    io,
    path::{Path, PathBuf},
    sync::{
        mpsc::{self, TryRecvError},
        Arc,
    },
    time::{Duration, Instant},
};

impl Pages {
    fn paths<'a>(app: &'a Controller, ids: &'a [QueueId]) -> impl Iterator<Item = &'a Path> {
        ids.iter()
            .filter_map(|&id| app.queue.row(id))
            .filter(|row| supports_merge(&row.item.path))
            .map(|row| row.item.path.as_path())
    }
    pub fn sync(&mut self, app: &Controller, force: bool) {
        if force {
            self.source_probe = None;
            self.next_check = Instant::now() + Duration::from_secs(1);
            let (ids, _) = app.queue.selected_rows(true, true);
            self.update_sources(app, Self::paths(app, &ids).map(Source::read).collect());
            return;
        }
        if let Some(probe) = &self.source_probe {
            let result = match probe.result.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Disconnected) => Err(std::io::Error::other(
                    "Проверка исходных документов прервана",
                )),
                Err(TryRecvError::Empty) => return,
            };
            let (ids, _) = app.queue.selected_rows(true, true);
            let current = Self::paths(app, &ids).eq(probe.paths.iter().map(PathBuf::as_path));
            self.source_probe = None;
            if current {
                self.update_sources(app, result);
            } else {
                self.next_check = Instant::now();
            }
        }
        if Instant::now() < self.next_check {
            return;
        }
        self.next_check = Instant::now() + Duration::from_secs(1);
        let (ids, _) = app.queue.selected_rows(true, true);
        let paths: Arc<[_]> = Self::paths(app, &ids).map(Path::to_owned).collect();
        if paths.is_empty() {
            self.update_sources(app, Ok(Arc::default()));
            return;
        }
        let paths_to_read = paths.clone();
        let (sender, result) = mpsc::sync_channel(1);
        match std::thread::Builder::new()
            .name("multifora-preview-sources".into())
            .spawn(move || {
                let _ = sender.send(
                    paths_to_read
                        .iter()
                        .map(|path| Source::read(path))
                        .collect(),
                );
            }) {
            Ok(_) => self.source_probe = Some(SourceProbe { paths, result }),
            Err(error) => self.update_sources(app, Err(error)),
        }
    }

    fn update_sources(&mut self, app: &Controller, result: std::io::Result<Arc<[Source]>>) {
        let next_check = self.next_check;
        let signature = match result {
            Ok(signature) => signature,
            Err(error) => {
                self.clear();
                self.next_check = next_check;
                self.source_error = true;
                self.error = Some(io::Error::new(
                    error.kind(),
                    format!("Нет доступа к исходным документам: {error}"),
                ));
                return;
            }
        };
        if signature == self.signature && !self.source_error {
            return;
        }
        let changed = signature
            .iter()
            .map(|s| &s.path)
            .eq(self.signature.iter().map(|s| &s.path))
            && (self.changed || !self.order.custom_order().is_empty());
        self.clear();
        self.next_check = next_check;
        self.changed = changed;
        self.signature = signature;
        if self.signature.is_empty() {
            return;
        }
        match start_visible_preview(app.resources.clone(), self.signature.clone()) {
            Ok((job, requests)) => {
                self.job = Some(job);
                self.requests = Some(requests);
            }
            Err(error) => self.error = Some(error),
        }
    }
    pub fn busy(&self) -> bool {
        self.source_probe.is_some()
            || self.job.is_some()
                && (!self.ready
                    || self
                        .requested
                        .iter()
                        .any(|page| !self.thumbnails.contains_key(page)))
    }

    pub fn poll(&mut self) {
        let Some(job) = self.job.as_ref() else {
            return;
        };
        let mut finished = None;
        for _ in 0..12 {
            match job.events.try_recv() {
                Ok(PreviewEvent::Layout(pages)) => {
                    self.order.pages = pages;
                    self.ready = true;
                }
                Ok(PreviewEvent::Page(page)) => {
                    if self.requests.is_none() {
                        self.order.pages.push(page.index);
                    }
                    if self.requests.is_none() || self.requested.contains(&page.index) {
                        self.thumbnails.insert(page.index, page.png);
                    }
                }
                Ok(PreviewEvent::Finished(result)) => {
                    finished = Some(result);
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    finished = Some(Err(io::Error::other("Предпросмотр прерван")));
                    break;
                }
            }
        }
        if let Some(result) = finished {
            self.job = None;
            self.requests = None;
            self.requested.clear();
            if let Err(error) = result {
                if !self.ready {
                    self.thumbnails.clear();
                    self.images.clear();
                    self.order = PageOrder::default();
                }
                self.error = Some(error);
            } else {
                self.ready = !self.order.pages.is_empty();
            }
        }
    }

    pub(super) fn request_visible(&mut self, ctx: &egui::Context, mut visible: HashSet<PageIndex>) {
        let Some(requests) = &self.requests else {
            return;
        };
        if let Some(dragging) = self.dragging {
            visible.insert(dragging);
        }
        if visible == self.requested {
            return;
        }
        let mut missing = visible
            .iter()
            .filter(|page| !self.thumbnails.contains_key(page))
            .copied()
            .collect::<Vec<_>>();
        missing.sort_unstable();
        if requests.try_send(missing).is_ok() {
            self.requested = visible;
            self.thumbnails
                .retain(|page, _| self.requested.contains(page));
        } else {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }

    pub(super) fn image(
        &mut self,
        ctx: &egui::Context,
        page: PageIndex,
    ) -> Option<&egui::TextureHandle> {
        match self.images.entry(page) {
            std::collections::hash_map::Entry::Occupied(entry) => Some(entry.into_mut()),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let bytes = self.thumbnails.get(&page)?;
                let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
                    .ok()?
                    .into_rgba8();
                let pixels = egui::ColorImage::from_rgba_unmultiplied(
                    [image.width() as usize, image.height() as usize],
                    image.as_raw(),
                );
                Some(entry.insert(ctx.load_texture(
                    format!("merge-{page:?}"),
                    pixels,
                    egui::TextureOptions::LINEAR,
                )))
            }
        }
    }
    pub(in crate::desktop) fn source_problem(&self) -> Option<&io::Error> {
        self.error.as_ref().filter(|error| {
            self.source_error || error.get_ref().is_some_and(|e| e.is::<InvalidDocx>())
        })
    }

    pub fn order_for(&self, app: &Controller) -> Result<Vec<PageIndex>, String> {
        if let Some(error) = self.source_problem() {
            return Err(error.to_string());
        }
        let (ids, _) = app.queue.selected_rows(true, true);
        let mut sources = self.signature.iter();
        let mut unchanged = true;
        for path in Self::paths(app, &ids) {
            let stamp = file_stamp(path).map_err(|error| error.to_string())?;
            unchanged &= sources
                .next()
                .is_some_and(|source| source.path == path && source.stamp == stamp);
        }
        if !unchanged || sources.next().is_some() {
            return Err("Исходные файлы изменились. Обновите предпросмотр.".into());
        }
        if self.changed && !self.ready && self.job.is_some() {
            return Err("Дождитесь обновления предпросмотра.".into());
        }
        if self.ready {
            Ok(self.order.custom_order())
        } else {
            Ok(Vec::new())
        }
    }
    pub fn matches_plan(&self, plan: &multifora_core::merge::MergePlan) -> bool {
        self.signature.iter().map(|s| &s.path).eq(plan.paths.iter())
            && self
                .signature
                .iter()
                .map(|s| &s.stamp)
                .eq(plan.source_stamps.iter())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use multifora_app::{controller::Resources, merge_preview::sources, queue::Page};
    use multifora_platform::{filesystem::ScratchDir, metadata::read_file_item, profile::Profile};
    use std::fs;

    // Проверяет, что отчёт об ошибках объединения включает нечитаемые исходники после изменённого документа.
    #[test]
    fn merge_order_reports_unreadable_sources_even_after_a_changed_document() {
        let scratch = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let root = scratch.path();
        let resources = Resources {
            root: root.into(),
            engine_cache: root.into(),
        };
        let mut app = Controller::open(Profile::from_home(root), resources).unwrap();
        app.queue.filter.page = Page::Merge;
        let paths = [root.join("первый.pdf"), root.join("второй.pdf")];
        for path in &paths {
            fs::write(path, b"example").unwrap();
            app.queue
                .append(read_file_item(path, true).unwrap())
                .unwrap();
        }
        let pages = Pages {
            signature: sources(&paths).unwrap().into(),
            ..Pages::default()
        };
        assert!(pages.order_for(&app).unwrap().is_empty());

        fs::write(&paths[0], b"changed document").unwrap();
        assert!(pages
            .order_for(&app)
            .unwrap_err()
            .contains("Исходные файлы изменились"));
        fs::remove_file(&paths[1]).unwrap();
        let expected = file_stamp(&paths[1]).unwrap_err().to_string();
        assert_eq!(pages.order_for(&app).unwrap_err(), expected);
    }
}

//! Page grid: document signature, asynchronous loading and stable page identity.
use super::motion;
use eframe::egui;
use multifora_app::{
    controller::Controller,
    merge_preview::{sources, start_preview, PageOrder, PreviewEvent, PreviewJob, Source},
};
use multifora_core::{formats::supports_merge, merge::PageIndex};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::mpsc::TryRecvError,
    time::{Duration, Instant},
};

pub struct Pages {
    signature: Vec<Source>,
    order: PageOrder,
    thumbnails: HashMap<PageIndex, Vec<u8>>,
    images: HashMap<PageIndex, egui::TextureHandle>,
    job: Option<PreviewJob>,
    ready: bool,
    error: Option<String>,
    source_error: bool,
    changed: bool,
    next_check: Instant,
    anchor: Option<PageIndex>,
    dragging: Option<PageIndex>,
    moving: Option<PageMove>,
}

struct PageMove {
    from: usize,
    to: usize,
    progress: motion::Motion<f32>,
}

impl PageMove {
    fn previous_index(&self, index: usize) -> usize {
        if index == self.to {
            self.from
        } else if (self.from..self.to).contains(&index) {
            index + 1
        } else if (self.to + 1..=self.from).contains(&index) {
            index - 1
        } else {
            index
        }
    }
}
impl Default for Pages {
    fn default() -> Self {
        Self {
            signature: Vec::new(),
            order: PageOrder::default(),
            thumbnails: HashMap::new(),
            images: HashMap::new(),
            job: None,
            ready: false,
            error: None,
            source_error: false,
            changed: false,
            next_check: Instant::now(),
            anchor: None,
            dragging: None,
            moving: None,
        }
    }
}
impl Pages {
    pub fn clear(&mut self) {
        self.job = None;
        self.signature.clear();
        self.order = PageOrder::default();
        self.thumbnails.clear();
        self.images.clear();
        self.ready = false;
        self.error = None;
        self.source_error = false;
        self.changed = false;
        self.anchor = None;
        self.dragging = None;
        self.moving = None;
        self.next_check = Instant::now();
    }
    fn paths(app: &Controller) -> Vec<PathBuf> {
        app.queue
            .selected_files(true, true)
            .into_iter()
            .filter(|file| supports_merge(&file.path))
            .map(|file| file.path)
            .collect()
    }
    pub fn sync(&mut self, app: &Controller, force: bool) {
        if !force && Instant::now() < self.next_check {
            return;
        }
        self.next_check = Instant::now() + Duration::from_secs(1);
        let paths = Self::paths(app);
        let signature = match sources(&paths) {
            Ok(signature) => signature,
            Err(error) => {
                self.clear();
                self.source_error = true;
                self.error = Some(format!("Нет доступа к исходным документам: {error}"));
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
        self.changed = changed;
        self.signature = signature;
        if self.signature.is_empty() {
            return;
        }
        match start_preview(app.resources.clone(), self.signature.clone()) {
            Ok(job) => self.job = Some(job),
            Err(error) => self.error = Some(error.to_string()),
        }
    }
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    pub fn poll(&mut self) {
        let Some(job) = self.job.as_ref() else {
            return;
        };
        let mut finished = None;
        for _ in 0..12 {
            match job.events.try_recv() {
                Ok(PreviewEvent::Page(page)) => {
                    self.thumbnails.insert(page.index, page.png);
                    self.order.pages.push(page.index);
                }
                Ok(PreviewEvent::Finished(result)) => {
                    finished = Some(result.map_err(|error| error.to_string()));
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    finished = Some(Err("Предпросмотр прерван".into()));
                    break;
                }
            }
        }
        if let Some(result) = finished {
            self.job = None;
            self.ready = result.is_ok() && !self.order.pages.is_empty();
            if let Err(error) = result {
                self.thumbnails.clear();
                self.images.clear();
                self.order = PageOrder::default();
                self.error = Some(error);
            }
        }
    }

    fn image(&mut self, ctx: &egui::Context, page: PageIndex) -> Option<&egui::TextureHandle> {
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
    pub fn order_for(&self, app: &Controller) -> Result<Vec<PageIndex>, String> {
        if self.source_error {
            return Err(self.error.clone().unwrap_or_default());
        }
        let current = sources(&Self::paths(app)).map_err(|error| error.to_string())?;
        if current != self.signature {
            return Err("Исходные файлы изменились. Обновите предпросмотр.".into());
        }
        if self.changed && self.job.is_some() {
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
    pub fn show(&mut self, ui: &mut egui::Ui, app: &Controller) {
        ui.horizontal(|ui| {
            ui.heading("Страницы результата");
            if self.job.is_some() {
                ui.spinner();
                ui.label("Загрузка всех страниц");
            }
            if self.error.is_some()
                && !self.source_error
                && ui.button("Повторить предпросмотр").clicked()
            {
                self.signature.clear();
                self.sync(app, true);
            }
        });
        if let Some(error) = &self.error {
            ui.label(if self.source_error {
                error.clone()
            } else {
                format!("Предпросмотр недоступен. Можно объединить документы целиком. {error}")
            });
        }
        if self.changed {
            ui.colored_label(ui.visuals().warn_fg_color,"Исходные файлы изменились. Проверьте предпросмотр и заново выберите или переставьте страницы.");
        }
        if self.order.pages.is_empty() {
            ui.label("Добавьте PDF или DOCX для объединения.");
            return;
        }
        ui.label("Ctrl или Shift: выбрать несколько страниц. Перетащите карточку или используйте стрелки.");
        ui.add_enabled_ui(self.ready, |ui| {
            let mut move_to = None;
            let mut clicked = None;
            let columns = (ui.available_width() / 260.0).floor().clamp(1.0, 3.0) as usize;
            let width = (ui.available_width() / columns as f32 - 8.0).max(190.0);
            let released = ui.input(|i| i.pointer.any_released());
            let count = self.order.pages.len();
            let now = ui.input(|i| i.time);
            let gap = ui.spacing().item_spacing;
            let remaining = self.moving.as_ref().map_or(0.0, |moving| {
                moving
                    .progress
                    .sample(now, 0.220, motion::ease_out, |from, to, t| {
                        egui::lerp(from..=to, t)
                    })
                    .0
            });
            if remaining > 0.0 {
                ui.ctx().request_repaint();
            } else {
                self.moving = None;
            }
            let slot = |index: usize| {
                egui::vec2(
                    (index % columns) as f32 * (width + gap.x),
                    (index / columns) as f32 * (88.0 + gap.y),
                )
            };
            egui::ScrollArea::vertical()
                .id_salt("merge_pages_scroll")
                .show_rows(ui, 88.0, count.div_ceil(columns), |ui, range| {
                    let start = range.start * columns;
                    let end = (range.end * columns).min(count);
                    let visible = &self.order.pages[start..end];
                    let visible_pages = visible
                        .iter()
                        .copied()
                        .collect::<std::collections::HashSet<_>>();
                    self.images.retain(|page, _| visible_pages.contains(page));
                    for line in range {
                        ui.horizontal(|ui| {
                            for column in 0..columns {
                                let position = line * columns + column;
                                let Some(&page) = self.order.pages.get(position) else {
                                    break;
                                };
                                ui.push_id(page, |ui| {
                                    let (cell, _) = ui.allocate_exact_size(
                                        egui::vec2(width, 88.0),
                                        egui::Sense::hover(),
                                    );
                                    let offset =
                                        self.moving.as_ref().map_or(egui::Vec2::ZERO, |moving| {
                                            (slot(moving.previous_index(position)) - slot(position))
                                                * remaining
                                        });
                                    let mut card = ui.new_child(
                                        egui::UiBuilder::new()
                                            .id_salt("card")
                                            .max_rect(cell.translate(offset))
                                            .layout(egui::Layout::top_down(egui::Align::Min)),
                                    );
                                    let selected = self.order.selected.contains(&page);
                                    let fill = if selected {
                                        ui.visuals().selection.bg_fill
                                    } else {
                                        ui.visuals().widgets.inactive.bg_fill
                                    };
                                    let frame = egui::Frame::new()
                                        .fill(fill)
                                        .stroke(ui.visuals().widgets.inactive.bg_stroke)
                                        .corner_radius(6)
                                        .inner_margin(6);
                                    let response = frame
                                        .show(&mut card, |ui| {
                                            ui.set_width(width - 14.0);
                                            ui.set_min_height(74.0);
                                            ui.horizontal(|ui| {
                                                ui.label((position + 1).to_string());
                                                if let Some(image) = self.image(ui.ctx(), page) {
                                                    ui.add(
                                                        egui::Image::new(image)
                                                            .fit_to_exact_size(egui::vec2(
                                                                52.0, 66.0,
                                                            ))
                                                            .maintain_aspect_ratio(true),
                                                    );
                                                }
                                                ui.vertical(|ui| {
                                                    if let Some(source) = self.signature.get(page.0)
                                                    {
                                                        ui.add(
                                                            egui::Label::new(
                                                                source
                                                                    .path
                                                                    .file_name()
                                                                    .unwrap_or_default()
                                                                    .to_string_lossy(),
                                                            )
                                                            .truncate(),
                                                        )
                                                        .on_hover_text(
                                                            source.path.display().to_string(),
                                                        );
                                                    }
                                                    ui.label(format!("Страница {}", page.1 + 1));
                                                    ui.horizontal(|ui| {
                                                        if ui
                                                            .add_enabled(
                                                                position > 0,
                                                                egui::Button::new("←"),
                                                            )
                                                            .clicked()
                                                        {
                                                            move_to =
                                                                Some((position, position - 1));
                                                        }
                                                        if ui
                                                            .add_enabled(
                                                                position + 1 < count,
                                                                egui::Button::new("→"),
                                                            )
                                                            .clicked()
                                                        {
                                                            move_to =
                                                                Some((position, position + 1));
                                                        }
                                                    });
                                                });
                                            });
                                        })
                                        .response
                                        .interact(egui::Sense::click_and_drag());
                                    if response.clicked() {
                                        clicked = Some(page);
                                    }
                                    if response.drag_started() {
                                        self.dragging = Some(page);
                                    }
                                    if released && response.contains_pointer() {
                                        if let Some(from) = self.dragging.and_then(|id| {
                                            self.order.pages.iter().position(|p| *p == id)
                                        }) {
                                            move_to = Some((from, position));
                                        }
                                    }
                                });
                            }
                        });
                    }
                });
            if released {
                self.dragging = None;
            }
            if let Some(page) = clicked {
                let mods = ui.input(|i| i.modifiers);
                if mods.shift {
                    let start = self
                        .anchor
                        .and_then(|id| self.order.pages.iter().position(|p| *p == id))
                        .unwrap_or(0);
                    let end = self
                        .order
                        .pages
                        .iter()
                        .position(|p| *p == page)
                        .unwrap_or(start);
                    if !mods.command {
                        self.order.selected.clear();
                    }
                    self.order.selected.extend(
                        self.order.pages[start.min(end)..=start.max(end)]
                            .iter()
                            .copied(),
                    );
                } else if mods.command {
                    if !self.order.selected.insert(page) {
                        self.order.selected.remove(&page);
                    }
                    self.anchor = Some(page);
                } else {
                    self.order.selected.clear();
                    self.order.selected.insert(page);
                    self.anchor = Some(page);
                }
            }
            if let Some((from, to)) = move_to {
                if from != to {
                    self.order.move_page(from, to);
                    self.moving = Some(PageMove {
                        from,
                        to,
                        progress: motion::Motion::new(1.0, 0.0, now),
                    });
                    ui.ctx().request_repaint();
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocates_textures_for_visible_rows_and_releases_them_on_close() {
        let ctx = egui::Context::default();
        let mut pages = Pages::default();
        let bytes = include_bytes!("../../../multifora-platform/tests/fixtures/other.png");
        for index in 0..250 {
            let page = (0, index);
            pages.order.pages.push(page);
            pages.thumbnails.insert(page, bytes.to_vec());
        }
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(740.0, 360.0),
            )),
            ..Default::default()
        };
        let root = multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
        let profile = multifora_platform::profile::Profile::from_home(root.path());
        let resources = multifora_app::controller::Resources {
            root: root.path().to_path_buf(),
            engine_cache: root.path().to_path_buf(),
        };
        let app = Controller::open(profile, resources).unwrap();
        let mut output = ctx.run_pass(input, |ctx| {
            ctx.root_ui(|ui| {
                egui::CentralPanel::default().show(ui, |ui| pages.show(ui, &app));
            });
        });
        output.textures_delta.clear();
        assert_eq!(pages.thumbnails.len(), 250);
        assert!(
            (1..=12).contains(&pages.images.len()),
            "{}",
            pages.images.len()
        );
        pages.clear();
        assert!(pages.images.is_empty());
        assert!(pages.thumbnails.is_empty());
    }
}

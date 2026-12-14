//! Page grid: document signature, asynchronous loading and stable page identity.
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
    images: HashMap<PageIndex, egui::TextureHandle>,
    job: Option<PreviewJob>,
    ready: bool,
    error: Option<String>,
    source_error: bool,
    changed: bool,
    next_check: Instant,
    generation: u64,
    anchor: Option<PageIndex>,
    dragging: Option<PageIndex>,
}
impl Default for Pages {
    fn default() -> Self {
        Self {
            signature: Vec::new(),
            order: PageOrder::default(),
            images: HashMap::new(),
            job: None,
            ready: false,
            error: None,
            source_error: false,
            changed: false,
            next_check: Instant::now(),
            generation: 0,
            anchor: None,
            dragging: None,
        }
    }
}
impl Pages {
    pub fn clear(&mut self) {
        self.job = None;
        self.signature.clear();
        self.order = PageOrder::default();
        self.images.clear();
        self.ready = false;
        self.error = None;
        self.source_error = false;
        self.changed = false;
        self.anchor = None;
        self.dragging = None;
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
        self.generation = self.generation.wrapping_add(1);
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

    pub fn poll(&mut self, ctx: &egui::Context) {
        let Some(job) = self.job.as_ref() else {
            return;
        };
        let mut finished = None;
        for _ in 0..12 {
            match job.events.try_recv() {
                Ok(PreviewEvent::Page(page)) => match image::load_from_memory(&page.png) {
                    Ok(image) => {
                        let image = image.to_rgba8();
                        let pixels = egui::ColorImage::from_rgba_unmultiplied(
                            [image.width() as usize, image.height() as usize],
                            image.as_raw(),
                        );
                        let texture = ctx.load_texture(
                            format!("merge-{}-{:?}", self.generation, page.index),
                            pixels,
                            egui::TextureOptions::LINEAR,
                        );
                        self.images.insert(page.index, texture);
                        self.order.pages.push(page.index);
                    }
                    Err(error) => {
                        finished = Some(Err(error.to_string()));
                        break;
                    }
                },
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
                self.images.clear();
                self.order = PageOrder::default();
                self.error = Some(error);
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
            egui::ScrollArea::vertical()
                .id_salt("merge_pages_scroll")
                .show(ui, |ui| {
                    for (line, chunk) in self.order.pages.chunks(columns).enumerate() {
                        ui.horizontal(|ui| {
                            for (column, page) in chunk.iter().copied().enumerate() {
                                let position = line * columns + column;
                                ui.push_id(page, |ui| {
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
                                        .show(ui, |ui| {
                                            ui.set_width(width - 12.0);
                                            ui.horizontal(|ui| {
                                                ui.label((position + 1).to_string());
                                                if let Some(image) = self.images.get(&page) {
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
                                                                position + 1
                                                                    < self.order.pages.len(),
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
                self.order.move_page(from, to);
            }
        });
    }
}

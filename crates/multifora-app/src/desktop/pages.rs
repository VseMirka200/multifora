//! Сетка страниц, фоновая загрузка и устойчивые идентификаторы страниц.
use super::{motion, theme};
use eframe::egui;
use multifora_app::{
    controller::Controller,
    merge_preview::{sources, start_preview, PageOrder, PreviewEvent, PreviewJob, Source},
};
use multifora_core::{formats::supports_merge, merge::PageIndex};
use std::{
    collections::{HashMap, HashSet},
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
}

fn index_before_move(from: usize, to: usize, index: usize) -> usize {
    if index == to {
        from
    } else if (from..to).contains(&index) {
        index + 1
    } else if (to + 1..=from).contains(&index) {
        index - 1
    } else {
        index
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
        }
    }
}
impl Pages {
    pub fn clear(&mut self) {
        *self = Self::default();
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
        let palette = theme::Palette::new(!ui.visuals().dark_mode);
        if !self.ready || !ui.is_enabled() {
            self.dragging = None;
        }
        let can_retry = self.error.is_some() && !self.source_error;
        if self.job.is_some() || can_retry {
            ui.horizontal(|ui| {
                if self.job.is_some() {
                    ui.spinner();
                    ui.label("Загрузка всех страниц");
                }
                if can_retry && ui.button("Повторить предпросмотр").clicked() {
                    self.signature.clear();
                    self.sync(app, true);
                }
            });
        }
        if let Some(error) = &self.error {
            ui.colored_label(
                palette.error,
                if self.source_error {
                    error.clone()
                } else {
                    format!("Предпросмотр недоступен. Можно объединить документы целиком. {error}")
                },
            );
        }
        if self.changed {
            ui.colored_label(ui.visuals().warn_fg_color,"Исходные файлы изменились. Проверьте предпросмотр и заново выберите или переставьте страницы.");
        }
        if self.order.pages.is_empty() {
            ui.label("Добавьте PDF или DOCX для объединения.");
            return;
        }
        ui.add_enabled_ui(self.ready, |ui| {
            let mut clicked = None;
            let gap = ui.spacing().item_spacing;
            let columns = ((ui.available_width() + gap.x) / (220.0 + gap.x))
                .floor()
                .clamp(1.0, 3.0) as usize;
            let width =
                ((ui.available_width() - gap.x * (columns - 1) as f32) / columns as f32).max(1.0);
            const CARD_HEIGHT: f32 = 80.0;
            let (pointer, released, dragging) = ui.input(|i| {
                (
                    i.pointer.interact_pos(),
                    i.pointer.button_released(egui::PointerButton::Primary),
                    i.pointer.primary_down(),
                )
            });
            let count = self.order.pages.len();
            let slot_animation = ui.make_persistent_id("merge_page_slot");
            let slot = |index: usize| {
                egui::vec2(
                    (index % columns) as f32 * (width + gap.x),
                    (index / columns) as f32 * (CARD_HEIGHT + gap.y),
                )
            };
            let dragged = self.dragging.filter(|_| dragging || released);
            let from = dragged.and_then(|page| self.order.pages.iter().position(|&id| id == page));
            let drop_target = egui::ScrollArea::vertical()
                .id_salt("merge_pages_scroll")
                .show_rows(ui, CARD_HEIGHT, count.div_ceil(columns), |ui, range| {
                    let start = range.start * columns;
                    let origin = ui.cursor().min;
                    let drop_target = from.and_then(|from| {
                        let pointer = pointer.filter(|&point| ui.clip_rect().contains(point))?;
                        let relative = pointer - origin;
                        if relative.x < 0.0 || relative.y < 0.0 {
                            return None;
                        }
                        let column = ((relative.x + gap.x / 2.0) / (width + gap.x)) as usize;
                        let line = ((relative.y + gap.y / 2.0) / (CARD_HEIGHT + gap.y)) as usize;
                        if column >= columns || line >= range.len() {
                            return None;
                        }
                        let target = start + line * columns + column;
                        (target < count).then_some((from, target))
                    });
                    let page_at = |position| {
                        drop_target
                            .map_or(position, |(from, to)| index_before_move(from, to, position))
                    };
                    let mut visible_pages = HashSet::new();
                    for line in range {
                        ui.horizontal(|ui| {
                            for column in 0..columns {
                                let position = line * columns + column;
                                if position >= count {
                                    break;
                                }
                                let page = self.order.pages[page_at(position)];
                                ui.push_id(page, |ui| {
                                    let (cell, _) = ui.allocate_exact_size(
                                        egui::vec2(width, CARD_HEIGHT),
                                        egui::Sense::hover(),
                                    );
                                    let target_slot = slot(position);
                                    let animated_slot = motion::target(
                                        ui.ctx(),
                                        slot_animation.with(page),
                                        target_slot,
                                        0.16,
                                        motion::ease_out,
                                        |from, to, t| egui::lerp(from..=to, t),
                                    );
                                    if dragged == Some(page) {
                                        if drop_target.is_some() {
                                            let accent = ui.visuals().selection.stroke.color;
                                            ui.painter().rect_stroke(
                                                cell,
                                                6,
                                                egui::Stroke::new(2.0, accent),
                                                egui::StrokeKind::Inside,
                                            );
                                            ui.painter().text(
                                                cell.center(),
                                                egui::Align2::CENTER_CENTER,
                                                "Вставить сюда",
                                                egui::TextStyle::Small.resolve(ui.style()),
                                                accent,
                                            );
                                        }
                                        return;
                                    }
                                    let card_rect = cell.translate(animated_slot - target_slot);
                                    // show_rows включает запасную строку за краем области прокрутки.
                                    if !ui.is_rect_visible(card_rect) {
                                        return;
                                    }
                                    visible_pages.insert(page);
                                    let mut card = ui.new_child(
                                        egui::UiBuilder::new()
                                            .id_salt("card")
                                            .max_rect(card_rect)
                                            .layout(egui::Layout::top_down(egui::Align::Min)),
                                    );
                                    let (fill, border) = if self.order.selected.contains(&page) {
                                        (palette.selection, palette.accent)
                                    } else {
                                        (palette.surface, palette.border)
                                    };
                                    let frame = egui::Frame::new()
                                        .fill(fill)
                                        .stroke(egui::Stroke::new(1.0, border))
                                        .corner_radius(6)
                                        .inner_margin(5);
                                    let content_size = (cell.size() - frame.total_margin().sum())
                                        .max(egui::vec2(1.0, 0.0));
                                    let response = frame
                                        .show(&mut card, |ui| {
                                            ui.allocate_ui_with_layout(
                                                content_size,
                                                egui::Layout::left_to_right(egui::Align::Center),
                                                |ui| {
                                                    ui.set_min_size(content_size);
                                                    ui.label((position + 1).to_string());
                                                    if let Some(image) = self.image(ui.ctx(), page)
                                                    {
                                                        ui.add(
                                                            egui::Image::new(image)
                                                                .fit_to_exact_size(egui::vec2(
                                                                    46.0, 58.0,
                                                                ))
                                                                .maintain_aspect_ratio(true),
                                                        );
                                                    }
                                                    let source = self.signature.get(page.0);
                                                    let mut text_height = ui
                                                        .text_style_height(&egui::TextStyle::Small);
                                                    if source.is_some() {
                                                        text_height +=
                                                            ui.text_style_height(
                                                                &egui::TextStyle::Body,
                                                            ) + ui.spacing().item_spacing.y;
                                                    }
                                                    ui.allocate_ui_with_layout(
                                                        egui::vec2(
                                                            ui.available_width(),
                                                            text_height,
                                                        ),
                                                        egui::Layout::top_down(egui::Align::Min),
                                                        |ui| {
                                                            if let Some(source) = source {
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
                                                                    source
                                                                        .path
                                                                        .display()
                                                                        .to_string(),
                                                                );
                                                            }
                                                            ui.label(
                                                                egui::RichText::new(format!(
                                                                    "Страница {}",
                                                                    page.1 + 1
                                                                ))
                                                                .small()
                                                                .color(palette.muted),
                                                            );
                                                        },
                                                    );
                                                },
                                            );
                                        })
                                        .response
                                        .interact(egui::Sense::click_and_drag());
                                    if response.clicked() {
                                        clicked = Some(page);
                                    }
                                    if response.drag_started() {
                                        self.dragging = Some(page);
                                        ui.ctx().request_repaint();
                                    }
                                });
                            }
                        });
                    }
                    self.images.retain(|page, _| {
                        visible_pages.contains(page) || self.dragging == Some(*page)
                    });
                    drop_target
                })
                .inner;
            if released && dragged.is_some() {
                if let Some((from, to)) = drop_target {
                    self.order.move_page(from, to);
                }
                ui.ctx().request_repaint();
            }
            if released || !dragging {
                self.dragging = None;
            }
            let lift = ui.ctx().animate_bool_with_time(
                ui.make_persistent_id("merge_page_drag_preview"),
                self.dragging.is_some(),
                0.12,
            );
            if let (Some(page), Some(pointer)) = (self.dragging, pointer) {
                self.paint_drag_preview(ui, page, pointer, lift);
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
        });
    }

    fn paint_drag_preview(&self, ui: &egui::Ui, page: PageIndex, pointer: egui::Pos2, lift: f32) {
        let palette = theme::Palette::new(!ui.visuals().dark_mode);
        let viewport = ui.ctx().content_rect().shrink(4.0);
        let size = egui::vec2(210.0, 52.0).min(viewport.size());
        let origin = pointer + egui::vec2(12.0, 6.0 + 8.0 * lift);
        let rect = egui::Rect::from_min_size(origin.clamp(viewport.min, viewport.max - size), size);
        let painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            ui.make_persistent_id("merge_page_drag_overlay"),
        ));
        painter.rect(
            rect,
            6,
            palette.raised,
            egui::Stroke::new(1.0, palette.accent),
            egui::StrokeKind::Inside,
        );
        let mut text_x = rect.left() + 8.0;
        if let Some(texture) = self.images.get(&page) {
            let thumbnail = egui::vec2(30.0, 40.0);
            let pixels = texture.size_vec2();
            let scale = (thumbnail.x / pixels.x).min(thumbnail.y / pixels.y);
            let center = egui::pos2(text_x + thumbnail.x / 2.0, rect.center().y);
            painter.image(
                texture.id(),
                egui::Rect::from_center_size(center, pixels * scale),
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
            text_x += thumbnail.x + theme::GAP;
        }
        let title = self
            .signature
            .get(page.0)
            .and_then(|source| source.path.file_name())
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let mut text = egui::text::LayoutJob::simple(
            title,
            egui::TextStyle::Body.resolve(ui.style()),
            palette.text,
            (rect.right() - text_x - 8.0).max(0.0),
        );
        text.wrap.max_rows = 1;
        let title = painter.layout_job(text);
        painter.galley(
            egui::pos2(text_x, rect.center().y - title.size().y - 1.0),
            title,
            palette.text,
        );
        painter.text(
            egui::pos2(text_x, rect.center().y + 3.0),
            egui::Align2::LEFT_TOP,
            format!("Страница {}", page.1 + 1),
            egui::TextStyle::Small.resolve(ui.style()),
            palette.muted,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_order_matches_the_order_after_dropping() {
        let original: Vec<_> = (0..5).map(|page| (0, page)).collect();
        for from in 0..original.len() {
            for to in 0..original.len() {
                let preview: Vec<_> = (0..original.len())
                    .map(|index| original[index_before_move(from, to, index)])
                    .collect();
                let mut order = PageOrder::default();
                order.pages.clone_from(&original);
                order.move_page(from, to);
                assert_eq!(preview, order.pages);
            }
        }
    }

    #[test]
    fn preview_card_centers_its_contents() {
        let ctx = egui::Context::default();
        let palette = theme::apply(&ctx, "dark");
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../multifora-platform/tests/fixtures/other.png");
        let mut pages = Pages {
            signature: sources(&[fixture]).unwrap(),
            ready: true,
            ..Pages::default()
        };
        let page = (0, 0);
        pages.order.pages.push(page);
        pages.thumbnails.insert(
            page,
            include_bytes!("../../../multifora-platform/tests/fixtures/other.png").to_vec(),
        );
        let root = multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
        let profile = multifora_platform::profile::Profile::from_home(root.path());
        let resources = multifora_app::controller::Resources {
            root: root.path().to_path_buf(),
            engine_cache: root.path().to_path_buf(),
        };
        let app = Controller::open(profile, resources).unwrap();
        let mut output = ctx.run_pass(egui::RawInput::default(), |ctx| {
            ctx.root_ui(|ui| egui::CentralPanel::default().show(ui, |ui| pages.show(ui, &app)));
        });
        output.textures_delta.clear();
        let card = output
            .shapes
            .iter()
            .find_map(|item| match &item.shape {
                egui::Shape::Rect(rect) if rect.fill == palette.surface => Some(rect.rect),
                _ => None,
            })
            .unwrap();
        let label_rect = |label| {
            output
                .shapes
                .iter()
                .find_map(|item| match &item.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => {
                        Some(text.galley.rect.translate(text.pos.to_vec2()))
                    }
                    _ => None,
                })
                .unwrap()
        };
        let number = label_rect("1");
        let caption = label_rect("other.png").union(label_rect("Страница 1"));
        let texture = pages.images[&page].id();
        let thumbnail = output
            .shapes
            .iter()
            .find_map(|item| match &item.shape {
                egui::Shape::Rect(rect)
                    if rect
                        .brush
                        .as_ref()
                        .is_some_and(|brush| brush.fill_texture_id == texture) =>
                {
                    Some(rect.rect)
                }
                _ => None,
            })
            .unwrap();
        for bounds in [number, thumbnail, caption] {
            assert!(
                (card.center().y - bounds.center().y).abs() <= 1.0,
                "{card:?} {bounds:?}"
            );
        }
    }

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
        let root = multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
        let profile = multifora_platform::profile::Profile::from_home(root.path());
        let resources = multifora_app::controller::Resources {
            root: root.path().to_path_buf(),
            engine_cache: root.path().to_path_buf(),
        };
        let app = Controller::open(profile, resources).unwrap();
        for (height, visible_pages) in [(360.0, 15), (320.0, 12)] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(740.0, height),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_pass(input, |ctx| {
                ctx.root_ui(|ui| {
                    egui::CentralPanel::default().show(ui, |ui| pages.show(ui, &app));
                });
            });
            output.textures_delta.clear();
            assert_eq!(
                pages.images.keys().copied().collect::<HashSet<_>>(),
                (0..visible_pages).map(|page| (0, page)).collect()
            );
        }
        assert_eq!(pages.thumbnails.len(), 250);
        pages.clear();
        assert!(pages.images.is_empty());
        assert!(pages.thumbnails.is_empty());
    }
}

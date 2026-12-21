//! Сетка страниц, фоновая загрузка и устойчивые идентификаторы страниц.
mod preview;

use super::{motion, theme};
use eframe::egui;
use multifora_app::{
    controller::Controller,
    merge_preview::{PageOrder, PreviewJob, Source},
};
use multifora_core::merge::PageIndex;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        mpsc::{Receiver, SyncSender},
        Arc,
    },
    time::Instant,
};

pub struct Pages {
    signature: Arc<[Source]>,
    order: PageOrder,
    thumbnails: HashMap<PageIndex, Vec<u8>>,
    images: HashMap<PageIndex, egui::TextureHandle>,
    job: Option<PreviewJob>,
    requests: Option<SyncSender<Vec<PageIndex>>>,
    requested: HashSet<PageIndex>,
    source_probe: Option<SourceProbe>,
    ready: bool,
    error: Option<String>,
    source_error: bool,
    changed: bool,
    next_check: Instant,
    anchor: Option<PageIndex>,
    dragging: Option<PageIndex>,
}

struct SourceProbe {
    paths: Arc<[PathBuf]>,
    result: Receiver<std::io::Result<Arc<[Source]>>>,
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
            signature: Arc::default(),
            order: PageOrder::default(),
            thumbnails: HashMap::new(),
            images: HashMap::new(),
            job: None,
            requests: None,
            requested: HashSet::new(),
            source_probe: None,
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
    pub fn show(&mut self, ui: &mut egui::Ui, app: &Controller) {
        let palette = theme::Palette::new(!ui.visuals().dark_mode);
        if !self.ready || !ui.is_enabled() {
            self.dragging = None;
        }
        let can_retry = self.error.is_some() && !self.source_error;
        if can_retry && ui.button("Повторить предпросмотр").clicked() {
            self.signature = Arc::default();
            self.sync(app, true);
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
        let loading_rect = (!self.ready && self.job.is_some())
            .then(|| ui.available_rect_before_wrap().intersect(ui.clip_rect()));
        if self.order.pages.is_empty() {
            if let Some(rect) = loading_rect {
                show_loading(ui, rect, palette);
            } else if self.error.is_none() {
                ui.label("Добавьте PDF или DOCX для объединения.");
            }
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
                    self.request_visible(ui.ctx(), visible_pages);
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
        if let Some(rect) = loading_rect {
            show_loading(ui, rect, palette);
        }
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
            let pixels = texture.resolution_vec2();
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

fn show_loading(ui: &mut egui::Ui, rect: egui::Rect, palette: theme::Palette) {
    if !rect.is_positive() {
        return;
    }
    ui.painter()
        .rect_filled(rect, 6, palette.window.gamma_multiply(0.55));
    let spinner_size = 28.0;
    let content_height =
        spinner_size + ui.spacing().item_spacing.y + ui.text_style_height(&egui::TextStyle::Body);
    let mut overlay = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("merge_loading")
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Center)),
    );
    overlay.shrink_clip_rect(rect);
    overlay.add_space(((rect.height() - content_height) / 2.0).max(0.0));
    overlay.add(egui::Spinner::new().size(spinner_size));
    overlay.label("Загрузка всех страниц");
}

#[cfg(test)]
mod tests {
    use super::*;
    use multifora_app::merge_preview::{sources, PreviewEvent};
    use std::{sync::mpsc, time::Duration};

    // Проверяет освобождение данных миниатюр за пределами видимой области.
    #[test]
    fn visible_thumbnail_requests_drop_offscreen_data() {
        let ctx = egui::Context::default();
        let (sender, requested) = mpsc::sync_channel(1);
        let mut pages = Pages {
            requests: Some(sender),
            ..Pages::default()
        };
        pages.thumbnails.insert((0, 0), vec![1]);
        pages.request_visible(&ctx, HashSet::from([(0, 2), (0, 1)]));
        assert_eq!(requested.try_recv().unwrap(), [(0, 1), (0, 2)]);
        assert!(pages.thumbnails.is_empty());
        pages.thumbnails.insert((0, 1), vec![1]);
        pages.request_visible(&ctx, HashSet::from([(0, 1), (0, 3)]));
        assert_eq!(requested.try_recv().unwrap(), [(0, 3)]);
        assert!(pages.thumbnails.contains_key(&(0, 1)));
    }

    // Проверяет отображение индикатора загрузки поверх предпросмотра до получения страниц.
    #[test]
    fn loading_covers_the_preview_while_pages_arrive() {
        use super::super::Desktop;
        use multifora_app::merge_preview::Thumbnail;
        use multifora_platform::{filesystem::ScratchDir, profile::Profile};

        let ctx = egui::Context::default();
        let scratch = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let profile = Profile::from_home(scratch.path());
        let resources = multifora_app::controller::Resources {
            root: scratch.path().to_path_buf(),
            engine_cache: scratch.path().to_path_buf(),
        };
        let mut controller = Controller::open(profile, resources).unwrap();
        controller.queue.filter.page = multifora_app::queue::Page::Merge;
        let path = scratch.path().join("input.pdf");
        std::fs::write(&path, b"example").unwrap();
        controller
            .queue
            .append(multifora_platform::metadata::read_file_item(&path, true).unwrap())
            .unwrap();
        let mut desktop = Desktop::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            controller,
            vec![],
            true,
        );
        desktop.pages.signature = sources(&[path]).unwrap().into();
        desktop.pages.next_check = Instant::now() + Duration::from_secs(30);
        let (sender, events) = std::sync::mpsc::channel();
        desktop.pages.job = Some(PreviewJob {
            events,
            cancel: Default::default(),
        });
        let overlay_color = desktop.palette.window.gamma_multiply(0.55);
        let mut frame = eframe::Frame::_new_kittest();
        let mut render = || {
            let mut output = ctx.run_pass(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(900.0, 550.0),
                    )),
                    ..Default::default()
                },
                |ctx| ctx.root_ui(|ui| eframe::App::ui(&mut desktop, ui, &mut frame)),
            );
            output.textures_delta.clear();
            output.shapes
        };
        let loading_rect = |shapes: &[egui::epaint::ClippedShape]| {
            shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect) if rect.fill == overlay_color => Some(rect.rect),
                _ => None,
            })
        };
        let text_position = |shapes: &[egui::epaint::ClippedShape], label| {
            shapes.iter().position(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == label))
        };

        render();
        let initial = render();
        let rect = loading_rect(&initial).unwrap();
        assert!(rect.left() > 176.0 && rect.width() > 600.0 && rect.height() > 300.0);
        let label = text_position(&initial, "Загрузка всех страниц").unwrap();
        if let egui::Shape::Text(text) = &initial[label].shape {
            let bounds = text.visual_bounding_rect();
            assert!((bounds.center().x - rect.center().x).abs() <= 2.0);
            assert!((bounds.center().y - rect.center().y).abs() <= 30.0);
        }

        sender
            .send(PreviewEvent::Page(Thumbnail {
                index: (0, 0),
                png: include_bytes!("../../../multifora-platform/tests/fixtures/other.png")
                    .to_vec(),
            }))
            .unwrap();
        let partial = render();
        assert_eq!(loading_rect(&partial), Some(rect));
        let page = text_position(&partial, "Страница 1").unwrap();
        let overlay = partial.iter().position(|shape| matches!(&shape.shape, egui::Shape::Rect(shape) if shape.fill == overlay_color)).unwrap();
        assert!(page < overlay);

        sender.send(PreviewEvent::Finished(Ok(()))).unwrap();
        let ready = render();
        assert!(loading_rect(&ready).is_none());
        assert!(text_position(&ready, "Страница 1").is_some());
    }

    // Проверяет порядок страниц в предпросмотре после перетаскивания.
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

    // Проверяет центрирование содержимого карточки предпросмотра.
    #[test]
    fn preview_card_centers_its_contents() {
        let ctx = egui::Context::default();
        let palette = theme::apply(&ctx, "dark");
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../multifora-platform/tests/fixtures/other.png");
        let mut pages = Pages {
            signature: sources(&[fixture]).unwrap().into(),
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

    // Проверяет создание текстур видимых строк и освобождение при закрытии.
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

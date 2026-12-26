//! Сетка страниц, фоновая загрузка и устойчивые идентификаторы страниц.
mod preview;

use super::{
    motion,
    theme::{self, ButtonHint},
};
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

/// Хранит порядок страниц и текстуры видимой части сетки.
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
    error: Option<std::io::Error>,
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

/// Вычисляет исходный индекс карточки для предварительной раскладки при перетаскивании.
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
        if can_retry
            && ui
                .button("Повторить предпросмотр")
                .hint("Заново загрузить изображения страниц.")
                .clicked()
        {
            self.signature = Arc::default();
            self.sync(app, true);
        }
        if let Some(error) = self.source_problem() {
            ui.colored_label(palette.error, error.to_string());
        } else if let Some(error) = &self.error {
            ui.colored_label(
                palette.error,
                "Предпросмотр недоступен. Можно объединить документы целиком.",
            )
            .on_hover_text(error.to_string());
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
mod tests;

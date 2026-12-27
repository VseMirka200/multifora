use std::collections::HashSet;

use eframe::egui::{self, Pos2, Rect, Vec2};
use multifora_core::queue::QueueId;

use super::{theme, Desktop, Page};

struct RowDrag {
    lead: QueueId,
    group: Vec<QueueId>,
}

#[derive(Default)]
pub(in crate::desktop) struct QueueGestures {
    active: Option<RowDrag>,
}

impl QueueGestures {
    pub(in crate::desktop) fn cancel(&mut self) {
        self.active = None;
    }
}

pub(super) struct QueueInput {
    pointer: Option<Pos2>,
    down: bool,
    released: bool,
    cancelled: bool,
    bounds: Rect,
    rows: Vec<(usize, Rect)>,
    move_start: Option<usize>,
}

impl QueueInput {
    pub(super) fn new(ui: &egui::Ui) -> Self {
        ui.input(|input| Self {
            pointer: input.pointer.interact_pos(),
            down: input.pointer.primary_down(),
            released: input.pointer.button_released(egui::PointerButton::Primary),
            cancelled: !input.focused || input.key_pressed(egui::Key::Escape),
            bounds: Rect::NOTHING,
            rows: Vec::new(),
            move_start: None,
        })
    }

    pub(super) fn track_scroll(&mut self, ui: &egui::Ui, bounds: Rect, drag_active: bool) {
        self.bounds = bounds.intersect(ui.clip_rect());
        if let Some(pointer) = self
            .pointer
            .filter(|p| drag_active && self.down && !self.cancelled && self.bounds.contains(*p))
        {
            let edge = 18.0;
            let up = (edge - (pointer.y - self.bounds.top())).max(0.0);
            let down = (edge - (self.bounds.bottom() - pointer.y)).max(0.0);
            if up != down {
                ui.scroll_with_delta(Vec2::new(0.0, (up - down) * 0.6));
                ui.ctx().request_repaint();
            }
        }
    }

    pub(super) fn drag_row(&mut self, index: usize, response: &egui::Response) {
        if response.drag_started_by(egui::PointerButton::Primary) {
            self.move_start = Some(index);
        }
    }

    pub(super) fn row(&mut self, index: usize, rect: Rect) {
        if rect.intersects(self.bounds) {
            self.rows.push((index, rect));
        }
    }

    fn drop_target(&self, pointer: Pos2) -> Option<(usize, f32)> {
        if !self.bounds.contains(pointer) {
            return None;
        }
        if let Some(&(index, rect)) = self
            .rows
            .iter()
            .find(|(_, rect)| pointer.y < rect.center().y)
        {
            Some((index, rect.top().max(self.bounds.top())))
        } else {
            self.rows
                .last()
                .map(|&(index, rect)| (index + 1, rect.bottom().min(self.bounds.bottom())))
        }
    }
}

fn moved_order(ids: &[QueueId], group: &[QueueId], before: usize) -> Vec<QueueId> {
    let members: HashSet<_> = group.iter().copied().collect();
    let mut remaining = ids.iter().copied().filter(|id| !members.contains(id));
    let mut order = Vec::with_capacity(ids.len());
    let position = before
        - ids[..before]
            .iter()
            .filter(|id| members.contains(id))
            .count();
    order.extend(remaining.by_ref().take(position));
    order.extend_from_slice(group);
    order.extend(remaining);
    order
}

impl Desktop {
    pub(in crate::desktop) fn queue_gesture_active(&self) -> bool {
        self.queue_gestures.active.is_some()
    }

    pub(super) fn apply_queue_input(&mut self, ui: &egui::Ui, ids: &[QueueId], input: QueueInput) {
        if !ui.is_enabled() || self.app.busy() || input.cancelled {
            self.queue_gestures.cancel();
            return;
        }
        if let Some(index) = input
            .move_start
            .filter(|_| self.queue_gestures.active.is_none())
        {
            let lead = ids[index];
            if !self.queue_row_selected(lead) {
                self.select_queue_row(ids, lead, false, false);
            }
            let group = ids
                .iter()
                .copied()
                .filter(|&id| self.queue_row_selected(id))
                .collect();
            self.queue_gestures.active = Some(RowDrag { lead, group });
        }

        let active = self.queue_gestures.active.take();
        if let (Some(drag), Some(pointer)) = (&active, input.pointer) {
            let target = input.drop_target(pointer);
            if input.released {
                if let Some((before, _)) = target {
                    let order = moved_order(ids, &drag.group, before);
                    let merge = self.app.queue.filter.page == Page::Merge;
                    if order != ids && self.app.queue.reorder_visible(&order, merge) {
                        self.dirty = true;
                        self.save();
                    }
                }
            } else if input.down {
                if let Some((_, y)) = target {
                    self.paint_queue_drop_target(ui, input.bounds, y);
                }
                self.paint_queue_drag(ui, drag.lead, drag.group.len(), pointer);
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                ui.ctx().request_repaint();
            }
        }
        if input.down && !input.released {
            self.queue_gestures.active = active;
        }
    }

    fn paint_queue_drop_target(&self, ui: &egui::Ui, bounds: Rect, y: f32) {
        const MARKER_RADIUS: f32 = 4.0;
        // У границы области прокрутки оставляем весь указатель внутри видимой части.
        let marker = bounds.shrink(MARKER_RADIUS);
        if !marker.is_positive() {
            return;
        }
        let y = y.clamp(marker.top(), marker.bottom());
        let painter = ui
            .ctx()
            .layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                ui.make_persistent_id("file_queue_drop_target"),
            ))
            .with_clip_rect(bounds);
        let x = marker.x_range();
        painter.hline(x, y, (6.0, self.palette.window));
        painter.hline(x, y, (3.0, self.palette.accent));
        for endpoint in [x.min, x.max] {
            painter.circle(
                egui::pos2(endpoint, y),
                MARKER_RADIUS - 0.5,
                self.palette.accent,
                (1.0, self.palette.window),
            );
        }
    }

    fn paint_queue_drag(&self, ui: &egui::Ui, lead: QueueId, count: usize, pointer: Pos2) {
        let Some(row) = self.app.queue.row(lead) else {
            return;
        };
        let title = row.item.name.to_string_lossy();
        let title = if count == 1 {
            title.into_owned()
        } else {
            format!("{title} +{}", count - 1)
        };
        let viewport = ui.ctx().content_rect().shrink(4.0);
        let size = egui::vec2(220.0, theme::ROW).min(viewport.size());
        let origin = (pointer + egui::vec2(12.0, 12.0)).clamp(viewport.min, viewport.max - size);
        let rect = Rect::from_min_size(origin, size);
        let painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            ui.make_persistent_id("file_queue_drag"),
        ));
        painter.rect(
            rect,
            6,
            self.palette.raised,
            (1.0, self.palette.accent),
            egui::StrokeKind::Inside,
        );
        let mut text = egui::text::LayoutJob::simple(
            title,
            egui::TextStyle::Body.resolve(ui.style()),
            self.palette.text,
            (rect.width() - 16.0).max(0.0),
        );
        text.wrap.max_rows = 1;
        let galley = painter.layout_job(text);
        painter.galley(
            rect.left_center() + egui::vec2(8.0, -galley.size().y / 2.0),
            galley,
            self.palette.text,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Проверяет перенос несмежных строк группой с сохранением исходного порядка.
    #[test]
    fn moves_non_adjacent_rows_as_a_group_in_queue_order() {
        let ids = [0, 1, 2, 3, 4, 5].map(QueueId);
        let group = [ids[1], ids[3]];
        assert_eq!(
            moved_order(&ids, &group, 5),
            [0, 2, 4, 1, 3, 5].map(QueueId)
        );
        assert_eq!(
            moved_order(&ids, &group, 0),
            [1, 3, 0, 2, 4, 5].map(QueueId)
        );
    }
}

//! Индикация перетаскивания, наведения и переходов выбора.

use super::{super::motion, Palette};
use eframe::egui::{self, Color32, Stroke};

pub(super) fn selection_shape(rect: egui::Rect, p: Palette) -> egui::Shape {
    egui::Shape::Vec(vec![
        egui::Shape::rect_filled(rect, 6, p.selection),
        egui::Shape::rect_stroke(
            rect,
            6,
            Stroke::new(1.0, p.accent),
            egui::StrokeKind::Inside,
        ),
    ])
}

pub fn drop_outline(ui: &egui::Ui, rect: egui::Rect, accent: Color32) {
    let dragging = ui.input(|input| {
        !input.raw.hovered_files.is_empty()
            && input
                .pointer
                .hover_pos()
                .is_none_or(|position| rect.contains(position))
    });
    if dragging {
        let rect = rect.shrink(2.0);
        ui.painter().extend(egui::Shape::dashed_line(
            &[
                rect.left_top(),
                rect.right_top(),
                rect.right_bottom(),
                rect.left_bottom(),
                rect.left_top(),
            ],
            Stroke::new(2.0, accent),
            5.0,
            3.0,
        ));
    }
}

pub(super) fn indicator_rect(
    ui: &egui::Ui,
    id: egui::Id,
    target: egui::Rect,
    duration: f32,
) -> egui::Rect {
    motion::target(
        ui.ctx(),
        id,
        target,
        duration,
        motion::ease_out,
        |from, to, t| {
            egui::Rect::from_min_size(
                from.min + (to.min - from.min) * t,
                egui::lerp(from.size()..=to.size(), t),
            )
        },
    )
}

pub(super) fn paint_hover(
    ui: &egui::Ui,
    shape: egui::layers::ShapeIdx,
    rect: egui::Rect,
    response: &egui::Response,
    p: Palette,
    selected: bool,
    animate: bool,
) {
    let active = (response.hovered() || response.has_focus()) && !selected && ui.is_enabled();
    let alpha = if animate {
        ui.ctx()
            .animate_bool_with_time(response.id.with("hover"), active, 0.120)
    } else {
        f32::from(active)
    };
    if alpha > 0.0 {
        let fill = p.selection.gamma_multiply(
            alpha
                * if response.is_pointer_button_down_on() {
                    1.0
                } else {
                    0.65
                },
        );
        ui.painter()
            .set(shape, egui::Shape::rect_filled(rect, 6, fill));
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            6,
            Stroke::new(1.0, p.accent),
            egui::StrokeKind::Inside,
        );
    }
}

pub(super) fn mix(first: Color32, second: Color32, weight: f32) -> Color32 {
    let channel =
        |a: u8, b: u8| (f32::from(a) * (1.0 - weight) + f32::from(b) * weight).round() as u8;
    Color32::from_rgb(
        channel(first.r(), second.r()),
        channel(first.g(), second.g()),
        channel(first.b(), second.b()),
    )
}

//! Навигация по панелям и плитки справки.

use super::{
    icons::{paint_icon, Icon, IconTone},
    interaction::{mix, paint_hover, selection_shape},
    Palette, GAP, NAV_ICON_SIZE, SECTION_TEXT_SIZE, SIDEBAR_WIDTH,
};
use eframe::egui::{self, AtomExt as _, Color32, FontId, Stroke, Vec2};

#[derive(Clone, Copy)]
pub enum NavigationStyle {
    Toolbar,
    Sidebar,
}

pub fn navigation(
    ui: &mut egui::Ui,
    palette: Palette,
    style: NavigationStyle,
    buttons: impl FnOnce(&mut egui::Ui) -> Option<egui::Rect>,
) {
    let indicator = ui.painter().add(egui::Shape::Noop);
    if let Some(rect) = buttons(ui) {
        let shape = match style {
            NavigationStyle::Toolbar => egui::Shape::line_segment(
                [
                    rect.left_bottom() - egui::vec2(0.0, 0.5),
                    rect.right_bottom() - egui::vec2(0.0, 0.5),
                ],
                Stroke::new(2.0, palette.accent),
            ),
            NavigationStyle::Sidebar => selection_shape(rect, palette),
        };
        ui.painter().set(indicator, shape);
    }
}

pub fn arrow_selection(
    ui: &egui::Ui,
    buttons: &[egui::Response],
    backward: egui::Key,
    forward: egui::Key,
) -> Option<usize> {
    if !ui.is_enabled() {
        return None;
    }
    let current = buttons.iter().position(egui::Response::has_focus)?;
    let next = ui.input_mut(|input| {
        if input.consume_key(egui::Modifiers::NONE, backward) {
            Some((current + buttons.len() - 1) % buttons.len())
        } else if input.consume_key(egui::Modifiers::NONE, forward) {
            Some((current + 1) % buttons.len())
        } else {
            None
        }
    })?;
    buttons[next].request_focus();
    Some(next)
}

pub fn navigation_button(
    ui: &mut egui::Ui,
    p: Palette,
    icon: Icon,
    text: &str,
    selected: bool,
    style: NavigationStyle,
) -> (egui::Response, Option<egui::Rect>) {
    let dark = ui.visuals().dark_mode;
    let tone = if dark {
        IconTone::White
    } else if selected {
        IconTone::Accent
    } else {
        IconTone::Normal
    };
    let min_size = match style {
        NavigationStyle::Toolbar => Vec2::new(0.0, 30.0),
        NavigationStyle::Sidebar => Vec2::new(SIDEBAR_WIDTH, 30.0),
    };
    let focused = matches!(style, NavigationStyle::Toolbar)
        && ui.memory(|memory| memory.has_focus(ui.next_auto_id()));
    let color = if dark {
        p.navigation_text
    } else if selected {
        p.accent
    } else if focused {
        p.text
    } else {
        p.navigation_text
    };
    let text_id = egui::IdSalt::new("navigation_text");
    let label = egui::RichText::new(text).color(color);
    let button = egui::Button::new((icon.image(ui, tone, NAV_ICON_SIZE), label.atom_id(text_id)))
        .min_size(min_size)
        .gap(GAP)
        .selected(selected);
    let (response, underline) = match style {
        NavigationStyle::Toolbar => {
            let button = button.frame(false).atom_ui(ui);
            if dark && button.response.has_focus() {
                ui.painter().rect_stroke(
                    button.response.rect,
                    6,
                    Stroke::new(1.0, p.accent),
                    egui::StrokeKind::Inside,
                );
            }
            let underline = button.rect(text_id).map(|text| {
                egui::Rect::from_x_y_ranges(text.x_range(), button.response.rect.y_range())
            });
            (button.response, underline)
        }
        NavigationStyle::Sidebar => {
            let hover = ui.painter().add(egui::Shape::Noop);
            let response = ui.add(button.fill(Color32::TRANSPARENT).stroke(Stroke::NONE));
            paint_hover(ui, hover, response.rect, &response, p, selected, false);
            (response, None)
        }
    };
    (
        response.on_hover_cursor(egui::CursorIcon::PointingHand),
        underline,
    )
}

pub fn support_tile(
    ui: &mut egui::Ui,
    p: Palette,
    icon: Option<Icon>,
    title: &str,
) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 96.0), egui::Sense::click());
    let hover = ui.ctx().animate_bool_with_time(
        response.id.with("hover"),
        response.hovered() || response.has_focus(),
        0.120,
    );
    let fill = mix(
        p.surface,
        p.accent,
        hover
            * if response.is_pointer_button_down_on() {
                0.25
            } else {
                0.18
            },
    );
    ui.painter().rect_filled(rect, 7, fill);
    ui.painter().rect_stroke(
        rect,
        7,
        Stroke::new(1.0_f32, mix(p.border, p.accent, hover * 0.6)),
        egui::StrokeKind::Inside,
    );
    let (text_pos, alignment) = if let Some(icon) = icon {
        const TILE_ICON_SIZE: f32 = 32.0;
        let icon_rect = egui::Rect::from_min_size(
            rect.left_top() + Vec2::splat(14.0),
            Vec2::splat(TILE_ICON_SIZE),
        );
        icon.image(ui, IconTone::Accent, TILE_ICON_SIZE)
            .paint_at(ui, icon_rect);
        paint_icon(
            ui,
            Icon::Next,
            rect.right_center() - Vec2::new(20.0, 0.0),
            NAV_ICON_SIZE,
        );
        (
            rect.left_bottom() + Vec2::new(14.0, -14.0),
            egui::Align2::LEFT_BOTTOM,
        )
    } else {
        (
            rect.left_center() + Vec2::new(14.0, 0.0),
            egui::Align2::LEFT_CENTER,
        )
    };
    ui.painter().text(
        text_pos,
        alignment,
        title,
        FontId::proportional(SECTION_TEXT_SIZE),
        p.text,
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), title));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

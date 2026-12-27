//! Общие кнопки, поля, диалоги и переключатели.

use super::{
    icons::{Icon, IconTone},
    interaction::{indicator_rect, mix, paint_hover, selection_shape},
    Palette, CARD_INSET, CHECKBOX_SIZE, CONTROL, DIALOG_INSET, GAP, ICON_SIZE, SWITCH_HEIGHT,
    SWITCH_WIDTH,
};
use eframe::egui::{self, AtomExt, Color32, CornerRadius, Stroke, Vec2};

pub fn card(p: Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(7)
        .inner_margin(egui::Margin::same(CARD_INSET))
}

pub fn dialog(
    ctx: &egui::Context,
    palette: Palette,
    title: &str,
    size: [f32; 2],
    mut content: impl FnMut(&mut egui::Ui) -> bool,
) -> bool {
    let mut builder = egui::ViewportBuilder::default()
        .with_title(title)
        .with_inner_size(size)
        .with_resizable(false)
        .with_minimize_button(false)
        .with_maximize_button(false);
    if let Some(icon) = crate::app_icon() {
        builder = builder.with_icon(icon);
    }
    if let Some(parent) = ctx.input(|input| input.viewport().inner_rect) {
        builder = builder.with_position(parent.center() - Vec2::from(size) / 2.0);
    }

    ctx.show_viewport_immediate(
        egui::ViewportId::from_hash_of(title),
        builder,
        |ui, class| {
            let close = if class == egui::ViewportClass::EmbeddedWindow {
                let mut open = true;
                let clicked = egui::Window::new(title)
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .default_width(size[0] - 2.0 * f32::from(DIALOG_INSET))
                    .show(ui.ctx(), &mut content)
                    .and_then(|response| response.inner)
                    .unwrap_or(false);
                clicked || !open
            } else {
                egui::CentralPanel::default()
                    .frame(
                        egui::Frame::new()
                            .fill(palette.window)
                            .inner_margin(DIALOG_INSET),
                    )
                    .show(ui, &mut content)
                    .inner
                    || ui.input(|input| input.viewport().close_requested())
            };
            close || ui.input(|input| input.key_pressed(egui::Key::Escape))
        },
    )
}

pub fn icon_button(ui: &mut egui::Ui, icon: Icon, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new((icon.image(ui, IconTone::Normal, ICON_SIZE), text))
            .gap(GAP)
            .min_size(Vec2::new(0.0, CONTROL)),
    )
}

pub fn centered_button(
    ui: &mut egui::Ui,
    enabled: bool,
    button: egui::Button<'_>,
) -> egui::Response {
    ui.with_layout(
        egui::Layout::top_down_justified(egui::Align::Center),
        |ui| ui.add_enabled(enabled, button),
    )
    .inner
}

pub fn text_input(text: &mut dyn egui::TextBuffer, width: f32) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(text)
        .align(egui::Align2::LEFT_CENTER)
        .margin(super::INPUT_MARGIN)
        .desired_width(width)
        .min_size(egui::vec2(0.0, CONTROL))
}

pub fn text_button(text: impl Into<egui::WidgetText>) -> egui::Button<'static> {
    let text: egui::WidgetText = text.into();
    egui::Button::new(text).min_size(Vec2::new(0.0, CONTROL))
}

const BUTTON_HINTS_DISABLED: &str = "button_hints_disabled";

pub fn set_button_hints_disabled(ctx: &egui::Context, disabled: bool) {
    ctx.data_mut(|data| data.insert_temp(egui::Id::unique(BUTTON_HINTS_DISABLED), disabled));
}

pub fn button_hints_disabled(ctx: &egui::Context) -> bool {
    ctx.data(|data| {
        data.get_temp(egui::Id::unique(BUTTON_HINTS_DISABLED))
            .unwrap_or(false)
    })
}

pub trait ButtonHint {
    fn hint(self, description: impl Into<egui::WidgetText>) -> Self;

    fn shortcut_hint(self, description: &str, keys: &str) -> Self
    where
        Self: Sized,
    {
        self.hint(format!("{description}\n({keys})"))
    }
}

impl ButtonHint for egui::Response {
    fn hint(self, description: impl Into<egui::WidgetText>) -> Self {
        if button_hints_disabled(&self.ctx) {
            self
        } else if self.enabled() {
            self.on_hover_text(description)
        } else {
            self.on_disabled_hover_text(description)
        }
    }
}

pub fn update_check_button(ui: &mut egui::Ui, enabled: bool, checking: bool) -> egui::Response {
    let label = if checking {
        "Проверяем обновления…"
    } else {
        "Проверить обновления"
    };
    ui.add_enabled(
        enabled && !checking,
        text_button(egui::RichText::new(label).small()),
    )
    .hint("Проверить, доступна ли новая версия.")
}

pub fn button_width(ui: &egui::Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let width = ui.fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(text.to_owned(), font, Color32::WHITE)
            .size()
            .x
    });
    (width + 2.0 * ui.spacing().button_padding.x).ceil()
}

pub fn icon_button_width(ui: &egui::Ui, text: &str) -> f32 {
    button_width(ui, text) + ICON_SIZE + GAP
}

pub fn field_label(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let palette = Palette::new(!ui.visuals().dark_mode);
    ui.label(egui::RichText::new(text).small().color(palette.muted))
}

pub fn combo_box(id: &str, width: f32) -> egui::ComboBox<'_> {
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .wrap_mode(egui::TextWrapMode::Truncate)
        .icon(|ui, rect, visuals, _| {
            paint_dropdown_arrow(ui, rect.center(), visuals.fg_stroke.color);
        })
}

pub fn dropdown_button(label: &'static str) -> egui::Button<'static> {
    let arrow = egui::Atom::paint(Vec2::splat(14.0), |ui, args| {
        paint_dropdown_arrow(ui, args.rect.center(), ui.visuals().text_color());
    })
    .atom_grow(true)
    .atom_align(egui::Align2::RIGHT_CENTER);
    egui::Button::new((label, arrow)).min_size(Vec2::new(0.0, CONTROL))
}

fn paint_dropdown_arrow(ui: &egui::Ui, center: egui::Pos2, color: Color32) {
    ui.painter().add(egui::Shape::line(
        vec![
            center + egui::vec2(-4.0, -2.0),
            center + egui::vec2(0.0, 2.0),
            center + egui::vec2(4.0, -2.0),
        ],
        Stroke::new(1.5, color),
    ));
}

pub fn segmented_with_tooltips(
    ui: &mut egui::Ui,
    options: &[&str],
    selected: usize,
    tooltips: &[impl AsRef<str>],
) -> Option<usize> {
    let palette = Palette::new(!ui.visuals().dark_mode);
    let border = Stroke::new(1.0, palette.border);
    let outline = ui.painter().add(egui::Shape::Noop);
    let separators = ui.painter().add(egui::Shape::Noop);
    let indicator = ui.painter().add(egui::Shape::Noop);
    let mut target = None;
    let mut lines = Vec::with_capacity(options.len().saturating_sub(1));
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let width = ui.available_width() / options.len() as f32;
        let mut clicked = None;
        for (index, &label) in options.iter().enumerate() {
            let active = index == selected;
            let text = egui::RichText::new(label).color(if active {
                palette.accent
            } else {
                palette.text
            });
            let hover = ui.painter().add(egui::Shape::Noop);
            let button = egui::Button::new(text)
                .selected(active)
                .truncate()
                .frame(false);
            let response = ui.add_sized([width, CONTROL], button);
            if let Some(tooltip) = tooltips.get(index) {
                response.clone().hint(tooltip.as_ref());
            }
            if active {
                target = Some(response.rect.shrink(2.0));
            }
            paint_hover(
                ui,
                hover,
                response.rect.shrink(2.0),
                &response,
                palette,
                active,
                true,
            );
            if index > 0 {
                let inner = response.rect.shrink2(egui::vec2(0.0, 5.0));
                lines.push(egui::Shape::line_segment(
                    [inner.left_top(), inner.left_bottom()],
                    border,
                ));
            }
            if response.clicked() {
                clicked = Some(index);
            }
        }
        clicked
    });
    ui.painter().set(
        outline,
        egui::Shape::rect_stroke(row.response.rect, 6, border, egui::StrokeKind::Inside),
    );
    ui.painter().set(separators, egui::Shape::Vec(lines));
    if let Some(target) = target {
        let id = ui.scope_id().with(("segments", options[0]));
        let rect = indicator_rect(ui, id, target, 0.170);
        ui.painter().set(indicator, selection_shape(rect, palette));
    }
    row.inner
}

pub fn primary_icon_button(
    ui: &mut egui::Ui,
    p: Palette,
    icon: Icon,
    text: &str,
) -> egui::Response {
    let enabled = ui.is_enabled();
    let tone = if enabled {
        IconTone::Primary
    } else {
        IconTone::Normal
    };
    let label = primary_label(p, text, enabled);
    let button = egui::Button::new((icon.image(ui, tone, ICON_SIZE), label)).gap(GAP);
    ui.add(style_primary_button(button, p, enabled))
}

pub fn primary_button(p: Palette, text: impl Into<String>, enabled: bool) -> egui::Button<'static> {
    style_primary_button(
        egui::Button::new(primary_label(p, text, enabled)),
        p,
        enabled,
    )
}

fn primary_label(p: Palette, text: impl Into<String>, enabled: bool) -> egui::RichText {
    egui::RichText::new(text).color(if enabled { p.on_accent } else { p.muted })
}

fn style_primary_button(
    button: egui::Button<'static>,
    p: Palette,
    enabled: bool,
) -> egui::Button<'static> {
    button
        .fill(if enabled { p.accent } else { p.raised })
        .stroke(Stroke::new(1.0, p.border))
        .min_size(Vec2::new(0.0, CONTROL))
}

pub fn checkbox<'a>(value: &'a mut bool, label: impl Into<String> + 'a) -> impl egui::Widget + 'a {
    move |ui: &mut egui::Ui| {
        let p = Palette::new(!ui.visuals().dark_mode);
        let original_style = ui.style().clone();
        let style = ui.style_mut();
        style.spacing.icon_width = CHECKBOX_SIZE;
        style.spacing.icon_width_inner = 9.0;
        style.spacing.icon_spacing = GAP;
        let checked = *value;
        let widgets = &mut style.visuals.widgets;
        for (visuals, border) in [
            (&mut widgets.inactive, p.muted),
            (&mut widgets.hovered, p.accent),
            (&mut widgets.active, p.text),
        ] {
            visuals.corner_radius = CornerRadius::same(3);
            visuals.bg_fill = if checked { p.accent } else { p.raised };
            visuals.bg_stroke = Stroke::new(1.0, border);
            visuals.fg_stroke = Stroke::new(1.6, p.on_accent);
        }
        let response = ui.checkbox(value, egui::RichText::new(label).color(p.text));
        ui.set_style(original_style);
        if response.changed() {
            ui.ctx().request_repaint();
        }
        response
    }
}

pub fn switch(ui: &mut egui::Ui, p: Palette, value: &mut bool) -> egui::Response {
    let (track, mut response) =
        ui.allocate_exact_size(Vec2::new(SWITCH_WIDTH, SWITCH_HEIGHT), egui::Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    let t = ui.ctx().animate_bool(response.id, *value);
    ui.painter().rect(
        track,
        12,
        mix(p.raised, p.accent, t),
        Stroke::new(1.0, mix(p.border, p.accent, t)),
        egui::StrokeKind::Inside,
    );
    let thumb = egui::pos2(
        egui::lerp(track.left() + 12.0..=track.right() - 12.0, t),
        track.center().y,
    );
    ui.painter()
        .circle_filled(thumb, 8.0, mix(p.muted, p.on_accent, t));
    if response.has_focus() {
        ui.painter().rect_stroke(
            track.expand(1.5),
            14,
            Stroke::new(1.0_f32, p.accent),
            egui::StrokeKind::Outside,
        );
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Switch, ui.is_enabled(), *value, "")
    });
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

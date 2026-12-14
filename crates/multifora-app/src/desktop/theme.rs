//! Colors, dimensions and icons from the original Qt theme.
use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Vec2};

pub const CONTROL: f32 = 28.0;
pub const ACTION: f32 = 34.0;
pub const ROW: f32 = 32.0;

#[derive(Clone, Copy)]
pub struct Palette {
    pub window: Color32,
    pub nav: Color32,
    pub surface: Color32,
    pub raised: Color32,
    pub alternate: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub border: Color32,
    pub selection: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub error: Color32,
}
fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}
impl Palette {
    pub fn new(light: bool) -> Self {
        let values = if light {
            [
                0xf3f5f8, 0xffffff, 0xffffff, 0xe6eaf0, 0xf4f6f9, 0x202832, 0x596474, 0x2862b8,
                0xffffff, 0xc9d0dc, 0xe5eefc, 0x22794d, 0x8a560e, 0xa52b38,
            ]
        } else {
            [
                0x191b20, 0x14161a, 0x22252c, 0x2b3039, 0x252932, 0xf2f4f7, 0xa7b0bf, 0x95b9ff,
                0x14243e, 0x383e48, 0x293b57, 0x84d5a5, 0xf2c277, 0xf2989b,
            ]
        }
        .map(rgb);
        Self {
            window: values[0],
            nav: values[1],
            surface: values[2],
            raised: values[3],
            alternate: values[4],
            text: values[5],
            muted: values[6],
            accent: values[7],
            on_accent: values[8],
            border: values[9],
            selection: values[10],
            success: values[11],
            warning: values[12],
            error: values[13],
        }
    }
}

pub fn apply(ctx: &egui::Context, mode: &str) -> Palette {
    ctx.set_theme(match mode {
        "light" => egui::ThemePreference::Light,
        "dark" => egui::ThemePreference::Dark,
        _ => egui::ThemePreference::System,
    });
    let active = ctx.theme();
    let light = active == egui::Theme::Light;
    let p = Palette::new(light);
    let mut style = (*ctx.style_of(active)).clone();
    style.visuals = if light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    style.visuals.panel_fill = p.window;
    style.visuals.window_fill = p.surface;
    style.visuals.extreme_bg_color = p.nav;
    style.visuals.faint_bg_color = p.alternate;
    style.visuals.override_text_color = Some(p.text);
    style.visuals.selection.bg_fill = p.selection;
    style.visuals.selection.stroke = Stroke::new(1.0_f32, p.accent);
    style.visuals.widgets.noninteractive.bg_fill = p.surface;
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.muted);
    style.visuals.widgets.inactive.bg_fill = p.raised;
    style.visuals.widgets.inactive.weak_bg_fill = p.raised;
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    style.visuals.widgets.hovered.bg_fill = p.selection;
    style.visuals.widgets.hovered.weak_bg_fill = p.selection;
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.accent);
    style.visuals.widgets.active.bg_fill = p.selection;
    style.visuals.widgets.active.weak_bg_fill = p.selection;
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.accent);
    for widget in [
        &mut style.visuals.widgets.noninteractive,
        &mut style.visuals.widgets.inactive,
        &mut style.visuals.widgets.hovered,
        &mut style.visuals.widgets.active,
        &mut style.visuals.widgets.open,
    ] {
        widget.corner_radius = CornerRadius::same(6);
    }
    style.spacing.item_spacing = Vec2::new(8.0, 4.0);
    style.spacing.interact_size = Vec2::new(40.0, CONTROL);
    style.spacing.button_padding = Vec2::new(8.0, 4.0);
    style.spacing.window_margin = egui::Margin::same(12);
    style.spacing.menu_margin = egui::Margin::same(6);
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(14.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(13.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(22.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(13.0, FontFamily::Monospace),
    );
    ctx.set_style_of(active, style);
    p
}

pub fn install_fonts(ctx: &egui::Context) {
    // Use the system font, not a redistributed copy.
    #[cfg(windows)]
    {
        let mut fonts = egui::FontDefinitions::default();
        let root = std::env::var_os("WINDIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"));
        for (name, filename, family) in [
            ("Segoe UI", "segoeui.ttf", FontFamily::Proportional),
            ("Consolas", "consola.ttf", FontFamily::Monospace),
        ] {
            if let Ok(data) = std::fs::read(root.join("Fonts").join(filename)) {
                fonts
                    .font_data
                    .insert(name.into(), egui::FontData::from_owned(data).into());
                fonts
                    .families
                    .entry(family)
                    .or_default()
                    .insert(0, name.into());
            }
        }
        ctx.set_fonts(fonts);
    }
    #[cfg(not(windows))]
    let _ = ctx;
}

pub fn card(p: Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(7)
        .inner_margin(egui::Margin::same(10))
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
    if let Some(parent) = ctx.input(|input| input.viewport().inner_rect) {
        builder = builder.with_position(parent.center() - Vec2::from(size) / 2.0);
    }

    ctx.show_viewport_immediate(
        egui::ViewportId::from_hash_of(title),
        builder,
        |ctx, class| {
            let close = if class == egui::ViewportClass::EmbeddedWindow {
                let mut open = true;
                let clicked = egui::Window::new(title)
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .default_width(size[0] - 24.0)
                    .show(ctx, &mut content)
                    .and_then(|response| response.inner)
                    .unwrap_or(false);
                clicked || !open
            } else {
                ctx.root_ui(|ui| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::new().fill(palette.window).inner_margin(12))
                        .show(ui, &mut content)
                        .inner
                }) || ctx.input(|input| input.viewport().close_requested())
            };
            close || ctx.input(|input| input.key_pressed(egui::Key::Escape))
        },
    )
}

macro_rules! icon_source {
    ($light:expr,$name:literal) => {
        if $light {
            egui::include_image!(concat!("../../../../assets/ui/icons/light/", $name, ".svg"))
        } else {
            egui::include_image!(concat!("../../../../assets/ui/icons/dark/", $name, ".svg"))
        }
    };
}

fn icon_source(light: bool, name: &str) -> egui::ImageSource<'static> {
    match name {
        "rename" => icon_source!(light, "rename"),
        "convert" => icon_source!(light, "convert"),
        "compress" => icon_source!(light, "compress"),
        "merge" => icon_source!(light, "merge"),
        "settings" => icon_source!(light, "settings"),
        "help" => icon_source!(light, "help"),
        "add-file" => icon_source!(light, "add-file"),
        "add-folder" => icon_source!(light, "add-folder"),
        "remove" => icon_source!(light, "remove"),
        "save" => icon_source!(light, "save"),
        "queue" => icon_source!(light, "queue"),
        "windows" => icon_source!(light, "choose-folder"),
        "guide" => icon_source!(light, "guide"),
        "updates" => icon_source!(light, "updates"),
        "feedback" => icon_source!(light, "document"),
        _ => icon_source!(light, "document"),
    }
}

pub fn icon_button(ui: &mut egui::Ui, name: &str, text: &str) -> egui::Response {
    let source = icon_source(!ui.visuals().dark_mode, name);
    ui.add(
        egui::Button::image_and_text(
            egui::Image::new(source).fit_to_exact_size(Vec2::splat(16.0)),
            text,
        )
        .min_size(Vec2::new(0.0, CONTROL)),
    )
}

pub fn primary_icon_button(
    ui: &mut egui::Ui,
    p: Palette,
    name: &str,
    text: &str,
) -> egui::Response {
    let source = icon_source(ui.visuals().dark_mode, name);
    ui.add(
        egui::Button::image_and_text(
            egui::Image::new(source).fit_to_exact_size(Vec2::splat(16.0)),
            egui::RichText::new(text).color(p.on_accent),
        )
        .fill(p.accent)
        .min_size(Vec2::new(0.0, CONTROL)),
    )
}

fn mix(first: Color32, second: Color32, weight: f32) -> Color32 {
    let channel =
        |a: u8, b: u8| (f32::from(a) * (1.0 - weight) + f32::from(b) * weight).round() as u8;
    Color32::from_rgb(
        channel(first.r(), second.r()),
        channel(first.g(), second.g()),
        channel(first.b(), second.b()),
    )
}

pub fn switch(ui: &mut egui::Ui, p: Palette, value: &mut bool) -> egui::Response {
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(44.0, 24.0), egui::Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    let track = egui::Rect::from_center_size(rect.center(), Vec2::new(38.0, 18.0));
    let t = ui.ctx().animate_bool(response.id, *value);
    let color = if *value && ui.is_enabled() {
        p.accent
    } else {
        mix(p.surface, p.text, 0.5)
    };
    ui.painter().rect_filled(track, 9, color);
    let thumb = egui::pos2(
        egui::lerp(track.left() + 9.0..=track.right() - 9.0, t),
        track.center().y,
    );
    ui.painter().circle_filled(thumb, 7.0, p.on_accent);
    if response.has_focus() {
        ui.painter().rect_stroke(
            track.expand(1.5),
            11,
            Stroke::new(1.0_f32, p.accent),
            egui::StrokeKind::Outside,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn navigation_button(
    ui: &mut egui::Ui,
    p: Palette,
    name: &str,
    text: &str,
    selected: bool,
    width: f32,
    height: f32,
) -> egui::Response {
    let source = icon_source(!ui.visuals().dark_mode, name);
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        widgets.inactive.bg_fill = if selected {
            p.selection
        } else {
            Color32::TRANSPARENT
        };
        widgets.inactive.weak_bg_fill = widgets.inactive.bg_fill;
        widgets.inactive.bg_stroke = if selected {
            Stroke::new(1.0_f32, p.accent)
        } else {
            Stroke::NONE
        };
        widgets.inactive.fg_stroke.color = if selected { p.accent } else { p.muted };
        widgets.hovered.bg_fill = p.selection;
        widgets.hovered.weak_bg_fill = p.selection;
        widgets.hovered.fg_stroke.color = p.accent;
        let button = egui::Button::image_and_text(
            egui::Image::new(source).fit_to_exact_size(Vec2::splat(16.0)),
            text,
        )
        .min_size(Vec2::new(width, height));
        ui.add(button)
            .on_hover_cursor(egui::CursorIcon::PointingHand)
    })
    .inner
}

pub fn support_card(
    ui: &mut egui::Ui,
    p: Palette,
    name: &str,
    title: &str,
    detail: &str,
) -> egui::Response {
    let source = icon_source(!ui.visuals().dark_mode, name);
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 56.0), egui::Sense::click());
    let fill = if response.hovered() {
        mix(p.surface, p.accent, 0.18)
    } else {
        p.surface
    };
    ui.painter().rect_filled(rect, 7, fill);
    ui.painter().rect_stroke(
        rect,
        7,
        Stroke::new(1.0_f32, p.border),
        egui::StrokeKind::Inside,
    );
    let icon = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 28.0, rect.center().y),
        Vec2::splat(36.0),
    );
    ui.painter().rect_filled(icon, 6, p.raised);
    egui::Image::new(source)
        .fit_to_exact_size(Vec2::splat(20.0))
        .paint_at(
            ui,
            egui::Rect::from_center_size(icon.center(), Vec2::splat(20.0)),
        );
    ui.painter().text(
        egui::pos2(rect.left() + 54.0, rect.top() + 17.0),
        egui::Align2::LEFT_CENTER,
        title,
        FontId::proportional(16.0),
        p.text,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 54.0, rect.top() + 37.0),
        egui::Align2::LEFT_CENTER,
        detail,
        FontId::proportional(13.0),
        p.muted,
    );
    ui.painter().text(
        egui::pos2(rect.right() - 16.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        "›",
        FontId::proportional(22.0),
        p.muted,
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn empty_queue_icon(ui: &mut egui::Ui) {
    let source = if ui.visuals().dark_mode {
        egui::include_image!("../../../../assets/ui/icons/dark-accent/document.svg")
    } else {
        egui::include_image!("../../../../assets/ui/icons/light-accent/document.svg")
    };
    ui.add(egui::Image::new(source).fit_to_exact_size(Vec2::splat(28.0)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_multifora_theme_overrides_the_host_theme() {
        let ctx = egui::Context::default();
        for (host, requested, expected) in [
            (egui::Theme::Light, "dark", egui::Theme::Dark),
            (egui::Theme::Dark, "light", egui::Theme::Light),
        ] {
            let mut output = ctx.run_pass(
                egui::RawInput {
                    system_theme: Some(host),
                    ..Default::default()
                },
                |ctx| {
                    let palette = apply(ctx, requested);
                    assert_eq!(ctx.theme(), expected);
                    assert_eq!(ctx.global_style().visuals.extreme_bg_color, palette.nav);
                    assert_eq!(ctx.global_style().spacing.interact_size.y, CONTROL);
                },
            );
            output.textures_delta.clear();
        }
    }
}

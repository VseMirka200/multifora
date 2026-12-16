//! Цвета, размеры и значки оформления.
use super::motion;
use eframe::egui::{
    self, AtomExt as _, Color32, CornerRadius, FontId, Stroke, TextStyle, Vec2,
};
#[cfg(windows)]
use eframe::egui::FontFamily;

pub const CONTROL: f32 = 28.0;
pub const CHECKBOX_SIZE: f32 = 16.0;
pub const FIELD_GAP: f32 = 3.0;
pub const GAP: f32 = 6.0;
pub const APP_INSET: i8 = 16;
pub const SECTION_GAP: f32 = 8.0;
pub const CARD_INSET: i8 = 8;
pub const DIALOG_INSET: i8 = 10;
const ICON_SIZE: f32 = 18.0;
const NAV_ICON_SIZE: f32 = 16.0;
const POPUP_INDICATOR_WIDTH: f32 = 10.0;
pub const ACTION: f32 = 32.0;
pub const ROW: f32 = 28.0;
pub const SWITCH_WIDTH: f32 = 44.0;
pub const SWITCH_HEIGHT: f32 = 24.0;
pub const SIDEBAR_WIDTH: f32 = 164.0;
pub const SECTION_TEXT_SIZE: f32 = 16.0;
const CAPTION_TEXT_SIZE: f32 = 13.0;
const BODY_TEXT_SIZE: f32 = 14.0;
const TITLE_TEXT_SIZE: f32 = 22.0;

#[derive(Clone, Copy)]
pub struct Palette {
    pub window: Color32,
    pub nav: Color32,
    pub surface: Color32,
    pub raised: Color32,
    pub alternate: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub navigation_text: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub border: Color32,
    pub selection: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub error: Color32,
    pub terminal_bg: Color32,
    pub terminal_text: Color32,
}
fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}
impl Palette {
    pub fn new(light: bool) -> Self {
        if light {
            Self {
                window: rgb(0xf3f5f8),
                nav: Color32::WHITE,
                surface: Color32::WHITE,
                raised: rgb(0xe6eaf0),
                alternate: rgb(0xf4f6f9),
                text: rgb(0x202832),
                muted: rgb(0x596474),
                navigation_text: rgb(0x596474),
                accent: rgb(0x2862b8),
                on_accent: Color32::WHITE,
                border: rgb(0xc9d0dc),
                selection: rgb(0xe5eefc),
                success: rgb(0x21764b),
                warning: rgb(0x8a560e),
                error: rgb(0xa52b38),
                terminal_bg: rgb(0xedf6e9),
                terminal_text: rgb(0x234627),
            }
        } else {
            Self {
                window: rgb(0x191b20),
                nav: rgb(0x14161a),
                surface: rgb(0x22252c),
                raised: rgb(0x2b3039),
                alternate: rgb(0x252932),
                text: rgb(0xf2f4f7),
                muted: rgb(0xa7b0bf),
                navigation_text: Color32::WHITE,
                accent: rgb(0x95b9ff),
                on_accent: rgb(0x14243e),
                border: rgb(0x383e48),
                selection: rgb(0x293b57),
                success: rgb(0x84d5a5),
                warning: rgb(0xf2c277),
                error: rgb(0xf2989b),
                terminal_bg: rgb(0x101a14),
                terminal_text: rgb(0xb3ec99),
            }
        }
    }
}

pub fn apply(ctx: &egui::Context, mode: &str) -> Palette {
    ctx.set_theme(match mode {
        "light" => egui::ThemePreference::Light,
        "dark" => egui::ThemePreference::Dark,
        _ => egui::ThemePreference::System,
    });
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        apply_style(ctx, theme);
    }
    Palette::new(ctx.theme() == egui::Theme::Light)
}

fn apply_style(ctx: &egui::Context, theme: egui::Theme) {
    let light = theme == egui::Theme::Light;
    let p = Palette::new(light);
    let mut style = (*ctx.style_of(theme)).clone();
    style.visuals = if light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    style.visuals.panel_fill = p.window;
    style.visuals.window_fill = p.surface;
    style.visuals.window_stroke = Stroke::new(1.0, p.border);
    style.visuals.extreme_bg_color = p.nav;
    style.visuals.text_edit_bg_color = Some(p.nav);
    style.visuals.code_bg_color = p.raised;
    style.visuals.faint_bg_color = p.alternate;
    style.visuals.override_text_color = Some(p.text);
    style.visuals.weak_text_color = Some(p.muted);
    style.visuals.hyperlink_color = p.accent;
    style.visuals.warn_fg_color = p.warning;
    style.visuals.error_fg_color = p.error;
    style.visuals.text_cursor.stroke = Stroke::new(1.0, p.text);
    style.visuals.selection.bg_fill = p.selection;
    style.visuals.selection.stroke = Stroke::new(1.0_f32, p.accent);
    style.visuals.widgets.noninteractive.bg_fill = p.surface;
    style.visuals.widgets.noninteractive.weak_bg_fill = p.surface;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    style.visuals.widgets.inactive.bg_fill = p.raised;
    style.visuals.widgets.inactive.weak_bg_fill = p.raised;
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    style.visuals.widgets.hovered.bg_fill = p.selection;
    style.visuals.widgets.hovered.weak_bg_fill = p.selection;
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.accent);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text);
    style.visuals.widgets.active = style.visuals.widgets.hovered;
    style.visuals.widgets.open = style.visuals.widgets.hovered;
    for widget in [
        &mut style.visuals.widgets.noninteractive,
        &mut style.visuals.widgets.inactive,
        &mut style.visuals.widgets.hovered,
        &mut style.visuals.widgets.active,
        &mut style.visuals.widgets.open,
    ] {
        widget.corner_radius = CornerRadius::same(6);
    }
    style.spacing.item_spacing = Vec2::new(GAP, FIELD_GAP);
    style.spacing.interact_size = Vec2::new(40.0, CONTROL);
    style.spacing.button_padding = Vec2::new(8.0, FIELD_GAP);
    style.spacing.window_margin = egui::Margin::same(DIALOG_INSET);
    style.spacing.menu_margin = egui::Margin::same(6);
    style.text_styles.extend([
        (TextStyle::Body, FontId::proportional(BODY_TEXT_SIZE)),
        (TextStyle::Button, FontId::proportional(BODY_TEXT_SIZE)),
        (TextStyle::Small, FontId::proportional(CAPTION_TEXT_SIZE)),
        (TextStyle::Heading, FontId::proportional(TITLE_TEXT_SIZE)),
        (TextStyle::Monospace, FontId::monospace(CAPTION_TEXT_SIZE)),
    ]);
    ctx.set_style_of(theme, style);
}

pub fn install_fonts(ctx: &egui::Context) {
    // Шрифт загружается из системы, поэтому его копия не нужна в поставке.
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

#[derive(Clone, Copy)]
pub enum Icon {
    Rename,
    Convert,
    Compress,
    Merge,
    Settings,
    Help,
    AddFile,
    AddFolder,
    Remove,
    Save,
    Queue,
    Folder,
    Guide,
    Updates,
    Document,
    Calendar,
    Camera,
    Number,
    Width,
    Height,
    Search,
    Next,
    ClearSelection,
    SelectAll,
}

#[derive(Clone, Copy)]
enum IconTone {
    Normal,
    Accent,
    Primary,
    White,
}

macro_rules! svg {
    ($variant:expr, $name:literal) => {
        egui::include_image!(concat!(
            "../../../../assets/ui/icons/",
            $variant,
            "/",
            $name,
            ".svg"
        ))
    };
}

macro_rules! themed_icon {
    ($light:expr, $tone:expr, $name:literal $(, $role:ident)*) => {{
        match ($light, $tone) {
            $(themed_icon!(@light $role) => svg!(themed_icon!(@light_dir $role), $name),
              themed_icon!(@dark $role) => svg!(themed_icon!(@dark_dir $role), $name),)*
            (true, _) => svg!("light", $name),
            (false, _) => svg!("dark", $name),
        }
    }};
    (@light accent) => { (true, IconTone::Accent) };
    (@dark accent) => { (false, IconTone::Accent) };
    (@light_dir accent) => { "light-accent" };
    (@dark_dir accent) => { "dark-accent" };
    (@light primary) => { (true, IconTone::Primary) };
    (@dark primary) => { (false, IconTone::Primary) };
    (@light_dir primary) => { "on-color" };
    (@dark_dir primary) => { "ink" };
    (@light white) => { (true, IconTone::White) };
    (@dark white) => { (false, IconTone::White) };
    (@light_dir white) => { "on-color" };
    (@dark_dir white) => { "on-color" };
}

impl Icon {
    fn source(self, light: bool, tone: IconTone) -> egui::ImageSource<'static> {
        match self {
            Self::Rename => themed_icon!(light, tone, "rename", accent, primary, white),
            Self::Convert => themed_icon!(light, tone, "convert", accent, primary, white),
            Self::Compress => themed_icon!(light, tone, "compress", accent, primary, white),
            Self::Merge => themed_icon!(light, tone, "merge", accent, primary, white),
            Self::Settings => themed_icon!(light, tone, "settings", accent, white),
            Self::Help => themed_icon!(light, tone, "help", accent, white),
            Self::AddFile => themed_icon!(light, tone, "add-file", primary),
            Self::AddFolder => themed_icon!(light, tone, "add-folder"),
            Self::Remove => themed_icon!(light, tone, "remove"),
            Self::Save => themed_icon!(light, tone, "save", primary),
            Self::Queue => themed_icon!(light, tone, "queue", accent, white),
            Self::Folder => themed_icon!(light, tone, "choose-folder", accent, white),
            Self::Guide => themed_icon!(light, tone, "guide", accent),
            Self::Updates => themed_icon!(light, tone, "updates", accent, primary),
            Self::Document => themed_icon!(light, tone, "document", accent),
            Self::Calendar => themed_icon!(light, tone, "calendar"),
            Self::Camera => themed_icon!(light, tone, "camera"),
            Self::Number => themed_icon!(light, tone, "number"),
            Self::Width => themed_icon!(light, tone, "width"),
            Self::Height => themed_icon!(light, tone, "height"),
            Self::Search => themed_icon!(light, tone, "search"),
            Self::Next => themed_icon!(light, tone, "next"),
            Self::ClearSelection => themed_icon!(light, tone, "clear-selection"),
            Self::SelectAll => themed_icon!(light, tone, "select-all"),
        }
    }

    fn image(self, ui: &egui::Ui, tone: IconTone, size: f32) -> egui::Image<'static> {
        egui::Image::new(self.source(!ui.visuals().dark_mode, tone))
            .fit_to_exact_size(Vec2::splat(size))
    }
}

pub fn icon_button(ui: &mut egui::Ui, icon: Icon, text: &str) -> egui::Response {
    ui.add(icon_text_button(ui, icon, text))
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

pub fn icon_text_button<'a>(
    ui: &egui::Ui,
    icon: Icon,
    text: impl Into<egui::WidgetText> + 'a,
) -> egui::Button<'a> {
    let text: egui::WidgetText = text.into();
    egui::Button::new((icon.image(ui, IconTone::Normal, ICON_SIZE), text))
        .gap(GAP)
        .min_size(Vec2::new(0.0, CONTROL))
}

pub fn update_check_button(
    ui: &mut egui::Ui,
    label: egui::RichText,
    enabled: bool,
    checking: bool,
) -> egui::Response {
    if !checking {
        return ui.add_enabled(enabled, icon_text_button(ui, Icon::Updates, label));
    }

    let spinner_id = egui::IdSalt::new("update_check_spinner");
    let icon_space = egui::Atom::custom(spinner_id, Vec2::splat(ICON_SIZE));
    let button = ui
        .add_enabled_ui(false, |ui| {
            egui::Button::new((icon_space, label))
                .gap(GAP)
                .min_size(Vec2::new(0.0, CONTROL))
                .atom_ui(ui)
        })
        .inner;
    if let Some(rect) = button.rect(spinner_id) {
        let palette = Palette::new(!ui.visuals().dark_mode);
        egui::Spinner::new()
            .color(palette.accent)
            .paint_at(ui, rect);
    }
    button.response
}

fn button_width(ui: &egui::Ui, text: &str) -> f32 {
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

pub fn popup_button(ui: &egui::Ui, label: String, width: f32) -> egui::Button<'static> {
    let label_width = width - 2.0 * ui.spacing().button_padding.x - GAP - POPUP_INDICATOR_WIDTH;
    let indicator_space = egui::Atom {
        size: Some(Vec2::new(POPUP_INDICATOR_WIDTH, 0.0)),
        ..Default::default()
    };
    egui::Button::new((label.atom_max_width(label_width), indicator_space))
        .gap(GAP)
        .min_size(Vec2::new(width, CONTROL))
        .truncate()
}

pub fn paint_popup_indicator(ui: &egui::Ui, button: &egui::Response) {
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(button));
    let center = button.rect.right_center()
        - Vec2::new(
            ui.spacing().button_padding.x + POPUP_INDICATOR_WIDTH / 2.0,
            0.0,
        );
    let direction = if open { -1.0 } else { 1.0 };
    let color = Palette::new(!ui.visuals().dark_mode).muted;
    ui.painter().add(egui::Shape::line(
        vec![
            center + Vec2::new(-4.0, -2.0 * direction),
            center + Vec2::new(0.0, 2.0 * direction),
            center + Vec2::new(4.0, -2.0 * direction),
        ],
        Stroke::new(1.2, color),
    ));
}
pub fn field_label(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let palette = Palette::new(!ui.visuals().dark_mode);
    ui.label(egui::RichText::new(text).small().color(palette.muted))
}

pub fn combo_box(id: &str, width: f32) -> egui::ComboBox<'_> {
    egui::ComboBox::from_id_salt(id)
        .width(width)
        .wrap_mode(egui::TextWrapMode::Truncate)
        .icon(|_, _, _, _| {})
}

pub fn segmented(ui: &mut egui::Ui, options: &[&str], selected: usize) -> Option<usize> {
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
    ui.add(primary_button(ui, p, icon, text, ui.is_enabled()))
}

pub fn primary_button(
    ui: &egui::Ui,
    p: Palette,
    icon: Icon,
    text: impl Into<String>,
    enabled: bool,
) -> egui::Button<'static> {
    let (tone, color, fill) = if enabled {
        (IconTone::Primary, p.on_accent, p.accent)
    } else {
        (IconTone::Normal, p.muted, p.raised)
    };
    egui::Button::new((
        icon.image(ui, tone, ICON_SIZE),
        egui::RichText::new(text).color(color),
    ))
    .fill(fill)
    .stroke(Stroke::new(1.0, p.border))
    .gap(GAP)
    .min_size(Vec2::new(0.0, CONTROL))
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

fn indicator_rect(ui: &egui::Ui, id: egui::Id, target: egui::Rect, duration: f32) -> egui::Rect {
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

fn selection_shape(rect: egui::Rect, p: Palette) -> egui::Shape {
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

fn paint_hover(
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

pub fn support_tile(ui: &mut egui::Ui, p: Palette, icon: Icon, title: &str) -> egui::Response {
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
    const TILE_ICON_SIZE: f32 = 32.0;
    let icon_rect = egui::Rect::from_min_size(
        rect.left_top() + Vec2::splat(14.0),
        Vec2::splat(TILE_ICON_SIZE),
    );
    icon.image(ui, IconTone::Accent, TILE_ICON_SIZE)
        .paint_at(ui, icon_rect);
    ui.painter().text(
        rect.left_bottom() + Vec2::new(14.0, -14.0),
        egui::Align2::LEFT_BOTTOM,
        title,
        FontId::proportional(SECTION_TEXT_SIZE),
        p.text,
    );
    paint_icon(
        ui,
        Icon::Next,
        rect.right_center() - Vec2::new(20.0, 0.0),
        NAV_ICON_SIZE,
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), title));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn empty_queue_icon(ui: &mut egui::Ui) {
    let palette = Palette::new(!ui.visuals().dark_mode);
    let (badge, _) = ui.allocate_exact_size(egui::vec2(52.0, 42.0), egui::Sense::hover());
    ui.painter().rect_filled(badge, 8, palette.raised);
    Icon::Queue.image(ui, IconTone::Accent, 26.0).paint_at(
        ui,
        egui::Rect::from_center_size(badge.center(), Vec2::splat(26.0)),
    );
}

pub fn paint_icon(ui: &egui::Ui, icon: Icon, center: egui::Pos2, size: f32) {
    icon.image(ui, IconTone::Normal, size)
        .paint_at(ui, egui::Rect::from_center_size(center, Vec2::splat(size)));
}

pub fn app_icon_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique("multifora_icon_texture");
    if let Some(texture) = ctx.data(|data| data.get_temp(id)) {
        return Some(texture);
    }
    let icon = crate::app_icon()?;
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [icon.width as usize, icon.height as usize],
        &icon.rgba,
    );
    let texture = ctx.load_texture("multifora-icon", image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
    Some(texture)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_text_contrasts_with_its_surfaces() {
        let luminance = |color: Color32| {
            let linear = egui::Rgba::from(color);
            0.2126 * linear.r() + 0.7152 * linear.g() + 0.0722 * linear.b()
        };
        let check = |text, background| {
            let foreground = luminance(text);
            let surface = luminance(background);
            let ratio = (foreground.max(surface) + 0.05) / (foreground.min(surface) + 0.05);
            assert!(ratio >= 4.5, "{text:?} on {background:?}: {ratio:.2}");
        };
        for light in [false, true] {
            let p = Palette::new(light);
            for background in [
                p.window,
                p.nav,
                p.surface,
                p.raised,
                p.alternate,
                p.selection,
            ] {
                for text in [p.text, p.muted, p.accent, p.success, p.warning, p.error] {
                    check(text, background);
                }
            }
            check(p.navigation_text, p.nav);
            check(p.navigation_text, p.selection);
            check(p.on_accent, p.accent);
            check(p.terminal_text, p.terminal_bg);
        }
    }

    #[test]
    fn update_check_spinner_stays_inside_the_button() {
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let render = |checking: bool, time| {
            let mut bounds = egui::Rect::NOTHING;
            let mut output = ctx.run_pass(
                egui::RawInput {
                    time: Some(time),
                    ..Default::default()
                },
                |ctx| {
                    ctx.root_ui(|ui| {
                        let button = update_check_button(
                            ui,
                            egui::RichText::new("Проверить обновления"),
                            !checking,
                            checking,
                        );
                        assert_eq!(button.enabled(), !checking);
                        bounds = button.rect;
                    });
                },
            );
            output.textures_delta.clear();
            (bounds, output.shapes)
        };
        let (idle, _) = render(false, 0.1);
        let (checking, shapes) = render(true, 0.2);
        assert_eq!(idle, checking);
        assert!(shapes
            .iter()
            .any(|item| matches!(&item.shape, egui::Shape::Path(_))
                && checking.contains_rect(item.shape.visual_bounding_rect())));
    }

    #[test]
    fn bundled_icons_load_at_control_and_high_dpi_sizes() {
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        assert!(Icon::Rename
            .source(false, IconTone::Accent)
            .uri()
            .unwrap()
            .ends_with("/dark-accent/rename.svg"));
        assert!(Icon::AddFile
            .source(false, IconTone::Primary)
            .uri()
            .unwrap()
            .ends_with("/ink/add-file.svg"));
        assert!(Icon::AddFile
            .source(true, IconTone::Primary)
            .uri()
            .unwrap()
            .ends_with("/on-color/add-file.svg"));
        let mut output = ctx.run_pass(egui::RawInput::default(), |ctx| {
            for icon in [
                Icon::Rename,
                Icon::Convert,
                Icon::Compress,
                Icon::Merge,
                Icon::Settings,
                Icon::Help,
                Icon::AddFile,
                Icon::AddFolder,
                Icon::Remove,
                Icon::Save,
                Icon::Queue,
                Icon::Folder,
                Icon::Guide,
                Icon::Updates,
                Icon::Document,
                Icon::Calendar,
                Icon::Camera,
                Icon::Number,
                Icon::Width,
                Icon::Height,
                Icon::Search,
                Icon::Next,
                Icon::ClearSelection,
                Icon::SelectAll,
            ] {
                for light in [false, true] {
                    for tone in [
                        IconTone::Normal,
                        IconTone::Accent,
                        IconTone::Primary,
                        IconTone::White,
                    ] {
                        for size in [ICON_SIZE, 2.0 * ICON_SIZE] {
                            let source = icon.source(light, tone);
                            let name = source.uri().unwrap().to_owned();
                            let image =
                                egui::Image::new(source).fit_to_exact_size(Vec2::splat(size));
                            let loaded = image
                                .load_for_size(ctx, Vec2::splat(size))
                                .unwrap_or_else(|error| panic!("{name}: {error}"));
                            assert!(
                                matches!(loaded, egui::load::TexturePoll::Ready { .. }),
                                "{name}: waiting for icon texture"
                            );
                        }
                    }
                }
            }
            let about_icon = app_icon_texture(ctx).expect("application icon");
            let icon = crate::app_icon().unwrap();
            assert_eq!(
                about_icon.size(),
                [icon.width as usize, icon.height as usize]
            );
            assert_eq!(app_icon_texture(ctx).unwrap().id(), about_icon.id());
        });
        output.textures_delta.clear();
    }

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
                    for theme in [egui::Theme::Light, egui::Theme::Dark] {
                        let style = ctx.style_of(theme);
                        let palette = Palette::new(theme == egui::Theme::Light);
                        assert_eq!(style.visuals.window_fill, palette.surface);
                        assert_eq!(style.visuals.text_edit_bg_color(), palette.nav);
                        assert_eq!(style.visuals.weak_text_color(), palette.muted);
                        assert_eq!(style.visuals.strong_text_color(), palette.text);
                        assert_eq!(
                            style.visuals.text_cursor.stroke,
                            Stroke::new(1.0, palette.text)
                        );
                        assert_eq!(style.visuals.widgets.open.bg_fill, palette.selection);
                        assert_eq!(TextStyle::Small.resolve(&style).size, CAPTION_TEXT_SIZE);
                        assert_eq!(TextStyle::Body.resolve(&style).size, BODY_TEXT_SIZE);
                        assert_eq!(TextStyle::Heading.resolve(&style).size, TITLE_TEXT_SIZE);
                    }
                },
            );
            output.textures_delta.clear();
        }
    }
}

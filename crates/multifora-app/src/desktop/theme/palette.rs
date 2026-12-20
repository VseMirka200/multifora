//! Палитры, стили egui и выбор системных шрифтов.

use super::{
    BODY_TEXT_SIZE, CAPTION_TEXT_SIZE, CONTROL, DIALOG_INSET, FIELD_GAP, GAP, TITLE_TEXT_SIZE,
};
#[cfg(windows)]
use eframe::egui::FontFamily;
use eframe::egui::{self, Color32, CornerRadius, FontId, Stroke, TextStyle, Vec2};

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

use eframe::egui::{self, Vec2};

use super::Palette;

#[derive(Clone, Copy)]
pub enum Icon {
    Rename,
    Convert,
    Compress,
    Merge,
    Settings,
    Help,
    Heart,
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
pub(super) enum IconTone {
    Normal,
    Accent,
    Primary,
    White,
}

macro_rules! svg {
    ($variant:expr, $name:literal) => {
        egui::include_image!(concat!(
            "../../../../../assets/ui/icons/",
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
    pub(super) fn source(self, light: bool, tone: IconTone) -> egui::ImageSource<'static> {
        match self {
            Self::Rename => themed_icon!(light, tone, "rename", accent, primary, white),
            Self::Convert => themed_icon!(light, tone, "convert", accent, primary, white),
            Self::Compress => themed_icon!(light, tone, "compress", accent, primary, white),
            Self::Merge => themed_icon!(light, tone, "merge", accent, primary, white),
            Self::Settings => themed_icon!(light, tone, "settings", accent, white),
            Self::Help => themed_icon!(light, tone, "help", accent, white),
            Self::Heart => themed_icon!(light, tone, "heart", accent),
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

    pub(super) fn image(self, ui: &egui::Ui, tone: IconTone, size: f32) -> egui::Image<'static> {
        egui::Image::new(self.source(!ui.visuals().dark_mode, tone))
            .fit_to_exact_size(Vec2::splat(size))
    }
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

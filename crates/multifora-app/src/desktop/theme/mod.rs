//! Общая тема, метрики интерфейса и публичные компоненты оформления.

mod controls;
mod icons;
mod interaction;
mod navigation;
mod palette;

pub use controls::{
    card, centered_button, checkbox, combo_box, dialog, field_label, icon_button,
    icon_button_width, icon_text_button, paint_popup_indicator, popup_button, primary_button,
    primary_icon_button, segmented, segmented_with_tooltips, switch, update_check_button,
};
pub use icons::{app_icon_texture, empty_queue_icon, paint_icon, Icon};
pub use interaction::drop_outline;
pub use navigation::{
    arrow_selection, navigation, navigation_button, support_tile, NavigationStyle,
};
pub use palette::{apply, install_fonts, Palette};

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

#[cfg(test)]
mod tests;

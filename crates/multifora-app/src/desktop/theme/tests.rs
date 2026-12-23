use super::icons::IconTone;
use super::*;
use eframe::egui::{self, Color32, Stroke, TextStyle, Vec2};

// Проверяет контраст текста палитры с фоновыми поверхностями.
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

// Проверяет, что индикатор проверки обновлений помещается в кнопку.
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

// Проверяет загрузку встроенных значков в размерах элементов управления и для высокого DPI.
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
            Icon::Heart,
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
                        let image = egui::Image::new(source).fit_to_exact_size(Vec2::splat(size));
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
            about_icon.resolution(),
            [icon.width as usize, icon.height as usize]
        );
        assert_eq!(app_icon_texture(ctx).unwrap().id(), about_icon.id());
    });
    output.textures_delta.clear();
}

// Проверяет приоритет явно выбранной темы программы над системной.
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

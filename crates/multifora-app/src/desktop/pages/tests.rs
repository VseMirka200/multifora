use super::*;
use multifora_app::merge_preview::{sources, PreviewEvent};
use std::{sync::mpsc, time::Duration};

// Проверяет освобождение данных миниатюр за пределами видимой области.
#[test]
fn visible_thumbnail_requests_drop_offscreen_data() {
    let ctx = egui::Context::default();
    let (sender, requested) = mpsc::sync_channel(1);
    let mut pages = Pages {
        requests: Some(sender),
        ..Pages::default()
    };
    pages.thumbnails.insert((0, 0), vec![1]);
    pages.request_visible(&ctx, HashSet::from([(0, 2), (0, 1)]));
    assert_eq!(requested.try_recv().unwrap(), [(0, 1), (0, 2)]);
    assert!(pages.thumbnails.is_empty());
    pages.thumbnails.insert((0, 1), vec![1]);
    pages.request_visible(&ctx, HashSet::from([(0, 1), (0, 3)]));
    assert_eq!(requested.try_recv().unwrap(), [(0, 3)]);
    assert!(pages.thumbnails.contains_key(&(0, 1)));
}

// Проверяет отображение индикатора загрузки поверх предпросмотра до получения страниц.
#[test]
fn loading_covers_the_preview_while_pages_arrive() {
    use super::super::Desktop;
    use multifora_app::merge_preview::Thumbnail;
    use multifora_platform::{filesystem::ScratchDir, profile::Profile};

    let ctx = egui::Context::default();
    let scratch = ScratchDir::new(&std::env::temp_dir()).unwrap();
    let profile = Profile::from_home(scratch.path());
    let resources = multifora_app::controller::Resources {
        root: scratch.path().to_path_buf(),
        engine_cache: scratch.path().to_path_buf(),
    };
    let mut controller = Controller::open(profile, resources).unwrap();
    controller.queue.filter.page = multifora_app::queue::Page::Merge;
    let path = scratch.path().join("input.pdf");
    std::fs::write(&path, b"example").unwrap();
    controller
        .queue
        .append(multifora_platform::metadata::read_file_item(&path, true).unwrap())
        .unwrap();
    let mut desktop = Desktop::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        controller,
        vec![],
        true,
    );
    desktop.pages.signature = sources(&[path]).unwrap().into();
    desktop.pages.next_check = Instant::now() + Duration::from_secs(30);
    let (sender, events) = std::sync::mpsc::channel();
    desktop.pages.job = Some(PreviewJob {
        events,
        cancel: Default::default(),
    });
    let overlay_color = desktop.palette.window.gamma_multiply(0.55);
    let mut frame = eframe::Frame::_new_kittest();
    let mut render = || {
        let mut output = ctx.run_pass(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 550.0),
                )),
                ..Default::default()
            },
            |ctx| ctx.root_ui(|ui| eframe::App::ui(&mut desktop, ui, &mut frame)),
        );
        output.textures_delta.clear();
        output.shapes
    };
    let loading_rect = |shapes: &[egui::epaint::ClippedShape]| {
        shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect) if rect.fill == overlay_color => Some(rect.rect),
            _ => None,
        })
    };
    let text_position = |shapes: &[egui::epaint::ClippedShape], label| {
        shapes.iter().position(
            |shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == label),
        )
    };

    render();
    let initial = render();
    let rect = loading_rect(&initial).unwrap();
    assert!(rect.left() > 176.0 && rect.width() > 600.0 && rect.height() > 300.0);
    let label = text_position(&initial, "Загрузка всех страниц").unwrap();
    if let egui::Shape::Text(text) = &initial[label].shape {
        let bounds = text.visual_bounding_rect();
        assert!((bounds.center().x - rect.center().x).abs() <= 2.0);
        assert!((bounds.center().y - rect.center().y).abs() <= 30.0);
    }

    sender
        .send(PreviewEvent::Page(Thumbnail {
            index: (0, 0),
            png: include_bytes!("../../../../multifora-platform/tests/fixtures/other.png").to_vec(),
        }))
        .unwrap();
    let partial = render();
    assert_eq!(loading_rect(&partial), Some(rect));
    let page = text_position(&partial, "Страница 1").unwrap();
    let overlay = partial
        .iter()
        .position(
            |shape| matches!(&shape.shape, egui::Shape::Rect(shape) if shape.fill == overlay_color),
        )
        .unwrap();
    assert!(page < overlay);

    sender.send(PreviewEvent::Finished(Ok(()))).unwrap();
    let ready = render();
    assert!(loading_rect(&ready).is_none());
    assert!(text_position(&ready, "Страница 1").is_some());
}

// Проверяет порядок страниц в предпросмотре после перетаскивания.
#[test]
fn preview_order_matches_the_order_after_dropping() {
    let original: Vec<_> = (0..5).map(|page| (0, page)).collect();
    for from in 0..original.len() {
        for to in 0..original.len() {
            let preview: Vec<_> = (0..original.len())
                .map(|index| original[index_before_move(from, to, index)])
                .collect();
            let mut order = PageOrder::default();
            order.pages.clone_from(&original);
            order.move_page(from, to);
            assert_eq!(preview, order.pages);
        }
    }
}

// Проверяет центрирование содержимого карточки предпросмотра.
#[test]
fn preview_card_centers_its_contents() {
    let ctx = egui::Context::default();
    let palette = theme::apply(&ctx, "dark");
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../multifora-platform/tests/fixtures/other.png");
    let mut pages = Pages {
        signature: sources(&[fixture]).unwrap().into(),
        ready: true,
        ..Pages::default()
    };
    let page = (0, 0);
    pages.order.pages.push(page);
    pages.thumbnails.insert(
        page,
        include_bytes!("../../../../multifora-platform/tests/fixtures/other.png").to_vec(),
    );
    let root = multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
    let profile = multifora_platform::profile::Profile::from_home(root.path());
    let resources = multifora_app::controller::Resources {
        root: root.path().to_path_buf(),
        engine_cache: root.path().to_path_buf(),
    };
    let app = Controller::open(profile, resources).unwrap();
    let mut output = ctx.run_pass(egui::RawInput::default(), |ctx| {
        ctx.root_ui(|ui| egui::CentralPanel::default().show(ui, |ui| pages.show(ui, &app)));
    });
    output.textures_delta.clear();
    let card = output
        .shapes
        .iter()
        .find_map(|item| match &item.shape {
            egui::Shape::Rect(rect) if rect.fill == palette.surface => Some(rect.rect),
            _ => None,
        })
        .unwrap();
    let label_rect = |label| {
        output
            .shapes
            .iter()
            .find_map(|item| match &item.shape {
                egui::Shape::Text(text) if text.galley.text() == label => {
                    Some(text.galley.rect.translate(text.pos.to_vec2()))
                }
                _ => None,
            })
            .unwrap()
    };
    let number = label_rect("1");
    let caption = label_rect("other.png").union(label_rect("Страница 1"));
    let texture = pages.images[&page].id();
    let thumbnail = output
        .shapes
        .iter()
        .find_map(|item| match &item.shape {
            egui::Shape::Rect(rect)
                if rect
                    .brush
                    .as_ref()
                    .is_some_and(|brush| brush.fill_texture_id == texture) =>
            {
                Some(rect.rect)
            }
            _ => None,
        })
        .unwrap();
    for bounds in [number, thumbnail, caption] {
        assert!(
            (card.center().y - bounds.center().y).abs() <= 1.0,
            "{card:?} {bounds:?}"
        );
    }
}

// Проверяет создание текстур видимых строк и освобождение при закрытии.
#[test]
fn allocates_textures_for_visible_rows_and_releases_them_on_close() {
    let ctx = egui::Context::default();
    let mut pages = Pages::default();
    let bytes = include_bytes!("../../../../multifora-platform/tests/fixtures/other.png");
    for index in 0..250 {
        let page = (0, index);
        pages.order.pages.push(page);
        pages.thumbnails.insert(page, bytes.to_vec());
    }
    let root = multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
    let profile = multifora_platform::profile::Profile::from_home(root.path());
    let resources = multifora_app::controller::Resources {
        root: root.path().to_path_buf(),
        engine_cache: root.path().to_path_buf(),
    };
    let app = Controller::open(profile, resources).unwrap();
    for (height, visible_pages) in [(360.0, 15), (320.0, 12)] {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(740.0, height),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_pass(input, |ctx| {
            ctx.root_ui(|ui| {
                egui::CentralPanel::default().show(ui, |ui| pages.show(ui, &app));
            });
        });
        output.textures_delta.clear();
        assert_eq!(
            pages.images.keys().copied().collect::<HashSet<_>>(),
            (0..visible_pages).map(|page| (0, page)).collect()
        );
    }
    assert_eq!(pages.thumbnails.len(), 250);
    pages.clear();
    assert!(pages.images.is_empty());
    assert!(pages.thumbnails.is_empty());
}

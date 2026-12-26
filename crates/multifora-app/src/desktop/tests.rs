use super::*;
use eframe::egui;
use std::time::Duration;

#[test]
fn dropped_folder_prompts_once_and_imports_the_selected_tree() {
    #[derive(Debug)]
    struct DroppedFolder(PathBuf);

    impl egui::DroppedFile for DroppedFolder {
        fn path(&self) -> &std::path::Path {
            &self.0
        }

        fn bytes(&self) -> Result<Vec<u8>, String> {
            Err("A folder has no file contents".into())
        }
    }

    let ctx = egui::Context::default();
    let scratch = multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
    let parent = scratch.path().join("Документы");
    let child = parent.join("Вложенная папка");
    let file = child.join("отчёт.pdf");
    std::fs::create_dir_all(&child).unwrap();
    std::fs::write(&file, b"example").unwrap();
    let profile = multifora_platform::profile::Profile::from_home(scratch.path());
    let resources = multifora_app::controller::Resources {
        root: scratch.path().to_owned(),
        engine_cache: scratch.path().to_owned(),
    };
    let mut desktop = Desktop::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        Controller::open(profile, resources).unwrap(),
        vec![],
        true,
    );
    let mut frame = eframe::Frame::_new_kittest();
    let mut render = |desktop: &mut Desktop, input| {
        let mut output = ctx.run_pass(input, |ctx| {
            ctx.root_ui(|ui| eframe::App::ui(desktop, ui, &mut frame));
        });
        output.textures_delta.clear();
    };
    desktop.accept_paths(
        vec![parent.clone(), file.clone()],
        path_intake::PathKinds {
            folders: true,
            files: true,
        },
        false,
    );
    render(
        &mut desktop,
        egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        },
    );
    assert!(desktop.dialog.is_none());
    assert!(!desktop.app.busy());
    assert!(desktop.app.queue.rows().is_empty());
    render(
        &mut desktop,
        egui::RawInput {
            dropped_files: vec![std::sync::Arc::new(DroppedFolder(parent.clone()))],
            ..Default::default()
        },
    );
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while desktop.dialog.is_none() {
        assert!(std::time::Instant::now() < deadline);
        render(&mut desktop, egui::RawInput::default());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(matches!(desktop.dialog, Some(Dialog::Folders { .. })));
    render(
        &mut desktop,
        egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Num2,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        },
    );
    while desktop.app.busy() || desktop.path_intake.busy() {
        assert!(std::time::Instant::now() < deadline);
        render(&mut desktop, egui::RawInput::default());
        assert!(desktop.dialog.is_none());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(desktop.dialog.is_none());
    let imported: Vec<_> = desktop
        .app
        .queue
        .rows()
        .iter()
        .map(|row| row.item.path.clone())
        .collect();
    assert_eq!(imported, [parent, child, file]);
}

#[test]
fn desktop_text_fields_accept_unicode_paste() {
    use egui::accesskit::{Action, ActionRequest, Role, TreeId};

    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let scratch = multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
    let profile = multifora_platform::profile::Profile::from_home(scratch.path());
    let resources = multifora_app::controller::Resources {
        root: scratch.path().to_path_buf(),
        engine_cache: scratch.path().to_path_buf(),
    };
    let controller = Controller::open(profile, resources).unwrap();
    let mut desktop = Desktop::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        controller,
        vec![],
        true,
    );
    let mut frame = eframe::Frame::_new_kittest();
    let mut render = |desktop: &mut Desktop, events| {
        let mut output = ctx.run_pass(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1128.0, 804.0),
                )),
                events,
                ..Default::default()
            },
            |ctx| ctx.root_ui(|ui| eframe::App::ui(desktop, ui, &mut frame)),
        );
        output.textures_delta.clear();
        (
            output.platform_output.accesskit_update.unwrap().nodes,
            output.platform_output.ime,
        )
    };
    let mut check_paste = |desktop: &mut Desktop, initial: &str| {
        render(desktop, vec![]);
        let (nodes, _) = render(desktop, vec![]);
        let (id, field) = nodes
            .iter()
            .find(|(_, node)| node.role() == Role::TextInput && node.value() == Some(initial))
            .unwrap_or_else(|| panic!("Missing text field with value {initial:?}"));
        let (_, ime) = render(
            desktop,
            vec![egui::Event::AccessKitActionRequest(ActionRequest {
                action: Action::Focus,
                target_tree: TreeId::ROOT,
                target_node: *id,
                data: None,
            })],
        );
        let bounds = field.bounds().unwrap();
        let caret = ime.unwrap().cursor_rect;
        assert!(
            (bounds.y1 - bounds.y0 - f64::from(theme::CONTROL)).abs() <= 1.0,
            "{initial}: {bounds:?}"
        );
        assert!(
            (f64::from(caret.center().y) - (bounds.y0 + bounds.y1) / 2.0).abs() <= 1.5,
            "{initial}: {caret:?} in {bounds:?}"
        );
        let (nodes, _) = render(desktop, vec![egui::Event::Paste("—Жé😀".into())]);
        let edited = nodes.iter().find(|(node_id, _)| node_id == id).unwrap();
        assert_eq!(edited.1.value().unwrap(), format!("{initial}—Жé😀"));
    };

    desktop.app.queue.filter.page = Page::Convert;
    desktop.app.queue.filter.query = "search".into();
    desktop.conversion_mode = ConversionOutputMode::Custom;
    desktop.conversion_path = "conversion".into();
    check_paste(&mut desktop, "search");
    check_paste(&mut desktop, "conversion");

    desktop.app.queue.filter.page = Page::Compress;
    desktop.image_mode = ImageOutputMode::Custom;
    desktop.image_path = "images".into();
    check_paste(&mut desktop, "images");
    desktop.compression_kind = CompressionKind::Pdf;
    desktop.pdf_mode = ImageOutputMode::Custom;
    desktop.pdf_path = "pdf".into();
    check_paste(&mut desktop, "pdf");

    desktop.dialog = Some(Dialog::ManualRename(
        multifora_core::queue::QueueId(0),
        "file".into(),
    ));
    check_paste(&mut desktop, "file");
    desktop.dialog = None;
    desktop.app.queue.filter.page = Page::Rename;
    desktop.rename.rule = multifora_core::templates::CUSTOM_RENAME_RULE.into();
    desktop
        .rename
        .data
        .insert("template".into(), "{name}".into());
    check_paste(&mut desktop, "{name}");
    desktop.library.begin_save(&desktop.rename, &desktop.app);
    check_paste(&mut desktop, "Мой шаблон 1");
}

// Проверяет, что подтверждение переименования требует нового нажатия Enter.
#[test]
fn rename_requires_a_fresh_confirmation_unless_skipping_is_enabled() {
    let ctx = egui::Context::default();
    let scratch = multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
    let profile = multifora_platform::profile::Profile::from_home(scratch.path());
    let resources = multifora_app::controller::Resources {
        root: scratch.path().to_path_buf(),
        engine_cache: scratch.path().to_path_buf(),
    };
    let mut controller = Controller::open(profile, resources).unwrap();
    controller.queue.filter.page = Page::Rename;
    let source = scratch.path().join("input.pdf");
    std::fs::write(&source, b"example").unwrap();
    controller
        .queue
        .append(multifora_platform::metadata::read_file_item(&source, true).unwrap())
        .unwrap();
    let mut desktop = Desktop::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        controller,
        vec![],
        true,
    );
    desktop.rename.rule = "Добавить текст".into();
    desktop.rename.data.insert("text".into(), "new-".into());
    desktop
        .rename
        .data
        .insert("position".into(), "start".into());
    desktop.refresh();
    let mut frame = eframe::Frame::_new_kittest();
    let mut render = |desktop: &mut Desktop, events| {
        let mut output = ctx.run_pass(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 550.0),
                )),
                events,
                ..Default::default()
            },
            |ctx| ctx.root_ui(|ui| eframe::App::ui(desktop, ui, &mut frame)),
        );
        output.textures_delta.clear();
    };
    let enter = |pressed| egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    render(&mut desktop, vec![]);
    let id = desktop.app.queue.rows()[0].id;
    desktop.app.queue.set_checked(id, true);
    desktop.app.settings.skip_copy_confirmations = true;
    render(&mut desktop, vec![enter(true)]);
    assert!(matches!(
        desktop.dialog,
        Some(Dialog::Confirm {
            operation: Some(_),
            title: "Подтверждение переименования",
            ..
        })
    ));
    assert!(!desktop.app.operating());
    render(&mut desktop, vec![enter(true)]);
    assert!(matches!(
        desktop.dialog,
        Some(Dialog::Confirm {
            operation: Some(_),
            ..
        })
    ));
    assert!(!desktop.app.operating());
    render(&mut desktop, vec![enter(false), enter(true)]);
    assert!(desktop.dialog.is_none());
    assert!(desktop.app.operating());
    let wait_for_rename = |desktop: &mut Desktop| {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while desktop.app.operating() {
            assert!(std::time::Instant::now() < deadline);
            desktop.app.poll();
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    wait_for_rename(&mut desktop);
    let renamed = scratch.path().join("new-input.pdf");
    assert_eq!(std::fs::read(&renamed).unwrap(), b"example");

    desktop.dialog = Some(Dialog::Remove(HashSet::from([id]), false, false));
    render(
        &mut desktop,
        vec![
            enter(false),
            egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    assert!(desktop.dialog.is_none());
    assert!(desktop.app.queue.row(id).is_some());

    desktop.dialog = Some(Dialog::Remove(HashSet::from([id]), false, false));
    render(&mut desktop, vec![enter(true)]);
    assert!(desktop.dialog.is_none());
    assert!(desktop.app.queue.row(id).is_none());
    assert_eq!(std::fs::read(&renamed).unwrap(), b"example");

    desktop
        .app
        .queue
        .append(multifora_platform::metadata::read_file_item(&renamed, true).unwrap())
        .unwrap();
    desktop.app.settings.skip_operation_confirmations = true;
    desktop.refresh();
    render(&mut desktop, vec![enter(false), enter(true)]);
    assert!(desktop.dialog.is_none());
    assert!(desktop.app.operating());
    wait_for_rename(&mut desktop);
    assert_eq!(
        std::fs::read(scratch.path().join("new-new-input.pdf")).unwrap(),
        b"example"
    );
}

// Проверяет автоматическое определение DOCX и других однозначных исходных форматов.
#[test]
fn conversion_infers_docx_and_only_unambiguous_input_types() {
    let ctx = egui::Context::default();
    let scratch = multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
    let profile = multifora_platform::profile::Profile::from_home(scratch.path());
    let resources = multifora_app::controller::Resources {
        root: scratch.path().to_path_buf(),
        engine_cache: scratch.path().to_path_buf(),
    };
    let mut controller = Controller::open(profile, resources).unwrap();
    controller.queue.filter.page = Page::Convert;
    let mut desktop = Desktop::new(
        &eframe::CreationContext::_new_kittest(ctx),
        controller,
        vec![],
        true,
    );
    for (paths, category, source) in [
        (
            &["first.docx", "second.DOCX"][..],
            Some(Category::Document),
            Some(Format::Docx),
        ),
        (
            &["first.docx", "second.odt"][..],
            Some(Category::Document),
            None,
        ),
        (&["first.docx", "second.png"][..], None, None),
        (&["first.html"][..], None, None),
    ] {
        desktop.app.queue.clear();
        desktop.category = None;
        desktop.source = None;
        for path in paths {
            desktop
                .app
                .queue
                .append(multifora_core::files::FileItem::from_parts(
                    scratch.path().join(path),
                    true,
                    0,
                ))
                .unwrap();
        }
        desktop.refresh();
        assert_eq!((desktop.category, desktop.source), (category, source));
    }
}

#[test]
fn compression_infers_the_type_of_files_selected_for_processing() {
    use multifora_core::{files::FileItem, operations::PdfMethod};

    let ctx = egui::Context::default();
    let scratch = multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
    let profile = multifora_platform::profile::Profile::from_home(scratch.path());
    let resources = multifora_app::controller::Resources {
        root: scratch.path().to_path_buf(),
        engine_cache: scratch.path().to_path_buf(),
    };
    let mut controller = Controller::open(profile, resources).unwrap();
    controller.queue.filter.page = Page::Compress;
    let append = |queue: &mut multifora_app::queue::Queue, name| {
        queue
            .append(FileItem::from_parts(scratch.path().join(name), true, 0))
            .unwrap()
            .unwrap()
    };
    let pdf = append(&mut controller.queue, "report.PDF");
    append(&mut controller.queue, "notes.docx");
    let mut desktop = Desktop::new(
        &eframe::CreationContext::_new_kittest(ctx),
        controller,
        vec![],
        true,
    );
    desktop.refresh();
    assert_eq!(desktop.compression().compression_type, CompressionKind::Pdf);
    assert_eq!(desktop.compression().pdf_method, PdfMethod::Auto);
    assert_eq!(desktop.launch_state().2, 1);

    let image = append(&mut desktop.app.queue, "photo.png");
    desktop.refresh();
    assert_eq!(desktop.compression().compression_type, CompressionKind::Pdf);

    desktop.app.queue.set_checked(image, true);
    desktop.refresh();
    assert_eq!(
        desktop.compression().compression_type,
        CompressionKind::Image
    );
    assert_eq!(desktop.compression().level, 65);
    assert_eq!(desktop.launch_state().2, 1);

    desktop.app.queue.set_checked(pdf, true);
    desktop.app.queue.set_checked(image, false);
    desktop.refresh();
    assert_eq!(desktop.compression().compression_type, CompressionKind::Pdf);
    assert_eq!(desktop.launch_state().2, 1);

    desktop.app.queue.set_checked(pdf, false);
    desktop.app.queue.filter.query = "photo".into();
    desktop.refresh();
    assert_eq!(
        desktop.compression().compression_type,
        CompressionKind::Image
    );
    assert_eq!(desktop.launch_state().2, 1);
}

// Проверяет выбор Word по умолчанию для очереди PDF и обязательное подтверждение.
#[test]
fn pdf_queue_defaults_to_word_and_word_to_pdf_always_requires_confirmation() {
    let ctx = egui::Context::default();
    let scratch = multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
    let profile = multifora_platform::profile::Profile::from_home(scratch.path());
    let resources = multifora_app::controller::Resources {
        root: scratch.path().to_path_buf(),
        engine_cache: scratch.path().to_path_buf(),
    };
    let mut controller = Controller::open(profile, resources).unwrap();
    controller.queue.filter.page = Page::Convert;
    let pdf = scratch.path().join("input.pdf");
    let row_id = controller
        .queue
        .append(multifora_core::files::FileItem::from_parts(pdf, true, 0))
        .unwrap()
        .unwrap();
    let mut desktop = Desktop::new(
        &eframe::CreationContext::_new_kittest(ctx),
        controller,
        vec![],
        true,
    );
    desktop.conversion_mode = ConversionOutputMode::Alongside;
    desktop.refresh();
    let request = desktop.conversion().unwrap();
    assert_eq!(request.conversion_type, Category::Document);
    assert_eq!(request.source_format, Some(Format::Pdf));
    assert_eq!(request.target_format, Format::Docx);
    assert_eq!(
        desktop
            .app
            .queue
            .row(row_id)
            .unwrap()
            .preview
            .conversion_target,
        Some(Format::Docx)
    );
    let prepared = desktop.app.prepare_conversion(request).unwrap();
    assert_eq!(prepared.files.len(), 1);
    desktop.confirm(prepared, "Конвертировать файл?".into());
    assert!(matches!(
        desktop.dialog.as_ref(),
        Some(Dialog::Confirm { operation: Some(_), message, .. })
            if message.contains("оформление может измениться")
    ));

    desktop.target = Some(Format::Png);
    desktop.refresh();
    assert_eq!(desktop.conversion().unwrap().target_format, Format::Png);

    desktop.dialog = None;
    desktop.app.queue.clear();
    let docx = scratch.path().join("input.docx");
    desktop
        .app
        .queue
        .append(multifora_core::files::FileItem::from_parts(docx, true, 0))
        .unwrap();
    desktop.source = Some(Format::Docx);
    desktop.target = Some(Format::Pdf);
    desktop.refresh();
    let request = desktop.conversion().unwrap();
    assert_eq!(request.source_format, Some(Format::Docx));
    assert_eq!(request.target_format, Format::Pdf);
    let prepared = desktop.app.prepare_conversion(request).unwrap();
    desktop.app.settings.skip_operation_confirmations = true;
    desktop.confirm(prepared, "Конвертировать файл?".into());
    assert!(matches!(
        desktop.dialog,
        Some(Dialog::Confirm {
            operation: Some(_),
            ..
        })
    ));
    assert!(!desktop.app.operating());
}

// Проверяет отображение очереди и действий на страницах операций без файлов.
#[test]
fn empty_operation_pages_keep_the_queue_and_actions_visible() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let root = multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
    let profile = multifora_platform::profile::Profile::from_home(root.path());
    let resources = multifora_app::controller::Resources {
        root: root.path().to_path_buf(),
        engine_cache: root.path().to_path_buf(),
    };
    let controller = Controller::open(profile, resources).unwrap();
    let mut desktop = Desktop::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        controller,
        vec![],
        true,
    );
    let mut frame = eframe::Frame::_new_kittest();

    for (page, action) in [
        (Page::Rename, "Переименовать"),
        (Page::Convert, "Конвертировать"),
        (Page::Compress, "Сжать файлы"),
        (Page::Merge, "Объединить"),
    ] {
        desktop.set_page(page);
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 550.0),
            )),
            ..Default::default()
        };
        if page == Page::Compress {
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(1.5);
        }
        let mut output = ctx.run_pass(input.clone(), |ctx| {
            ctx.root_ui(|ui| eframe::App::ui(&mut desktop, ui, &mut frame));
        });
        assert!(
            output.shapes.iter().any(|item| matches!(
                &item.shape, egui::Shape::Rect(badge)
                    if badge.fill == desktop.palette.raised
                        && badge.rect.size() == egui::vec2(52.0, 42.0)
            )),
            "{page:?}: missing compact empty-queue badge"
        );
        assert!(
            !output.shapes.iter().any(|item| matches!(
                &item.shape, egui::Shape::LineSegment { points: [top, bottom], .. }
                    if (top.x - bottom.x).abs() < 0.1 && (top.y - bottom.y).abs() > 100.0
            )),
            "{page:?}: resize guides cross the empty queue"
        );
        output.textures_delta.clear();
        let nodes = output.platform_output.accesskit_update.unwrap().nodes;
        let bounds = |label| {
            nodes
                .iter()
                .filter(|(_, node)| node.label().or_else(|| node.value()) == Some(label))
                .filter_map(|(_, node)| node.bounds())
                .max_by(|first, second| first.y0.total_cmp(&second.y0))
                .unwrap_or_else(|| panic!("Missing control: {label}"))
        };
        let heading = if page == Page::Merge {
            bounds("Исходные документы")
        } else {
            let columns = [
                bounds("Старое имя"),
                bounds("Новое имя"),
                bounds("Тип файла"),
                bounds("Размер файла"),
                bounds("Исходная папка"),
                bounds("Статус"),
            ];
            assert!(columns[0].x0 >= 0.0 && columns[5].x1 <= 900.0);
            for pair in columns.windows(2) {
                assert!(pair[0].x1 <= pair[1].x0, "{columns:?}");
            }
            columns[0]
        };
        let add = bounds("Добавить файлы");
        let launch = bounds(action);
        let details = bounds("Подробности");
        if page == Page::Rename {
            let reason = bounds("Добавьте файлы или папки.");
            assert!(reason.x1 <= launch.x0);
            assert!(bounds("Правило").y1 <= heading.y0);
        }
        assert!(add.y1 < details.y0 && details.y1 <= 550.0);
        assert!(heading.y1 < add.y0 && add.y1 < launch.y0);
        assert!(nodes.iter().all(
            |(_, node)| node
                .label()
                .or_else(|| node.value())
                .is_none_or(|text| !text.starts_with("Будет обработан")
                    && !text.starts_with("Новых файлов:"))
        ));
        assert!(
            launch.x1 <= 900.0 && launch.y1 <= 550.0,
            "{page:?}: {launch:?}"
        );
        if page == Page::Compress {
            assert_eq!(ctx.pixels_per_point(), 1.5);
            let labels = [
                "Режим сжатия",
                "Изображения",
                "PDF",
                "Авто",
                "Максимум",
                "Качество",
                "Оптимизация",
                "Способ сохранения",
            ];
            let expected = labels.map(bounds);
            desktop.compression_kind = CompressionKind::Pdf;
            let mut output = ctx.run_pass(input, |ctx| {
                ctx.root_ui(|ui| eframe::App::ui(&mut desktop, ui, &mut frame));
            });
            output.textures_delta.clear();
            for label in labels {
                assert!(
                    output.shapes.iter().any(|item| matches!(
                        &item.shape,
                        egui::Shape::Text(text)
                            if text.galley.text() == label
                                && !text.galley.elided
                                && item.clip_rect.contains_rect(text.visual_bounding_rect())
                    )),
                    "Clipped or missing at 150% scale: {label}"
                );
            }
            let nodes = output.platform_output.accesskit_update.unwrap().nodes;
            let actual = labels.map(|label| {
                nodes
                    .iter()
                    .find(|(_, node)| node.label().or_else(|| node.value()) == Some(label))
                    .and_then(|(_, node)| node.bounds())
                    .unwrap_or_else(|| panic!("Missing control: {label}"))
            });
            assert_eq!(expected, actual);
        }
    }

    let input = |events| egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(900.0, 550.0),
        )),
        events,
        ..Default::default()
    };
    let mut render = |events| {
        let mut output = ctx.run_pass(input(events), |ctx| {
            ctx.root_ui(|ui| eframe::App::ui(&mut desktop, ui, &mut frame));
        });
        output.textures_delta.clear();
        output.platform_output.accesskit_update.unwrap().nodes
    };
    let merge = render(vec![])
        .into_iter()
        .find(|(_, node)| node.label() == Some("Объединение"))
        .unwrap()
        .0;
    render(vec![egui::Event::AccessKitActionRequest(
        egui::accesskit::ActionRequest {
            action: egui::accesskit::Action::Focus,
            target_tree: egui::accesskit::TreeId::ROOT,
            target_node: merge,
            data: None,
        },
    )]);
    render(vec![egui::Event::Key {
        key: egui::Key::ArrowLeft,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }]);
    assert_eq!(desktop.app.queue.filter.page, Page::Compress);

    desktop.help = true;
    let mut render_help = |events| {
        let mut output = ctx.run_pass(input(events), |ctx| {
            ctx.root_ui(|ui| eframe::App::ui(&mut desktop, ui, &mut frame));
        });
        output.textures_delta.clear();
        output.platform_output
    };
    let nodes = render_help(vec![]).accesskit_update.unwrap().nodes;
    for (label, url) in [
        (
            "Обратная связь",
            "https://vsemirka200.github.io/multifora/user/feedback/",
        ),
        (
            "Поддержать проект",
            "https://vsemirka200.github.io/multifora/#support",
        ),
    ] {
        let target_node = nodes
            .iter()
            .find(|(_, node)| node.label() == Some(label))
            .unwrap_or_else(|| panic!("Missing control: {label}"))
            .0;
        let output = render_help(vec![egui::Event::AccessKitActionRequest(
            egui::accesskit::ActionRequest {
                action: egui::accesskit::Action::Click,
                target_tree: egui::accesskit::TreeId::ROOT,
                target_node,
                data: None,
            },
        )]);
        assert!(output.commands.iter().any(|command| matches!(
            command,
            egui::OutputCommand::OpenUrl(link) if link.url == url
        )));
    }
}

// Проверяет отсутствие панели последнего результата в настройках и справке.
#[test]
fn last_result_is_hidden_in_settings_and_help() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let root = multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
    let profile = multifora_platform::profile::Profile::from_home(root.path());
    let resources = multifora_app::controller::Resources {
        root: root.path().to_path_buf(),
        engine_cache: root.path().to_path_buf(),
    };
    let mut controller = Controller::open(profile, resources).unwrap();
    controller.last_result = Some(multifora_core::operations::OperationResult {
        new_files: vec![multifora_core::files::FileItem::from_parts(
            root.path().join("result.pdf"),
            true,
            7,
        )],
        ..Default::default()
    });
    let mut desktop = Desktop::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        controller,
        vec![],
        true,
    );
    let mut frame = eframe::Frame::_new_kittest();
    for (settings, help) in [(true, false), (false, true), (false, false)] {
        desktop.settings = settings;
        desktop.help = help;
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
        let nodes = output.platform_output.accesskit_update.unwrap().nodes;
        let details_visible = nodes
            .iter()
            .any(|(_, node)| node.label().or_else(|| node.value()) == Some("Подробности"));
        assert_eq!(details_visible, !settings && !help);
        assert!(nodes.iter().all(|(_, node)| node
            .label()
            .or_else(|| node.value())
            .is_none_or(|text| !text.starts_with("Новых файлов:"))));
    }
}

use super::*;
use multifora_app::controller::Controller;

// Проверяет границы общей таблицы при перетаскивании разделителя и сужении окна.
#[test]
fn shared_queue_columns_fit_after_dragging_and_resizing() {
    assert_shared_queue_columns_fit(true);
}

#[cfg(windows)]
#[test]
fn shared_queue_columns_fit_with_windows_fonts() {
    assert_shared_queue_columns_fit(false);
}

fn assert_shared_queue_columns_fit(use_default_fonts: bool) {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let scratch = multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
    let profile = multifora_platform::profile::Profile::from_home(scratch.path());
    let resources = multifora_app::controller::Resources {
        root: scratch.path().to_path_buf(),
        engine_cache: scratch.path().to_path_buf(),
    };
    let mut controller = Controller::open(profile, resources).unwrap();
    for name in ["document.txt", "source.pdf"] {
        let id = controller
            .queue
            .append(multifora_core::files::FileItem::from_parts(
                scratch.path().join(name),
                true,
                0,
            ))
            .unwrap()
            .unwrap();
        controller.queue.row_mut(id).unwrap().status = Some(
            multifora_app::queue::RowStatus::Warning("Описание предупреждения".into()),
        );
    }
    let mut desktop = Desktop::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        controller,
        vec![],
        true,
    );
    if use_default_fonts {
        ctx.set_fonts(egui::FontDefinitions::default());
    }
    desktop.set_page(Page::Rename);

    let mut frame = eframe::Frame::_new_kittest();
    let window_width = std::cell::Cell::new(1128.0);
    let mut render = |page, events| {
        if desktop.app.queue.filter.page != page {
            desktop.set_page(page);
        }
        let mut output = ctx.run_pass(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(window_width.get(), 550.0),
                )),
                events,
                ..Default::default()
            },
            |ctx| ctx.root_ui(|ui| eframe::App::ui(&mut desktop, ui, &mut frame)),
        );
        output.textures_delta.clear();
        output
    };
    let heading = |output: &egui::FullOutput, name| {
        output
            .platform_output
            .accesskit_update
            .as_ref()
            .unwrap()
            .nodes
            .iter()
            .filter(|(_, node)| node.label().or_else(|| node.value()) == Some(name))
            .filter_map(|(_, node)| node.bounds())
            .min_by(|first, second| first.y0.total_cmp(&second.y0))
            .unwrap_or_else(|| panic!("Не найден заголовок {name}"))
    };
    let rename = Page::Rename;
    render(rename, vec![]);
    if use_default_fonts {
        ctx.fonts(|fonts| {
            assert_eq!(fonts.definitions(), &egui::FontDefinitions::default());
        });
    }
    let before = render(rename, vec![]);
    let before_name = heading(&before, "Новое имя");
    let before_status = heading(&before, "Статус");
    let padding = f32::from(theme::CARD_INSET);
    let title_rect = before
        .shapes
        .iter()
        .find_map(|item| match &item.shape {
            egui::Shape::Text(text) if text.galley.text() == "Старое имя" => {
                Some(text.galley.rect.translate(text.pos.to_vec2()))
            }
            _ => None,
        })
        .expect("painted table heading");
    let header = before
        .shapes
        .iter()
        .find_map(|item| match &item.shape {
            egui::Shape::Rect(shape)
                if shape.corner_radius.nw == 6
                    && shape.corner_radius.ne == 6
                    && shape.corner_radius.sw == 0
                    && shape.rect.contains(title_rect.min) =>
            {
                Some(shape.rect)
            }
            _ => None,
        })
        .expect("table header background");
    let left_padding = title_rect.left() - header.left();
    assert!(
        (left_padding - padding).abs() <= 1.0,
        "Горизонтальный отступ заголовка: {left_padding}"
    );
    // Метрики шрифта меняют положение текста внутри кнопки заголовка.
    assert!(
        header.contains_rect(title_rect),
        "Область текста {title_rect:?}, фон заголовка {header:?}"
    );
    let painted_text = |label| {
        before
            .shapes
            .iter()
            .find_map(|item| match &item.shape {
                egui::Shape::Text(text) if text.galley.text() == label => Some(text.pos),
                _ => None,
            })
            .expect("painted queue text")
    };
    let file_pos = painted_text("document.txt");
    assert!((file_pos.x - title_rect.left()).abs() <= 1.0);
    let row_right = before
        .shapes
        .iter()
        .filter_map(|item| match &item.shape {
            egui::Shape::Rect(shape)
                if shape.rect.y_range().contains(file_pos.y)
                    && shape.rect.height() <= header.height() =>
            {
                Some(shape.rect.right())
            }
            _ => None,
        })
        .max_by(f32::total_cmp)
        .expect("painted row");
    assert!((row_right - header.right()).abs() <= 1.5);
    let border = egui::pos2(
        before_name.x0 as f32 - padding,
        ((before_name.y0 + before_name.y1) * 0.5) as f32,
    );
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let on_border = render(rename, vec![egui::Event::PointerMoved(border)]);
    assert_eq!(
        on_border.platform_output.cursor_icon,
        egui::CursorIcon::ResizeColumn
    );
    render(rename, vec![button(border, true)]);
    let destination = egui::pos2(window_width.get() + 200.0, border.y);
    let dragging = render(rename, vec![egui::Event::PointerMoved(destination)]);
    assert_eq!(
        dragging.platform_output.cursor_icon,
        egui::CursorIcon::ResizeColumn
    );
    render(rename, vec![button(destination, false)]);
    let resized = render(rename, vec![]);
    let resized_name = heading(&resized, "Новое имя");
    assert!(
        resized_name.x0 > before_name.x0 + 10.0,
        "{before_name:?} -> {resized_name:?}"
    );
    let resized_status = heading(&resized, "Статус");
    assert!((resized_status.x0 - before_status.x0).abs() <= 1.0);
    assert!((resized_status.x1 - before_status.x1).abs() <= 1.0);
    for page in [Page::Convert, Page::Compress] {
        let switched = render(page, vec![]);
        assert!((heading(&switched, "Новое имя").x0 - resized_name.x0).abs() <= 1.0);
        assert!(heading(&switched, "document.txt").y0 >= heading(&switched, "Новое имя").y1);
    }
    window_width.set(900.0);
    let narrow = render(Page::Compress, vec![]);
    let mut right = 0.0;
    for title in [
        "Старое имя",
        "Новое имя",
        "Тип файла",
        "Размер файла",
        "Исходная папка",
        "Статус",
    ] {
        let bounds = heading(&narrow, title);
        assert!(
            bounds.x0 >= right && bounds.x1 <= 900.0,
            "{title}: {bounds:?}"
        );
        right = bounds.x1;
    }
    assert!(narrow.shapes.iter().any(|item| {
        matches!(&item.shape, egui::Shape::Text(text)
            if text.galley.text() == "Предупреждение" && !text.galley.elided)
    }));
    let merge = render(Page::Merge, vec![]);
    assert!(heading(&merge, "source.pdf").y0 > heading(&merge, "Исходные документы").y0);
    let returned = render(rename, vec![]);
    assert!((heading(&returned, "Статус").x0 - heading(&narrow, "Статус").x0).abs() <= 1.0);
}

// Проверяет клики по строкам, выбор файлов для операции и перетаскивание группы.
#[test]
fn queue_selects_rows_with_clicks_and_drags_selected_groups() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let scratch = multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
    let profile = multifora_platform::profile::Profile::from_home(scratch.path());
    let resources = multifora_app::controller::Resources {
        root: scratch.path().to_path_buf(),
        engine_cache: scratch.path().to_path_buf(),
    };
    let mut controller = Controller::open(profile, resources).unwrap();
    for index in 0..5 {
        controller
            .queue
            .append(multifora_core::files::FileItem::from_parts(
                scratch.path().join(format!("file{index}.txt")),
                true,
                0,
            ))
            .unwrap();
    }
    let mut desktop = Desktop::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        controller,
        vec![],
        true,
    );
    let ids = desktop.app.queue.visible_ids(true);
    let time = std::cell::Cell::new(0.0);
    let render = |desktop: &mut Desktop, mut events: Vec<egui::Event>, modifiers| {
        time.set(time.get() + 1.0 / 60.0);
        events.insert(0, egui::Event::ModifiersChanged(modifiers));
        let mut output = ctx.run_pass(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 550.0),
                )),
                events,
                time: Some(time.get()),
                ..Default::default()
            },
            |ctx| ctx.root_ui(|ui| desktop.show_workspace(ui, ctx, false)),
        );
        output.textures_delta.clear();
        output
    };
    let no_mod = egui::Modifiers::NONE;
    render(&mut desktop, vec![], no_mod);
    let initial = render(&mut desktop, vec![], no_mod);
    let name_text = initial
        .shapes
        .iter()
        .find_map(|item| match &item.shape {
            egui::Shape::Text(text) if text.galley.text() == "file1.txt" => {
                Some(text.pos + egui::vec2(5.0, text.galley.size().y / 2.0))
            }
            _ => None,
        })
        .expect("painted file name");
    let nodes = initial.platform_output.accesskit_update.unwrap().nodes;
    let center = |rect: egui::accesskit::Rect| {
        egui::pos2(
            ((rect.x0 + rect.x1) / 2.0) as f32,
            ((rect.y0 + rect.y1) / 2.0) as f32,
        )
    };
    assert!(nodes
        .iter()
        .all(|(_, node)| node.role() != egui::accesskit::Role::CheckBox));
    let names: Vec<_> = (0..5)
        .map(|index| {
            let label = format!("file{index}.txt");
            let rect = nodes
                .iter()
                .find(|(_, node)| node.label() == Some(label.as_str()))
                .and_then(|(_, node)| node.bounds())
                .unwrap();
            assert!(rect.x1 - rect.x0 >= 100.0);
            assert!((rect.y1 - rect.y0 - f64::from(theme::ROW)).abs() <= 1.0);
            egui::pos2(rect.x1 as f32 - 8.0, center(rect).y)
        })
        .collect();
    let pointer = |desktop: &mut Desktop, pos, pressed, modifiers| {
        render(
            desktop,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers,
                },
            ],
            modifiers,
        );
    };
    let click = |desktop: &mut Desktop, pos, modifiers| {
        pointer(desktop, pos, true, modifiers);
        pointer(desktop, pos, false, modifiers);
    };
    let selected = |desktop: &Desktop| desktop.app.queue.selected_ids(true, true).0;
    let other_cell = names[1] + egui::vec2(180.0, 0.0);
    let hover_fill = ctx.global_style().visuals.table_hovered_row_fill();
    let row_highlighted = |output: &egui::FullOutput| {
        [name_text, other_cell].into_iter().all(|point| {
            output.shapes.iter().any(|item| {
                matches!(&item.shape, egui::Shape::Rect(shape)
                    if shape.fill == hover_fill && shape.rect.contains(point))
            })
        })
    };
    for point in [other_cell, name_text] {
        render(&mut desktop, vec![egui::Event::PointerMoved(point)], no_mod);
        assert!(row_highlighted(&render(&mut desktop, vec![], no_mod)));
    }
    time.set(time.get() + 1.0);
    assert!(row_highlighted(&render(&mut desktop, vec![], no_mod)));
    assert!(desktop.app.queue.rows().iter().all(|row| !row.checked));
    render(&mut desktop, vec![egui::Event::PointerGone], no_mod);
    assert!(!row_highlighted(&render(&mut desktop, vec![], no_mod)));
    click(&mut desktop, other_cell, no_mod);
    assert_eq!(selected(&desktop), [ids[1]]);
    assert!(desktop.dialog.is_none());
    time.set(time.get() + 1.0);
    click(&mut desktop, other_cell, no_mod);
    assert_eq!(selected(&desktop), ids);
    assert!(desktop.dialog.is_none());

    time.set(time.get() + 1.0);
    click(&mut desktop, names[1], no_mod);
    let blank = names[4] + egui::vec2(0.0, 42.0);
    click(&mut desktop, blank, no_mod);
    assert_eq!(selected(&desktop), ids);
    assert!(desktop.selection_anchor.is_none());

    click(&mut desktop, names[1], no_mod);
    let ctrl = egui::Modifiers {
        ctrl: true,
        command: true,
        ..no_mod
    };
    click(&mut desktop, names[3], ctrl);
    assert_eq!(selected(&desktop), [ids[1], ids[3]]);
    let shift = egui::Modifiers {
        shift: true,
        ..no_mod
    };
    click(&mut desktop, names[4], shift);
    assert_eq!(selected(&desktop), [ids[3], ids[4]]);

    #[cfg(windows)]
    {
        // Несуществующий файл позволяет проверить команду открытия без запуска стороннего приложения.
        time.set(time.get() + 1.0);
        click(&mut desktop, names[1], no_mod);
        assert_eq!(selected(&desktop), [ids[1]]);
        time.set(time.get() + 1.0);
        click(&mut desktop, names[1], no_mod);
        assert_eq!(selected(&desktop), ids);
        assert!(desktop.dialog.is_none());
        click(&mut desktop, names[1], no_mod);
        assert!(matches!(desktop.dialog.take(), Some(Dialog::Message(..))));
        assert_eq!(selected(&desktop), [ids[1]]);
    }
    click(&mut desktop, names[0], no_mod);
    click(&mut desktop, names[2], ctrl);
    assert_eq!(selected(&desktop), [ids[0], ids[2]]);
    let target = names[4] + egui::vec2(0.0, 8.0);
    pointer(&mut desktop, names[2], true, no_mod);
    let preview = render(
        &mut desktop,
        vec![egui::Event::PointerMoved(target)],
        no_mod,
    );
    assert!(preview.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == "file2.txt +1")));
    let accent = desktop.palette.accent;
    let marker_y = |output: &egui::FullOutput| {
        output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::LineSegment { points, stroke }
                if (points[0].y - points[1].y).abs() < 0.1
                    && points[1].x - points[0].x > 500.0
                    && stroke.color == accent
                    && (stroke.width - 3.0).abs() < 0.1 =>
            {
                Some(points[0].y)
            }
            _ => None,
        })
    };
    assert!(marker_y(&preview).is_some_and(|y| y > target.y));
    let before = names[1] - egui::vec2(0.0, 8.0);
    let preview = render(
        &mut desktop,
        vec![egui::Event::PointerMoved(before)],
        no_mod,
    );
    assert!(marker_y(&preview).is_some_and(|y| y < before.y));
    let outside = egui::pos2(-10.0, target.y);
    let preview = render(
        &mut desktop,
        vec![egui::Event::PointerMoved(outside)],
        no_mod,
    );
    assert!(marker_y(&preview).is_none());
    let preview = render(
        &mut desktop,
        vec![egui::Event::PointerMoved(target)],
        no_mod,
    );
    assert!(marker_y(&preview).is_some_and(|y| y > target.y));
    assert_eq!(desktop.app.queue.visible_ids(true), ids);
    pointer(&mut desktop, target, false, no_mod);
    assert_eq!(
        desktop.app.queue.visible_ids(true),
        [ids[1], ids[3], ids[4], ids[0], ids[2]]
    );
}

// Проверяет, что меню фильтра остаётся под кнопкой при сокращении списка.
#[test]
fn filter_menu_stays_below_the_button_when_the_list_needs_to_shrink() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let scratch = multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
    let profile = multifora_platform::profile::Profile::from_home(scratch.path());
    let resources = multifora_app::controller::Resources {
        root: scratch.path().to_path_buf(),
        engine_cache: scratch.path().to_path_buf(),
    };
    let mut desktop = Desktop::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        Controller::open(profile, resources).unwrap(),
        vec![],
        true,
    );
    let mut render = |events| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 550.0),
            )),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_pass(input, |ctx| {
            ctx.root_ui(|ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.add_space(240.0);
                    desktop.queue_toolbar(ui);
                });
            });
        });
        output.textures_delta.clear();
        output.platform_output.accesskit_update.unwrap().nodes
    };
    let (button, node) = render(vec![])
        .into_iter()
        .find(|(_, node)| node.label() == Some("Фильтры"))
        .unwrap();
    let button_bounds = node.bounds().unwrap();
    render(vec![egui::Event::AccessKitActionRequest(
        egui::accesskit::ActionRequest {
            action: egui::accesskit::Action::Click,
            target_tree: egui::accesskit::TreeId::ROOT,
            target_node: button,
            data: None,
        },
    )]);
    let nodes = render(vec![]);
    for label in ["Типы", "Расширения"] {
        assert!(nodes
            .iter()
            .any(|(_, node)| node.label().or_else(|| node.value()) == Some(label)));
    }
    let commands = nodes
        .iter()
        .find(|(_, node)| node.label() == Some("Снять все отметки"))
        .and_then(|(_, node)| node.bounds())
        .unwrap();
    assert!(commands.y0 >= button_bounds.y1 && commands.y1 <= 550.0);
    assert!(commands.x1 <= button_bounds.x1);
}

// Проверяет удаление только видимых выделенных строк или строк, соответствующих фильтру.
#[test]
fn queue_removal_uses_the_same_scope_for_the_toolbar_and_delete() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let scratch = multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
    let profile = multifora_platform::profile::Profile::from_home(scratch.path());
    let resources = multifora_app::controller::Resources {
        root: scratch.path().to_path_buf(),
        engine_cache: scratch.path().to_path_buf(),
    };
    let mut desktop = Desktop::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        Controller::open(profile, resources).unwrap(),
        vec![],
        true,
    );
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
        output.platform_output.accesskit_update.unwrap().nodes
    };
    let paths =
        ["match-first.txt", "match-second.txt", "hidden.pdf"].map(|name| scratch.path().join(name));
    for path in &paths {
        std::fs::write(path, b"example").unwrap();
    }

    for (query, extension, selected, expected, label) in [
        (
            "match",
            None,
            &[0, 2][..],
            &[0][..],
            "Убрать выделенные (1)",
        ),
        (
            "match",
            None,
            &[1, 2][..],
            &[1][..],
            "Убрать выделенные (1)",
        ),
        (
            "",
            Some(".txt"),
            &[][..],
            &[0, 1][..],
            "Убрать найденные (2)",
        ),
    ] {
        let queue = &mut desktop.app.queue;
        queue.clear();
        queue.filter.reset();
        let ids = paths.each_ref().map(|path| {
            queue
                .append(multifora_platform::metadata::read_file_item(path, true).unwrap())
                .unwrap()
                .unwrap()
        });
        queue.replace_selection(selected.iter().map(|&index| ids[index]));
        queue.filter.query = query.into();
        if let Some(extension) = extension {
            queue.filter.extensions = HashSet::from([extension.into()]);
        }

        let (button, node) = render(&mut desktop, vec![])
            .into_iter()
            .find(|(_, node)| node.label() == Some(label))
            .unwrap();
        assert!(node
            .description()
            .is_some_and(|description| description.ends_with("\n(Delete)")));
        render(
            &mut desktop,
            vec![egui::Event::AccessKitActionRequest(
                egui::accesskit::ActionRequest {
                    action: egui::accesskit::Action::Click,
                    target_tree: egui::accesskit::TreeId::ROOT,
                    target_node: button,
                    data: None,
                },
            )],
        );
        let expected_ids = expected.iter().map(|&index| ids[index]).collect();
        assert!(matches!(
            &desktop.dialog,
            Some(Dialog::Remove(ids, false, false)) if *ids == expected_ids
        ));

        let enter = |pressed| egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        render(&mut desktop, vec![enter(false), enter(true)]);
        assert!(desktop.dialog.is_none());
        for (index, id) in ids.into_iter().enumerate() {
            assert_eq!(
                desktop.app.queue.row(id).is_none(),
                expected.contains(&index)
            );
            assert_eq!(std::fs::read(&paths[index]).unwrap(), b"example");
        }
    }

    let key = |key, pressed| egui::Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    desktop.app.queue.clear();
    desktop.app.queue.filter.reset();
    for path in &paths {
        desktop
            .app
            .queue
            .append(multifora_platform::metadata::read_file_item(path, true).unwrap())
            .unwrap();
    }
    desktop.app.queue.filter.query = "match".into();
    desktop.refresh();
    assert_eq!(desktop.queue_view_ids().len(), 2);
    assert!(desktop.app.queue.rows().iter().all(|row| !row.checked));
    let visible: HashSet<_> = desktop.queue_view_ids().into_iter().collect();
    render(&mut desktop, vec![key(egui::Key::Delete, true)]);
    assert!(
        matches!(&desktop.dialog, Some(Dialog::Remove(rows, false, false)) if *rows == visible)
    );
    render(
        &mut desktop,
        vec![key(egui::Key::Delete, false), key(egui::Key::Escape, true)],
    );
    assert!(desktop.dialog.is_none());
    assert_eq!(desktop.app.queue.rows().len(), 3);
    desktop.app.queue.filter.reset();
    desktop.refresh();
    render(
        &mut desktop,
        vec![key(egui::Key::Escape, false), key(egui::Key::Delete, true)],
    );
    assert!(matches!(&desktop.dialog, Some(Dialog::Remove(rows, false, false)) if rows.len() == 3));
    render(
        &mut desktop,
        vec![key(egui::Key::Enter, false), key(egui::Key::Enter, true)],
    );
    assert!(desktop.dialog.is_none());
    assert!(desktop.app.queue.rows().is_empty());
    for path in &paths {
        assert_eq!(std::fs::read(path).unwrap(), b"example");
    }
}

// Проверяет размещение кнопок очереди при минимальной ширине окна.
#[test]
fn queue_toolbar_buttons_fit_at_minimum_window_width() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let scratch = multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
    let profile = multifora_platform::profile::Profile::from_home(scratch.path());
    let resources = multifora_app::controller::Resources {
        root: scratch.path().to_path_buf(),
        engine_cache: scratch.path().to_path_buf(),
    };
    let mut controller = Controller::open(profile, resources).unwrap();
    for index in 0..64 {
        let path = scratch.path().join(format!("file-{index:02}.txt"));
        controller
            .queue
            .append(multifora_core::files::FileItem::from_parts(path, true, 0))
            .unwrap();
    }
    let mut desktop = Desktop::new(
        &eframe::CreationContext::_new_kittest(ctx.clone()),
        controller,
        vec![],
        true,
    );
    let render = |desktop: &mut Desktop, time, events| {
        let input = egui::RawInput {
            time: Some(time),
            events,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 550.0),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_pass(input, |ctx| {
            ctx.root_ui(|ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    desktop.queue_toolbar(ui);
                    desktop.table(ui);
                });
            });
        });
        output.textures_delta.clear();
        output.platform_output.accesskit_update.unwrap().nodes
    };
    render(&mut desktop, 0.0, vec![]);
    let nodes = render(&mut desktop, 0.01, vec![]);
    let bounds = |nodes: &[(egui::accesskit::NodeId, egui::accesskit::Node)], label| {
        nodes
            .iter()
            .find(|(_, node)| node.label().or_else(|| node.value()) == Some(label))
            .and_then(|(_, node)| node.bounds())
            .unwrap_or_else(|| panic!("Missing control: {label}"))
    };
    let clear = bounds(&nodes, "Убрать все (64)");
    let filters = bounds(&nodes, "Фильтры");
    assert!(!nodes
        .iter()
        .any(|(_, node)| matches!(node.label(), Some("Добавить файлы" | "Добавить папку"))));
    assert!(clear.x0 - filters.x1 >= f64::from(theme::GAP) - 1.0);
    assert!(clear.x1 <= 900.0);

    desktop.app.queue.filter.extensions.clear();
    desktop.app.queue.filter.types.clear();
    let nodes = render(&mut desktop, 0.02, vec![]);
    let count = bounds(&nodes, "0 из 64");
    let reset = bounds(&nodes, "Сбросить");
    assert!(bounds(&nodes, "Фильтры").x1 <= count.x0);
    assert!(count.x1 <= reset.x0);
    assert!(reset.x1 <= bounds(&nodes, "Убрать из списка").x0);
    assert!(bounds(&nodes, "Убрать из списка").x1 <= 900.0);
    let (reset_button, _) = nodes
        .iter()
        .find(|(_, node)| node.label() == Some("Сбросить"))
        .unwrap();
    render(
        &mut desktop,
        0.03,
        vec![egui::Event::AccessKitActionRequest(
            egui::accesskit::ActionRequest {
                action: egui::accesskit::Action::Click,
                target_tree: egui::accesskit::TreeId::ROOT,
                target_node: *reset_button,
                data: None,
            },
        )],
    );
    assert!(!desktop.app.queue.filter.is_active());
    assert_eq!(desktop.app.queue.counts().visible, 64);
}

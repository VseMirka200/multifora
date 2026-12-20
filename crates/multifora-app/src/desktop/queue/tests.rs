use super::*;
use multifora_app::controller::Controller;

#[test]
fn queue_accepts_checkbox_sweeps_modifier_clicks_and_group_drops() {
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
    let render = |desktop: &mut Desktop, mut events: Vec<egui::Event>, modifiers| {
        events.insert(0, egui::Event::ModifiersChanged(modifiers));
        let mut output = ctx.run_pass(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 550.0),
                )),
                events,
                ..Default::default()
            },
            |ctx| {
                ctx.root_ui(|ui| {
                    egui::CentralPanel::default()
                        .show(ui, |ui| desktop.table(ui))
                        .inner
                })
            },
        );
        output.textures_delta.clear();
        output
    };
    let no_mod = egui::Modifiers::NONE;
    render(&mut desktop, vec![], no_mod);
    let nodes = render(&mut desktop, vec![], no_mod)
        .platform_output
        .accesskit_update
        .unwrap()
        .nodes;
    let center = |rect: egui::accesskit::Rect| {
        egui::pos2(
            ((rect.x0 + rect.x1) / 2.0) as f32,
            ((rect.y0 + rect.y1) / 2.0) as f32,
        )
    };
    let mut boxes: Vec<_> = nodes
        .iter()
        .filter(|(_, node)| node.role() == egui::accesskit::Role::CheckBox)
        .filter_map(|(_, node)| node.bounds())
        .map(center)
        .collect();
    boxes.sort_by(|a, b| a.y.total_cmp(&b.y));
    assert_eq!(boxes.len(), 6);
    let names: Vec<_> = (0..5)
        .map(|index| {
            let label = format!("file{index}.txt");
            let rect = nodes
                .iter()
                .find(|(_, node)| node.label() == Some(label.as_str()))
                .and_then(|(_, node)| node.bounds())
                .unwrap();
            assert!(rect.x1 - rect.x0 >= 100.0);
            assert!((rect.y1 - rect.y0 - 32.0).abs() <= 1.0);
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
    let checks = |desktop: &Desktop| {
        desktop
            .app
            .queue
            .rows()
            .iter()
            .map(|row| row.checked)
            .collect::<Vec<_>>()
    };
    pointer(&mut desktop, boxes[1], true, no_mod);
    render(
        &mut desktop,
        vec![egui::Event::PointerMoved(boxes[3])],
        no_mod,
    );
    pointer(&mut desktop, boxes[3], false, no_mod);
    assert_eq!(checks(&desktop), [true, true, true, false, false]);

    let ctrl = egui::Modifiers {
        ctrl: true,
        command: true,
        ..no_mod
    };
    pointer(&mut desktop, boxes[2], true, ctrl);
    pointer(&mut desktop, boxes[2], false, ctrl);
    assert_eq!(checks(&desktop), [true, false, true, false, false]);
    let shift = egui::Modifiers {
        shift: true,
        ..no_mod
    };
    pointer(&mut desktop, boxes[5], true, shift);
    pointer(&mut desktop, boxes[5], false, shift);
    assert_eq!(checks(&desktop), [true; 5]);

    pointer(&mut desktop, names[0], true, no_mod);
    pointer(&mut desktop, names[0], false, no_mod);
    pointer(&mut desktop, names[2], true, ctrl);
    pointer(&mut desktop, names[2], false, ctrl);
    assert_eq!(
        desktop.app.queue.highlighted,
        HashSet::from([ids[0], ids[2]])
    );
    let target = names[4] + egui::vec2(0.0, 8.0);
    pointer(&mut desktop, names[2], true, no_mod);
    let preview = render(
        &mut desktop,
        vec![egui::Event::PointerMoved(target)],
        no_mod,
    );
    assert!(preview.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == "file2.txt +1")));
    assert!(preview.shapes.iter().any(|shape| matches!(
        &shape.shape,
        egui::Shape::LineSegment { points, stroke }
            if (points[0].y - points[1].y).abs() < 0.1
                && points[0].y >= target.y
                && stroke.color == desktop.palette.accent
                && (stroke.width - 2.0).abs() < 0.1
    )));
    assert_eq!(desktop.app.queue.visible_ids(true), ids);
    pointer(&mut desktop, target, false, no_mod);
    assert_eq!(
        desktop.app.queue.visible_ids(true),
        [ids[1], ids[3], ids[4], ids[0], ids[2]]
    );
}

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

#[test]
fn queue_toolbar_removes_only_visible_selected_rows_or_filter_matches() {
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

    for (query, extension, highlighted, checked, expected, label) in [
        (
            "match",
            None,
            &[0, 2][..],
            &[1, 2][..],
            &[0][..],
            "Убрать выделенные (1)",
        ),
        (
            "match",
            None,
            &[2][..],
            &[1, 2][..],
            &[1][..],
            "Убрать отмеченные (1)",
        ),
        (
            "",
            Some(".txt"),
            &[][..],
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
        queue.highlighted = highlighted.iter().map(|&index| ids[index]).collect();
        for &index in checked {
            queue.set_checked(ids[index], true);
        }
        queue.filter.query = query.into();
        if let Some(extension) = extension {
            queue.filter.extensions = HashSet::from([extension.into()]);
        }

        let (button, _) = render(&mut desktop, vec![])
            .into_iter()
            .find(|(_, node)| node.label() == Some(label))
            .unwrap();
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
}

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

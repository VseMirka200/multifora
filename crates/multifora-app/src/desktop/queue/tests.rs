use super::*;
use multifora_app::controller::Controller;

#[test]
fn extension_menu_stays_below_the_button_when_the_list_needs_to_shrink() {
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
        .find(|(_, node)| node.label() == Some("Расширения"))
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

    for (query, extension, highlighted, checked, expected) in [
        ("match", None, &[0, 2][..], &[1, 2][..], &[0][..]),
        ("match", None, &[2][..], &[1, 2][..], &[1][..]),
        ("", Some(".txt"), &[][..], &[][..], &[0, 1][..]),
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
            .find(|(_, node)| node.label() == Some("Очистить"))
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
    let render = |desktop: &mut Desktop, time| {
        let input = egui::RawInput {
            time: Some(time),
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
    render(&mut desktop, 0.0);
    let nodes = render(&mut desktop, 0.01);
    let bounds = |nodes: &[(egui::accesskit::NodeId, egui::accesskit::Node)], label| {
        nodes
            .iter()
            .find(|(_, node)| node.label() == Some(label))
            .and_then(|(_, node)| node.bounds())
            .unwrap_or_else(|| panic!("Missing control: {label}"))
    };
    let clear = bounds(&nodes, "Очистить");
    let types = bounds(&nodes, "Все типы");
    let extensions = bounds(&nodes, "Расширения");
    assert!(!nodes
        .iter()
        .any(|(_, node)| matches!(node.label(), Some("Добавить файлы" | "Добавить папку"))));
    assert!(clear.x0 - types.x1 >= f64::from(theme::GAP) - 1.0);
    assert!(clear.x1 <= 900.0);
    assert_eq!(types.width(), extensions.width());

    desktop.app.queue.filter.extensions.clear();
    desktop.app.queue.filter.types.clear();
    let nodes = render(&mut desktop, 0.02);
    assert_eq!(bounds(&nodes, "Типы: 0"), types);
    assert_eq!(bounds(&nodes, "Расширения: 0"), extensions);

    desktop
        .app
        .queue
        .filter
        .extensions
        .extend(extension_options().into_iter().take(12));
    desktop.app.queue.filter.types.insert(FILE_TYPES[0]);
    let nodes = render(&mut desktop, 0.03);
    assert_eq!(bounds(&nodes, "Типы: 1"), types);
    assert_eq!(bounds(&nodes, "Расширения: 12"), extensions);
}

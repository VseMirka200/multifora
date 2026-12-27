use super::*;
use egui::accesskit::{Action, ActionRequest, Node, NodeId, Role, TreeId};

fn frame(
    ctx: &egui::Context,
    editor: &mut RenameEditor,
    events: Vec<egui::Event>,
) -> (Vec<(NodeId, Node)>, Option<TemplateAction>) {
    let (output, response) = render(ctx, editor, events);
    (
        output.platform_output.accesskit_update.unwrap().nodes,
        response.action,
    )
}

fn render(
    ctx: &egui::Context,
    editor: &mut RenameEditor,
    events: Vec<egui::Event>,
) -> (egui::FullOutput, EditorResponse) {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(900.0, 550.0),
        )),
        events,
        ..Default::default()
    };
    let mut response = None;
    let mut output = ctx.run_pass(input, |ctx| {
        ctx.root_ui(|ui| {
            egui::CentralPanel::default().show(ui, |ui| response = Some(editor.show(ui)));
        });
    });
    output.textures_delta.clear();
    (output, response.unwrap())
}

fn control<'a>(nodes: &'a [(NodeId, Node)], label: &str) -> &'a (NodeId, Node) {
    nodes
        .iter()
        .find(|(_, node)| node.label().or_else(|| node.value()) == Some(label))
        .unwrap_or_else(|| panic!("Missing control: {label}"))
}

fn request(target: NodeId, action: Action) -> egui::Event {
    egui::Event::AccessKitActionRequest(ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: target,
        data: None,
    })
}

fn click(target: NodeId) -> Vec<egui::Event> {
    vec![request(target, Action::Click)]
}

#[test]
fn rule_drafts_survive_switching_and_reopening_the_editor() {
    let mut editor = RenameEditor::restore(None);
    editor.select_rule("Добавить текст");
    editor.data.insert("text".into(), json!("Фото — "));
    editor.select_rule("Заменить текст другим");
    editor.data.insert("find".into(), json!("Старый"));
    editor.data.insert("replace".into(), json!("Новый"));
    editor.select_rule("Добавить текст");
    assert_eq!(editor.data["text"], "Фото — ");

    let mut reopened = RenameEditor::restore(Some(&editor.session()));
    assert_eq!(reopened.data["text"], "Фото — ");
    reopened.select_rule("Заменить текст другим");
    assert_eq!(reopened.data["find"], "Старый");
    assert_eq!(reopened.data["replace"], "Новый");

    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let (nodes, _) = frame(&ctx, &mut reopened, vec![]);
    assert!(nodes
        .iter()
        .all(|(_, node)| node.label() != Some("Шаблоны")));
}

// Проверяет, что поле нумерации сообщает об изменении только после правки значения.
#[test]
fn reports_changes_only_when_the_numbering_value_is_edited() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let session = Map::from_iter([("selected_template".into(), json!("Нумерация"))]);
    let mut editor = RenameEditor::restore(Some(&session));
    editor.data.insert("start".into(), json!(12));

    let (output, response) = render(&ctx, &mut editor, vec![]);
    assert!(!response.changed);
    assert!(!response.rule_changed);
    let nodes = output.platform_output.accesskit_update.unwrap().nodes;
    let (start, _) = nodes
        .iter()
        .find(|(_, node)| node.numeric_value() == Some(12.0))
        .unwrap();

    let (_, response) = render(&ctx, &mut editor, vec![request(*start, Action::Increment)]);
    assert!(response.changed);
    assert!(!response.rule_changed);
    assert_eq!(editor.data["start"], 13);

    let (_, response) = render(&ctx, &mut editor, vec![]);
    assert!(!response.changed);
}

// Проверяет, что панель правил оставляет место для очереди.
#[test]
fn rule_panel_leaves_space_for_the_queue() {
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 550.0));
    for rule in RENAME_RULES {
        let session = Map::from_iter([("selected_template".into(), json!(rule))]);
        let mut editor = RenameEditor::restore(Some(&session));
        let input = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        let mut output = ctx.run_pass(input, |ctx| {
            ctx.root_ui(|ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let card = theme::card(theme::Palette::new(false)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        editor.show(ui);
                    });
                    let queue_top = ui.label("Очередь файлов").rect.top();
                    assert!(
                        queue_top < screen.center().y,
                        "{rule}: card {:?} pushed the queue down to {queue_top}",
                        card.response.rect
                    );
                });
            });
        });
        output.textures_delta.clear();
    }
}

// Проверяет расположение кнопок под маской и вставку полей в пользовательский шаблон.
#[test]
fn custom_template_actions_are_below_the_mask_and_insert_fields() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = RenameEditor::restore(None);
    editor.rule = CUSTOM_RENAME_RULE.to_owned();
    editor.data = default_rename_data(CUSTOM_RENAME_RULE);
    let (nodes, _) = frame(&ctx, &mut editor, vec![]);
    let field = control(&nodes, "фото_{num:03d}_{date}_{name}");
    let field_bounds = field.1.bounds().unwrap();
    let save = control(&nodes, "Сохранить");
    let manage = control(&nodes, "Шаблоны");
    let insert = control(&nodes, "Вставить поле");
    let [save_bounds, manage_bounds, insert_bounds] =
        [save, manage, insert].map(|(_, node)| node.bounds().unwrap());
    assert!(field_bounds.y1 <= save_bounds.y0);
    assert!(save_bounds.x1 <= manage_bounds.x0 && manage_bounds.x1 <= insert_bounds.x0);
    assert!(insert_bounds.x1 <= 900.0);
    let (_, action) = frame(&ctx, &mut editor, click(save.0));
    assert!(matches!(action, Some(TemplateAction::Save)));
    let (_, action) = frame(&ctx, &mut editor, click(manage.0));
    assert!(matches!(action, Some(TemplateAction::Manage)));
    frame(&ctx, &mut editor, vec![request(field.0, Action::Focus)]);
    let home = egui::Event::Key {
        key: egui::Key::Home,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    frame(&ctx, &mut editor, vec![home]);
    frame(&ctx, &mut editor, click(insert.0));
    let (menu, _) = frame(&ctx, &mut editor, vec![]);
    let field = control(&menu, "Имя строчными · {name:lower}");
    frame(&ctx, &mut editor, click(field.0));
    assert_eq!(
        editor.data["template"],
        "{name:lower}фото_{num:03d}_{date}_{name}"
    );
    assert!(editor.typed().is_ok());
}

// Проверяет выбор компактного префикса с датой и восстановление этого выбора.
#[test]
fn compact_date_prefix_is_selectable_and_restored() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut editor = RenameEditor::restore(None);
    editor.rule = "Дата в начале названия".to_owned();
    editor.data = default_rename_data(&editor.rule);

    let (nodes, _) = frame(&ctx, &mut editor, vec![]);
    frame(&ctx, &mut editor, click(control(&nodes, "2024-01-15").0));
    let (nodes, _) = frame(&ctx, &mut editor, vec![]);
    for format in DateChoice::ALL {
        control(&nodes, format.example());
    }
    let compact = control(&nodes, "20240115");
    frame(&ctx, &mut editor, click(compact.0));
    assert_eq!(editor.data["date_format"], 2);

    let mut restored = RenameEditor::restore(Some(&editor.session()));
    let (nodes, _) = frame(&ctx, &mut restored, vec![]);
    control(&nodes, "20240115");
}

// Проверяет, что поля нумерации соответствуют выбранному режиму.
#[test]
fn numbering_controls_follow_the_selected_mode() {
    let ctx = egui::Context::default();
    theme::apply(&ctx, "dark");
    ctx.enable_accesskit();
    let mut editor = RenameEditor::restore(None);
    editor.rule = "Нумерация".to_owned();
    editor.data = default_rename_data(&editor.rule);
    editor.data.insert("start".into(), json!(12));
    let (nodes, _) = frame(&ctx, &mut editor, vec![]);
    let mode = control(&nodes, "С датой");
    let separator = control(&nodes, "Разделитель:").1.bounds().unwrap();
    assert!(mode.1.bounds().unwrap().x1 < separator.x0);
    let rule = control(&nodes, "Правило").1.bounds().unwrap();
    let mode_label = control(&nodes, "Режим").1.bounds().unwrap();
    assert!(rule.x1 < mode_label.x0);
    assert_eq!(rule.y0, mode_label.y0);
    assert_eq!(rule.y0, separator.y0);
    let [start, step, digits] = ["Первый номер", "Шаг", "Количество цифр"]
        .map(|label| control(&nodes, label).1.bounds().unwrap());
    assert_eq!(start.x0, mode_label.x0);
    assert!(separator.y1 < start.y0);
    for (left, right) in [(start, step), (step, digits)] {
        assert!(left.x1 < right.x0);
        assert_eq!(left.y0, right.y0);
    }
    let start_field = nodes
        .iter()
        .find(|(_, node)| node.numeric_value() == Some(12.0))
        .unwrap();
    assert!(nodes.iter().all(|(_, node)| {
        !matches!(
            node.label(),
            Some("Увеличить «Первый номер»" | "Уменьшить «Первый номер»")
        )
    }));
    frame(
        &ctx,
        &mut editor,
        vec![request(start_field.0, Action::Increment)],
    );
    assert_eq!(editor.data["start"], 13);
    let (nodes, _) = frame(&ctx, &mut editor, click(mode.0));
    assert_eq!(editor.data["start"], 1);
    assert_eq!(editor.data["numbering_mode"], NUMBERING_MODES[2]);
    control(&nodes, "2024-01-15");
    frame(&ctx, &mut editor, click(control(&nodes, "Простая").0));
    assert_eq!(editor.data["start"], 13);
}

// Проверяет сохранение размера поля нумерации при редактировании.
#[test]
fn numbering_field_keeps_its_size_when_editing() {
    let ctx = egui::Context::default();
    theme::apply(&ctx, "dark");
    ctx.enable_accesskit();
    let session = Map::from_iter([("selected_template".into(), json!("Нумерация"))]);
    let mut editor = RenameEditor::restore(Some(&session));
    let (nodes, _) = frame(&ctx, &mut editor, vec![]);
    let (id, field) = nodes
        .iter()
        .find(|(_, node)| node.numeric_value() == Some(3.0))
        .unwrap();
    let bounds = field.bounds().unwrap();
    frame(&ctx, &mut editor, click(*id));
    let (output, _) = render(&ctx, &mut editor, vec![]);
    let nodes = output.platform_output.accesskit_update.unwrap().nodes;
    let edited = nodes.iter().find(|(node_id, _)| node_id == id).unwrap();
    assert_eq!(edited.1.value(), Some("3"));
    assert_eq!(edited.1.bounds(), Some(bounds));
    let caret = output.platform_output.ime.unwrap().cursor_rect;
    assert!((f64::from(caret.center().y) - (bounds.y0 + bounds.y1) / 2.0).abs() <= 1.5);
    let field_rect = egui::Rect::from_min_max(
        egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
        egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
    );
    let accent = theme::Palette::new(false).accent;
    let focus_outlines: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect)
                if rect.stroke.color == accent
                    && rect.stroke.width > 0.0
                    && rect.rect.intersects(field_rect) =>
            {
                Some(rect.rect)
            }
            _ => None,
        })
        .collect();
    assert_eq!(focus_outlines, [field_rect]);
}

#[test]
fn caret_stays_centered_when_numbering_separator_is_empty() {
    let ctx = egui::Context::default();
    theme::apply(&ctx, "dark");
    ctx.enable_accesskit();
    let session = Map::from_iter([("selected_template".into(), json!("Нумерация"))]);
    let mut editor = RenameEditor::restore(Some(&session));
    editor.data.insert("separator".into(), json!(""));

    let (nodes, _) = frame(&ctx, &mut editor, vec![]);
    let (id, field) = nodes
        .iter()
        .find(|(_, node)| node.role() == Role::TextInput)
        .unwrap();
    let bounds = field.bounds().unwrap();
    let (output, _) = render(&ctx, &mut editor, vec![request(*id, Action::Focus)]);
    let caret = output.platform_output.ime.unwrap().cursor_rect;

    let center_y = ((bounds.y0 + bounds.y1) / 2.0) as f32;
    assert!(
        (caret.center().y - center_y).abs() <= 1.0,
        "{caret:?} in {bounds:?}"
    );
}

#[test]
fn rename_text_fields_accept_unicode_typing_and_paste() {
    for (rule, key, mode) in [
        ("Добавить текст", "text", None),
        ("Удалить определенный текст", "remove_text", None),
        ("Заменить текст другим", "find", None),
        ("Заменить текст другим", "replace", None),
        ("Нумерация", "separator", Some(NUMBERING_MODES[0])),
        ("Нумерация", "prefix", Some(NUMBERING_MODES[1])),
        (CUSTOM_RENAME_RULE, "template", None),
    ] {
        let ctx = egui::Context::default();
        theme::apply(&ctx, "dark");
        ctx.enable_accesskit();
        let session = Map::from_iter([("selected_template".into(), json!(rule))]);
        let mut editor = RenameEditor::restore(Some(&session));
        editor.data.insert(key.into(), json!("_"));
        if let Some(mode) = mode {
            editor.data.insert("numbering_mode".into(), json!(mode));
        }

        let (nodes, _) = frame(&ctx, &mut editor, vec![]);
        let (id, _) = nodes
            .iter()
            .find(|(_, node)| node.role() == Role::TextInput && node.value() == Some("_"))
            .unwrap_or_else(|| panic!("Missing text field {rule}/{key}"));
        frame(&ctx, &mut editor, vec![request(*id, Action::Focus)]);
        render(&ctx, &mut editor, vec![egui::Event::Text("Ж".into())]);
        assert_eq!(editor.data[key], "_Ж", "{rule}/{key}");
        render(&ctx, &mut editor, vec![egui::Event::Paste("—é😀".into())]);
        assert_eq!(editor.data[key], "_Ж—é😀", "{rule}/{key}");
    }
}

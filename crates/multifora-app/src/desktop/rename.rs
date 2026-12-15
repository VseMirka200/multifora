use super::{motion, theme};
use eframe::egui::{self, TextBuffer};
use multifora_core::{
    template_library::migrate_rename_rule,
    templates::{DateChoice, RenameRule, CUSTOM_RENAME_RULE, NUMBERING_MODES, RENAME_RULES},
};
use serde_json::{json, Map, Value};

pub enum TemplateAction {
    Save,
    Manage,
}

#[derive(Debug, Clone)]
pub struct RenameEditor {
    pub rule: String,
    pub data: Map<String, Value>,
    numbering_values: [Option<[i64; 3]>; 3],
}
impl RenameEditor {
    pub fn restore(session: Option<&Map<String, Value>>) -> Self {
        let rule = session
            .and_then(|m| m.get("selected_template"))
            .and_then(Value::as_str)
            .unwrap_or(RENAME_RULES[0]);
        let data = session
            .and_then(|m| m.get("template_data"))
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let (mut rule, data) = migrate_rename_rule(rule, data);
        if !RENAME_RULES.contains(&rule.as_str()) {
            rule = RENAME_RULES[0].into();
        }
        let mut editor = Self {
            data: defaults(&rule),
            rule,
            numbering_values: [None; 3],
        };
        editor.data.extend(data);
        editor
    }
    pub fn session(&self) -> Map<String, Value> {
        Map::from_iter([
            ("selected_template".into(), json!(self.rule)),
            ("template_data".into(), Value::Object(self.data.clone())),
        ])
    }
    pub fn typed(&self) -> Result<RenameRule, String> {
        RenameRule::from_data(&self.rule, &self.data).map_err(|error| error.to_string())
    }
    pub fn show(&mut self, ui: &mut egui::Ui) -> (bool, Option<TemplateAction>) {
        let before_rule = self.rule.clone();
        let before_data = self.data.clone();
        let mut action = None;
        let progress = motion::target(
            ui.ctx(),
            ui.make_persistent_id("numbering_reveal"),
            f32::from(self.rule == "Нумерация"),
            0.220,
            motion::ease_in_out,
            |from, to, t| egui::lerp(from..=to, t),
        );
        let share = egui::lerp(0.275..=0.32, progress);
        let rule_width = (ui.available_width() * share).max(250.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(rule_width);
                let label = theme::field_label(ui, "Правило");
                egui::ComboBox::from_id_salt("rename_rule")
                    .width(rule_width)
                    .wrap_mode(egui::TextWrapMode::Truncate)
                    .selected_text(&self.rule)
                    .show_ui(ui, |ui| {
                        for rule in RENAME_RULES {
                            if ui
                                .selectable_value(&mut self.rule, rule.to_owned(), rule)
                                .clicked()
                            {
                                ui.close();
                            }
                        }
                    })
                    .response
                    .labelled_by(label.id);
                if self.rule != before_rule {
                    self.data = defaults(&self.rule);
                    self.numbering_values = [None; 3];
                }
                self.numbering_mode(ui, progress);
            });
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                match self.rule.as_str() {
                    "Добавить текст" => {
                        self.position_fields(
                            ui,
                            ["В начало", "В конец"],
                            |ui, data| {
                                text(ui, data, "text", "Текст", "Текст", usize::MAX);
                            },
                        );
                    }
                    "Удалить символы" => {
                        self.position_fields(
                            ui,
                            ["С начала", "С конца"],
                            |ui, data| {
                                number(ui, data, "count", "Символов", 1..=100, 72.0, false);
                            },
                        );
                    }
                    "Удалить определенный текст" => text(
                        ui,
                        &mut self.data,
                        "remove_text",
                        "Удалить текст:",
                        "Текст",
                        usize::MAX,
                    ),
                    "Заменить текст другим" => {
                        ui.columns_const(|[find, replace]| {
                            text(
                                find,
                                &mut self.data,
                                "find",
                                "Что заменить:",
                                "старый текст",
                                usize::MAX,
                            );
                            text(
                                replace,
                                &mut self.data,
                                "replace",
                                "На что заменить:",
                                "новый текст",
                                usize::MAX,
                            );
                        })
                    }
                    "Изменить регистр" => choice_buttons(
                        ui,
                        "Преобразование:",
                        &mut self.data,
                        "case_mode",
                        &[
                            ("lower", "нижний"),
                            ("upper", "ВЕРХНИЙ"),
                            ("title", "Каждое Слово"),
                            ("sentence", "С заглавной"),
                            ("swap", "иНВЕРСИЯ"),
                        ],
                    ),
                    "Нумерация" => {
                        ui.add_space(
                            progress * (theme::CONTROL + ui.spacing().item_spacing.y) / 2.0,
                        );
                        self.numbering_fields(ui);
                    }
                    "Дата в начале названия" => {
                        date(ui, &mut self.data, "Дата в начале:")
                    }
                    CUSTOM_RENAME_RULE => action = self.custom_fields(ui),
                    _ => {}
                }
            });
        });
        (before_rule != self.rule || before_data != self.data, action)
    }

    fn position_fields(
        &mut self,
        ui: &mut egui::Ui,
        labels: [&str; 2],
        draw_field: impl FnOnce(&mut egui::Ui, &mut Map<String, Value>),
    ) {
        let width = (ui.available_width() - ui.spacing().item_spacing.x) / 3.0;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(width);
                choice_buttons(
                    ui,
                    "Позиция",
                    &mut self.data,
                    "position",
                    &[("start", labels[0]), ("end", labels[1])],
                );
            });
            draw_field(ui, &mut self.data);
        });
    }

    fn numbering_mode(&mut self, ui: &mut egui::Ui, progress: f32) {
        let visible = self.rule == "Нумерация";
        let selection_id = ui.make_persistent_id("numbering_selection");
        let current = if visible {
            let current = self.numbering_index();
            ui.data_mut(|data| data.insert_temp(selection_id, current));
            current
        } else {
            ui.data(|data| data.get_temp(selection_id)).unwrap_or(0)
        };
        if progress <= 0.0 {
            return;
        }
        let (clip, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), theme::CONTROL * progress),
            egui::Sense::hover(),
        );
        let content = egui::Rect::from_min_max(
            egui::pos2(clip.left(), clip.bottom() - theme::CONTROL),
            clip.max,
        );
        let mut strip = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("numbering_modes")
                .max_rect(content),
        );
        strip.shrink_clip_rect(clip);
        strip.multiply_opacity(progress);
        let Some(mode) = strip
            .add_enabled_ui(visible && progress == 1.0, |ui| {
                theme::segmented(ui, &["Простая", "С префиксом", "С датой"], current)
            })
            .inner
        else {
            return;
        };
        if mode != current {
            let keys = ["start", "step", "digits"];
            self.numbering_values[current] = Some([
                self.data["start"].as_i64().unwrap_or(1),
                self.data["step"].as_i64().unwrap_or(1),
                self.data["digits"].as_i64().unwrap_or(3),
            ]);
            let values = self.numbering_values[mode].unwrap_or([1, 1, 3]);
            for (key, value) in keys.into_iter().zip(values) {
                self.data.insert(key.into(), json!(value));
            }
            self.data
                .insert("numbering_mode".into(), json!(NUMBERING_MODES[mode]));
        }
    }

    fn numbering_index(&self) -> usize {
        NUMBERING_MODES
            .iter()
            .position(|mode| self.data["numbering_mode"].as_str() == Some(mode))
            .unwrap_or(0)
    }

    fn numbering_fields(&mut self, ui: &mut egui::Ui) {
        let width = (ui.available_width() - 3.0 * ui.spacing().item_spacing.x).max(0.0);
        let number_width = (width * 0.20).floor();
        let format_width = width - 3.0 * number_width;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(format_width);
                match self.numbering_index() {
                    1 => text(ui, &mut self.data, "prefix", "Префикс:", "", usize::MAX),
                    2 => date(ui, &mut self.data, "Формат даты:"),
                    _ => text(ui, &mut self.data, "separator", "Разделитель:", "", 5),
                }
            });
            for (key, label, range) in [
                ("start", "Начало", 1..=9999),
                ("step", "Шаг", 1..=100),
                ("digits", "Цифры", 1..=6),
            ] {
                ui.vertical(|ui| {
                    ui.set_width(number_width);
                    number(ui, &mut self.data, key, label, range, number_width, true);
                });
            }
        });
    }

    fn custom_fields(&mut self, ui: &mut egui::Ui) -> Option<TemplateAction> {
        let mut mask = self.data["template"].as_str().unwrap_or("").to_owned();
        let label = theme::field_label(ui, "Маска имени");
        let mut edit = egui::TextEdit::singleline(&mut mask)
            .id_salt("rename_template_mask")
            .min_size(egui::vec2(ui.available_width(), theme::CONTROL))
            .hint_text("Например, фото_{num:03d}_{name}")
            .show(ui);
        let response = edit.response.response.labelled_by(label.id);
        let mut action = None;
        let token = ui.columns_const(|[save, manage, insert]| {
            let save_button = theme::icon_text_button(save, theme::Icon::Save, "Сохранить");
            if theme::centered_button(save, true, save_button)
                .on_hover_text("Сохранить текущее правило как шаблон")
                .clicked()
            {
                action = Some(TemplateAction::Save);
            }
            let manage_button = theme::icon_text_button(manage, theme::Icon::Queue, "Шаблоны");
            if theme::centered_button(manage, true, manage_button).clicked() {
                action = Some(TemplateAction::Manage);
            }
            let insert_button =
                theme::icon_text_button(insert, theme::Icon::AddFile, "Вставить поле");
            let menu_button = theme::centered_button(insert, true, insert_button);
            field_menu(&menu_button)
        });
        if let Some(token) = token {
            let cursor = edit.state.cursor.char_range().unwrap_or_else(|| {
                egui::text::CCursorRange::one(egui::text::CCursor::new(mask.chars().count()))
            });
            let [start, end] = cursor.sorted_cursors();
            let length = egui::text::CharIndex(mask.chars().count());
            let start = start.index.min(length);
            mask.delete_char_range(start..end.index.min(length));
            let inserted = mask.insert_text(&token, start);
            edit.state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(
                    egui::text::CCursor::new(start + inserted),
                )));
            edit.state.store(ui.ctx(), response.id);
            response.request_focus();
        }
        if self.data["template"].as_str() != Some(mask.as_str()) {
            self.data.insert("template".into(), json!(mask));
        }
        action
    }
}

fn field_menu(button: &egui::Response) -> Option<String> {
    let mut selected = None;
    egui::Popup::menu(button).show(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let height = ui.ctx().content_rect().height() - 24.0;
        egui::ScrollArea::vertical()
            .max_height(height)
            .show(ui, |ui| {
                for (index, fields) in TEMPLATE_FIELDS.iter().enumerate() {
                    if index > 0 {
                        ui.separator();
                    }
                    for (label, token, icon) in *fields {
                        if ui
                            .add(
                                theme::icon_text_button(ui, *icon, format!("{label} · {token}"))
                                    .frame(false),
                            )
                            .clicked()
                        {
                            selected = Some((*token).to_owned());
                            ui.close();
                        }
                    }
                }
                ui.separator();
                for (title, field, icon) in [
                    ("Текущая дата", "date", theme::Icon::Calendar),
                    ("Дата создания", "created", theme::Icon::Calendar),
                    ("Дата изменения", "modified", theme::Icon::Calendar),
                    ("Дата файла", "file_date", theme::Icon::Calendar),
                    ("Дата съёмки (EXIF)", "exif_date", theme::Icon::Camera),
                ] {
                    let button = theme::icon_text_button(ui, icon, title)
                        .frame(false)
                        .right_text(egui::menu::SubMenuButton::arrow_atom(None));
                    egui::menu::SubMenuButton::from_button(button).ui(ui, |ui| {
                        for format in DateChoice::ALL {
                            if ui.button(format.example()).clicked() {
                                let spec = format.specifier();
                                selected = Some(if spec.is_empty() {
                                    format!("{{{field}}}")
                                } else {
                                    format!("{{{field}:{spec}}}")
                                });
                            }
                        }
                    });
                }
            });
        if selected.is_some() {
            ui.close();
        }
    });
    selected
}

const TEMPLATE_FIELDS: &[&[(&str, &str, theme::Icon)]] = &[
    &[
        ("Исходное имя", "{name}", theme::Icon::Rename),
        ("Имя строчными", "{name:lower}", theme::Icon::Rename),
        ("Имя прописными", "{name:upper}", theme::Icon::Rename),
        ("Имя с заглавных букв", "{name:title}", theme::Icon::Rename),
        ("Расширение без точки", "{ext}", theme::Icon::Document),
        ("Имя родительской папки", "{parent}", theme::Icon::Folder),
        ("Размер файла в байтах", "{size}", theme::Icon::Help),
    ],
    &[
        (
            "Порядковый номер",
            "{num:03d,start=1,step=1}",
            theme::Icon::Number,
        ),
        ("Номер без ведущих нулей", "{num:1d}", theme::Icon::Number),
    ],
    &[
        ("Ширина изображения", "{width}", theme::Icon::Width),
        ("Высота изображения", "{height}", theme::Icon::Height),
    ],
];
fn defaults(rule: &str) -> Map<String, Value> {
    let value = match rule {
        "Добавить текст" => json!({"position":"start","text":"префикс_"}),
        "Удалить символы" => json!({"position":"start","count":1}),
        "Удалить определенный текст" => json!({"remove_text":""}),
        "Заменить текст другим" => json!({"find":"","replace":""}),
        "Изменить регистр" => json!({"case_mode":"lower"}),
        "Нумерация" => {
            json!({"numbering_mode":NUMBERING_MODES[0],"start":1,"step":1,"digits":3,"separator":"_","prefix":"фото_","date_format":0})
        }
        "Дата в начале названия" => json!({"date_format":0}),
        _ => json!({"template":"фото_{num:03d}_{date}_{name}"}),
    };
    value.as_object().cloned().unwrap_or_default()
}
fn text(
    ui: &mut egui::Ui,
    data: &mut Map<String, Value>,
    key: &str,
    label: &str,
    placeholder: &str,
    limit: usize,
) {
    let mut value = data
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    ui.vertical(|ui| {
        let label = theme::field_label(ui, label);
        if ui
            .add_sized(
                [ui.available_width(), theme::CONTROL],
                egui::TextEdit::singleline(&mut value)
                    .id_salt(key)
                    .hint_text(placeholder)
                    .char_limit(limit),
            )
            .labelled_by(label.id)
            .changed()
        {
            data.insert(key.into(), json!(value));
        }
    });
}

fn number(
    ui: &mut egui::Ui,
    data: &mut Map<String, Value>,
    key: &str,
    label: &str,
    range: std::ops::RangeInclusive<i64>,
    width: f32,
    steppers: bool,
) {
    let mut value = data[key].as_i64().unwrap_or(*range.start());
    let previous = value;
    ui.vertical(|ui| {
        let field_label = theme::field_label(ui, label);
        let field_width = width.min(ui.available_width());
        let palette = theme::Palette::new(!ui.visuals().dark_mode);
        let frame = steppers.then(|| ui.painter().add(egui::Shape::Noop));
        let response = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let arrow_width = if steppers { 18.0 } else { 0.0 };
            let value_size = egui::vec2((field_width - arrow_width).max(0.0), theme::CONTROL);
            let value_response = ui
                .allocate_ui_with_layout(
                    value_size,
                    egui::Layout::top_down_justified(egui::Align::Min),
                    |ui| {
                        if steppers {
                            let visuals = ui.visuals_mut();
                            visuals.text_edit_bg_color = Some(egui::Color32::TRANSPARENT);
                            visuals.selection.stroke.color = egui::Color32::TRANSPARENT;
                            for widget in [
                                &mut visuals.widgets.inactive,
                                &mut visuals.widgets.hovered,
                                &mut visuals.widgets.active,
                            ] {
                                widget.weak_bg_fill = egui::Color32::TRANSPARENT;
                                widget.bg_stroke.color = egui::Color32::TRANSPARENT;
                            }
                        }
                        ui.add(
                            egui::DragValue::new(&mut value)
                                .range(range.clone())
                                .speed(1.0)
                                .clip_text(true)
                                .min_size(value_size),
                        )
                        .labelled_by(field_label.id)
                    },
                )
                .inner;
            if steppers {
                ui.vertical(|ui| {
                    ui.spacing_mut().interact_size = egui::Vec2::ZERO;
                    ui.spacing_mut().button_padding = egui::Vec2::ZERO;
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let size = egui::vec2(arrow_width, theme::CONTROL / 2.0);
                    for (step, action) in [(1, "Увеличить"), (-1, "Уменьшить")] {
                        let next = value.saturating_add(step);
                        let response = ui
                            .add_enabled(
                                range.contains(&next),
                                egui::Button::new(egui::Atoms::default())
                                    .frame(false)
                                    .min_size(size),
                            )
                            .accessible_name(format!("{action} «{label}»"));
                        let center = response.rect.center();
                        let direction = -(step as f32);
                        let color = if response.hovered() || response.has_focus() {
                            palette.accent
                        } else {
                            palette.muted
                        };
                        ui.painter().add(egui::Shape::convex_polygon(
                            vec![
                                center + egui::vec2(-4.0, -2.0 * direction),
                                center + egui::vec2(4.0, -2.0 * direction),
                                center + egui::vec2(0.0, 2.0 * direction),
                            ],
                            color.gamma_multiply(if response.enabled() { 1.0 } else { 0.42 }),
                            egui::Stroke::NONE,
                        ));
                        if response.clicked() {
                            value = next;
                        }
                    }
                });
            }
            value_response
        });
        if let Some(frame) = frame {
            let border = if response.inner.has_focus() {
                palette.accent
            } else {
                palette.border
            };
            ui.painter().set(
                frame,
                egui::epaint::RectShape::new(
                    response.response.rect,
                    4,
                    palette.nav,
                    egui::Stroke::new(1.0, border),
                    egui::StrokeKind::Inside,
                ),
            );
        }
        if response.response.contains_pointer() && ui.is_enabled() {
            let steps = ui.input_mut(|input| {
                let steps = input
                    .events
                    .iter()
                    .filter_map(|event| match event {
                        egui::Event::MouseWheel {
                            delta,
                            source: egui::MouseWheelSource::Wheel | egui::MouseWheelSource::Unknown,
                            modifiers,
                            ..
                        } if *modifiers == egui::Modifiers::NONE
                            && delta.y.abs() > delta.x.abs() =>
                        {
                            Some(delta.y.signum() as i64)
                        }
                        _ => None,
                    })
                    .sum::<i64>();
                if steps != 0 {
                    input.smooth_scroll_delta.y = 0.0;
                }
                steps
            });
            if steps != 0 {
                value = value
                    .saturating_add(steps)
                    .clamp(*range.start(), *range.end());
                ui.ctx().request_repaint();
            }
        }
    });
    if value != previous {
        data.insert(key.into(), json!(value));
    }
}

fn choice_buttons<const N: usize>(
    ui: &mut egui::Ui,
    label: &str,
    data: &mut Map<String, Value>,
    key: &str,
    options: &[(&str, &str); N],
) {
    let selected = options
        .iter()
        .position(|(value, _)| data[key].as_str() == Some(value))
        .unwrap_or(0);
    theme::field_label(ui, label);
    if let Some(index) = theme::segmented(ui, &options.map(|(_, text)| text), selected) {
        data.insert(key.into(), json!(options[index].0));
    }
}

fn date(ui: &mut egui::Ui, data: &mut Map<String, Value>, label: &str) {
    let selected = DateChoice::from_index(data["date_format"].as_i64().unwrap_or(0));
    let label = theme::field_label(ui, label);
    egui::ComboBox::from_id_salt("rename_date_format")
        .width(ui.available_width())
        .selected_text(selected.example())
        .show_ui(ui, |ui| {
            for (index, format) in DateChoice::ALL.into_iter().enumerate() {
                if ui
                    .selectable_label(format == selected, format.example())
                    .clicked()
                {
                    data.insert("date_format".into(), json!(index));
                    ui.close();
                }
            }
        })
        .response
        .labelled_by(label.id);
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::accesskit::{Action, ActionRequest, Node, NodeId, TreeId};

    fn frame(
        ctx: &egui::Context,
        editor: &mut RenameEditor,
        events: Vec<egui::Event>,
    ) -> (Vec<(NodeId, Node)>, Option<TemplateAction>) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 550.0),
            )),
            events,
            ..Default::default()
        };
        let mut action = None;
        let mut output = ctx.run_pass(input, |ctx| {
            ctx.root_ui(|ui| {
                egui::CentralPanel::default().show(ui, |ui| action = editor.show(ui).1);
            });
        });
        output.textures_delta.clear();
        (
            output.platform_output.accesskit_update.unwrap().nodes,
            action,
        )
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

    #[test]
    fn custom_template_actions_are_below_the_mask_and_insert_fields() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut editor = RenameEditor::restore(None);
        editor.rule = CUSTOM_RENAME_RULE.to_owned();
        editor.data = defaults(CUSTOM_RENAME_RULE);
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

    #[test]
    fn compact_date_prefix_is_selectable_and_restored() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut editor = RenameEditor::restore(None);
        editor.rule = "Дата в начале названия".to_owned();
        editor.data = defaults(&editor.rule);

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

    #[test]
    fn numbering_controls_follow_the_selected_mode() {
        let ctx = egui::Context::default();
        theme::apply(&ctx, "dark");
        ctx.enable_accesskit();
        let mut editor = RenameEditor::restore(None);
        editor.rule = "Нумерация".to_owned();
        editor.data = defaults(&editor.rule);
        editor.data.insert("start".into(), json!(12));
        let (nodes, _) = frame(&ctx, &mut editor, vec![]);
        let mode = control(&nodes, "С датой");
        let separator = control(&nodes, "Разделитель:").1.bounds().unwrap();
        assert!(mode.1.bounds().unwrap().x1 < separator.x0);
        let mut previous = separator;
        for label in ["Начало", "Шаг", "Цифры"] {
            let bounds = control(&nodes, label).1.bounds().unwrap();
            assert!(previous.x1 < bounds.x0);
            assert_eq!(separator.y0, bounds.y0);
            previous = bounds;
        }
        let start_field = nodes
            .iter()
            .find(|(_, node)| node.numeric_value() == Some(12.0))
            .unwrap();
        let value_bounds = start_field.1.bounds().unwrap();
        let up = control(&nodes, "Увеличить «Начало»");
        let down = control(&nodes, "Уменьшить «Начало»");
        let up_bounds = up.1.bounds().unwrap();
        let down_bounds = down.1.bounds().unwrap();
        assert!(value_bounds.x1 <= up_bounds.x0 && up_bounds.x0 == down_bounds.x0);
        assert!(up_bounds.y0 >= value_bounds.y0 && down_bounds.y1 <= value_bounds.y1);
        assert!(up_bounds.y1 <= down_bounds.y0);
        frame(&ctx, &mut editor, click(up.0));
        assert_eq!(editor.data["start"], 13);
        frame(&ctx, &mut editor, click(down.0));
        assert_eq!(editor.data["start"], 12);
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
}

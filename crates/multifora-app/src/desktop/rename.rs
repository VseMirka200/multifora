use eframe::egui::{self, ComboBox};
use multifora_core::{
    template_library::migrate_rename_rule,
    templates::{RenameRule, CUSTOM_RENAME_RULE, NUMBERING_MODES, RENAME_RULES},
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
        let before = self.clone();
        let mut action = None;
        let text_width = ui.available_width() - 542.0;
        ui.horizontal_wrapped(|ui| {
            ui.vertical(|ui| {
                ui.label("Правило");
                let old = self.rule.clone();
                ComboBox::from_id_salt("rename_rule")
                    .width(248.0)
                    .selected_text(&self.rule)
                    .show_ui(ui, |ui| {
                        for rule in RENAME_RULES {
                            if ui
                                .selectable_value(&mut self.rule, rule.to_owned(), rule)
                                .clicked()
                            {
                                ui.close_menu();
                            }
                        }
                        ui.separator();
                        if ui.button("Сохранить как шаблон").clicked() {
                            action = Some(TemplateAction::Save);
                            ui.close_menu();
                        }
                        if ui.button("Пользовательские шаблоны").clicked() {
                            action = Some(TemplateAction::Manage);
                            ui.close_menu();
                        }
                    });
                if old != self.rule {
                    self.data = defaults(&self.rule);
                }
            });
            match self.rule.as_str() {
                "Добавить текст" => {
                    ui.separator();
                    position(ui, &mut self.data, ["В начало", "В конец"]);
                    text(ui, &mut self.data, "text", "Текст", text_width);
                }
                "Удалить символы" => {
                    ui.separator();
                    position(ui, &mut self.data, ["С начала", "С конца"]);
                    number(ui, &mut self.data, "count", "Количество", 1..=100);
                }
                "Удалить определенный текст" => {
                    text(ui, &mut self.data, "remove_text", "Удаляемый текст", 300.0)
                }
                "Заменить текст другим" => {
                    text(ui, &mut self.data, "find", "Найти", 200.0);
                    text(ui, &mut self.data, "replace", "Заменить на", 200.0);
                }
                "Изменить регистр" => choice(
                    ui,
                    &mut self.data,
                    "case_mode",
                    "Регистр",
                    &[
                        ("lower", "нижний регистр"),
                        ("upper", "ВЕРХНИЙ РЕГИСТР"),
                        ("title", "Каждое Слово"),
                        ("sentence", "Как в предложении"),
                        ("swap", "иНВЕРСИЯ"),
                    ],
                ),
                "Дата в начале названия" => date(ui, &mut self.data),
                "Нумерация" => {
                    let modes = NUMBERING_MODES.map(|name| (name, name));
                    choice(ui, &mut self.data, "numbering_mode", "Режим", &modes);
                    number(ui, &mut self.data, "start", "Начало", 1..=9999);
                    number(ui, &mut self.data, "step", "Шаг", 1..=100);
                    number(ui, &mut self.data, "digits", "Цифр", 1..=6);
                    match self.data["numbering_mode"].as_str() {
                        Some("Нумерация с префиксом") => {
                            text(ui, &mut self.data, "prefix", "Префикс", 130.0)
                        }
                        Some("Нумерация с датой") => date(ui, &mut self.data),
                        _ => text(ui, &mut self.data, "separator", "Разделитель", 100.0),
                    }
                }
                CUSTOM_RENAME_RULE => {
                    text(
                        ui,
                        &mut self.data,
                        "template",
                        "Маска имени",
                        (ui.available_width() - 12.0).max(230.0),
                    );
                    ui.menu_button("Поля", |ui| {
                        for (field, label) in [
                            ("{name}", "Имя"),
                            ("{ext}", "Расширение"),
                            ("{num:03d}", "Номер"),
                            ("{date}", "Дата"),
                            ("{created}", "Создан"),
                            ("{modified}", "Изменён"),
                            ("{file_date}", "Дата файла"),
                            ("{exif_date}", "Дата съёмки"),
                            ("{width}", "Ширина"),
                            ("{height}", "Высота"),
                            ("{parent}", "Папка"),
                            ("{size}", "Размер"),
                        ] {
                            if ui.button(label).clicked() {
                                let mut mask =
                                    self.data["template"].as_str().unwrap_or("").to_owned();
                                mask.push_str(field);
                                self.data.insert("template".into(), json!(mask));
                                ui.close_menu();
                            }
                        }
                    });
                }
                _ => {}
            }
        });
        (before.rule != self.rule || before.data != self.data, action)
    }
}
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
fn text(ui: &mut egui::Ui, data: &mut Map<String, Value>, key: &str, label: &str, width: f32) {
    let mut value = data
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    ui.vertical(|ui| {
        ui.label(label);
        if ui
            .add_sized(
                [width.max(100.0), super::theme::CONTROL],
                egui::TextEdit::singleline(&mut value),
            )
            .changed()
        {
            data.insert(key.into(), json!(value));
        }
    });
}
fn position(ui: &mut egui::Ui, data: &mut Map<String, Value>, labels: [&str; 2]) {
    ui.vertical(|ui| {
        ui.label("Позиция");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (id, label) in ["start", "end"].into_iter().zip(labels) {
                let selected = data["position"].as_str() == Some(id);
                let button = egui::Button::new(label).selected(selected);
                if ui
                    .add_sized([132.0, super::theme::CONTROL], button)
                    .clicked()
                {
                    data.insert("position".into(), json!(id));
                }
            }
        });
    });
}
fn number(
    ui: &mut egui::Ui,
    data: &mut Map<String, Value>,
    key: &str,
    label: &str,
    range: std::ops::RangeInclusive<i64>,
) {
    let mut value = data
        .get(key)
        .and_then(Value::as_i64)
        .unwrap_or(*range.start());
    ui.vertical(|ui| {
        ui.label(label);
        if ui
            .add(egui::DragValue::new(&mut value).range(range))
            .changed()
        {
            data.insert(key.into(), json!(value));
        }
    });
}
fn choice(
    ui: &mut egui::Ui,
    data: &mut Map<String, Value>,
    key: &str,
    label: &str,
    options: &[(&str, &str)],
) {
    let mut value = data
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or(options[0].0)
        .to_owned();
    ui.vertical(|ui| {
        ui.label(label);
        let selected = options
            .iter()
            .find(|(id, _)| *id == value)
            .map_or(options[0].1, |(_, label)| *label);
        ComboBox::from_id_salt(key)
            .selected_text(selected)
            .show_ui(ui, |ui| {
                for (id, label) in options {
                    if ui
                        .selectable_value(&mut value, (*id).to_owned(), *label)
                        .changed()
                    {
                        data.insert(key.into(), json!(value));
                    }
                }
            });
    });
}
fn date(ui: &mut egui::Ui, data: &mut Map<String, Value>) {
    let mut value = data.get("date_format").and_then(Value::as_i64).unwrap_or(0);
    ui.vertical(|ui| {
        ui.label("Формат даты");
        ComboBox::from_id_salt("date_format")
            .selected_text(if value == 1 {
                "ДД-ММ-ГГГГ"
            } else {
                "ГГГГ-ММ-ДД"
            })
            .show_ui(ui, |ui| {
                for (index, label) in [(0, "ГГГГ-ММ-ДД"), (1, "ДД-ММ-ГГГГ")] {
                    if ui.selectable_value(&mut value, index, label).changed() {
                        data.insert("date_format".into(), json!(value));
                    }
                }
            });
    });
}

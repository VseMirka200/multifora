//! Редактор переименования, библиотека шаблонов и фоновый предпросмотр.

mod fields;
pub(super) mod library;
pub(super) mod preview;

use super::theme;
use super::theme::ButtonHint;
use eframe::egui::{self, TextBuffer};
use fields::{choice_buttons, date, number, text};
use multifora_core::{
    template_library::{default_rename_data, migrate_rename_rule},
    templates::{DateChoice, RenameRule, CUSTOM_RENAME_RULE, NUMBERING_MODES, RENAME_RULES},
};
use serde_json::{json, Map, Value};
use std::mem;

pub enum TemplateAction {
    Save,
    Manage,
}

pub(super) struct EditorResponse {
    pub changed: bool,
    pub rule_changed: bool,
    pub action: Option<TemplateAction>,
}

/// Параметры выбранного правила и состояние числовых полей.
#[derive(Debug, Clone)]
pub struct RenameEditor {
    pub rule: String,
    pub data: Map<String, Value>,
    numbering_values: [Option<[i64; 3]>; 3],
    rule_drafts: Map<String, Value>,
    session_fields: Map<String, Value>,
}
impl RenameEditor {
    /// Восстанавливает параметры с учётом прежних имён правил.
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
        let mut session_fields = session.cloned().unwrap_or_default();
        session_fields.remove("selected_template");
        session_fields.remove("template_data");
        let rule_drafts = session_fields
            .remove("rule_drafts")
            .and_then(|value| value.as_object().cloned())
            .unwrap_or_default();
        let numbering_values = session_fields
            .remove("numbering_values")
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default();
        let mut editor = Self {
            data: default_rename_data(&rule),
            rule,
            numbering_values,
            rule_drafts,
            session_fields,
        };
        editor.data.extend(data);
        editor
    }
    /// Собирает поля сессии для сохранения в профиле.
    pub fn session(&self) -> Map<String, Value> {
        let mut session = self.session_fields.clone();
        session.insert("selected_template".into(), json!(self.rule));
        session.insert("template_data".into(), Value::Object(self.data.clone()));
        if !self.rule_drafts.is_empty() {
            session.insert(
                "rule_drafts".into(),
                Value::Object(self.rule_drafts.clone()),
            );
        }
        if self.numbering_values.iter().any(Option::is_some) {
            session.insert("numbering_values".into(), json!(self.numbering_values));
        }
        session
    }

    fn select_rule(&mut self, rule: &str) -> bool {
        if self.rule == rule {
            return false;
        }
        self.rule_drafts.insert(
            mem::replace(&mut self.rule, rule.to_owned()),
            Value::Object(mem::take(&mut self.data)),
        );
        self.data = default_rename_data(rule);
        if let Some(Value::Object(data)) = self.rule_drafts.remove(rule) {
            self.data.extend(data);
        }
        true
    }
    /// Преобразует значения редактора в правило для предпросмотра и обработки.
    pub fn typed(&self) -> Result<RenameRule, String> {
        RenameRule::from_data(&self.rule, &self.data).map_err(|error| error.to_string())
    }
    pub(super) fn show(&mut self, ui: &mut egui::Ui) -> EditorResponse {
        let mut rule_changed = false;
        let mut action = None;
        const RULE_WIDTH: f32 = 250.0;
        let changed = ui
            .horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(RULE_WIDTH);
                    let label = theme::field_label(ui, "Правило");
                    let selected_rule = self.rule.clone();
                    theme::combo_box("rename_rule", RULE_WIDTH)
                        .selected_text(&selected_rule)
                        .show_ui(ui, |ui| {
                            for rule in RENAME_RULES {
                                if ui.selectable_label(selected_rule == rule, rule).clicked() {
                                    rule_changed = self.select_rule(rule);
                                    ui.close();
                                }
                            }
                        })
                        .response
                        .labelled_by(label.id)
                        .hint(selected_rule);
                });
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    match self.rule.as_str() {
                        "Добавить текст" => self.position_fields(
                            ui,
                            ["В начало", "В конец"],
                            |ui, data| text(ui, data, "text", "Текст", "Текст", usize::MAX),
                        ),
                        "Удалить символы" => self.position_fields(
                            ui,
                            ["С начала", "С конца"],
                            |ui, data| number(ui, data, "count", "Символов", 1..=100),
                        ),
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
                                let find_changed = text(
                                    find,
                                    &mut self.data,
                                    "find",
                                    "Найти",
                                    "старый текст",
                                    usize::MAX,
                                );
                                let replace_changed = text(
                                    replace,
                                    &mut self.data,
                                    "replace",
                                    "Заменить на",
                                    "новый текст",
                                    usize::MAX,
                                );
                                find_changed || replace_changed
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
                            let mode_changed = ui
                                .horizontal_top(|ui| {
                                    let mode_width =
                                        (ui.available_width() - ui.spacing().item_spacing.x) * 0.56;
                                    let mode = ui
                                        .vertical(|ui| {
                                            ui.set_width(mode_width);
                                            theme::field_label(ui, "Режим");
                                            self.numbering_mode(ui)
                                        })
                                        .inner;
                                    let field = ui
                                        .vertical(|ui| match self.numbering_index() {
                                            1 => text(
                                                ui,
                                                &mut self.data,
                                                "prefix",
                                                "Префикс:",
                                                "",
                                                usize::MAX,
                                            ),
                                            2 => date(ui, &mut self.data, "Формат даты:"),
                                            _ => text(
                                                ui,
                                                &mut self.data,
                                                "separator",
                                                "Разделитель:",
                                                "",
                                                5,
                                            ),
                                        })
                                        .inner;
                                    mode || field
                                })
                                .inner;
                            self.numbering_fields(ui) || mode_changed
                        }
                        "Дата в начале названия" => {
                            date(ui, &mut self.data, "Дата в начале:")
                        }
                        CUSTOM_RENAME_RULE => {
                            let (changed, selected_action) = self.custom_fields(ui);
                            action = selected_action;
                            changed
                        }
                        _ => false,
                    }
                })
                .inner
            })
            .inner;
        EditorResponse {
            changed: rule_changed || changed,
            rule_changed,
            action,
        }
    }

    fn position_fields(
        &mut self,
        ui: &mut egui::Ui,
        labels: [&str; 2],
        draw_field: impl FnOnce(&mut egui::Ui, &mut Map<String, Value>) -> bool,
    ) -> bool {
        let width = (ui.available_width() - ui.spacing().item_spacing.x) / 3.0;
        ui.horizontal_top(|ui| {
            let position_changed = ui
                .vertical(|ui| {
                    ui.set_width(width);
                    choice_buttons(
                        ui,
                        "Позиция",
                        &mut self.data,
                        "position",
                        &[("start", labels[0]), ("end", labels[1])],
                    )
                })
                .inner;
            draw_field(ui, &mut self.data) || position_changed
        })
        .inner
    }

    fn numbering_mode(&mut self, ui: &mut egui::Ui) -> bool {
        let current = self.numbering_index();
        let Some(mode) = theme::segmented_with_tooltips(
            ui,
            &["Простая", "С префиксом", "С датой"],
            current,
            &[
                "Добавить к имени порядковый номер.",
                "Использовать префикс перед порядковым номером.",
                "Использовать дату вместе с порядковым номером.",
            ],
        ) else {
            return false;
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
        mode != current
    }

    fn numbering_index(&self) -> usize {
        NUMBERING_MODES
            .iter()
            .position(|mode| self.data["numbering_mode"].as_str() == Some(mode))
            .unwrap_or(0)
    }

    fn numbering_fields(&mut self, ui: &mut egui::Ui) -> bool {
        ui.columns_const::<3, _>(|columns| {
            let mut changed = false;
            for (ui, (key, label, range)) in columns.iter_mut().zip([
                ("start", "Первый номер", 1..=9999),
                ("step", "Шаг", 1..=100),
                ("digits", "Количество цифр", 1..=6),
            ]) {
                changed |= number(ui, &mut self.data, key, label, range);
            }
            changed
        })
    }

    fn custom_fields(&mut self, ui: &mut egui::Ui) -> (bool, Option<TemplateAction>) {
        let mut mask = self.data["template"].as_str().unwrap_or("").to_owned();
        let label = theme::field_label(ui, "Маска имени");
        let mut edit = theme::text_input(&mut mask, ui.available_width())
            .id_salt("rename_template_mask")
            .hint_text("Например, фото_{num:03d}_{name}")
            .show(ui);
        let response = edit.response.response.labelled_by(label.id);
        let mut action = None;
        let token = ui.columns_const(|[save, manage, insert]| {
            let save_button = theme::text_button("Сохранить");
            if theme::centered_button(save, true, save_button)
                .on_hover_text("Сохранить текущее правило как шаблон")
                .clicked()
            {
                action = Some(TemplateAction::Save);
            }
            if theme::centered_button(manage, true, theme::text_button("Шаблоны"))
                .hint("Открыть библиотеку сохранённых шаблонов.")
                .clicked()
            {
                action = Some(TemplateAction::Manage);
            }
            let insert_button = theme::text_button("Вставить поле");
            let menu_button = theme::centered_button(insert, true, insert_button)
                .hint("Выбрать поле для вставки в маску имени.");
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
        let changed = self.data["template"].as_str() != Some(mask.as_str());
        if changed {
            self.data.insert("template".into(), Value::String(mask));
        }
        (changed, action)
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
                    for (label, token) in *fields {
                        if ui
                            .add(theme::text_button(format!("{label} · {token}")).frame(false))
                            .hint(format!("Вставить поле «{label}» в маску имени."))
                            .clicked()
                        {
                            selected = Some((*token).to_owned());
                            ui.close();
                        }
                    }
                }
                ui.separator();
                for (title, field) in [
                    ("Текущая дата", "date"),
                    ("Дата создания", "created"),
                    ("Дата изменения", "modified"),
                    ("Дата файла", "file_date"),
                    ("Дата съёмки (EXIF)", "exif_date"),
                ] {
                    let button = theme::text_button(title).frame(false);
                    let (response, _) =
                        egui::menu::SubMenuButton::from_button(button).ui(ui, |ui| {
                            for format in DateChoice::ALL {
                                if ui
                                    .button(format.example())
                                    .hint("Вставить дату в показанном формате.")
                                    .clicked()
                                {
                                    let spec = format.specifier();
                                    selected = Some(if spec.is_empty() {
                                        format!("{{{field}}}")
                                    } else {
                                        format!("{{{field}:{spec}}}")
                                    });
                                }
                            }
                        });
                    response.hint(format!("Выбрать формат для поля «{title}»."));
                }
            });
        if selected.is_some() {
            ui.close();
        }
    });
    selected
}

const TEMPLATE_FIELDS: &[&[(&str, &str)]] = &[
    &[
        ("Исходное имя", "{name}"),
        ("Имя строчными", "{name:lower}"),
        ("Имя прописными", "{name:upper}"),
        ("Имя с заглавных букв", "{name:title}"),
        ("Расширение без точки", "{ext}"),
        ("Имя родительской папки", "{parent}"),
        ("Размер файла в байтах", "{size}"),
    ],
    &[
        ("Порядковый номер", "{num:03d,start=1,step=1}"),
        ("Номер без ведущих нулей", "{num:1d}"),
    ],
    &[
        ("Ширина изображения", "{width}"),
        ("Высота изображения", "{height}"),
    ],
];
#[cfg(test)]
mod tests;

//! Редактор переименования, библиотека шаблонов и фоновый предпросмотр.

mod fields;
pub(super) mod library;
pub(super) mod preview;

use super::theme;
use eframe::egui::{self, TextBuffer};
use fields::{choice_buttons, date, number, text};
use multifora_core::{
    template_library::{default_rename_data, migrate_rename_rule},
    templates::{DateChoice, RenameRule, CUSTOM_RENAME_RULE, NUMBERING_MODES, RENAME_RULES},
};
use serde_json::{json, Map, Value};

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
        let mut editor = Self {
            data: default_rename_data(&rule),
            rule,
            numbering_values: [None; 3],
        };
        editor.data.extend(data);
        editor
    }
    /// Собирает поля сессии для сохранения в профиле.
    pub fn session(&self) -> Map<String, Value> {
        Map::from_iter([
            ("selected_template".into(), json!(self.rule)),
            ("template_data".into(), Value::Object(self.data.clone())),
        ])
    }
    /// Преобразует значения редактора в правило для предпросмотра и обработки.
    pub fn typed(&self) -> Result<RenameRule, String> {
        RenameRule::from_data(&self.rule, &self.data).map_err(|error| error.to_string())
    }
    pub(super) fn show(&mut self, ui: &mut egui::Ui) -> EditorResponse {
        let mut rule_changed = false;
        let mut action = None;
        let numbering = self.rule == "Нумерация";
        let share = if numbering { 0.32 } else { 0.275 };
        let rule_width = (ui.available_width() * share).max(250.0);
        let changed = ui
            .horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(rule_width);
                    let label = theme::field_label(ui, "Правило");
                    egui::ComboBox::from_id_salt("rename_rule")
                        .width(rule_width)
                        .wrap_mode(egui::TextWrapMode::Truncate)
                        .selected_text(&self.rule)
                        .show_ui(ui, |ui| {
                            for rule in RENAME_RULES {
                                let selected = self.rule == rule;
                                if ui.selectable_label(selected, rule).clicked() {
                                    if !selected {
                                        self.rule = rule.to_owned();
                                        rule_changed = true;
                                    }
                                    ui.close();
                                }
                            }
                        })
                        .response
                        .labelled_by(label.id);
                    if rule_changed {
                        self.data = default_rename_data(&self.rule);
                        self.numbering_values = [None; 3];
                        ui.ctx().request_repaint();
                    }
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
                            |ui, data| number(ui, data, "count", "Символов", 1..=100, false),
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
                                    "Что заменить:",
                                    "старый текст",
                                    usize::MAX,
                                );
                                let replace_changed = text(
                                    replace,
                                    &mut self.data,
                                    "replace",
                                    "На что заменить:",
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
        let Some(mode) = theme::segmented(ui, &["Простая", "С префиксом", "С датой"], current)
        else {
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
                ("start", "Начало", 1..=9999),
                ("step", "Шаг", 1..=100),
                ("digits", "Цифры", 1..=6),
            ]) {
                changed |= number(ui, &mut self.data, key, label, range, true);
            }
            changed
        })
    }

    fn custom_fields(&mut self, ui: &mut egui::Ui) -> (bool, Option<TemplateAction>) {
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
#[cfg(test)]
mod tests;

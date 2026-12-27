//! Библиотека шаблонов переименования с поддержкой прежнего профиля и JSON-файлов.
use super::{
    theme::{self, ButtonHint},
    RenameEditor,
};
use crate::desktop::shortcuts::consume_key_press;
use eframe::egui;
use jiff::ZonedDateTime;
use multifora_app::controller::Controller;
use multifora_core::{
    template_library::{
        delete_template, import_templates, matching_name, normalize_saved_templates,
        rename_template, TemplateLibrary,
    },
    templates::RENAME_RULES,
};
use multifora_platform::settings_store::{read_settings, write_settings};
use serde_json::{json, Map, Value};

#[derive(Default)]
pub struct Library {
    pub open: bool,
    selected: Option<String>,
    loaded: Option<String>,
    prompt: Option<Prompt>,
    error: Option<String>,
}

enum Prompt {
    Save(String),
    Overwrite(String),
    Rename(String, String),
    Delete(String),
}

impl Library {
    pub fn active(&self) -> bool {
        self.open || self.prompt.is_some()
    }

    pub fn rule_changed(&mut self) {
        self.loaded = None;
    }

    pub fn begin_manage(&mut self) {
        self.selected = self.loaded.clone();
        self.error = None;
        self.open = true;
    }

    pub fn begin_save(&mut self, editor: &RenameEditor, app: &Controller) {
        match editor.typed() {
            Ok(_) => {
                self.prompt = Some(Prompt::Save(self.loaded.clone().unwrap_or_else(|| {
                    format!("Мой шаблон {}", app.settings.custom_templates.len() + 1)
                })))
            }
            Err(error) => {
                self.error = Some(error);
                self.open = true;
            }
        }
    }

    fn commit(&mut self, app: &mut Controller, next: TemplateLibrary) -> bool {
        let previous = std::mem::replace(&mut app.settings.custom_templates, next);
        if let Err(error) = app.save_settings() {
            app.settings.custom_templates = previous;
            self.error = Some(format!("Не удалось записать шаблоны: {error}"));
            false
        } else {
            true
        }
    }

    fn save(&mut self, app: &mut Controller, editor: &RenameEditor, name: String) {
        let mut next = app.settings.custom_templates.clone();
        let created = next
            .get(&name)
            .and_then(|v| v.get("created"))
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| {
                ZonedDateTime::now()
                    .strftime("%Y-%m-%dT%H:%M:%S")
                    .to_string()
            });
        next.insert(
            name.clone(),
            json!({"type":editor.rule,"data":editor.data,"created":created}),
        );
        if self.commit(app, next) {
            app.status = format!("Сохранён шаблон «{name}»");
            self.loaded = Some(name.clone());
            self.selected = Some(name);
        }
    }

    fn apply(&mut self, app: &mut Controller, editor: &mut RenameEditor, name: &str) -> bool {
        let Some(template) = app.settings.custom_templates.get(name) else {
            return false;
        };
        let Some(rule) = template.get("type").and_then(Value::as_str) else {
            return false;
        };
        if !RENAME_RULES.contains(&rule) {
            return false;
        }
        let session = Map::from_iter([
            ("selected_template".into(), Value::from(rule)),
            ("template_data".into(), template["data"].clone()),
        ]);
        let next = RenameEditor::restore(Some(&session));
        if let Err(error) = next.typed() {
            self.error = Some(error);
            return false;
        }
        editor.select_rule(&next.rule);
        editor.data = next.data;
        self.loaded = Some(name.into());
        app.status = format!("Применён шаблон «{name}»");
        self.open = false;
        true
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        app: &mut Controller,
        editor: &mut RenameEditor,
    ) -> bool {
        let mut applied = false;
        if self.open {
            let mut apply = false;
            let palette = theme::Palette::new(ctx.theme() == egui::Theme::Light);
            let close = theme::dialog(
                ctx,
                palette,
                "Пользовательские шаблоны - Мультифора",
                [540.0, 310.0],
                |ui| {
                    ui.add_enabled_ui(self.prompt.is_none(), |ui| {
                        if self
                            .selected
                            .as_ref()
                            .is_none_or(|name| !app.settings.custom_templates.contains_key(name))
                        {
                            self.selected = app.settings.custom_templates.keys().next().cloned();
                        }
                        let spacing = ui.spacing().item_spacing.y;
                        let error_height = self.error.as_ref().map_or(0.0, |error| {
                            ui.painter()
                                .layout(
                                    error.clone(),
                                    egui::TextStyle::Body.resolve(ui.style()),
                                    palette.error,
                                    ui.available_width(),
                                )
                                .size()
                                .y
                                + spacing
                        });
                        let list_frame = theme::card(palette).inner_margin(4).corner_radius(0);
                        let list_height = (ui.available_height()
                            - list_frame.total_margin().sum().y
                            - theme::SECTION_GAP
                            - 2.0 * theme::CONTROL
                            - spacing
                            - error_height)
                            .max(0.0);
                        list_frame.show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .auto_shrink([false, false])
                                .max_height(list_height)
                                .show(ui, |ui| {
                                    for (name, value) in &app.settings.custom_templates {
                                        let rule =
                                            value.get("type").and_then(Value::as_str).unwrap_or("");
                                        let supported = RENAME_RULES.contains(&rule);
                                        let label = if supported {
                                            name.clone()
                                        } else {
                                            format!("{name} · устаревшее правило")
                                        };
                                        let row = ui
                                            .selectable_label(
                                                self.selected.as_ref() == Some(name),
                                                label,
                                            )
                                            .on_hover_text(rule);
                                        if row.clicked() {
                                            self.selected = Some(name.clone());
                                        }
                                        if row.double_clicked() && supported {
                                            self.selected = Some(name.clone());
                                            apply = true;
                                        }
                                    }
                                });
                        });
                        ui.add_space(theme::SECTION_GAP - ui.spacing().item_spacing.y);
                        let can_apply = self
                            .selected
                            .as_ref()
                            .and_then(|name| app.settings.custom_templates.get(name))
                            .and_then(|v| v.get("type"))
                            .and_then(Value::as_str)
                            .is_some_and(|rule| RENAME_RULES.contains(&rule));
                        ui.columns_const(|[apply_ui, rename_ui, delete_ui]| {
                            let (fill, text) = if can_apply {
                                (palette.accent, palette.on_accent)
                            } else {
                                (palette.raised, palette.muted)
                            };
                            let apply_button =
                                egui::Button::new(egui::RichText::new("Применить").color(text))
                                    .fill(fill)
                                    .stroke(egui::Stroke::new(1.0, palette.border))
                                    .min_size(egui::vec2(0.0, theme::CONTROL));
                            if theme::centered_button(apply_ui, can_apply, apply_button)
                                .shortcut_hint(
                                    "Подставить выбранный шаблон в параметры переименования.",
                                    "Enter",
                                )
                                .clicked()
                                || (can_apply && shortcut(apply_ui, egui::Key::Enter))
                            {
                                apply = true;
                            }
                            let rename = template_button(
                                rename_ui,
                                "Переименовать",
                                self.selected.is_some(),
                            )
                            .shortcut_hint("Изменить имя выбранного шаблона.", "R");
                            let delete =
                                template_button(delete_ui, "Удалить", self.selected.is_some())
                                    .shortcut_hint(
                                        "Удалить выбранный шаблон после подтверждения.",
                                        "Delete",
                                    );
                            if let Some(name) = self.selected.clone() {
                                if rename.clicked() || shortcut(rename_ui, egui::Key::R) {
                                    self.prompt = Some(Prompt::Rename(name.clone(), name));
                                } else if delete.clicked() || shortcut(delete_ui, egui::Key::Delete)
                                {
                                    self.prompt = Some(Prompt::Delete(name));
                                }
                            }
                        });
                        ui.columns_const(|[import, export, close]| {
                            if template_button(import, "Импорт JSON", true)
                                .shortcut_hint("Загрузить шаблоны из файла JSON.", "I")
                                .clicked()
                                || shortcut(import, egui::Key::I)
                            {
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_title("Импорт шаблонов")
                                    .add_filter("JSON", &["json"])
                                    .pick_file()
                                {
                                    match read_settings(&path) {
                                        Ok(Some(data)) => {
                                            let imported =
                                                normalize_saved_templates(&Value::Object(data));
                                            if imported.is_empty() {
                                                self.error = Some("В файле нет шаблонов.".into());
                                            } else {
                                                let mut next =
                                                    app.settings.custom_templates.clone();
                                                import_templates(&mut next, imported);
                                                self.commit(app, next);
                                            }
                                        }
                                        Ok(None) => self.error = Some("Файл не найден.".into()),
                                        Err(error) => self.error = Some(error.to_string()),
                                    }
                                }
                            }
                            if template_button(
                                export,
                                "Экспорт JSON",
                                !app.settings.custom_templates.is_empty(),
                            )
                            .shortcut_hint("Сохранить все шаблоны в файл JSON.", "E")
                            .clicked()
                                || (!app.settings.custom_templates.is_empty()
                                    && shortcut(export, egui::Key::E))
                            {
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_title("Экспорт шаблонов")
                                    .add_filter("JSON", &["json"])
                                    .set_file_name("multifora-templates.json")
                                    .save_file()
                                {
                                    if let Err(error) =
                                        write_settings(&path, &app.settings.custom_templates)
                                    {
                                        self.error = Some(error.to_string());
                                    }
                                }
                            }
                            if template_button(close, "Закрыть", true)
                                .shortcut_hint("Закрыть окно шаблонов.", "Esc")
                                .clicked()
                            {
                                self.open = false;
                            }
                        });
                    });
                    if let Some(error) = &self.error {
                        ui.colored_label(ui.visuals().error_fg_color, error);
                    }
                    !self.open
                },
            );
            self.open &= !close;
            if !self.open {
                self.error = None;
            }
            if apply {
                if let Some(name) = self.selected.clone() {
                    applied = self.apply(app, editor, &name);
                }
            }
        }
        if let Some(mut prompt) = self.prompt.take() {
            let mut accepted = false;
            let mut cancelled = false;
            let (title, height) = match &prompt {
                Prompt::Save(_) => ("Сохранить шаблон", 115.0),
                Prompt::Overwrite(_) => ("Сохранить шаблон", 125.0),
                Prompt::Rename(_, _) => ("Переименовать шаблон", 115.0),
                Prompt::Delete(_) => ("Удалить шаблон", 125.0),
            };
            let palette = theme::Palette::new(ctx.theme() == egui::Theme::Light);
            let closed = theme::dialog(ctx, palette, title, [420.0, height], |ui| {
                match &mut prompt {
                    Prompt::Save(name) | Prompt::Rename(_, name) => {
                        let label = theme::field_label(ui, "Имя шаблона");
                        ui.add(theme::text_input(name, ui.available_width()).return_key(None))
                            .labelled_by(label.id);
                    }
                    Prompt::Overwrite(name) => {
                        ui.label(format!("Обновить шаблон «{name}»?"));
                    }
                    Prompt::Delete(name) => {
                        ui.label(format!("Удалить шаблон «{name}»?"));
                    }
                }
                ui.add_space(theme::SECTION_GAP - ui.spacing().item_spacing.y);
                ui.columns_const(|[confirm, cancel]| {
                    accepted = template_button(confirm, "Подтвердить", true)
                        .shortcut_hint("Подтвердить действие с шаблоном.", "Enter")
                        .clicked();
                    cancelled = template_button(cancel, "Отмена", true)
                        .shortcut_hint("Вернуться к шаблонам без изменений.", "Esc")
                        .clicked();
                });
                cancelled |= consume_key_press(ui.ctx(), egui::Key::Escape);
                accepted =
                    !cancelled && (accepted || consume_key_press(ui.ctx(), egui::Key::Enter));
                accepted || cancelled
            });
            if accepted {
                match prompt {
                    Prompt::Save(name) => {
                        let name = name.trim().to_owned();
                        if name.is_empty() {
                            self.prompt = Some(Prompt::Save(name));
                        } else if let Some(existing) =
                            matching_name(&app.settings.custom_templates, &name)
                        {
                            self.prompt = Some(Prompt::Overwrite(existing.into()));
                        } else {
                            self.save(app, editor, name);
                        }
                    }
                    Prompt::Overwrite(name) => self.save(app, editor, name),
                    Prompt::Rename(old, new) => {
                        let mut next = app.settings.custom_templates.clone();
                        if rename_template(&mut next, &old, &new) {
                            if self.commit(app, next) {
                                let new = new.trim().to_owned();
                                if self.loaded.as_ref() == Some(&old) {
                                    self.loaded = Some(new.clone());
                                }
                                self.selected = Some(new);
                            }
                        } else {
                            self.error = Some("Укажите новое непустое уникальное имя.".into());
                        }
                    }
                    Prompt::Delete(name) => {
                        let mut next = app.settings.custom_templates.clone();
                        if delete_template(&mut next, &name) && self.commit(app, next) {
                            if self.loaded.as_ref() == Some(&name) {
                                self.loaded = None;
                            }
                            self.selected = None;
                        }
                    }
                }
            } else if !closed {
                self.prompt = Some(prompt);
            }
        }
        if self.error.is_some() && !self.open {
            self.open = true;
        }
        applied
    }
}

fn template_button(ui: &mut egui::Ui, text: &str, enabled: bool) -> egui::Response {
    theme::centered_button(
        ui,
        enabled,
        egui::Button::new(text).min_size(egui::vec2(0.0, theme::CONTROL)),
    )
}

fn shortcut(ui: &egui::Ui, key: egui::Key) -> bool {
    ui.is_enabled() && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key))
}

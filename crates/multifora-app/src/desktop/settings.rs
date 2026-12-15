use super::{theme, Desktop};
use eframe::egui::{self, Align, Layout, RichText, Vec2};
use egui_extras::{Column, TableBuilder};
use multifora_app::engine_settings::Action;
use multifora_platform::craft::ENGINES;

const SECTION_TEXT_SIZE: f32 = 17.0;
const ENGINE_NAME_SIZE: f32 = 15.0;
const SETTING_TEXT_SIZE: f32 = 14.0;
const CONTROL_TEXT_SIZE: f32 = 13.0;
const DETAIL_TEXT_SIZE: f32 = 12.0;

fn section(
    ui: &mut egui::Ui,
    palette: theme::Palette,
    title: &str,
    body: impl FnOnce(&mut egui::Ui),
) {
    theme::card(palette).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new(title)
                .size(SECTION_TEXT_SIZE)
                .strong()
                .color(palette.text),
        );
        ui.add_space(theme::FIELD_GAP);
        body(ui);
    });
    ui.add_space(theme::SECTION_GAP - ui.spacing().item_spacing.y);
}

fn switch_row(
    ui: &mut egui::Ui,
    palette: theme::Palette,
    value: &mut bool,
    title: &str,
    detail: &str,
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_width(
                (ui.available_width() - theme::SWITCH_WIDTH - ui.spacing().item_spacing.x).max(0.0),
            );
            ui.label(
                RichText::new(title)
                    .size(SETTING_TEXT_SIZE)
                    .color(palette.text),
            );
            if !detail.is_empty() {
                ui.label(
                    RichText::new(detail)
                        .size(DETAIL_TEXT_SIZE)
                        .color(palette.muted),
                );
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            theme::switch(ui, palette, value)
                .accessible_name(title)
                .on_hover_text(title);
        });
    });
}

impl Desktop {
    pub(super) fn settings_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let before = self.app.settings.clone();
        let p = self.palette;
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(theme::SIDEBAR_WIDTH, 0.0), Layout::top_down(Align::Min), |ui| {
                let style = theme::NavigationStyle::Sidebar;
                theme::navigation(ui, p, style, |ui| {
                    let buttons = [
                        (0, "Основные", theme::Icon::Settings),
                        (1, "Очередь файлов", theme::Icon::Queue),
                        (2, "Windows", theme::Icon::Folder),
                        (3, "Движки", theme::Icon::Convert),
                    ].map(|(index, label, icon)| {
                        theme::navigation_button(ui, p, icon, label, self.settings_page == index, style).0
                    });
                    let keyboard = theme::arrow_selection(ui, &buttons, egui::Key::ArrowUp, egui::Key::ArrowDown);
                    if let Some(index) = keyboard.or_else(|| buttons.iter().position(egui::Response::clicked)) {
                        self.settings_page = index;
                    }
                    Some(buttons[self.settings_page].rect)
                });
            });
            ui.add_space(theme::SECTION_GAP);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical().id_salt(("settings", self.settings_page)).auto_shrink([false, false]).show(ui, |ui| {
                match self.settings_page {
                    0 => {
                        section(ui,p,"Оформление",|ui| {
                            ui.label(RichText::new("Тема").size(CONTROL_TEXT_SIZE).color(p.muted));
                            ui.columns(3, |columns| {
                                for (column, (id, label, preview)) in columns.iter_mut().zip([
                                    ("system", "Как в системе", egui::include_image!("../../../../assets/ui/theme-previews/system.svg")),
                                    ("dark", "Тёмная", egui::include_image!("../../../../assets/ui/theme-previews/dark.svg")),
                                    ("light", "Светлая", egui::include_image!("../../../../assets/ui/theme-previews/light.svg")),
                                ]) {
                                    let width = column.available_width();
                                    let preview_width = (width - 2.0 * theme::GAP).clamp(0.0, 196.0);
                                    let preview_size = Vec2::new(preview_width, preview_width * 72.0 / 232.0);
                                    let size = Vec2::new(width, preview_size.y + 26.0);
                                    let (rect, response) = column.allocate_exact_size(size, egui::Sense::click());
                                    let selected = self.app.settings.theme_mode == id;
                                    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
                                    let fill = if response.hovered() { p.raised } else { p.window };
                                    column.painter().rect(rect, 6, fill, egui::Stroke::new(1.0_f32, if selected { p.accent } else { p.border }), egui::StrokeKind::Inside);
                                    let preview_rect = egui::Rect::from_min_size(
                                        egui::pos2(rect.center().x - preview_width / 2.0, rect.top() + theme::GAP),
                                        preview_size,
                                    );
                                    egui::Image::new(preview).paint_at(column, preview_rect);
                                    let label_center = egui::pos2(
                                        rect.center().x,
                                        (preview_rect.bottom() + rect.bottom()) / 2.0,
                                    );
                                    column.painter().text(label_center, egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(CONTROL_TEXT_SIZE), if selected { p.accent } else { p.muted });
                                    if response.clicked() {
                                        self.app.settings.theme_mode = id.into();
                                    }
                                }
                            });
                        });
                        section(ui,p,"Уведомления",|ui|{
                            switch_row(ui,p,&mut self.app.settings.disable_warning_dialogs,"Предупреждения в строке состояния","Показывать предупреждения внизу окна без всплывающих диалогов.");
                            ui.add_space(theme::FIELD_GAP);
                            switch_row(ui,p,&mut self.app.settings.skip_copy_confirmations,"Пропускать подтверждение при сохранении копий","Действует для конвертации, объединения и сжатия с сохранением исходников.");
                        });
                        section(ui,p,"Обновления",|ui|{
                            switch_row(ui,p,&mut self.app.settings.auto_check_updates,"Проверять обновления при запуске","");
                        });
                    }
                    1 => {
                        section(ui,p,"Автоочистка",|ui|{
                            switch_row(ui,p,&mut self.app.settings.auto_clear_enabled,"Очищать очередь автоматически","После успешной операции записи удаляются из очереди. Файлы остаются на диске.");
                            ui.separator();
                            ui.add_enabled_ui(self.app.settings.auto_clear_enabled, |ui| {
                                ui.label(RichText::new("После каких операций очищать очередь").size(SETTING_TEXT_SIZE));
                                for (id,label) in [("rename","Переименование"),("convert","Конвертация"),("compress","Сжатие")] {
                                    let mut value=self.app.settings.auto_clear_by_operation.get(id).and_then(serde_json::Value::as_bool).unwrap_or(false);
                                    if ui.add(theme::checkbox(&mut value, label)).changed() {
                                        self.app.settings.auto_clear_by_operation.insert(id.into(),value.into());
                                    }
                                }
                            });
                        });
                    }
                    2 => self.windows_settings(ui),
                    _ => self.engine_settings(ui),
                }
                    if before != self.app.settings && !self.app.status.is_empty() {
                        ui.label(RichText::new(&self.app.status).size(DETAIL_TEXT_SIZE));
                    }
                });
            });
        });
        if before.theme_mode != self.app.settings.theme_mode {
            self.palette = theme::apply(ctx, &self.app.settings.theme_mode);
        }
        if before != self.app.settings {
            self.save();
        }
    }

    fn engine_settings(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        section(ui, p, "Обновления движков", |ui| {
            switch_row(
                ui,
                p,
                &mut self.app.settings.auto_update_engines,
                "Автоматически обновлять движки при запуске",
                "Обновляются уже установленные движки.",
            );
        });
        if !self.engines_opened && !self.engines.busy() {
            self.engines_opened = true;
            if let Err(error) = self
                .engines
                .start(self.app.resources.clone(), Action::Inspect)
            {
                self.engines.feedback = error.to_string();
            }
        }
        let mut action = None;
        section(ui, p, "Установка и обновления", |ui| {
            let busy = self.engines.busy();
            let enabled = !busy && !self.app.busy();
            TableBuilder::new(ui)
                .id_salt("engine_table")
                .vscroll(false)
                .striped(true)
                .cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::auto())
                .column(Column::auto().at_most(208.0).clip(true))
                .column(Column::remainder().clip(true))
                .column(Column::auto())
                .body(|mut body| {
                    for (engine, (name, description)) in ENGINES.into_iter().zip([
                        (
                            "PdfCraft",
                            "Сжатие PDF и экспорт в Word, текст или изображения",
                        ),
                        (
                            "WordCraft",
                            "Конвертация документов Word и ODT, экспорт в PDF",
                        ),
                        (
                            "DeckCraft",
                            "Экспорт презентаций PowerPoint в PDF и изображения",
                        ),
                        ("GridCraft", "Конвертация таблиц Excel, ODS и CSV"),
                        ("PhotoCraft", "Сжатие и конвертация изображений"),
                        (
                            "VectorCraft",
                            "Векторная графика и экспорт страниц PDF в SVG",
                        ),
                    ]) {
                        let state = self.engines.states.get(&engine);
                        body.row(theme::ROW + 8.0, |mut row| {
                            row.col(|ui| {
                                ui.visuals_mut().hyperlink_color = p.text;
                                ui.hyperlink_to(
                                    RichText::new(name).size(ENGINE_NAME_SIZE),
                                    format!("https://github.com/storytold/{}", engine.id()),
                                );
                            });
                            row.col(|ui| {
                                let Some(state) = state else {
                                    ui.label(RichText::new("—").size(CONTROL_TEXT_SIZE));
                                    return;
                                };
                                let install = state.can_install(engine);
                                let mut label = state.version.clone().unwrap_or_else(|| {
                                    if state.path.is_some() {
                                        "Установлен · версия неизвестна".into()
                                    } else {
                                        "Не установлен".into()
                                    }
                                });
                                if let Some(latest) = state
                                    .latest
                                    .as_ref()
                                    .and_then(|release| release.version(engine))
                                {
                                    if install {
                                        label.push_str(&format!(" · доступна {latest}"));
                                    } else if state.version.is_some() && !state.rate_limited {
                                        label.push_str(" · актуальна");
                                    }
                                }
                                let color = if install || state.path.is_none() {
                                    p.warning
                                } else {
                                    p.success
                                };
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(label).size(CONTROL_TEXT_SIZE).color(color),
                                    )
                                    .wrap(),
                                )
                                .on_hover_text(
                                    state
                                        .path
                                        .as_ref()
                                        .map(|path| path.display().to_string())
                                        .unwrap_or_default(),
                                );
                            });
                            row.col(|ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(description)
                                            .size(CONTROL_TEXT_SIZE)
                                            .color(p.muted),
                                    )
                                    .wrap(),
                                );
                            });
                            row.col(|ui| {
                                let Some(state) = state.filter(|state| state.can_install(engine))
                                else {
                                    return;
                                };
                                if ui
                                    .add_enabled(
                                        enabled,
                                        egui::Button::new(
                                            RichText::new(if state.path.is_some() {
                                                "Обновить"
                                            } else {
                                                "Установить"
                                            })
                                            .size(CONTROL_TEXT_SIZE),
                                        ),
                                    )
                                    .clicked()
                                {
                                    if let Some(release) = state.latest.clone() {
                                        action = Some(Action::Install(vec![(engine, release)]));
                                    }
                                }
                            });
                        });
                    }
                });
            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        enabled,
                        theme::icon_text_button(
                            ui,
                            theme::Icon::Updates,
                            RichText::new("Проверить обновления").size(CONTROL_TEXT_SIZE),
                        ),
                    )
                    .clicked()
                {
                    action = Some(Action::CheckOnline);
                }
                let updates = self.engines.updates();
                if ui
                    .add_enabled(
                        enabled && !updates.is_empty(),
                        egui::Button::new(RichText::new("Обновить всё").size(CONTROL_TEXT_SIZE)),
                    )
                    .clicked()
                {
                    action = Some(Action::Install(updates));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .button(RichText::new("Лицензии и авторство").size(CONTROL_TEXT_SIZE))
                        .clicked()
                    {
                        if let Err(error) = super::open_file(
                            &self
                                .app
                                .resources
                                .root
                                .join("licenses/Multifora-and-ArtCraft.txt"),
                        ) {
                            self.error(error);
                        }
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                if busy {
                    ui.spinner();
                    if ui
                        .button(RichText::new("Отмена").size(CONTROL_TEXT_SIZE))
                        .clicked()
                    {
                        self.engines.cancel();
                    }
                }
                if !self.engines.feedback.is_empty() {
                    ui.label(RichText::new(&self.engines.feedback).size(CONTROL_TEXT_SIZE));
                }
            });
        });
        if let Some(action) = action {
            if let Err(error) = self.engines.start(self.app.resources.clone(), action) {
                self.engines.feedback = error.to_string();
            }
        }
    }

    fn windows_settings(&mut self, ui: &mut egui::Ui) {
        #[cfg(not(windows))]
        ui.label(RichText::new("Интеграция доступна в Windows.").size(SETTING_TEXT_SIZE));
        #[cfg(windows)]
        {
            use multifora_platform::shell;
            let p = self.palette;
            let Ok(exe) = std::env::current_exe() else {
                return;
            };
            section(ui, p, "Ярлыки", |ui| {
                for (location, label) in [
                    (shell::ShortcutLocation::Desktop, "Ярлык на рабочем столе"),
                    (shell::ShortcutLocation::StartMenu, "Ярлык в меню «Пуск»"),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(label).size(SETTING_TEXT_SIZE));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    theme::icon_text_button(
                                        ui,
                                        theme::Icon::AddFile,
                                        RichText::new("Создать ярлык").size(CONTROL_TEXT_SIZE),
                                    )
                                    .min_size(Vec2::new(128.0, theme::CONTROL)),
                                )
                                .clicked()
                            {
                                match shell::shortcut_path(location)
                                    .and_then(|path| shell::write_shortcut(&path, &exe, None))
                                {
                                    Ok(()) => {
                                        match location {
                                            shell::ShortcutLocation::Desktop => {
                                                self.app.settings.desktop_shortcut = true
                                            }
                                            shell::ShortcutLocation::StartMenu => {
                                                self.app.settings.start_menu_shortcut = true
                                            }
                                        }
                                        self.app.status = "Ярлык создан".into();
                                    }
                                    Err(error) => self.error(error),
                                }
                            }
                        });
                    });
                    ui.separator();
                }
            });
            section(ui, p, "Проводник", |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 140.0).max(100.0));
                        ui.label(RichText::new("«Добавить в Мультифору»").size(SETTING_TEXT_SIZE));
                        ui.label(
                            RichText::new(
                                "Команда появляется в меню по правому щелчку на файле или папке.",
                            )
                            .size(DETAIL_TEXT_SIZE)
                            .color(p.muted),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let installed =
                            shell::is_context_menu_registered(&exe, true).unwrap_or(false);
                        if ui
                            .add(
                                theme::icon_text_button(
                                    ui,
                                    if installed {
                                        theme::Icon::Remove
                                    } else {
                                        theme::Icon::AddFile
                                    },
                                    RichText::new(if installed {
                                        "Удалить пункт"
                                    } else {
                                        "Добавить пункт"
                                    })
                                    .size(CONTROL_TEXT_SIZE),
                                )
                                .min_size(Vec2::new(128.0, theme::CONTROL)),
                            )
                            .clicked()
                        {
                            let result = if installed {
                                shell::unregister_context_menu()
                            } else {
                                shell::register_context_menu(&exe, None).map(|_| ())
                            };
                            match result {
                                Ok(()) => self.app.settings.windows_context_menu = !installed,
                                Err(error) => self.error(error),
                            }
                        }
                    });
                });
            });
        }
    }
}

use super::{
    theme::{self, ButtonHint},
    Desktop,
};
use eframe::egui::{self, Align, Layout, RichText, Vec2};
use egui_extras::{Column, TableBuilder};
use multifora_app::engine_settings::Action;
use multifora_core::settings::SavedSettings;
use multifora_platform::craft::ENGINES;

const SKIP_OPERATION_CONFIRMATIONS_LABEL: &str =
    "Пропускать подтверждения и предупреждения перед запуском";

const DISABLE_BUTTON_HINTS_LABEL: &str = "Отключить подсказки кнопок";

fn settings_switches(settings: &SavedSettings) -> [bool; 10] {
    [
        settings.disable_button_hints,
        settings.skip_operation_confirmations,
        settings.auto_clear_enabled,
        settings.auto_clear_for("rename"),
        settings.auto_clear_for("convert"),
        settings.auto_clear_for("compress"),
        settings.auto_update_engines,
        settings.desktop_shortcut,
        settings.start_menu_shortcut,
        settings.windows_context_menu,
    ]
}

fn section(
    ui: &mut egui::Ui,
    palette: theme::Palette,
    title: &str,
    body: impl FnOnce(&mut egui::Ui),
) {
    theme::card(palette).show(ui, |ui| {
        ui.set_width(ui.available_width());
        section_heading(ui, palette, title);
        ui.add_space(theme::FIELD_GAP);
        body(ui);
    });
    ui.add_space(theme::SECTION_GAP - ui.spacing().item_spacing.y);
}

fn section_heading(ui: &mut egui::Ui, palette: theme::Palette, title: &str) {
    ui.label(
        RichText::new(title)
            .size(theme::SECTION_TEXT_SIZE)
            .strong()
            .color(palette.text),
    );
}

fn switch_row(
    ui: &mut egui::Ui,
    palette: theme::Palette,
    value: &mut bool,
    heading: Option<&str>,
    title: &str,
) {
    ui.horizontal_top(|ui| {
        let text_width =
            (ui.available_width() - theme::SWITCH_WIDTH - ui.spacing().item_spacing.x).max(0.0);
        let text = if let Some(heading) = heading {
            ui.vertical(|ui| {
                ui.set_width(text_width);
                section_heading(ui, palette, heading);
                ui.add_space(theme::FIELD_GAP);
                ui.label(title);
            })
        } else {
            ui.allocate_ui_with_layout(
                Vec2::new(text_width, theme::SWITCH_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_min_size(Vec2::new(text_width, theme::SWITCH_HEIGHT));
                    ui.label(title);
                },
            )
        };
        ui.allocate_ui_with_layout(
            Vec2::new(theme::SWITCH_WIDTH, text.response.rect.height()),
            Layout::right_to_left(Align::Center),
            |ui| {
                theme::switch(ui, palette, value).accessible_name(title);
            },
        );
    });
}

impl Desktop {
    pub(super) fn settings_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let before = settings_switches(&self.app.settings);
        let mut theme_changed = false;
        let p = self.palette;
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(theme::SIDEBAR_WIDTH, 0.0), Layout::top_down(Align::Min), |ui| {
                let style = theme::NavigationStyle::Sidebar;
                theme::navigation(ui, p, style, |ui| {
                    let buttons = [
                        (0, "Основные", theme::Icon::Settings, "Настроить тему и подтверждение операций."),
                        (1, "Очередь файлов", theme::Icon::Queue, "Настроить автоматическую очистку очереди."),
                        (2, "Windows", theme::Icon::Folder, "Настроить ярлыки и добавление файлов из Проводника."),
                        (3, "Движки", theme::Icon::Convert, "Проверить версии и обновить движки обработки."),
                    ].map(|(index, label, icon, description)| {
                        theme::navigation_button(ui, p, icon, label, self.settings_page == index, style).0.hint(description)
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
                            theme::field_label(ui, "Тема");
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
                                    let response = response.hint(match id {
                                        "system" => "Использовать тему Windows.",
                                        "dark" => "Использовать тёмную тему программы.",
                                        _ => "Использовать светлую тему программы.",
                                    });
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
                                    column.painter().text(label_center, egui::Align2::CENTER_CENTER, label, egui::TextStyle::Small.resolve(column.style()), if selected { p.accent } else { p.text });
                                    if response.clicked() && !selected {
                                        self.app.settings.theme_mode = id.into();
                                        theme_changed = true;
                                    }
                                }
                            });
                            ui.add_space(theme::FIELD_GAP);
                            let disabled = &mut self.app.settings.disable_button_hints;
                            let previous = *disabled;
                            switch_row(ui, p, disabled, None, DISABLE_BUTTON_HINTS_LABEL);
                            if *disabled != previous {
                                theme::set_button_hints_disabled(ui.ctx(), *disabled);
                            }
                        });
                        self.confirmation_settings(ui);
                    }
                    1 => {
                        section(ui,p,"Автоочистка",|ui|{
                            switch_row(ui,p,&mut self.app.settings.auto_clear_enabled,None,"Очищать очередь автоматически");
                            ui.separator();
                            ui.add_enabled_ui(self.app.settings.auto_clear_enabled, |ui| {
                                ui.label("После каких операций очищать очередь");
                                for (id,label) in [("rename","Переименование"),("convert","Конвертация"),("compress","Сжатие")] {
                                    let mut value=self.app.settings.auto_clear_for(id);
                                    if ui.add(theme::checkbox(&mut value, label)).changed() {
                                        self.app.settings.set_auto_clear_for(id,value);
                                    }
                                }
                            });
                        });
                    }
                    2 => self.windows_settings(ui),
                    _ => self.engine_settings(ui),
                }
                    if (theme_changed || before != settings_switches(&self.app.settings)) && !self.app.status.is_empty() {
                        ui.label(RichText::new(&self.app.status).small().color(p.muted));
                    }
                });
            });
        });
        if theme_changed {
            self.palette = theme::apply(ctx, &self.app.settings.theme_mode);
        }
        if theme_changed || before != settings_switches(&self.app.settings) {
            self.save();
        }
    }

    fn confirmation_settings(&mut self, ui: &mut egui::Ui) {
        let palette = self.palette;
        let settings = &mut self.app.settings;
        section(
            ui,
            palette,
            "Подтверждение операций",
            |ui| {
                switch_row(
                    ui,
                    palette,
                    &mut settings.skip_operation_confirmations,
                    None,
                    SKIP_OPERATION_CONFIRMATIONS_LABEL,
                );
                ui.label(
                RichText::new("Действует и при переименовании или замене исходных файлов. Конвертация Word в PDF всегда требует подтверждения.")
                        .small()
                        .color(palette.muted),
                );
            },
        );
    }

    fn engine_settings(&mut self, ui: &mut egui::Ui) {
        let p = self.palette;
        theme::card(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            switch_row(
                ui,
                p,
                &mut self.app.settings.auto_update_engines,
                Some("Обновления движков"),
                "Автоматически обновлять движки при запуске",
            );
        });
        ui.add_space(theme::SECTION_GAP - ui.spacing().item_spacing.y);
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
            let checking = self.engines.checking_online();
            let enabled = !busy && !self.app.busy();
            let engine_labels = [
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
            ];
            const INSTALL: &str = "Установить";
            const UPDATE: &str = "Обновить";
            let has_install_action = ENGINES.iter().any(|&engine| {
                self.engines
                    .states
                    .get(&engine)
                    .is_some_and(|state| state.can_install(engine))
            });
            let versions = ENGINES.map(|engine| {
                let Some(state) = self.engines.states.get(&engine) else {
                    return ("—".to_owned(), p.text);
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
                (label, color)
            });
            let name_font = egui::TextStyle::Body.resolve(ui.style());
            let small_font = egui::TextStyle::Small.resolve(ui.style());
            let (name_width, description_width, version_width, action_width) =
                ui.fonts_mut(|fonts| {
                    let mut measure = |text: &str, font: &egui::FontId| {
                        fonts
                            .layout_no_wrap(text.to_owned(), font.clone(), egui::Color32::WHITE)
                            .size()
                            .x
                            .ceil()
                    };
                    let name_width = engine_labels
                        .iter()
                        .map(|(name, _)| measure(name, &name_font))
                        .fold(0.0, f32::max);
                    let description_width = engine_labels
                        .iter()
                        .map(|(_, description)| measure(description, &small_font))
                        .fold(0.0, f32::max);
                    let version_width = versions
                        .iter()
                        .map(|(label, _)| measure(label, &small_font))
                        .fold(0.0, f32::max)
                        .min(208.0);
                    let action_width = if has_install_action {
                        measure(INSTALL, &small_font).max(measure(UPDATE, &small_font))
                            + 2.0 * ui.spacing().button_padding.x
                    } else {
                        0.0
                    };
                    (name_width, description_width, version_width, action_width)
                });
            let cell_margins = 4.0 * ui.visuals().table.cell_margin.sum().x;
            let available_description =
                ui.available_width() - cell_margins - name_width - version_width - action_width;
            let description_width = description_width.min(available_description.max(0.0));
            TableBuilder::new(ui)
                .id_salt("engine_table")
                .vscroll(false)
                .striped(true)
                .cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::exact(name_width))
                .column(Column::exact(description_width).clip(true))
                .column(Column::exact(version_width))
                .column(Column::remainder())
                .body(|mut body| {
                    for ((engine, (name, description)), (version, color)) in
                        ENGINES.into_iter().zip(engine_labels).zip(versions)
                    {
                        let state = self.engines.states.get(&engine);
                        body.row(theme::ROW + 8.0, |mut row| {
                            row.col(|ui| {
                                ui.visuals_mut().hyperlink_color = p.text;
                                ui.hyperlink_to(
                                    name,
                                    format!("https://github.com/storytold/{}", engine.id()),
                                );
                            });
                            row.col(|ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(description).small().color(p.muted),
                                    )
                                    .wrap(),
                                );
                            });
                            row.col(|ui| {
                                ui.add(
                                    egui::Label::new(RichText::new(version).small().color(color))
                                        .truncate()
                                        .show_tooltip_when_elided(false),
                                );
                            });
                            row.col(|ui| {
                                let Some(state) = state.filter(|state| state.can_install(engine))
                                else {
                                    return;
                                };
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let label = if state.path.is_some() {
                                        UPDATE
                                    } else {
                                        INSTALL
                                    };
                                    if ui
                                        .add_enabled(
                                            enabled,
                                            egui::Button::new(RichText::new(label).small()),
                                        )
                                        .hint(format!("{label} движок {}.", name))
                                        .clicked()
                                    {
                                        if let Some(release) = state.latest.clone() {
                                            action = Some(Action::Install(vec![(engine, release)]));
                                        }
                                    }
                                });
                            });
                        });
                    }
                });
            ui.separator();
            ui.horizontal(|ui| {
                if theme::update_check_button(ui, enabled, checking).clicked() {
                    action = Some(Action::CheckOnline);
                }
                if ui
                    .add_enabled(checking, egui::Button::new(RichText::new("Отмена").small()))
                    .hint("Остановить проверку обновлений движков.")
                    .clicked()
                {
                    self.engines.cancel();
                }
                let updates = self.engines.updates();
                if ui
                    .add_enabled(
                        enabled && !updates.is_empty(),
                        egui::Button::new(RichText::new("Обновить всё").small()),
                    )
                    .hint("Установить все доступные обновления движков.")
                    .clicked()
                {
                    action = Some(Action::Install(updates));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .button(RichText::new("Лицензии и авторство").small())
                        .hint("Открыть сведения о лицензиях и авторах компонентов.")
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
                }
                if !self.engines.feedback.is_empty() {
                    ui.label(RichText::new(&self.engines.feedback).small());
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
        ui.label("Интеграция доступна в Windows.");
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
                        ui.label(label);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    theme::text_button(RichText::new("Создать ярлык").small())
                                        .min_size(Vec2::new(128.0, theme::CONTROL)),
                                )
                                .hint(match location {
                                    shell::ShortcutLocation::Desktop => {
                                        "Создать ярлык программы на рабочем столе."
                                    }
                                    shell::ShortcutLocation::StartMenu => {
                                        "Создать ярлык программы в меню «Пуск»."
                                    }
                                })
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
                    ui.label("«Добавить в Мультифору»");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let installed =
                            shell::is_context_menu_registered(&exe, true).unwrap_or(false);
                        if ui
                            .add(
                                theme::text_button(
                                    RichText::new(if installed {
                                        "Удалить пункт"
                                    } else {
                                        "Добавить пункт"
                                    })
                                    .small(),
                                )
                                .min_size(Vec2::new(128.0, theme::CONTROL)),
                            )
                            .hint(if installed {
                                "Убрать команду добавления файлов из меню Проводника."
                            } else {
                                "Добавить в меню Проводника команду отправки файлов в очередь."
                            })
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

#[cfg(test)]
mod tests {
    use super::*;

    // Проверяет расположение описания движка перед номером версии.
    #[test]
    fn engine_description_is_before_the_version() {
        use multifora_app::{
            controller::{Controller, Resources},
            engine_settings::EngineState,
        };
        use multifora_platform::{filesystem::ScratchDir, profile::Profile};

        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let scratch = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let root = scratch.path().to_path_buf();
        let profile = Profile::from_home(&root);
        let resources = Resources {
            root: root.clone(),
            engine_cache: root.clone(),
        };
        let mut desktop = Desktop::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            Controller::open(profile, resources).unwrap(),
            vec![],
            true,
        );
        desktop.engines_opened = true;
        desktop.engines.states.insert(
            multifora_core::formats::Engine::PdfCraft,
            EngineState {
                path: Some(root.join("pdfcraft.exe")),
                version: Some("0.23.2".into()),
                ..Default::default()
            },
        );
        let mut output = ctx.run_pass(egui::RawInput::default(), |ctx| {
            ctx.root_ui(|ui| desktop.engine_settings(ui));
        });
        output.textures_delta.clear();
        let nodes = output.platform_output.accesskit_update.unwrap().nodes;
        let left = |label| {
            nodes
                .iter()
                .find(|(_, node)| node.label().or_else(|| node.value()) == Some(label))
                .and_then(|(_, node)| node.bounds())
                .unwrap_or_else(|| panic!("Missing control: {label}"))
                .x0
        };
        let description = left("Сжатие PDF и экспорт в Word, текст или изображения");
        assert!(left("PdfCraft") < description);
        assert!(description < left("0.23.2"));
    }

    #[test]
    fn button_hint_switch_applies_and_persists_both_states() {
        use egui::accesskit::{Action, ActionRequest, NodeId, TreeId};
        use multifora_app::controller::{Controller, Resources};
        use multifora_platform::{filesystem::ScratchDir, profile::Profile};

        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let scratch = ScratchDir::new(&std::env::temp_dir()).unwrap();
        let profile = Profile::from_home(scratch.path());
        let resources = Resources {
            root: scratch.path().to_owned(),
            engine_cache: scratch.path().to_owned(),
        };
        let open = || Controller::open(profile.clone(), resources.clone()).unwrap();
        let mut desktop = Desktop::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            open(),
            vec![],
            true,
        );
        let render = |desktop: &mut Desktop, click: Option<NodeId>| {
            let events = click
                .map(|target_node| {
                    egui::Event::AccessKitActionRequest(ActionRequest {
                        action: Action::Click,
                        target_node,
                        target_tree: TreeId::ROOT,
                        data: None,
                    })
                })
                .into_iter()
                .collect();
            let mut output = ctx.run_pass(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    ctx.root_ui(|ui| desktop.settings_ui(ui, ctx));
                },
            );
            output.textures_delta.clear();
            output.platform_output.accesskit_update.unwrap().nodes
        };
        let nodes = render(&mut desktop, None);
        let switch = nodes
            .iter()
            .find(|(_, node)| {
                node.role() == egui::accesskit::Role::Switch
                    && node.label() == Some(DISABLE_BUTTON_HINTS_LABEL)
            })
            .unwrap()
            .0;
        for disabled in [true, false] {
            render(&mut desktop, Some(switch));
            let nodes = render(&mut desktop, None);
            let theme_button = nodes
                .iter()
                .find(|(_, node)| {
                    node.role() == egui::accesskit::Role::Button
                        && node.label() == Some("Как в системе")
                })
                .unwrap();
            assert_eq!(theme_button.1.description().is_none(), disabled);
            assert_eq!(open().settings.disable_button_hints, disabled);
        }
    }

    // Проверяет центрирование переключателей относительно их подписей.
    #[test]
    fn settings_switches_center_on_their_text() {
        let ctx = egui::Context::default();
        theme::apply(&ctx, "dark");
        ctx.enable_accesskit();
        let rows = [
            (None, SKIP_OPERATION_CONFIRMATIONS_LABEL),
            (None, "Очищать очередь автоматически"),
            (
                Some("Обновления движков"),
                "Автоматически обновлять движки при запуске",
            ),
        ];
        let mut output = ctx.run_pass(egui::RawInput::default(), |ctx| {
            ctx.root_ui(|ui| {
                for (heading, label) in rows {
                    let mut value = false;
                    switch_row(ui, theme::Palette::new(false), &mut value, heading, label);
                }
            });
        });
        output.textures_delta.clear();
        let nodes = output.platform_output.accesskit_update.unwrap().nodes;
        let bounds = |label, is_switch| {
            nodes
                .iter()
                .find(|(_, node)| {
                    (node.role() == egui::accesskit::Role::Switch) == is_switch
                        && node.label().or_else(|| node.value()) == Some(label)
                })
                .and_then(|(_, node)| node.bounds())
                .unwrap_or_else(|| panic!("Missing control: {label}"))
        };
        let right = bounds(rows[0].1, true).x1;
        for (heading, label) in rows {
            let description = bounds(label, false);
            let top = heading.map_or(description.y0, |heading| bounds(heading, false).y0);
            let switch = bounds(label, true);
            assert!(
                (top + description.y1 - switch.y0 - switch.y1).abs() <= 1.0,
                "{label}"
            );
            assert_eq!(switch.x1, right, "{label}");
        }
    }
}

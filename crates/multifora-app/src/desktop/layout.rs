use eframe::egui::{self, Align, Layout, RichText, Vec2};
use multifora_app::queue::Page;

use super::{
    results,
    theme::{self, ACTION},
    Desktop,
};

impl Desktop {
    pub(super) fn toolbar(&mut self, ui: &mut egui::Ui) {
        const OPERATIONS: [(Page, theme::Icon, &str); 4] = [
            (Page::Rename, theme::Icon::Rename, "Переименование"),
            (Page::Convert, theme::Icon::Convert, "Конвертация"),
            (Page::Compress, theme::Icon::Compress, "Сжатие"),
            (Page::Merge, theme::Icon::Merge, "Объединение"),
        ];
        let selected = if self.help {
            Some(5)
        } else if self.settings {
            Some(4)
        } else {
            OPERATIONS
                .iter()
                .position(|(page, _, _)| *page == self.app.queue.filter.page)
        };

        let style = theme::NavigationStyle::Toolbar;
        theme::navigation(ui, self.palette, style, |ui| {
            let buttons = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    let operations = std::array::from_fn(|index| {
                        let (_, icon, label) = OPERATIONS[index];
                        theme::navigation_button(
                            ui,
                            self.palette,
                            icon,
                            label,
                            selected == Some(index),
                            style,
                        )
                    });
                    let (settings, help) = ui
                        .with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let help = theme::navigation_button(
                                ui,
                                self.palette,
                                theme::Icon::Help,
                                "Справка",
                                self.help,
                                style,
                            );
                            let settings = theme::navigation_button(
                                ui,
                                self.palette,
                                theme::Icon::Settings,
                                "Настройки",
                                self.settings,
                                style,
                            );
                            (settings, help)
                        })
                        .inner;
                    let [rename, convert, compress, merge] = operations;
                    [rename, convert, compress, merge, settings, help]
                })
                .inner;

            let underlines = buttons.each_ref().map(|(_, underline)| *underline);
            let buttons = buttons.map(|(response, _)| response);
            let keyboard =
                theme::arrow_selection(ui, &buttons, egui::Key::ArrowLeft, egui::Key::ArrowRight);
            let clicked = buttons.iter().position(egui::Response::clicked);
            let mut active = selected;
            if let Some(index) = keyboard.or(clicked) {
                if let Some(&(page, _, _)) = OPERATIONS.get(index) {
                    if page != Page::Merge && buttons[index].double_clicked() {
                        self.collapsed = !self.collapsed;
                    }
                    self.set_page(page);
                    active = Some(index);
                } else {
                    let open = active != Some(index) || keyboard.is_some();
                    self.settings = open && index == 4;
                    self.help = open && index == 5;
                    active = if open {
                        Some(index)
                    } else {
                        OPERATIONS
                            .iter()
                            .position(|(page, _, _)| *page == self.app.queue.filter.page)
                    };
                }
            }
            active.and_then(|index| underlines[index])
        });
    }
    pub(super) fn show_footer(&mut self, ui: &mut egui::Ui, dialog_open: bool) {
        if self.settings || self.help {
            return;
        }
        const BOTTOM_MARGIN: i8 = 10;
        let height = (self.footer_controls_height(ui)
            + theme::GAP
            + ui.spacing().item_spacing.y
            + f32::from(BOTTOM_MARGIN))
        .ceil();
        egui::Panel::bottom("result_footer")
            .exact_size(height)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(self.palette.window)
                    .inner_margin(egui::Margin {
                        left: theme::APP_INSET,
                        right: theme::APP_INSET,
                        top: 0,
                        bottom: BOTTOM_MARGIN,
                    }),
            )
            .show(ui, |ui| {
                ui.add_enabled_ui(!dialog_open, |ui| self.footer(ui));
            });
    }

    fn footer_controls_height(&self, ui: &egui::Ui) -> f32 {
        let spacing = ui.spacing().item_spacing.y;
        let result_height = ui.text_style_height(&egui::TextStyle::Body) + spacing;
        let status_height = if !self.app.status_for_footer().is_empty()
            || self.app.queue.counts().hidden_checked > 0
        {
            ui.text_style_height(&egui::TextStyle::Small) + spacing
        } else {
            0.0
        };
        let launch_height = ACTION + ui.text_style_height(&egui::TextStyle::Small) + spacing;
        (ACTION + status_height + result_height).max(launch_height)
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        ui.add(egui::Separator::default().spacing(theme::GAP));

        let icon = match self.app.queue.filter.page {
            Page::Rename => theme::Icon::Rename,
            Page::Convert => theme::Icon::Convert,
            Page::Compress => theme::Icon::Compress,
            Page::Merge => theme::Icon::Merge,
            Page::Home => {
                self.footer_info(ui);
                return;
            }
        };
        let (label, enabled, count) = self.launch_state();
        let label = format!("{label} (Enter)");
        let action_width = theme::icon_button_width(ui, &label);
        let includes_folders = self.app.queue.filter.page == Page::Rename
            && self.preview.files.iter().any(|file| !file.is_file);
        let noun = file_count_label(count, includes_folders);
        let verb = if matches!(noun, "файл" | "элемент") {
            "Будет обработан"
        } else {
            "Будет обработано"
        };
        let count_label = format!("{verb} {count} {noun}");
        let count_width = ui.fonts_mut(|fonts| {
            fonts
                .layout_no_wrap(
                    count_label.clone(),
                    egui::TextStyle::Small.resolve(ui.style()),
                    self.palette.muted,
                )
                .size()
                .x
        });
        let launch_width = action_width.max(count_width);
        let height = self.footer_controls_height(ui);
        let info_width =
            (ui.available_width() - launch_width - ui.spacing().item_spacing.x).max(0.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(info_width, height),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_min_width(info_width);
                    self.footer_info(ui);
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(launch_width, height),
                Layout::top_down(Align::Max),
                |ui| {
                    ui.small(count_label);
                    let button = theme::primary_button(ui, self.palette, icon, label, enabled)
                        .min_size(Vec2::new(action_width, ACTION));
                    if ui.add_enabled(enabled, button).clicked() {
                        self.launch();
                    }
                },
            );
        });
    }

    fn footer_info(&mut self, ui: &mut egui::Ui) {
        let hidden_checked = self.app.queue.counts().hidden_checked;
        let status = self.app.status_for_footer();
        if hidden_checked > 0 || !status.is_empty() {
            let line_height = ui.text_style_height(&egui::TextStyle::Small);
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), line_height),
                Layout::left_to_right(Align::Center),
                |ui| {
                    if hidden_checked > 0 {
                        ui.label(
                            RichText::new(format!("Не участвуют из отмеченных: {hidden_checked}"))
                                .small()
                                .color(self.palette.warning),
                        );
                    }
                    if !status.is_empty() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(status).small().color(self.palette.muted),
                            )
                            .truncate(),
                        )
                        .on_hover_text(status);
                    }
                },
            );
        }
        let summary = results::summary(self.app.last_result.as_ref());
        ui.add(egui::Label::new(summary.as_ref()).truncate())
            .on_hover_text(summary.as_ref());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let files = self
                .app
                .last_result
                .as_ref()
                .map(|result| results::paths(result, false))
                .unwrap_or_default();
            let folders = self
                .app
                .last_result
                .as_ref()
                .map(|result| results::paths(result, true))
                .unwrap_or_default();
            if let Some(action) = results::path_button(ui, "Открыть (Ctrl+1)", &files) {
                self.result_action(action);
            }
            if let Some(action) = results::path_button(ui, "Папка результата (Ctrl+2)", &folders)
            {
                self.result_action(action);
            }
            if ui
                .add_enabled(
                    self.app.last_result.is_some(),
                    theme::icon_text_button(ui, theme::Icon::Help, "Подробности (Ctrl+3)")
                        .min_size(Vec2::new(0.0, ACTION))
                        .frame(false),
                )
                .clicked()
            {
                self.results = true;
            }
            if self.app.queue.filter.page == Page::Rename
                && ui
                    .add_enabled(
                        self.app.can_undo_rename(),
                        egui::Button::new("Откатить (F)")
                            .min_size(Vec2::new(0.0, ACTION))
                            .frame(false),
                    )
                    .on_disabled_hover_text("Доступно после переименования")
                    .on_hover_text("Вернуть исходные имена последнего переименования")
                    .clicked()
            {
                self.undo_rename();
            }
        });
    }
}

fn file_count_label(count: usize, includes_folders: bool) -> &'static str {
    let forms = if includes_folders {
        ["элемент", "элемента", "элементов"]
    } else {
        ["файл", "файла", "файлов"]
    };
    match (count % 10, count % 100) {
        (1, tail) if tail != 11 => forms[0],
        (2..=4, tail) if !(12..=14).contains(&tail) => forms[1],
        _ => forms[2],
    }
}

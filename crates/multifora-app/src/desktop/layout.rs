use eframe::egui::{self, Align, Layout, RichText, Vec2};
use multifora_app::queue::Page;

use super::{
    results,
    shortcuts::operation_key,
    theme::{self, ButtonHint, ACTION},
    Desktop,
};

impl Desktop {
    pub(super) fn toolbar(&mut self, ui: &mut egui::Ui) {
        const OPERATIONS: [(Page, theme::Icon, &str, &str); 4] = [
            (
                Page::Rename,
                theme::Icon::Rename,
                "Переименование",
                "Настроить новые имена файлов и папок.",
            ),
            (
                Page::Convert,
                theme::Icon::Convert,
                "Конвертация",
                "Выбрать формат, в который преобразовать файлы.",
            ),
            (
                Page::Compress,
                theme::Icon::Compress,
                "Сжатие",
                "Настроить уменьшение размера PDF и изображений.",
            ),
            (
                Page::Merge,
                theme::Icon::Merge,
                "Объединение",
                "Собрать несколько документов в один.",
            ),
        ];
        let selected = if self.help {
            Some(5)
        } else if self.settings {
            Some(4)
        } else {
            OPERATIONS
                .iter()
                .position(|(page, ..)| *page == self.app.queue.filter.page)
        };

        let style = theme::NavigationStyle::Toolbar;
        theme::navigation(ui, self.palette, style, |ui| {
            let buttons = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    let operations = std::array::from_fn(|index| {
                        let (_, icon, label, description) = OPERATIONS[index];
                        let (response, underline) = theme::navigation_button(
                            ui,
                            self.palette,
                            icon,
                            label,
                            selected == Some(index),
                            style,
                        );
                        (response.hint(description), underline)
                    });
                    let (settings, help) = ui
                        .with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let (help, help_underline) = theme::navigation_button(
                                ui,
                                self.palette,
                                theme::Icon::Help,
                                "Справка",
                                self.help,
                                style,
                            );
                            let (settings, settings_underline) = theme::navigation_button(
                                ui,
                                self.palette,
                                theme::Icon::Settings,
                                "Настройки",
                                self.settings,
                                style,
                            );
                            (
                                (
                                    settings.hint("Открыть настройки программы."),
                                    settings_underline,
                                ),
                                (
                                    help.hint(
                                        "Открыть руководство, обновления и сведения о программе.",
                                    ),
                                    help_underline,
                                ),
                            )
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
                if let Some(&(page, ..)) = OPERATIONS.get(index) {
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
                            .position(|(page, ..)| *page == self.app.queue.filter.page)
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
        let height = (self.footer_controls_height(ui) + f32::from(BOTTOM_MARGIN)).ceil();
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
        let warning_height = if self.app.queue.counts().hidden_checked > 0 {
            ui.text_style_height(&egui::TextStyle::Small) + spacing
        } else {
            0.0
        };
        ACTION + warning_height
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        let page = self.app.queue.filter.page;
        let Some(key) = operation_key(page) else {
            self.footer_info(ui);
            return;
        };
        let (label, enabled, _) = self.launch_state();
        let description = match page {
            Page::Rename => "Применить новые имена к файлам и папкам.",
            Page::Convert => "Преобразовать файлы в выбранный формат.",
            Page::Compress => "Уменьшить размер файлов с выбранными настройками.",
            Page::Merge => "Объединить выбранные страницы в один документ.",
            Page::Home => unreachable!(),
        };
        let action_width = theme::button_width(ui, label);
        let height = self.footer_controls_height(ui);
        let spacing = ui.spacing().item_spacing.x;
        let available_width = (ui.available_width() - action_width - spacing).max(0.0);
        let reason = (page == Page::Rename && !enabled).then(|| self.rename_block_reason());
        let reason_width = if reason.is_some() {
            let result_width = ["Открыть", "Папка результата", "Подробности", "Откатить"]
                .iter()
                .map(|label| theme::button_width(ui, label))
                .sum::<f32>()
                + 3.0 * spacing;
            (available_width - result_width - spacing).clamp(0.0, 420.0)
        } else {
            0.0
        };
        let info_width =
            (available_width - reason_width - if reason.is_some() { spacing } else { 0.0 })
                .max(0.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(info_width, height),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_min_width(info_width);
                    self.footer_info(ui);
                },
            );
            if let Some(reason) = reason {
                ui.allocate_ui_with_layout(
                    Vec2::new(reason_width, ACTION),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(reason).small().color(self.palette.muted),
                            )
                            .truncate()
                            .show_tooltip_when_elided(true),
                        );
                    },
                );
            }
            ui.allocate_ui_with_layout(
                Vec2::new(action_width, height),
                Layout::top_down(Align::Max),
                |ui| {
                    let button = theme::primary_button(self.palette, label, enabled)
                        .min_size(Vec2::new(action_width, ACTION));
                    if ui
                        .add_enabled(enabled, button)
                        .shortcut_hint(description, &format!("Enter / {}", key.name()))
                        .clicked()
                    {
                        self.launch();
                    }
                },
            );
        });
    }

    fn footer_info(&mut self, ui: &mut egui::Ui) {
        let hidden_checked = self.app.queue.counts().hidden_checked;
        if hidden_checked > 0 {
            let line_height = ui.text_style_height(&egui::TextStyle::Small);
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), line_height),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.label(
                        RichText::new(format!("Не участвуют из выделенных: {hidden_checked}"))
                            .small()
                            .color(self.palette.warning),
                    );
                },
            );
        }
        ui.horizontal(|ui| {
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
            if let Some(action) = results::path_button(
                ui,
                "Открыть",
                "Открыть файлы последней операции.",
                "Ctrl+1",
                &files,
            ) {
                self.result_action(action);
            }
            if let Some(action) = results::path_button(
                ui,
                "Папка результата",
                "Открыть папку с результатами последней операции.",
                "Ctrl+2",
                &folders,
            ) {
                self.result_action(action);
            }
            if ui
                .add_enabled(
                    self.app.last_result.is_some(),
                    theme::text_button("Подробности").min_size(Vec2::new(0.0, ACTION)),
                )
                .shortcut_hint(
                    "Посмотреть результаты и сообщения по каждому файлу.",
                    "Ctrl+3",
                )
                .clicked()
            {
                self.results = true;
            }
            if self.app.queue.filter.page == Page::Rename
                && ui
                    .add_enabled(
                        self.app.can_undo_rename(),
                        theme::text_button("Откатить").min_size(Vec2::new(0.0, ACTION)),
                    )
                    .shortcut_hint(
                        "Вернуть исходные имена после последнего переименования.",
                        "F",
                    )
                    .clicked()
            {
                self.undo_rename();
            }
        });
    }
}

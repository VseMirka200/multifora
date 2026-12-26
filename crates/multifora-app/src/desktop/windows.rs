use eframe::egui::{self, Align, Layout, RichText};

use super::{
    results,
    theme::{self, ButtonHint},
    Desktop,
};

impl Desktop {
    pub(super) fn supplemental_windows(&mut self, ctx: &egui::Context) {
        if self.logs {
            let text = self
                .log_snapshot
                .get_or_insert_with(|| self.app.journal_text());
            let mut export = false;
            let close = theme::dialog(
                ctx,
                self.palette,
                "Журнал операций",
                [720.0, 440.0],
                |ui| {
                    ui.label(
                        RichText::new("Журнал операций")
                            .heading()
                            .strong()
                            .color(self.palette.text),
                    );
                    ui.label(
                        RichText::new("Ход операций и сообщения об ошибках")
                            .small()
                            .color(self.palette.muted),
                    );
                    ui.add_space(theme::FIELD_GAP);
                    egui::Frame::new()
                        .fill(self.palette.nav)
                        .stroke(egui::Stroke::new(1.0_f32, self.palette.border))
                        .corner_radius(4)
                        .inner_margin(4)
                        .show(ui, |ui| {
                            let height = (ui.available_height() - 45.0).max(100.0);
                            let width = ui.available_width();
                            egui::ScrollArea::vertical()
                                .max_height(height)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    let mut view = text.as_str();
                                    ui.add_sized(
                                        [width, height],
                                        egui::TextEdit::multiline(&mut view)
                                            .font(egui::TextStyle::Monospace)
                                            .frame(egui::Frame::NONE)
                                            .margin(0)
                                            .hint_text("Журнал пока пуст."),
                                    );
                                });
                        });
                    ui.separator();
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        export = ui
                            .add(theme::primary_button(
                                self.palette,
                                "Сохранить журнал",
                                ui.is_enabled(),
                            ))
                            .shortcut_hint("Сохранить журнал операций в текстовый файл.", "S")
                            .clicked()
                            || ui.input(|input| {
                                !input.modifiers.command && input.key_pressed(egui::Key::S)
                            });
                        ui.button("Закрыть")
                            .shortcut_hint("Закрыть журнал операций.", "Esc")
                            .clicked()
                    })
                    .inner
                },
            );
            if close {
                self.logs = false;
                self.log_snapshot = None;
            }
            if export {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Текст", &["txt"])
                    .set_file_name("multifora_logs.txt")
                    .save_file()
                {
                    if let Err(error) = self.app.export_journal(&path) {
                        self.error(error);
                    }
                }
            }
        }
        if self.results {
            let mut open = self.results;
            let mut retry = false;
            egui::Window::new("Результаты операции")
                .open(&mut open)
                .default_size([820.0, 540.0])
                .show(ctx, |ui| {
                    if let Some(result) = &self.app.last_result {
                        results::details(ui, self.palette, result, self.result_technical);
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.add(theme::checkbox(
                                &mut self.result_technical,
                                "Технические подробности",
                            ));
                            if ui.button("Копировать").hint("Скопировать отчёт об операции в буфер обмена.").clicked() {
                                ctx.copy_text(format!("{result:#?}"));
                            }
                            if ui
                                .add_enabled(
                                    result.errors.iter().any(|error| {
                                        error.path.is_some() && error.retryable != Some(false)
                                    }) && self.app.last_request.is_some()
                                        && !self.app.busy(),
                                    egui::Button::new("Повторить"),
                                )
                                .hint("Повторить обработку файлов, для которых операция завершилась ошибкой.")
                                .clicked()
                            {
                                retry = true;
                            }
                        });
                    }
                });
            self.results = open;
            if retry {
                match self.app.retry() {
                    Ok(p) => {
                        self.results = false;
                        let message = format!("Повторить обработку файлов ({})?", p.files.len());
                        self.confirm(p, message);
                    }
                    Err(error) => self.error(error),
                }
            }
        }
        if let Some(paths) = self.result_paths.take() {
            let mut open = true;
            let mut selected = None;
            egui::Window::new("Результаты")
                .id(egui::Id::unique("result_paths"))
                .open(&mut open)
                .default_width(650.0)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(400.0)
                        .show(ui, |ui| {
                            for path in &paths {
                                if ui.link(path.display().to_string()).clicked() {
                                    selected = Some(path.clone());
                                }
                            }
                        });
                });
            if open {
                self.result_paths = Some(paths);
            }
            if let Some(path) = selected {
                self.result_action(results::Action::Open(path));
            }
        }
    }
}

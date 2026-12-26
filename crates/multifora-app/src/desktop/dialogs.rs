use std::{collections::HashSet, path::PathBuf};

use eframe::egui;
use multifora_app::controller::{ConfirmedOperation, FolderMode};
use multifora_core::queue::QueueId;

use super::theme;
use super::theme::ButtonHint;
use super::{consume_key_press, Desktop};

pub(super) enum Dialog {
    Message(String, String),
    Folders {
        paths: Vec<PathBuf>,
        explorer: bool,
        has_files: bool,
    },
    Confirm {
        operation: Option<ConfirmedOperation>,
        title: &'static str,
        action: &'static str,
        message: String,
    },
    Remove(HashSet<QueueId>, bool, bool),
    ManualRename(QueueId, String),
    Close,
}

impl Desktop {
    pub(super) fn dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let escape = consume_key_press(ctx, egui::Key::Escape);
        if escape && !matches!(&dialog, Dialog::Folders { .. }) {
            return;
        }
        let mut keep = true;
        let title = match &dialog {
            Dialog::Message(title, _) => title.clone(),
            Dialog::Folders { .. } => "Добавление папок".into(),
            Dialog::Confirm { title, .. } => (*title).into(),
            Dialog::Remove(_, _, _) => "Удаление из списка".into(),
            Dialog::ManualRename(_, _) => "Переименование".into(),
            Dialog::Close => "Закрытие приложения".into(),
        };
        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_max_width(500.0);
                match &mut dialog {
                    Dialog::Message(_, message) => {
                        ui.label(message.as_str());
                        if ui
                            .button("Закрыть")
                            .shortcut_hint("Закрыть сообщение.", "Enter / Esc")
                            .clicked()
                            || consume_key_press(ui.ctx(), egui::Key::Enter)
                        {
                            keep = false;
                        }
                    }
                    Dialog::Folders {
                        paths,
                        explorer,
                        has_files,
                    } => {
                        ui.label("Что добавить в очередь?");
                        if *has_files {
                            ui.label("Отдельно выбранные файлы добавятся при любом варианте.");
                        }
                        let folders = ui
                            .button("Только выбранные папки")
                            .shortcut_hint(
                                "Добавить выбранные папки как отдельные строки.",
                                "Enter",
                            )
                            .clicked();
                        let tree = ui
                            .button("Папки и всё содержимое")
                            .shortcut_hint(
                                "Добавить папки, подпапки и поддерживаемые файлы на всех уровнях.",
                                "2",
                            )
                            .clicked();
                        let contents = ui
                            .button("Только файлы из папок")
                            .shortcut_hint(
                                "Добавить поддерживаемые файлы, в том числе из подпапок.",
                                "3",
                            )
                            .clicked();
                        let skip = *has_files && ui.button("Пропустить папки").clicked();
                        let cancel = ui
                            .button("Отмена")
                            .shortcut_hint("Отменить добавление этого набора.", "Esc")
                            .clicked();
                        let mode = if skip {
                            Some(FolderMode::SkipFolders)
                        } else if tree || consume_key_press(ui.ctx(), egui::Key::Num2) {
                            Some(FolderMode::Tree)
                        } else if contents || consume_key_press(ui.ctx(), egui::Key::Num3) {
                            Some(FolderMode::Contents)
                        } else if folders || consume_key_press(ui.ctx(), egui::Key::Enter) {
                            Some(FolderMode::Folder)
                        } else {
                            None
                        };
                        if cancel || escape {
                            #[cfg(windows)]
                            if *explorer {
                                if let Err(error) = self.explorer_import.acknowledge_queued() {
                                    self.app.log(&error.to_string(), "WARNING");
                                }
                            }
                            keep = false;
                        } else if let Some(mode) = mode {
                            self.start_path_import(std::mem::take(paths), mode, *explorer);
                            keep = false;
                        }
                    }
                    Dialog::Confirm {
                        operation,
                        action,
                        message,
                        ..
                    } => {
                        ui.label(message.as_str());
                        if let Some(p) = operation.as_ref() {
                            if p.hidden_checked() > 0 {
                                ui.colored_label(
                                    self.palette.warning,
                                    format!(
                                        "Скрытые выделенные элементы не участвуют: {}",
                                        p.hidden_checked()
                                    ),
                                );
                            }
                        }
                        ui.horizontal(|ui| {
                            let confirm = ui
                                .button(*action)
                                .shortcut_hint("Подтвердить и начать операцию.", "Enter")
                                .clicked();
                            let cancel = ui
                                .button("Отмена")
                                .shortcut_hint("Закрыть окно и отменить действие.", "Esc")
                                .clicked();
                            if cancel {
                                keep = false;
                            } else if confirm || consume_key_press(ui.ctx(), egui::Key::Enter) {
                                if let Some(operation) = operation.take() {
                                    if let Err(error) = self.app.start_confirmed(operation) {
                                        self.error(error);
                                    }
                                }
                                keep = false;
                            }
                        });
                    }
                    Dialog::Remove(ids, files, folders) => {
                        ui.label(format!("Убрать элементы из списка ({})?", ids.len()));
                        ui.label("По умолчанию файлы и папки останутся на диске.");
                        #[cfg(windows)]
                        {
                            ui.add(theme::checkbox(files, "Переместить файлы в корзину"));
                            ui.add(theme::checkbox(
                                folders,
                                "Переместить папки и всё их содержимое в корзину",
                            ));
                            if *folders {
                                ui.colored_label(
                                    self.palette.warning,
                                    "В корзину будут перемещены папки вместе с вложенными файлами.",
                                );
                            }
                        }
                        ui.horizontal(|ui| {
                            let remove = ui
                                .button("Убрать из списка")
                                .shortcut_hint(
                                    "Убрать указанные строки с выбранными параметрами.",
                                    "Enter",
                                )
                                .clicked();
                            let cancel = ui
                                .button("Отмена")
                                .shortcut_hint("Закрыть окно и отменить действие.", "Esc")
                                .clicked();
                            if cancel {
                                keep = false;
                            } else if remove || consume_key_press(ui.ctx(), egui::Key::Enter) {
                                #[cfg(windows)]
                                if *files || *folders {
                                    self.recycle_requested = Some((ids.clone(), *files, *folders));
                                } else {
                                    self.remove_queue_rows(ids);
                                }
                                #[cfg(not(windows))]
                                {
                                    let _ = (files, folders);
                                    self.remove_queue_rows(ids);
                                }
                                self.dirty = true;
                                keep = false;
                            }
                        });
                    }
                    Dialog::ManualRename(id, name) => {
                        let label = theme::field_label(ui, "Новое имя");
                        ui.add(theme::text_input(name, ui.available_width()).return_key(None))
                            .labelled_by(label.id);
                        ui.horizontal(|ui| {
                            let rename = ui
                                .button("Переименовать")
                                .shortcut_hint("Сохранить новое имя файла или папки.", "Enter")
                                .clicked();
                            let cancel = ui
                                .button("Отмена")
                                .shortcut_hint("Закрыть окно и отменить действие.", "Esc")
                                .clicked();
                            if cancel {
                                keep = false;
                            } else if rename || consume_key_press(ui.ctx(), egui::Key::Enter) {
                                match self.app.manual_rename(*id, name) {
                                    Ok(()) => self.dirty = true,
                                    Err(error) => self.error(error),
                                }
                                keep = false;
                            }
                        });
                    }
                    Dialog::Close => {
                        ui.label("Выполняется операция. Выберите действие перед закрытием.");
                        ui.horizontal(|ui| {
                            let wait = ui
                                .button("Дождаться завершения")
                                .shortcut_hint(
                                    "Закрыть программу после завершения операции.",
                                    "Enter",
                                )
                                .clicked();
                            let stop = ui
                                .button("Отменить операцию и закрыть")
                                .shortcut_hint("Остановить операцию и закрыть программу.", "2")
                                .clicked();
                            let resume = ui
                                .button("Продолжить работу")
                                .shortcut_hint("Оставить программу открытой.", "Esc")
                                .clicked();
                            if resume {
                                keep = false;
                            } else if stop || consume_key_press(ui.ctx(), egui::Key::Num2) {
                                self.app.request_close();
                                self.closing = true;
                                keep = false;
                            } else if wait || consume_key_press(ui.ctx(), egui::Key::Enter) {
                                self.closing = true;
                                keep = false;
                            }
                        });
                    }
                }
            });
        if keep && self.dialog.is_none() {
            self.dialog = Some(dialog);
        }
    }
}

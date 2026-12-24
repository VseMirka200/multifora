use std::{collections::HashSet, path::PathBuf};

use eframe::egui;
use multifora_app::controller::{ConfirmedOperation, FolderMode};
use multifora_core::queue::QueueId;

#[cfg(windows)]
use super::theme;
use super::{consume_key_press, Desktop};

pub(super) enum Dialog {
    Message(String, String),
    Folders(Vec<PathBuf>, bool),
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
        if escape && !matches!(&dialog, Dialog::Folders(..)) {
            return;
        }
        let mut keep = true;
        let title = match &dialog {
            Dialog::Message(title, _) => title.clone(),
            Dialog::Folders(..) => "Добавление папки".into(),
            Dialog::Confirm { title, .. } => (*title).into(),
            Dialog::Remove(_, _, _) => "Удаление из списка".into(),
            Dialog::ManualRename(_, _) => "Переименование".into(),
            Dialog::Close => "Закрытие приложения".into(),
        };
        egui::Window::new(title).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER,[0.0,0.0]).show(ctx,|ui|{
            ui.set_max_width(500.0);
            match &mut dialog{
                Dialog::Message(_, message) => {
                    ui.label(message.as_str());
                    if ui.button("Закрыть (Enter / Esc)").clicked()
                        || consume_key_press(ui.ctx(), egui::Key::Enter)
                    {
                        keep = false;
                    }
                }
                Dialog::Folders(paths, explorer)=>{
                    ui.label("Добавьте саму папку для переименования или файлы из неё и всех вложенных папок.");
                    let folder = ui.button("Добавить папку (Enter)").clicked();
                    let contents = ui.button("Добавить содержимое папок (2)").clicked();
                    let cancel = ui.button("Отмена (Esc)").clicked();
                    let mode = if cancel || escape {
                        Some(FolderMode::SkipFolders)
                    } else if contents || consume_key_press(ui.ctx(), egui::Key::Num2) {
                        Some(FolderMode::Contents)
                    } else if folder || consume_key_press(ui.ctx(), egui::Key::Enter) {
                        Some(FolderMode::Folder)
                    } else {
                        None
                    };
                    if let Some(mode) = mode {
                        self.start_path_import(std::mem::take(paths), mode, *explorer);
                        keep = false;
                        self.dirty = true;
                    }
                }
                Dialog::Confirm { operation, action, message, .. } => {
                    ui.label(message.as_str());
                    if let Some(p)=operation.as_ref(){if p.hidden_checked()>0{ui.colored_label(self.palette.warning,format!("Скрытые выделенные элементы не участвуют: {}",p.hidden_checked()));}}
                    ui.horizontal(|ui| {
                        let confirm = ui.button(*action).clicked();
                        let cancel = ui.button("Отмена (Esc)").clicked();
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
                            ui.colored_label(self.palette.warning, "В корзину будут перемещены папки вместе с вложенными файлами.");
                        }
                    }
                    ui.horizontal(|ui| {
                        let remove = ui.button("Убрать из списка (Enter)").clicked();
                        let cancel = ui.button("Отмена (Esc)").clicked();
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
                Dialog::ManualRename(id,name)=>{
                    ui.label("Новое имя:");
                    ui.add(egui::TextEdit::singleline(name).return_key(None));
                    ui.horizontal(|ui|{
                        let rename = ui.button("Переименовать (Enter)").clicked();
                        let cancel = ui.button("Отмена (Esc)").clicked();
                        if cancel {
                            keep = false;
                        } else if rename || consume_key_press(ui.ctx(), egui::Key::Enter) {
                            match self.app.manual_rename(*id,name){
                                Ok(())=>self.dirty=true,
                                Err(error)=>self.error(error),
                            }
                            keep=false;
                        }
                    });
                }
                Dialog::Close=>{
                    ui.label("Выполняется операция. Выберите действие перед закрытием.");
                    ui.horizontal(|ui|{
                        let wait = ui.button("Дождаться завершения (Enter)").clicked();
                        let stop = ui.button("Отменить операцию и закрыть (2)").clicked();
                        let resume = ui.button("Продолжить работу (Esc)").clicked();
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

use multifora_app::{
    controller::{ConfirmedOperation, PreparedOperation},
    queue::Page,
};
use multifora_core::{
    formats::Format,
    operations::{ConversionOutputMode, OperationRequest},
};

use super::{Desktop, Dialog};

impl Desktop {
    pub(super) fn confirm(&mut self, prepared: PreparedOperation, mut message: String) {
        let word_to_pdf = matches!(
            &prepared.request,
            OperationRequest::Convert(request) if request.target_format == Format::Pdf
        ) && prepared.files.iter().any(|file| {
            matches!(
                Format::from_path(&file.path),
                Some(Format::Doc | Format::Docx)
            )
        });
        if self.app.settings.skip_operation_confirmations && !word_to_pdf {
            if let Err(error) = self.app.start(prepared) {
                self.error(error);
            }
            return;
        }

        let pdf_to_word = matches!(
            &prepared.request,
            OperationRequest::Convert(request) if request.target_format == Format::Docx
        ) && prepared
            .files
            .iter()
            .any(|file| Format::Pdf.matches_path(&file.path));
        if pdf_to_word {
            message.push_str(
                "\n\nПри преобразовании PDF в Word оформление может измениться. Проверьте текст, таблицы и расположение изображений после конвертации.",
            );
        }
        let (title, action) = match &prepared.request {
            OperationRequest::Rename(_) => ("Подтверждение переименования", "Переименовать"),
            OperationRequest::Convert(_) => ("Подтверждение конвертации", "Конвертировать"),
            OperationRequest::Compress(_) => ("Подтверждение сжатия", "Сжать"),
            OperationRequest::Merge(_) => ("Подтверждение объединения", "Объединить"),
        };
        match ConfirmedOperation::capture(prepared) {
            Ok(operation) => {
                self.dialog = Some(Dialog::Confirm {
                    operation: Some(operation),
                    title,
                    action,
                    message,
                });
            }
            Err(error) => self.error(error),
        }
    }
    pub(super) fn launch(&mut self) {
        self.compression_estimates.cancel();
        if self.app.busy() {
            return;
        }
        if self.dirty {
            self.refresh();
        }
        match self.app.queue.filter.page {
            Page::Rename => {
                if !self.preview.can_start() {
                    return;
                }
                let request = self.preview.request.clone().expect("validated preview");
                let message = format!(
                    "Имена файлов и папок изменятся на диске.\nОбъектов для переименования: {}.",
                    request.pairs.len()
                );
                self.confirm(
                    PreparedOperation {
                        request: OperationRequest::Rename(request),
                        files: self.preview.files.clone(),
                        hidden_checked: self.preview.hidden_checked,
                    },
                    message,
                );
            }
            Page::Convert => {
                let Some(mut req) = self.conversion() else {
                    return;
                };
                if req.output_mode == ConversionOutputMode::Ask {
                    let choice = rfd::MessageDialog::new()
                        .set_title("Куда сохранить результаты")
                        .set_description(
                            "Сохранить рядом с исходниками? Выберите «Нет», чтобы указать папку.",
                        )
                        .set_buttons(rfd::MessageButtons::YesNoCancel)
                        .show();
                    match choice {
                        rfd::MessageDialogResult::Yes => {
                            req.output_mode = ConversionOutputMode::Alongside
                        }
                        rfd::MessageDialogResult::No => {
                            let Some(folder) = rfd::FileDialog::new()
                                .set_title("Папка результатов")
                                .pick_folder()
                            else {
                                return;
                            };
                            req.output_mode = ConversionOutputMode::Custom;
                            req.output_dir = folder;
                        }
                        _ => return,
                    }
                }
                if req.output_mode == ConversionOutputMode::Custom
                    && req.output_dir.as_os_str().is_empty()
                {
                    let Some(folder) = rfd::FileDialog::new()
                        .set_title("Папка результатов")
                        .pick_folder()
                    else {
                        return;
                    };
                    req.output_dir = folder;
                }
                let target = req.target_format.label();
                match self.app.prepare_conversion(req) {
                    Ok(p) => {
                        let message = format!(
                            "Файлов для конвертации: {}.\nФормат результата: {target}.\nИсходные файлы сохранятся.",
                            p.files.len()
                        );
                        self.confirm(p, message);
                    }
                    Err(error) => self.error(error),
                }
            }
            Page::Compress => match self.app.prepare_compression(self.compression()) {
                Ok(p) => {
                    let message = format!(
                        "Файлов для сжатия: {}.\n{}",
                        p.files.len(),
                        if p.changes_sources() {
                            "Исходный файл будет заменён, только если результат окажется меньше."
                        } else {
                            "Сжатые копии сохранятся отдельно. Исходные файлы сохранятся."
                        }
                    );
                    self.confirm(p, message);
                }
                Err(error) => self.error(error),
            },
            Page::Merge => {
                self.pages.sync(&self.app, true);
                let order = match self.pages.order_for(&self.app) {
                    Ok(order) => order,
                    Err(error) => {
                        self.error(error);
                        return;
                    }
                };
                match self.app.merge_plan(&order) {
                    Ok((plan, files, hidden_checked)) => {
                        if !self.pages.matches_plan(&plan) {
                            self.error("Исходные файлы изменились. Обновите предпросмотр.");
                            return;
                        }
                        let mut dialog = rfd::FileDialog::new()
                            .set_title("Куда сохранить объединенный документ");
                        if let Some(first) = files.first() {
                            dialog = dialog.set_directory(&first.folder);
                        }
                        let ext = plan.output_formats[0].id();
                        for format in &plan.output_formats {
                            dialog = dialog.add_filter(format.id().to_uppercase(), &[format.id()]);
                        }
                        let Some(mut path) = dialog
                            .set_file_name(format!("Объединенный_документ.{ext}"))
                            .save_file()
                        else {
                            return;
                        };
                        if path.extension().is_none() {
                            path.set_extension(ext);
                        }
                        if path.exists() {
                            self.error(
                                "Выберите новое имя: существующие файлы не перезаписываются.",
                            );
                            return;
                        }
                        match plan.request(path) {
                            Ok(request) => {
                                let message = format!(
                                    "Документов для объединения: {}.\nБудет создан файл {}. Исходные документы сохранятся.\n{}",
                                    files.len(),
                                    request.output_format.id().to_uppercase(),
                                    request.output_path.display()
                                );
                                self.confirm(
                                    PreparedOperation {
                                        request: OperationRequest::Merge(request),
                                        files,
                                        hidden_checked,
                                    },
                                    message,
                                );
                            }
                            Err(error) => self.error(error),
                        }
                    }
                    Err(error) => self.error(error),
                }
            }
            Page::Home => {}
        }
    }
    pub(super) fn launch_state(&self) -> (&'static str, bool, usize) {
        let (label, count, minimum) = match self.app.queue.filter.page {
            Page::Rename => (
                "Переименовать",
                if self.preview.can_start() {
                    self.preview.files.len()
                } else {
                    0
                },
                1,
            ),
            Page::Convert => (
                "Конвертировать",
                self.conversion()
                    .map_or(0, |request| self.app.conversion_count(&request)),
                1,
            ),
            Page::Compress => (
                "Сжать файлы",
                self.app.compression_count(self.compression_kind),
                1,
            ),
            Page::Merge => (
                "Объединить",
                self.app.queue.selected_rows(true, true).0.len(),
                2,
            ),
            Page::Home => ("Обработка", 0, 1),
        };
        let source_problem =
            self.app.queue.filter.page == Page::Merge && self.pages.source_problem().is_some();
        (
            label,
            count >= minimum && !self.app.busy() && !source_problem,
            count,
        )
    }
}

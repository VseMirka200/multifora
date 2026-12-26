//! Фоновый расчёт предпросмотра переименования для больших очередей и метаданных.

use std::{
    io, mem,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

use jiff::ZonedDateTime;
use multifora_app::{
    queue::Page,
    rename_preview::{ComputedRenamePreview, RenamePreview, RenamePreviewInput},
};
use multifora_core::templates::RenameRule;
use multifora_platform::metadata::RenameMetadataCache;

use super::super::Desktop;

const INLINE_LIMIT: usize = 32;
type PreviewResult = (io::Result<ComputedRenamePreview>, RenameMetadataCache);

#[derive(Default)]
pub(in crate::desktop) struct Task {
    result: Option<Receiver<PreviewResult>>,
    obsolete: bool,
}

impl Task {
    pub(in crate::desktop) fn busy(&self) -> bool {
        self.result.is_some()
    }
}

impl Desktop {
    pub(in crate::desktop) fn rename_block_reason(&self) -> String {
        if self.app.busy() {
            return "Дождитесь завершения текущей задачи.".into();
        }
        if self.app.queue.rows().is_empty() {
            return "Добавьте файлы или папки.".into();
        }
        if self.app.queue.selected_rows(true, false).0.is_empty() {
            return "Покажите или выделите файлы в очереди.".into();
        }
        if self.rename_preview_task.busy() {
            return "Обновляется предпросмотр переименования.".into();
        }
        if let Some(error) = &self.preview.error {
            return error.clone();
        }
        if self.preview.issues.iter().any(|issue| issue.blocking()) {
            return "Исправьте недопустимые имена в столбце «Статус».".into();
        }
        let missing_text = match self.rename.rule.as_str() {
            "Добавить текст" => {
                Some(("text", "Введите текст, который нужно добавить."))
            }
            "Удалить определенный текст" => {
                Some(("remove_text", "Введите текст, который нужно удалить."))
            }
            "Заменить текст другим" => {
                Some(("find", "Введите текст, который нужно найти."))
            }
            _ => None,
        };
        if let Some((field, message)) = missing_text {
            if self.rename.data[field].as_str().is_none_or(str::is_empty) {
                return message.into();
            }
        }
        "Выбранное правило не меняет имена.".into()
    }

    pub(in crate::desktop) fn refresh_rename_preview(&mut self) {
        if self.rename_preview_task.busy() {
            self.rename_preview_task.obsolete = true;
            self.preview = RenamePreview::default();
            return;
        }
        let rule = match self.rename.typed() {
            Ok(rule) => rule,
            Err(error) => {
                self.rename_preview_error(error);
                return;
            }
        };
        let input = RenamePreviewInput::from_queue(&self.app.queue);
        let date = ZonedDateTime::now().date();
        let needs_metadata =
            matches!(&rule, RenameRule::Custom(template) if !template.metadata_fields.is_empty());
        if input.is_empty() || (input.len() <= INLINE_LIMIT && !needs_metadata) {
            let result = input.compute(&rule, date, &mut self.cache);
            self.apply_rename_preview(result);
            return;
        }
        self.preview = RenamePreview::default();
        self.app.queue.reset_previews();
        let mut cache = mem::take(&mut self.cache);
        let (sender, result) = mpsc::sync_channel(1);
        match thread::Builder::new()
            .name("multifora-rename-preview".into())
            .spawn(move || {
                let preview = input.compute(&rule, date, &mut cache);
                let _ = sender.send((preview, cache));
            }) {
            Ok(_) => self.rename_preview_task.result = Some(result),
            Err(error) => self.rename_preview_error(error.to_string()),
        }
    }

    pub(in crate::desktop) fn poll_rename_preview(&mut self) {
        let Some(result) = &self.rename_preview_task.result else {
            return;
        };
        let result = match result.try_recv() {
            Ok((preview, cache)) => {
                self.cache = cache;
                preview
            }
            Err(TryRecvError::Disconnected) => {
                Err(io::Error::other("Предпросмотр переименования прерван"))
            }
            Err(TryRecvError::Empty) => return,
        };
        let obsolete = self.rename_preview_task.obsolete || self.dirty;
        self.rename_preview_task = Task::default();
        if self.app.queue.filter.page == Page::Rename {
            if obsolete {
                self.dirty = true;
            } else {
                self.apply_rename_preview(result);
            }
        }
    }

    fn apply_rename_preview(&mut self, result: io::Result<ComputedRenamePreview>) {
        match result {
            Ok(preview) => self.preview = preview.apply(&mut self.app.queue),
            Err(error) => self.rename_preview_error(error.to_string()),
        }
    }

    fn rename_preview_error(&mut self, error: String) {
        self.app.queue.reset_previews();
        self.preview = RenamePreview {
            error: Some(error),
            ..RenamePreview::default()
        };
    }
}

//! Проверка плана и сборка PDF или DOCX из выбранных документов.

use super::{
    super::{validate_docx_package, CraftOperation, CraftRunner},
    invalid, name, Operations,
};
use crate::{
    filesystem::{lexists, move_without_overwriting, ScratchDir},
    metadata::file_stamp,
    paths::{absolute_path, normalized_path_key},
};
use multifora_core::{
    files::OperationFile,
    formats::{Engine, Format},
    merge::{MergeFormat, MergeRequest},
};
use std::io;

impl<R: CraftRunner> Operations<'_, R> {
    fn validate_merge(&self, req: &MergeRequest, files: &[OperationFile]) -> io::Result<()> {
        if !req.source_stamps.is_empty() {
            if req.source_stamps.len() != files.len() {
                return Err(invalid("Список исходных документов изменился"));
            }
            for (item, stamp) in files.iter().zip(&req.source_stamps) {
                self.cancel.checkpoint()?;
                if !file_stamp(&item.path).is_ok_and(|s| s == *stamp) {
                    return Err(invalid(format!("Документ «{}» изменился или недоступен. Проверьте предпросмотр и повторите объединение.",item.name.to_string_lossy())));
                }
            }
        }
        Ok(())
    }

    pub(super) fn merge(&mut self, req: &MergeRequest, files: &[OperationFile]) -> io::Result<()> {
        self.validate_merge(req, files)?;
        for item in files
            .iter()
            .filter(|item| Format::Docx.matches_path(&item.path))
        {
            self.cancel.checkpoint()?;
            validate_docx_package(&item.path)?;
        }
        let dest = absolute_path(&req.output_path)?;
        let key = normalized_path_key(&dest)?;
        for item in files {
            if normalized_path_key(&item.path)? == key {
                return Err(invalid("Результат не может заменить исходный файл"));
            }
        }
        if files.is_empty() {
            return Err(invalid("Нет документов для объединения"));
        }
        if lexists(&dest)? {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Результат уже существует",
            ));
        }
        let scratch = ScratchDir::new(
            dest.parent()
                .ok_or_else(|| invalid("Нет папки результата"))?,
        )?;
        let candidate = scratch
            .path()
            .join(format!("result.{}", req.output_format.id()));
        let mut inputs = Vec::new();
        let engine = match req.output_format {
            MergeFormat::Docx => {
                if !req.page_order.is_empty()
                    || files.iter().any(|i| !Format::Docx.matches_path(&i.path))
                {
                    return Err(invalid(
                        "Объединение в DOCX принимает только целые документы",
                    ));
                }
                inputs.extend(files.iter().map(|i| i.path.clone()));
                self.status(format!("Объединение документов в {}", dest.display()));
                Engine::WordCraft
            }
            MergeFormat::Pdf => {
                for (i, item) in files.iter().enumerate() {
                    self.cancel.checkpoint()?;
                    self.status(format!("Подготовка {}", name(item)?));
                    match Format::from_path(&item.path) {
                        Some(Format::Pdf) => inputs.push(item.path.clone()),
                        Some(Format::Docx) => {
                            let pdf = scratch.path().join(format!("document-{}.pdf", i + 1));
                            self.bridge.produce(
                                Engine::WordCraft,
                                CraftOperation::Convert { input: &item.path },
                                &pdf,
                                self.cancel,
                            )?;
                            inputs.push(pdf);
                        }
                        _ => return Err(invalid("Объединение поддерживает PDF и DOCX → PDF")),
                    }
                    self.progress((i + 1) * 70 / files.len());
                }
                self.status(format!("Объединение страниц в {}", dest.display()));
                Engine::PdfCraft
            }
        };
        let result = self.bridge.produce(
            engine,
            CraftOperation::Merge {
                inputs: &inputs,
                page_order: &req.page_order,
            },
            &candidate,
            self.cancel,
        )?;
        self.validate_merge(req, files)?;
        self.cancel.checkpoint()?;
        move_without_overwriting(&candidate, &dest)?;
        self.warnings(None, result);
        self.add(&dest)?;
        self.progress(100);
        Ok(())
    }
}

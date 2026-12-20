//! Конвертация файлов и продолжение экспорта страниц.

use super::{
    super::{CraftOperation, CraftRunner},
    invalid, name, unchanged, unique, Operations,
};
use crate::{
    filesystem::{move_without_overwriting, ScratchDir},
    metadata::file_stamp,
    paths::absolute_path,
};
use multifora_core::{
    files::OperationFile,
    formats::{extension, Engine, Format, RouteOperation},
    operations::{converted_name, ConversionRequest, PageExportProgress},
};
use std::{collections::BTreeMap, fs, io, path::Path};

impl<R: CraftRunner> Operations<'_, R> {
    pub(super) fn convert(
        &mut self,
        item: &OperationFile,
        req: &ConversionRequest,
    ) -> io::Result<()> {
        if let Some(format) = req.source_format {
            if !format.matches_path(&item.path) {
                return Err(invalid(format!(
                    "Расширение ({}) не соответствует исходному формату {}",
                    extension(&item.path).unwrap_or("отсутствует"),
                    format.label()
                )));
            }
        }
        let route = req.route(&item.path).ok_or_else(|| {
            invalid(format!(
                "Конвертация {} → {} не поддерживается",
                extension(&item.path).unwrap_or("файла без расширения"),
                req.target_format.label()
            ))
        })?;
        let folder = absolute_path(&req.output_mode.directory(&item.folder, &req.output_dir))?;
        fs::create_dir_all(&folder)?;
        let suffix = req.target_format.suffix();
        if route.operation == RouteOperation::RenderPages {
            return self.render(item, req, route.engine, &folder, suffix);
        }
        let dest = unique(folder.join(converted_name(name(item)?, suffix)))?;
        if route.engine == Engine::PdfCraft && req.target_format == Format::Docx {
            let scratch = ScratchDir::new(&folder)?;
            let raw = scratch.path().join("export.docx");
            let formatted = scratch.path().join("formatted.docx");
            let mut result = self.bridge.produce(
                Engine::PdfCraft,
                CraftOperation::Convert { input: &item.path },
                &raw,
                self.cancel,
            )?;
            let font = result.font_family.take();
            self.warnings(Some(item), result);
            let mut chosen = &raw;
            if let Some(font) = font {
                match self.bridge.produce(
                    Engine::WordCraft,
                    CraftOperation::ApplyFont {
                        input: &raw,
                        font_family: &font,
                    },
                    &formatted,
                    self.cancel,
                ) {
                    Ok(result) => {
                        self.warnings(Some(item), result);
                        chosen = &formatted;
                    }
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => return Err(error),
                    Err(error) => self.warning(
                        Some(item),
                        format!("Не удалось восстановить шрифт «{font}» в DOCX: {error}"),
                    ),
                }
            }
            self.cancel.checkpoint()?;
            move_without_overwriting(chosen, &dest)?;
        } else {
            let op = if route.operation == RouteOperation::Text {
                CraftOperation::Text { input: &item.path }
            } else {
                CraftOperation::Convert { input: &item.path }
            };
            let result = self.bridge.produce(route.engine, op, &dest, self.cancel)?;
            self.warnings(Some(item), result);
        }
        self.add(&dest)
    }

    fn render(
        &mut self,
        item: &OperationFile,
        req: &ConversionRequest,
        engine: Engine,
        folder: &Path,
        suffix: &str,
    ) -> io::Result<()> {
        let previous = self.pages.remove(&item.path);
        let stamp = file_stamp(&item.path)?;
        let mut completed = BTreeMap::new();
        if let Some(previous) = previous.filter(|p| p.source_stamp == stamp) {
            for (index, path, output_stamp) in previous.pages {
                if file_stamp(&path).is_ok_and(|s| s == output_stamp) {
                    completed.insert(index, (path, output_stamp));
                }
            }
        }
        let work = (|| {
            let count = self.bridge.page_count(engine, &item.path, self.cancel)?;
            let stem = Path::new(name(item)?)
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or_else(|| invalid("Некорректное имя исходника"))?;
            let scratch = ScratchDir::new(folder)?;
            for index in 0..if req.sample { 1 } else { count } {
                self.cancel.checkpoint()?;
                if completed.contains_key(&index) {
                    continue;
                }
                unchanged(&item.path, stamp)?;
                let filename = if count > 1 {
                    format!("{stem}_{:04}{suffix}", index + 1)
                } else {
                    format!("{stem}{suffix}")
                };
                let dest = unique(folder.join(filename))?;
                let candidate = scratch.path().join(format!("page{suffix}"));
                self.status(format!("{}: {}/{count}", name(item)?, index + 1));
                let op = CraftOperation::Render {
                    input: &item.path,
                    page: index,
                    dpi: 144,
                };
                let result = if engine == Engine::PdfCraft
                    && matches!(req.target_format, Format::Webp | Format::Bmp)
                {
                    let png = scratch.path().join("page.png");
                    self.bridge.produce(engine, op, &png, self.cancel)?;
                    let result = self.bridge.produce(
                        Engine::PhotoCraft,
                        CraftOperation::Convert { input: &png },
                        &candidate,
                        self.cancel,
                    )?;
                    fs::remove_file(png)?;
                    result
                } else {
                    self.bridge.produce(engine, op, &candidate, self.cancel)?
                };
                self.cancel.checkpoint()?;
                unchanged(&item.path, stamp)?;
                let output_stamp = file_stamp(&candidate)?;
                move_without_overwriting(&candidate, &dest)?;
                completed.insert(index, (dest.clone(), output_stamp));
                self.warnings(Some(item), result);
                self.add(&dest)?;
            }
            Ok(())
        })();
        if !completed.is_empty() {
            self.pages.insert(
                item.path.clone(),
                PageExportProgress {
                    source: item.path.clone(),
                    source_stamp: stamp,
                    pages: completed.into_iter().map(|(i, (p, s))| (i, p, s)).collect(),
                },
            );
        }
        work
    }
}

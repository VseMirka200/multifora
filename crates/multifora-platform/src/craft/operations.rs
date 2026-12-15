//! Пользовательские операции с файлами через типизированные команды ArtCraft.
use super::{frames::multiple_frames, CraftBridge, CraftOperation, CraftResult, CraftRunner};
use crate::{
    filesystem::{lexists, move_without_overwriting, ScratchDir},
    metadata::{file_stamp, read_file_item},
    paths::{absolute_path, normalized_path_key},
    worker::{issue, run_rename, start_operation, Cancellation, OperationEvent, Worker},
};
use multifora_core::{
    files::OperationFile,
    formats::{
        extension, route_for_path, supports_image_quality, CompressionKind, Engine, Format,
        RouteOperation,
    },
    merge::{FileStamp, MergeFormat, MergeRequest},
    operations::{
        compressed_name, converted_name, CompressionRequest, CompressionSize, ConversionRequest,
        ImageOutputMode, OperationRequest, OperationResult, PageExportProgress,
    },
};
use std::{
    collections::{BTreeMap, HashMap},
    fs, io,
    path::{Path, PathBuf},
};

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}
fn name(item: &OperationFile) -> io::Result<&str> {
    item.name
        .to_str()
        .ok_or_else(|| invalid("Имя файла не является корректной строкой Unicode"))
}
fn unique(path: PathBuf) -> io::Result<PathBuf> {
    if !lexists(&path)? {
        return Ok(path);
    }
    let base = path
        .file_stem()
        .ok_or_else(|| invalid("Имя результата отсутствует"))?;
    for index in 1_u64.. {
        let mut next = base.to_owned();
        next.push(format!("_{index}"));
        if let Some(ext) = path.extension() {
            next.push(".");
            next.push(ext);
        }
        let candidate = path.with_file_name(next);
        if !lexists(&candidate)? {
            return Ok(candidate);
        }
    }
    unreachable!()
}
fn unchanged(path: &Path, stamp: FileStamp) -> io::Result<()> {
    if file_stamp(path)? != stamp {
        return Err(invalid("Исходник изменился во время обработки"));
    }
    Ok(())
}

struct Operations<'a, R> {
    bridge: &'a mut CraftBridge<R>,
    cancel: &'a Cancellation,
    emit: &'a mut dyn FnMut(OperationEvent),
    result: OperationResult,
    pages: HashMap<PathBuf, PageExportProgress>,
}

impl<R: CraftRunner> Operations<'_, R> {
    fn status(&mut self, message: impl Into<String>) {
        (self.emit)(OperationEvent::Status(message.into()));
    }
    fn progress(&mut self, value: usize) {
        (self.emit)(OperationEvent::Progress(value.min(100) as u8));
    }
    fn warning(&mut self, item: Option<&OperationFile>, message: String) {
        self.result.warnings.push(issue(item, message, None));
    }
    fn warnings(&mut self, item: Option<&OperationFile>, result: CraftResult) {
        for message in result.warnings {
            self.warning(item, message);
        }
    }
    fn add(&mut self, path: &Path) -> io::Result<()> {
        self.result.new_files.push(read_file_item(path, false)?);
        Ok(())
    }
    fn report_error(&mut self, item: Option<&OperationFile>, err: io::Error) {
        let mut error = issue(item, err.to_string(), Some(err.kind()));
        if let Some(export) = item.and_then(|i| self.pages.get(&i.path)) {
            error.retryable = Some(true);
            error.page_export = Some(export.clone());
        }
        self.status(format!("Ошибка: {}", error.message));
        self.result.errors.push(error);
    }

    fn convert(&mut self, item: &OperationFile, req: &ConversionRequest) -> io::Result<()> {
        if let Some(format) = req.source_format {
            if !format.matches_path(&item.path) {
                return Err(invalid(format!(
                    "Расширение ({}) не соответствует исходному формату {}",
                    extension(&item.path).unwrap_or("отсутствует"),
                    format.label()
                )));
            }
        }
        let route = route_for_path(&item.path, req.target_format, Some(req.conversion_type))
            .ok_or_else(|| {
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
            let result = self.bridge.produce(
                Engine::PdfCraft,
                CraftOperation::Convert { input: &item.path },
                &raw,
                self.cancel,
            )?;
            let font = result.font_family.clone();
            self.warnings(Some(item), result);
            let mut chosen = raw.clone();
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
                        chosen = formatted;
                    }
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => return Err(error),
                    Err(error) => self.warning(
                        Some(item),
                        format!("Не удалось восстановить шрифт «{font}» в DOCX: {error}"),
                    ),
                }
            }
            self.cancel.checkpoint()?;
            move_without_overwriting(&chosen, &dest)?;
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
                self.status(format!("{}: {}/{count}", name(item)?, index + 1));
                let op = CraftOperation::Render {
                    input: &item.path,
                    page: index,
                    dpi: 144,
                };
                let result = if engine == Engine::PdfCraft
                    && matches!(req.target_format, Format::Webp | Format::Bmp)
                {
                    let scratch = ScratchDir::new(folder)?;
                    let png = scratch.path().join("page.png");
                    self.bridge.produce(engine, op, &png, self.cancel)?;
                    self.bridge.produce(
                        Engine::PhotoCraft,
                        CraftOperation::Convert { input: &png },
                        &dest,
                        self.cancel,
                    )?
                } else {
                    self.bridge.produce(engine, op, &dest, self.cancel)?
                };
                self.warnings(Some(item), result);
                self.add(&dest)?;
                unchanged(&item.path, stamp)?;
                completed.insert(index, (dest.clone(), file_stamp(&dest)?));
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

    fn compress(&mut self, item: &OperationFile, req: &CompressionRequest) -> io::Result<()> {
        if !req.compression_type.supports(&item.path) {
            return Err(invalid(format!(
                "Формат {} не подходит для выбранного типа сжатия",
                extension(&item.path).unwrap_or("без расширения")
            )));
        }
        let source = file_stamp(&item.path)?;
        let ext = extension(&item.path).unwrap_or("").to_ascii_lowercase();
        let image = req.compression_type == CompressionKind::Image;
        if image && multiple_frames(&item.path)? {
            self.warning(
                Some(item),
                "Сжатие изображения с несколькими кадрами пропущено; оригинал сохранён.".into(),
            );
            self.result.compression_sizes.push(CompressionSize {
                path: item.path.clone(),
                before: source.size,
                after: source.size,
            });
            return Ok(());
        }
        let replace = if image {
            req.image_output_mode == ImageOutputMode::Replace
        } else {
            req.replace_pdf
        };
        let folder = if image && req.image_output_mode == ImageOutputMode::Custom {
            &req.image_output_dir
        } else if !image && !replace && !req.pdf_output_dir.as_os_str().is_empty() {
            &req.pdf_output_dir
        } else {
            &item.folder
        };
        let folder = absolute_path(folder)?;
        let dest = if replace {
            absolute_path(&item.path)?
        } else {
            unique(folder.join(compressed_name(name(item)?, &ext)))?
        };
        let scratch = ScratchDir::new(&folder)?;
        let out_ext = if matches!(
            Format::from_path(&item.path),
            Some(Format::Jpg | Format::Jpeg)
        ) {
            ".jpg"
        } else {
            &ext
        };
        let candidate = scratch.path().join(format!("output{out_ext}"));
        let (engine, op) = if image {
            (
                Engine::PhotoCraft,
                CraftOperation::CompressImage {
                    input: &item.path,
                    quality: supports_image_quality(&item.path).then_some(req.level),
                },
            )
        } else {
            (
                Engine::PdfCraft,
                CraftOperation::CompressPdf {
                    input: &item.path,
                    method: req.pdf_method,
                },
            )
        };
        let result = self.bridge.produce(engine, op, &candidate, self.cancel)?;
        let after = fs::metadata(&candidate)?.len();
        if after >= source.size {
            self.warning(Some(item), "Файл не стал меньше; оригинал сохранён.".into());
            self.result.compression_sizes.push(CompressionSize {
                path: item.path.clone(),
                before: source.size,
                after: source.size,
            });
            return Ok(());
        }
        self.cancel.checkpoint()?;
        if replace {
            unchanged(&item.path, source)?;
            // В этом режиме пользователь явно запрашивает замену исходного файла.
            // Отклоняем точки повторной обработки, чтобы не заменить саму ссылку.
            if fs::symlink_metadata(&item.path)?.file_type().is_symlink() {
                return Err(invalid("Замена файла через символическую ссылку запрещена"));
            }
            fs::rename(&candidate, &dest)?;
            self.result
                .updated_files
                .push((item.clone(), item.path.clone()));
        } else {
            move_without_overwriting(&candidate, &dest)?;
            self.add(&dest)?;
        }
        self.warnings(Some(item), result);
        self.result.compression_sizes.push(CompressionSize {
            path: dest,
            before: source.size,
            after,
        });
        self.status(format!(
            "{}: размер уменьшен на {:.1}%",
            name(item)?,
            100.0 * (source.size - after) as f64 / source.size as f64
        ));
        Ok(())
    }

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

    fn merge(&mut self, req: &MergeRequest, files: &[OperationFile]) -> io::Result<()> {
        self.validate_merge(req, files)?;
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

/// Выполняет типизированный запрос. Исполнитель выбирает двоичные файлы ArtCraft.
/// В тестах его можно заменить для проверки последовательности команд.
pub fn run_craft<R: CraftRunner>(
    bridge: &mut CraftBridge<R>,
    request: &OperationRequest,
    files: &[OperationFile],
    cancel: &Cancellation,
    emit: &mut dyn FnMut(OperationEvent),
) -> OperationResult {
    if let OperationRequest::Rename(request) = request {
        return run_rename(request, files, cancel, emit);
    }
    let pages = if let OperationRequest::Convert(req) = request {
        req.page_exports
            .iter()
            .map(|p| (p.source.clone(), p.clone()))
            .collect()
    } else {
        HashMap::new()
    };
    let mut ops = Operations {
        bridge,
        cancel,
        emit,
        result: OperationResult::default(),
        pages,
    };
    match request {
        OperationRequest::Merge(req) => {
            if let Err(error) = ops.merge(req, files) {
                if error.kind() != io::ErrorKind::Interrupted {
                    ops.report_error(None, error);
                }
            }
        }
        OperationRequest::Convert(_) | OperationRequest::Compress(_) => {
            if matches!(request, OperationRequest::Convert(_)) {
                ops.status(format!("Получено файлов: {}", files.len()));
                ops.status("Проверка форматов и маршрутов конвертации");
            }
            for (i, item) in files.iter().enumerate() {
                if cancel.is_cancelled() {
                    break;
                }
                ops.status(format!(
                    "{}/{}: {}",
                    i + 1,
                    files.len(),
                    item.name.to_string_lossy()
                ));
                let work = match request {
                    OperationRequest::Convert(req) => ops.convert(item, req),
                    OperationRequest::Compress(req) => ops.compress(item, req),
                    _ => unreachable!(),
                };
                if let Err(error) = work {
                    if error.kind() == io::ErrorKind::Interrupted {
                        break;
                    }
                    ops.report_error(Some(item), error);
                }
                ops.progress((i + 1) * 100 / files.len());
                if matches!(request,OperationRequest::Convert(req) if req.sample) {
                    break;
                }
            }
        }
        OperationRequest::Rename(_) => unreachable!(),
    }
    ops.result.cancelled = cancel.is_cancelled();
    ops.result
}

pub fn start_craft<R: CraftRunner + Send + 'static>(
    mut bridge: CraftBridge<R>,
    request: OperationRequest,
    files: Vec<OperationFile>,
) -> io::Result<Worker<OperationEvent>> {
    start_operation(move |cancel, emit| run_craft(&mut bridge, &request, &files, cancel, emit))
}

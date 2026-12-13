use crate::formats::{self, Engine, Family, Route};
use crate::storage::{Scratch, checkpoint, move_new, numbered, occupied, path_key};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

mod image_frames;
pub(crate) mod process;
mod releases;

pub use releases::Craft;

#[derive(Clone, Debug)]
pub enum Folder {
    Beside,
    Converted,
    Custom(PathBuf),
}

#[derive(Clone, Copy, Debug)]
pub enum PdfMethod {
    Auto,
    Maximum,
    Quality,
    Optimize,
}

#[derive(Clone, Copy, Debug)]
pub enum MergeFormat {
    Pdf,
    Docx,
}

#[derive(Debug)]
pub struct Output {
    pub path: PathBuf,
    pub warnings: Vec<String>,
}

pub struct PagePreview {
    pub pages: usize,
    pub image: image::RgbImage,
}

#[derive(Debug)]
pub struct Compression {
    pub output: Option<PathBuf>,
    pub before: u64,
    pub after: u64,
    pub warnings: Vec<String>,
}

#[derive(Debug)]
pub struct Convert<'a> {
    pub target: &'a str,
    pub source: Option<&'a str>,
    pub family: Option<Family>,
    pub folder: &'a Folder,
    pub sample: bool,
}

#[derive(Debug, Default)]
pub struct ExportProgress {
    identity: Option<ExportIdentity>,
    pages: BTreeMap<usize, (PathBuf, FileRevision)>,
}

#[derive(Debug, PartialEq, Eq)]
struct ExportIdentity {
    source: PathBuf,
    stamp: FileRevision,
    directory: PathBuf,
    extension: &'static str,
    route: Route,
}

fn input(path: &Path) -> io::Result<PathBuf> {
    let path = std::path::absolute(path)?;
    if !fs::metadata(&path)?.is_file() {
        return Err(io::Error::other(format!(
            "Ожидался файл «{}»",
            path.display()
        )));
    }
    Ok(path)
}

fn directory(source: &Path, output: &Folder) -> io::Result<PathBuf> {
    let parent = source
        .parent()
        .ok_or_else(|| io::Error::other("У файла нет родительской папки"))?;
    let directory = match output {
        Folder::Beside => parent.to_owned(),
        Folder::Converted => parent.join("Конвертированные"),
        Folder::Custom(folder) => std::path::absolute(folder)?,
    };
    fs::create_dir_all(&directory)?;
    Ok(directory)
}

fn output_name(source: &Path, suffix: &str, extension: &str) -> OsString {
    let mut name = source.file_stem().unwrap_or_default().to_owned();
    name.push(suffix);
    name.push(".");
    name.push(extension);
    name
}

fn publish(candidate: &Path, target: &Path, number_collisions: bool) -> io::Result<PathBuf> {
    for number in 0..=10_000 {
        let destination = if number == 0 {
            target.to_owned()
        } else {
            numbered(target, number)
        };
        match move_new(candidate, &destination) {
            Ok(()) => return Ok(destination),
            Err(error)
                if number_collisions
                    && (error.kind() == io::ErrorKind::AlreadyExists
                        || occupied(&destination)?) => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        target.display().to_string(),
    ))
}

fn validate_output(path: &Path, allow_empty: bool) -> io::Result<u64> {
    let metadata = fs::symlink_metadata(path).map_err(|error| {
        io::Error::other(format!("Движок не создал «{}»: {error}", path.display()))
    })?;
    if !metadata.is_file() || (!allow_empty && metadata.len() == 0) {
        return Err(io::Error::other(format!(
            "Движок вернул некорректный файл «{}»",
            path.display()
        )));
    }
    Ok(metadata.len())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRevision {
    size: u64,
    modified: std::time::SystemTime,
    created: Option<std::time::SystemTime>,
}

pub fn file_revision(path: &Path) -> io::Result<FileRevision> {
    let metadata = fs::metadata(path)?;
    Ok(FileRevision {
        size: metadata.len(),
        modified: metadata.modified()?,
        created: metadata.created().ok(),
    })
}

fn check_stamp(path: &Path, expected: &FileRevision) -> io::Result<()> {
    if &file_revision(path)? != expected {
        return Err(io::Error::other(format!(
            "Исходник «{}» изменился во время операции",
            path.display()
        )));
    }
    Ok(())
}

fn os(value: impl AsRef<OsStr>) -> OsString {
    value.as_ref().to_owned()
}

impl Craft {
    pub fn preview_page(
        &self,
        source: &Path,
        page: usize,
        workspace: &Path,
        cancelled: &impl Fn() -> bool,
    ) -> io::Result<PagePreview> {
        self.with_preview_pdf(
            source,
            workspace,
            cancelled,
            |pdf, scratch, pages, check| {
                if page >= pages {
                    return Err(io::Error::other("Страницы с таким номером нет"));
                }
                let image = self
                    .render_preview(pdf, scratch, page, 55, cancelled)?
                    .thumbnail(480, 620)
                    .to_rgb8();
                check()?;
                Ok(PagePreview { pages, image })
            },
        )
    }

    pub fn visit_thumbnails(
        &self,
        source: &Path,
        workspace: &Path,
        cancelled: &impl Fn() -> bool,
        mut visit: impl FnMut(usize, image::RgbImage) -> io::Result<()>,
    ) -> io::Result<()> {
        self.with_preview_pdf(
            source,
            workspace,
            cancelled,
            |pdf, scratch, pages, check| {
                for page in 0..pages {
                    checkpoint(cancelled)?;
                    let image = self
                        .render_preview(pdf, scratch, page, 36, cancelled)?
                        .thumbnail(72, 88)
                        .to_rgb8();
                    check()?;
                    visit(page, image)?;
                }
                Ok(())
            },
        )
    }

    fn with_preview_pdf<T>(
        &self,
        source: &Path,
        workspace: &Path,
        cancelled: &impl Fn() -> bool,
        visit: impl FnOnce(&Path, &Scratch, usize, &dyn Fn() -> io::Result<()>) -> io::Result<T>,
    ) -> io::Result<T> {
        let source = input(source)?;
        let original = file_revision(&source)?;
        if self.installed(Engine::Pdf)?.is_none() {
            return Err(io::Error::other(
                "Установите PdfCraft, чтобы просматривать страницы",
            ));
        }
        let scratch = Scratch::new(workspace)?;
        let pdf = match formats::for_path(&source) {
            Some("PDF") => source.clone(),
            Some("DOCX") if self.installed(Engine::Word)?.is_some() => {
                let pdf = scratch.path().join("preview.pdf");
                self.whole(Engine::Word, &source, &pdf, cancelled)?;
                validate_output(&pdf, false)?;
                pdf
            }
            Some("DOCX") => {
                return Err(io::Error::other(
                    "Установите WordCraft, чтобы просматривать DOCX",
                ));
            }
            _ => return Err(io::Error::other("Предпросмотр доступен для PDF и DOCX")),
        };
        let pages = self.page_count(Engine::Pdf, &pdf, cancelled)?;
        let check = || check_stamp(&source, &original);
        visit(&pdf, &scratch, pages, &check)
    }

    fn render_preview(
        &self,
        pdf: &Path,
        scratch: &Scratch,
        page: usize,
        dpi: u16,
        cancelled: &impl Fn() -> bool,
    ) -> io::Result<image::DynamicImage> {
        let path = scratch.path().join("preview.png");
        let args = [
            os("render"),
            os(pdf),
            os("--page"),
            os((page + 1).to_string()),
            os("--dpi"),
            os(dpi.to_string()),
            os("--out"),
            os(&path),
        ];
        self.run(Engine::Pdf, &args, cancelled)?;
        checkpoint(cancelled)?;
        let mut reader = image::ImageReader::open(&path)?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        limits.max_alloc = Some(128 * 1024 * 1024);
        reader.limits(limits);
        let image = reader.decode().map_err(io::Error::other)?;
        fs::remove_file(path)?;
        Ok(image)
    }

    fn run(
        &self,
        engine: Engine,
        args: &[OsString],
        cancelled: &impl Fn() -> bool,
    ) -> io::Result<process::Report> {
        process::run(&self.ensure(engine, cancelled)?, args, cancelled)
    }

    fn whole(
        &self,
        engine: Engine,
        source: &Path,
        target: &Path,
        cancelled: &impl Fn() -> bool,
    ) -> io::Result<Vec<String>> {
        if engine == Engine::Pdf {
            return self.export_docx(source, target, cancelled);
        }
        let mut args = vec![os("convert"), os(source), os(target)];
        if engine == Engine::Vector {
            args.insert(0, os("--safe-mode"));
        }
        if engine == Engine::Word && formats::for_path(target) == Some("PDF") {
            args.push(os("--strict"));
        }
        Ok(self.run(engine, &args, cancelled)?.warnings())
    }

    fn export_docx(
        &self,
        source: &Path,
        target: &Path,
        cancelled: &impl Fn() -> bool,
    ) -> io::Result<Vec<String>> {
        let directory = target.parent().unwrap();
        let report = self.pdf_script(
            source,
            directory,
            &[
                json!({"tool": "doc_info", "args": {"doc": 1}}),
                json!({"tool": "doc_export_office", "args": {"doc": 1, "path": target}}),
            ],
            cancelled,
        )?;
        let mut warnings = report.warnings();
        let data: Value = serde_json::from_slice(&report.stdout)?;
        let export = &data["steps"][2]["result"][0];
        if export["truncated"].as_bool() == Some(true) {
            warnings.push(format!(
                "При экспорте PDF часть содержимого пропущена на страницах {}.",
                export["truncated_pages"]
            ));
        }
        if let Some(font) = common_font(&data["steps"][1]["result"][0]["fonts"]) {
            let scratch = Scratch::new(directory)?;
            let fixed = scratch.path().join("font-restored.docx");
            let args = [
                os("run"),
                os("--file"),
                os(target),
                os("--cmd"),
                os("select.all"),
                os("--cmd"),
                os(format!("format.font={}", json!({"name": font}))),
                os("--save"),
                os(&fixed),
            ];
            match self.run(Engine::Word, &args, cancelled).and_then(|report| {
                validate_output(&fixed, false)?;
                fs::rename(&fixed, target)?;
                Ok(report)
            }) {
                Ok(report) => warnings.extend(report.warnings()),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => return Err(error),
                Err(error) => {
                    warnings.push(format!("Не удалось восстановить шрифт «{font}»: {error}"))
                }
            }
        }
        Ok(warnings)
    }

    fn pdf_script(
        &self,
        source: &Path,
        directory: &Path,
        steps: &[Value],
        cancelled: &impl Fn() -> bool,
    ) -> io::Result<process::Report> {
        let mut script = vec![json!({"tool": "doc_open", "args": {"path": source}})];
        script.extend_from_slice(steps);
        let path = directory.join("steps.json");
        fs::write(&path, serde_json::to_vec(&script)?)?;
        self.run(
            Engine::Pdf,
            &[os("run"), os("--script"), os(path), os("--report")],
            cancelled,
        )
    }

    pub fn page_count(
        &self,
        engine: Engine,
        source: &Path,
        cancelled: &impl Fn() -> bool,
    ) -> io::Result<usize> {
        let source = input(source)?;
        let mut args = vec![os("info"), os(source)];
        if engine == Engine::Vector {
            args.insert(0, os("--safe-mode"));
        }
        let report = self.run(engine, &args, cancelled)?;
        let data: Value = serde_json::from_slice(&report.stdout)?;
        let value = match engine {
            Engine::Deck => &data["slides"],
            Engine::Vector => &data["artboards"],
            _ => data.get("pages").unwrap_or(&data["page_count"]),
        };
        value
            .as_array()
            .map(Vec::len)
            .or_else(|| value.as_u64().and_then(|count| usize::try_from(count).ok()))
            .filter(|&count| count > 0)
            .ok_or_else(|| {
                io::Error::other(format!("{}: неизвестный формат ответа info", engine.name()))
            })
    }

    fn render(
        &self,
        engine: Engine,
        source: &Path,
        target: &Path,
        index: usize,
        cancelled: &impl Fn() -> bool,
    ) -> io::Result<Vec<String>> {
        let one_based = os((index + 1).to_string());
        let args = match engine {
            Engine::Word => vec![
                os("render"),
                os(source),
                os(target),
                os("--page"),
                one_based,
                os("--strict"),
            ],
            Engine::Deck => vec![
                os("render"),
                os(source),
                os("--slide"),
                os(index.to_string()),
                os(target),
            ],
            Engine::Pdf => vec![
                os("render"),
                os(source),
                os("--page"),
                one_based,
                os("--dpi"),
                os("144"),
                os("--out"),
                os(target),
            ],
            Engine::Vector => vec![
                os("--safe-mode"),
                os("convert"),
                os(source),
                os(target),
                os("--artboard"),
                os(index.to_string()),
            ],
            _ => return Err(io::Error::other("Движок не поддерживает экспорт страниц")),
        };
        Ok(self.run(engine, &args, cancelled)?.warnings())
    }

    pub fn convert(
        &self,
        source: &Path,
        options: &Convert<'_>,
        cancelled: &impl Fn() -> bool,
        output: impl FnMut(Output),
    ) -> io::Result<()> {
        self.resume_conversion(
            source,
            options,
            &mut ExportProgress::default(),
            cancelled,
            output,
        )
    }

    pub fn resume_conversion(
        &self,
        source: &Path,
        options: &Convert<'_>,
        progress: &mut ExportProgress,
        cancelled: &impl Fn() -> bool,
        mut output: impl FnMut(Output),
    ) -> io::Result<()> {
        let source = input(source)?;
        let format = formats::for_path(&source)
            .ok_or_else(|| io::Error::other("Неизвестный исходный формат"))?;
        if options
            .source
            .is_some_and(|expected| !format.eq_ignore_ascii_case(expected))
        {
            return Err(io::Error::other(
                "Расширение файла не соответствует исходному формату",
            ));
        }
        let extension = formats::extension(options.target)
            .ok_or_else(|| io::Error::other("Неизвестный целевой формат"))?;
        let route = formats::route(format, options.target, options.family).ok_or_else(|| {
            io::Error::other(format!(
                "Конвертация {format} → {} недоступна",
                options.target
            ))
        })?;
        let original = file_revision(&source)?;
        let directory = directory(&source, options.folder)?;
        let identity = ExportIdentity {
            source: source.clone(),
            stamp: original.clone(),
            directory: directory.clone(),
            extension,
            route,
        };
        if progress.identity.as_ref() != Some(&identity) {
            progress.identity = Some(identity);
            progress.pages.clear();
        }
        let count = match route {
            Route::Pages(engine) => self.page_count(engine, &source, cancelled)?,
            _ => 1,
        };
        let scratch = Scratch::new(&directory)?;
        for index in 0..if options.sample { 1 } else { count } {
            checkpoint(cancelled)?;
            check_stamp(&source, &original)?;
            if progress.pages.get(&index).is_some_and(|(path, original)| {
                file_revision(path).is_ok_and(|current| &current == original)
            }) {
                continue;
            }
            let suffix = if count > 1 {
                format!("_{:04}", index + 1)
            } else {
                String::new()
            };
            let name = output_name(&source, &suffix, extension);
            let candidate = scratch.path().join(format!("output.{extension}"));
            let warnings = match route {
                Route::Convert(engine) => self.whole(engine, &source, &candidate, cancelled)?,
                Route::Text => {
                    let report = self.run(Engine::Pdf, &[os("text"), os(&source)], cancelled)?;
                    fs::write(
                        &candidate,
                        String::from_utf8_lossy(&report.stdout).as_bytes(),
                    )?;
                    report.warnings()
                }
                Route::Pages(Engine::Pdf) if matches!(extension, "webp" | "bmp") => {
                    let png = scratch.path().join("rendered.png");
                    let mut warnings = self.render(Engine::Pdf, &source, &png, index, cancelled)?;
                    warnings.extend(self.whole(Engine::Photo, &png, &candidate, cancelled)?);
                    fs::remove_file(png)?;
                    warnings
                }
                Route::Pages(engine) => {
                    self.render(engine, &source, &candidate, index, cancelled)?
                }
            };
            validate_output(&candidate, matches!(extension, "txt" | "md"))?;
            let candidate_stamp = file_revision(&candidate)?;
            check_stamp(&source, &original)?;
            checkpoint(cancelled)?;
            let path = publish(&candidate, &directory.join(name), true)?;
            progress
                .pages
                .insert(index, (path.clone(), candidate_stamp));
            output(Output { path, warnings });
        }
        Ok(())
    }

    pub fn merge(
        &self,
        sources: &[PathBuf],
        target: &Path,
        format: MergeFormat,
        pages: &[(usize, usize)],
        cancelled: &impl Fn() -> bool,
    ) -> io::Result<Output> {
        self.merge_with_revisions(sources, target, format, pages, None, cancelled)
    }

    pub fn merge_with_revisions(
        &self,
        sources: &[PathBuf],
        target: &Path,
        format: MergeFormat,
        pages: &[(usize, usize)],
        revisions: Option<&[FileRevision]>,
        cancelled: &impl Fn() -> bool,
    ) -> io::Result<Output> {
        if (pages.is_empty() && sources.len() < 2) || (!pages.is_empty() && pages.len() < 2) {
            return Err(io::Error::other(
                "Для объединения нужны два документа или две страницы",
            ));
        }
        let target = std::path::absolute(target)?;
        let expected = match format {
            MergeFormat::Pdf => "PDF",
            MergeFormat::Docx => "DOCX",
        };
        if formats::for_path(&target) != Some(expected) {
            return Err(io::Error::other(format!("Укажите расширение {expected}")));
        }
        let target_key = path_key(&target)?;
        let sources = sources
            .iter()
            .map(|p| input(p))
            .collect::<io::Result<Vec<_>>>()?;
        let stamps = sources
            .iter()
            .map(|path| file_revision(path))
            .collect::<io::Result<Vec<_>>>()?;
        if revisions.is_some_and(|expected| expected != stamps) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Состав или содержимое документов изменилось. Выберите страницы заново",
            ));
        }
        for source in &sources {
            if path_key(source)? == target_key {
                return Err(io::Error::other(
                    "Результат не может заменить исходный файл",
                ));
            }
        }
        let parent = target.parent().unwrap();
        fs::create_dir_all(parent)?;
        let scratch = Scratch::new(parent)?;
        let out = scratch
            .path()
            .join(format!("merged.{}", expected.to_ascii_lowercase()));
        let warnings = match format {
            MergeFormat::Docx => {
                if !pages.is_empty()
                    || sources
                        .iter()
                        .any(|source| formats::for_path(source) != Some("DOCX"))
                {
                    return Err(io::Error::other(
                        "Объединение в DOCX принимает только целые документы DOCX",
                    ));
                }
                let mut args = vec![os("run"), os("--file"), os(&sources[0])];
                for source in &sources[1..] {
                    args.extend([
                        os("--cmd"),
                        os("caret.docEnd={}"),
                        os("--cmd"),
                        os("insert.pageBreak={}"),
                        os("--cmd"),
                        os(format!("insert.textFromFile={}", json!({"path": source}))),
                    ]);
                }
                args.extend([os("--save"), os(&out)]);
                let mut warnings = self.run(Engine::Word, &args, cancelled)?.warnings();
                warnings.push("Проверьте колонтитулы, секции и разбивку страниц.".to_owned());
                warnings
            }
            MergeFormat::Pdf => self.merge_pdf(&sources, &out, pages, cancelled)?,
        };
        validate_output(&out, false)?;
        for (source, original) in sources.iter().zip(&stamps) {
            check_stamp(source, original)?;
        }
        checkpoint(cancelled)?;
        let path = publish(&out, &target, false)?;
        Ok(Output { path, warnings })
    }

    fn merge_pdf(
        &self,
        sources: &[PathBuf],
        output: &Path,
        pages: &[(usize, usize)],
        cancelled: &impl Fn() -> bool,
    ) -> io::Result<Vec<String>> {
        let directory = output.parent().unwrap();
        let mut pdfs = Vec::new();
        let mut warnings = Vec::new();
        for (index, source) in sources.iter().enumerate() {
            match formats::for_path(source) {
                Some("PDF") => pdfs.push(source.clone()),
                Some("DOCX") => {
                    let pdf = directory.join(format!("document-{index}.pdf"));
                    warnings.extend(self.whole(Engine::Word, source, &pdf, cancelled)?);
                    validate_output(&pdf, false)?;
                    pdfs.push(pdf);
                }
                _ => {
                    return Err(io::Error::other(
                        "Объединение в PDF принимает только PDF и DOCX",
                    ));
                }
            }
        }
        if !pages.is_empty() {
            let mut selected = Vec::new();
            for (index, &(source, page)) in pages.iter().enumerate() {
                let source = pdfs
                    .get(source)
                    .ok_or_else(|| io::Error::other("Недопустимый индекс документа"))?;
                let page = page
                    .checked_add(1)
                    .ok_or_else(|| io::Error::other("Недопустимый индекс страницы"))?;
                let part = directory.join(format!("page-{index}.pdf"));
                let args = [
                    os("extract"),
                    os(source),
                    os("--pages"),
                    os(page.to_string()),
                    os("--out"),
                    os(&part),
                ];
                warnings.extend(self.run(Engine::Pdf, &args, cancelled)?.warnings());
                validate_output(&part, false)?;
                selected.push(part);
            }
            pdfs = selected;
        }
        let mut args = vec![os("combine")];
        args.extend(pdfs.iter().map(os));
        args.extend([os("--out"), os(output)]);
        warnings.extend(self.run(Engine::Pdf, &args, cancelled)?.warnings());
        Ok(warnings)
    }

    pub fn compress(
        &self,
        source: &Path,
        folder: &Folder,
        quality: u8,
        method: PdfMethod,
        replace: bool,
        cancelled: &impl Fn() -> bool,
    ) -> io::Result<Compression> {
        let source = input(source)?;
        let format = formats::for_path(&source)
            .ok_or_else(|| io::Error::other("Неизвестный формат сжатия"))?;
        let extension = match format {
            "PDF" => "pdf",
            "JPG" | "JPEG" => "jpg",
            "WEBP" => "webp",
            "PNG" => "png",
            "TIFF" => "tiff",
            _ => {
                return Err(io::Error::other(
                    "Сжатие доступно для PDF, JPEG, WebP, PNG и TIFF",
                ));
            }
        };
        let original = file_revision(&source)?;
        if image_frames::multiple(&source, format)? {
            return Ok(Compression {
                output: None,
                before: original.size,
                after: original.size,
                warnings: vec!["Сжатие изображения с несколькими кадрами пропущено.".to_owned()],
            });
        }
        let parent = if replace {
            source.parent().unwrap().to_path_buf()
        } else {
            directory(&source, folder)?
        };
        let scratch = Scratch::new(&parent)?;
        let candidate = scratch.path().join(format!("compressed.{extension}"));
        let mut warnings = if format == "PDF" {
            self.compress_pdf(&source, &candidate, method, cancelled)?
        } else {
            if !(1..=100).contains(&quality) {
                return Err(io::Error::other(
                    "Допустимое качество изображения — от 1 до 100",
                ));
            }
            let mut args = vec![os("convert"), os(&source), os(&candidate)];
            if matches!(extension, "jpg" | "webp") {
                args.extend([os("--quality"), os(quality.to_string())]);
            }
            if extension == "tiff" {
                args.extend([os("--tiff-compression"), os("zip"), os("--tiff-layers")]);
            }
            self.run(Engine::Photo, &args, cancelled)?.warnings()
        };
        let size = validate_output(&candidate, false)?;
        check_stamp(&source, &original)?;
        checkpoint(cancelled)?;
        if size >= original.size {
            warnings.push("Файл не стал меньше. Оригинал сохранён.".to_owned());
            return Ok(Compression {
                output: None,
                before: original.size,
                after: original.size,
                warnings,
            });
        }
        let path = if replace {
            fs::rename(&candidate, &source)?;
            source
        } else {
            let original_suffix = source
                .extension()
                .and_then(OsStr::to_str)
                .unwrap_or(extension);
            publish(
                &candidate,
                &parent.join(output_name(&source, "_compressed", original_suffix)),
                true,
            )?
        };
        Ok(Compression {
            output: Some(path),
            before: original.size,
            after: size,
            warnings,
        })
    }

    fn compress_pdf(
        &self,
        source: &Path,
        output: &Path,
        method: PdfMethod,
        cancelled: &impl Fn() -> bool,
    ) -> io::Result<Vec<String>> {
        let directory = output.parent().unwrap();
        if matches!(method, PdfMethod::Quality | PdfMethod::Optimize) {
            let compression = if matches!(method, PdfMethod::Quality) {
                "zip"
            } else {
                "retain"
            };
            let options = json!({
                "tool": "doc_optimize",
                "args": {
                    "doc": 1, "path": output,
                    "color": {"downsample": false, "compression": compression},
                    "gray": {"downsample": false, "compression": compression},
                    "mono": {"downsample": false, "compression": "retain"},
                    "merge_fragments": false, "discard_thumbnails": false,
                    "discard_alternate_images": false, "remove_invalid_links": false,
                    "remove_unreferenced_dests": false,
                },
            });
            return Ok(self
                .pdf_script(source, directory, &[options], cancelled)?
                .warnings());
        }
        let batch = Scratch::new(directory)?;
        let (ppi, quality) = if matches!(method, PdfMethod::Maximum) {
            ("96", "45")
        } else {
            ("150", "60")
        };
        let args = [
            os("batch"),
            os(source),
            os("--steps"),
            os("optimize"),
            os("--out-dir"),
            os(batch.path()),
            os("--stop-on-error"),
            os("--ppi"),
            os(ppi),
            os("--quality"),
            os(quality),
        ];
        let report = self.run(Engine::Pdf, &args, cancelled)?;
        let mut files = Vec::new();
        find_pdf(batch.path(), &mut files)?;
        if files.len() != 1 {
            return Err(io::Error::other(
                "PdfCraft: не найден единственный результат оптимизации",
            ));
        }
        move_new(&files[0], output)?;
        Ok(report.warnings())
    }
}

fn find_pdf(directory: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            find_pdf(&entry.path(), files)?;
        } else if kind.is_file() && formats::for_path(&entry.path()) == Some("PDF") {
            files.push(entry.path());
        }
    }
    Ok(())
}

fn common_font(fonts: &Value) -> Option<&'static str> {
    let fonts = fonts.as_array()?;
    let family = |font: &Value| match font["name"].as_str()? {
        "Arial" | "ArialMT" | "Arial-BoldMT" | "Arial-ItalicMT" | "Arial-BoldItalicMT" => {
            Some("Arial")
        }
        "Calibri" | "Calibri-Bold" | "Calibri-Italic" | "Calibri-BoldItalic" => Some("Calibri"),
        "Times New Roman"
        | "TimesNewRomanPSMT"
        | "TimesNewRomanPS-BoldMT"
        | "TimesNewRomanPS-ItalicMT"
        | "TimesNewRomanPS-BoldItalicMT" => Some("Times New Roman"),
        _ => None,
    };
    let first = family(fonts.first()?)?;
    fonts
        .iter()
        .all(|font| family(font) == Some(first))
        .then_some(first)
}

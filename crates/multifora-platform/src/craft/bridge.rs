//! Команды ArtCraft, включая составные операции PDF.
use super::invalid_data;
use super::{CliOutput, CraftRunner};
use crate::{
    filesystem::{lexists, move_without_overwriting, ScratchDir},
    worker::Cancellation,
};
use multifora_core::{formats::Engine, merge::PageIndex, operations::PdfMethod};
use serde_json::{json, Value};
use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

macro_rules! args {
    ($($arg:expr),* $(,)?) => { vec![$(OsString::from($arg)),*] };
}

fn path_text(path: &Path) -> io::Result<&str> {
    path.to_str()
        .ok_or_else(|| invalid_data("CLI JSON requires a Unicode path"))
}
fn json_report(text: &str) -> io::Result<Value> {
    serde_json::from_str(text).map_err(|error| invalid_data(error.to_string()))
}
fn one_based(page: usize) -> io::Result<String> {
    page.checked_add(1)
        .map(|n| n.to_string())
        .ok_or_else(|| invalid_data("page number overflow"))
}

#[derive(Debug, Clone, Copy)]
pub enum CraftOperation<'a> {
    PageCount {
        input: &'a Path,
    },
    Convert {
        input: &'a Path,
    },
    Render {
        input: &'a Path,
        page: usize,
        dpi: u32,
    },
    Text {
        input: &'a Path,
    },
    Extract {
        input: &'a Path,
        pages: &'a [usize],
    },
    Merge {
        inputs: &'a [PathBuf],
        page_order: &'a [PageIndex],
    },
    ApplyFont {
        input: &'a Path,
        font_family: &'a str,
    },
    Sample,
    CompressImage {
        input: &'a Path,
        quality: Option<u8>,
    },
    CompressPdf {
        input: &'a Path,
        method: PdfMethod,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CraftResult {
    pub pages: Option<usize>,
    pub warnings: Vec<String>,
    pub font_family: Option<String>,
}

fn warning_value(value: &Value) -> Option<String> {
    match value {
        Value::Null | Value::Bool(false) => None,
        Value::String(s) if s.is_empty() => None,
        Value::Array(a) if a.is_empty() => None,
        Value::Object(o) if o.is_empty() => None,
        Value::Number(n) if n.as_f64() == Some(0.0) => None,
        Value::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}

fn warnings(output: &CliOutput) -> CraftResult {
    let mut result = CraftResult::default();
    if output.stderr.to_lowercase().contains("warning") {
        result.warnings.push(output.stderr.trim().into());
    }
    if let Ok(report) = serde_json::from_str::<Value>(&output.stdout) {
        for key in ["warnings", "importWarnings", "diagnostics"] {
            if let Some(values) = report[key].as_array() {
                result
                    .warnings
                    .extend(values.iter().filter_map(warning_value));
            } else if let Some(value) = warning_value(&report[key]) {
                result.warnings.push(value);
            }
        }
    }
    result
}

fn font_family(name: &str) -> Option<&'static str> {
    match name {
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
    }
}

pub struct CraftBridge<R> {
    pub runner: R,
    pub timeout: Duration,
}

impl<R: CraftRunner> CraftBridge<R> {
    pub fn new(runner: R) -> Self {
        Self {
            runner,
            timeout: Duration::from_secs(900),
        }
    }

    fn run(
        &mut self,
        engine: Engine,
        args: Vec<OsString>,
        cancel: &Cancellation,
    ) -> io::Result<CliOutput> {
        cancel.checkpoint()?;
        let output = self.runner.run(engine, &args, self.timeout, cancel)?;
        cancel.checkpoint()?;
        Ok(output)
    }

    pub fn page_count(
        &mut self,
        engine: Engine,
        input: &Path,
        cancel: &Cancellation,
    ) -> io::Result<usize> {
        let input = fs::canonicalize(input)?;
        let command = if engine == Engine::VectorCraft {
            args!["--safe-mode", "info", input]
        } else {
            args!["info", input]
        };
        let report = json_report(&self.run(engine, command, cancel)?.stdout)?;
        let count = match engine {
            Engine::VectorCraft => report["artboards"].as_array().map(Vec::len),
            Engine::DeckCraft => count_value(&report["slides"]),
            Engine::WordCraft | Engine::PdfCraft => {
                count_value(report.get("pages").unwrap_or(&report["page_count"]))
            }
            _ => None,
        };
        count
            .filter(|n| *n > 0)
            .ok_or_else(|| invalid_data(format!("{}: неизвестный формат ответа info", engine.id())))
    }

    /// Целевой путь должен быть свободен. CLI пишет во временный каталог
    /// на том же томе. При отмене, ошибке или пустом результате файл
    /// по целевому пути не появляется.
    pub fn produce(
        &mut self,
        engine: Engine,
        operation: CraftOperation<'_>,
        destination: &Path,
        cancel: &Cancellation,
    ) -> io::Result<CraftResult> {
        cancel.checkpoint()?;
        let destination = crate::paths::absolute_path(destination)?;
        if lexists(&destination)? {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("Файл уже существует: {}", destination.display()),
            ));
        }
        let parent = destination
            .parent()
            .ok_or_else(|| invalid_data("output parent missing"))?;
        let name = destination
            .file_name()
            .ok_or_else(|| invalid_data("output name missing"))?;
        let scratch = ScratchDir::new(parent)?;
        let candidate = scratch.path().join(name);
        let result = self.dispatch(engine, operation, &candidate, cancel)?;
        let metadata = fs::symlink_metadata(&candidate)?;
        let extension = candidate
            .extension()
            .and_then(|x| x.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let allow_empty = matches!(
            operation,
            CraftOperation::Convert { .. } | CraftOperation::Text { .. }
        ) && matches!(extension.as_str(), "txt" | "md");
        if !metadata.file_type().is_file() || (!allow_empty && metadata.len() == 0) {
            return Err(invalid_data(format!(
                "{}: выходной файл не создан",
                engine.id()
            )));
        }
        cancel.checkpoint()?;
        move_without_overwriting(&candidate, &destination)?;
        Ok(result)
    }

    fn pdf_script(
        &mut self,
        source: &Path,
        directory: &Path,
        commands: &[(&str, Value)],
        cancel: &Cancellation,
    ) -> io::Result<CliOutput> {
        let mut steps = vec![json!({"tool":"doc_open","args":{"path":path_text(source)?}})];
        for (tool, options) in commands {
            let mut args = options
                .as_object()
                .cloned()
                .ok_or_else(|| invalid_data("PDF options must be an object"))?;
            args.insert("doc".into(), json!(1));
            steps.push(json!({"tool":tool,"args":args}));
        }
        let scratch = ScratchDir::new(directory)?;
        let script = scratch.path().join("steps.json");
        fs::write(
            &script,
            serde_json::to_vec(&steps).map_err(|e| invalid_data(e.to_string()))?,
        )?;
        self.run(
            Engine::PdfCraft,
            args!["run", "--script", script, "--report"],
            cancel,
        )
    }

    fn pdf_docx(
        &mut self,
        source: &Path,
        output: &Path,
        cancel: &Cancellation,
    ) -> io::Result<CraftResult> {
        let response = self.pdf_script(
            source,
            output.parent().expect("staged output"),
            &[
                ("doc_info", json!({})),
                ("doc_export_office", json!({"path":path_text(output)?})),
            ],
            cancel,
        )?;
        let report = json_report(&response.stdout)?;
        let steps = report["steps"]
            .as_array()
            .ok_or_else(|| invalid_data("PdfCraft: отсутствуют шаги отчёта"))?;
        let exported = steps
            .last()
            .and_then(|s| s["result"].as_array())
            .and_then(|a| a.first())
            .ok_or_else(|| invalid_data("PdfCraft: отсутствует результат экспорта"))?;
        let mut result = warnings(&CliOutput {
            stdout: exported.to_string(),
            stderr: response.stderr,
        });
        if exported["truncated"].as_bool() == Some(true) {
            let pages = exported["truncated_pages"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(warning_value)
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();
            result.warnings.push(format!(
                "При экспорте PDF часть содержимого пропущена на страницах {pages}."
            ));
        }
        let fonts = steps
            .get(1)
            .and_then(|s| s["result"].as_array())
            .and_then(|a| a.first())
            .and_then(|v| v["fonts"].as_array());
        if let Some(fonts) = fonts {
            let families = fonts
                .iter()
                .map(|font| font["name"].as_str().and_then(font_family))
                .collect::<std::collections::HashSet<_>>();
            if families.len() == 1 {
                result.font_family = families.into_iter().next().flatten().map(str::to_owned);
            }
        }
        Ok(result)
    }

    fn pdf_compress(
        &mut self,
        input: &Path,
        output: &Path,
        method: PdfMethod,
        cancel: &Cancellation,
    ) -> io::Result<CraftResult> {
        if matches!(method, PdfMethod::Quality | PdfMethod::Optimize) {
            let compression = if method == PdfMethod::Quality {
                "zip"
            } else {
                "retain"
            };
            let options = json!({
                "path":path_text(output)?,
                "color":{"downsample":false,"compression":compression},
                "gray":{"downsample":false,"compression":compression},
                "mono":{"downsample":false,"compression":"retain"},
                "merge_fragments":false,"discard_thumbnails":false,"discard_alternate_images":false,
                "remove_invalid_links":false,"remove_unreferenced_dests":false
            });
            return self
                .pdf_script(
                    input,
                    output.parent().expect("staged output"),
                    &[("doc_optimize", options)],
                    cancel,
                )
                .map(|r| warnings(&r));
        }
        let scratch = ScratchDir::new(output.parent().expect("staged output"))?;
        let (ppi, quality) = if method == PdfMethod::Max {
            ("96", "45")
        } else {
            ("150", "60")
        };
        self.run(
            Engine::PdfCraft,
            args![
                "batch",
                input,
                "--steps",
                "optimize",
                "--out-dir",
                scratch.path(),
                "--stop-on-error",
                "--ppi",
                ppi,
                "--quality",
                quality
            ],
            cancel,
        )?;
        let mut pending = vec![scratch.path().to_owned()];
        let mut files = Vec::new();
        while let Some(dir) = pending.pop() {
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                let kind = entry.file_type()?;
                if kind.is_dir() {
                    pending.push(entry.path());
                } else if kind.is_file()
                    && entry
                        .path()
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
                {
                    files.push(entry.path());
                }
            }
        }
        if files.len() != 1 {
            return Err(invalid_data(
                "PdfCraft: не найден единственный результат оптимизации",
            ));
        }
        fs::copy(&files[0], output)?;
        Ok(CraftResult::default())
    }

    fn merge(
        &mut self,
        engine: Engine,
        inputs: &[PathBuf],
        order: &[PageIndex],
        output: &Path,
        cancel: &Cancellation,
    ) -> io::Result<CraftResult> {
        let inputs = inputs
            .iter()
            .map(fs::canonicalize)
            .collect::<io::Result<Vec<_>>>()?;
        let first = inputs
            .first()
            .ok_or_else(|| invalid_data("Нет документов для объединения"))?;
        if engine == Engine::WordCraft {
            if !order.is_empty() {
                return Err(invalid_data(
                    "DOCX: порядок отдельных страниц не поддерживается",
                ));
            }
            let mut command = args!["run", "--file", first.as_path()];
            for input in &inputs[1..] {
                command.extend(args![
                    "--cmd",
                    "caret.docEnd={}",
                    "--cmd",
                    "insert.pageBreak={}",
                    "--cmd",
                    format!("insert.textFromFile={}", json!({"path":path_text(input)?}))
                ]);
            }
            command.extend(args!["--save", output]);
            self.run(engine, command, cancel)?;
            return Ok(CraftResult {
                warnings: vec!["Проверьте колонтитулы, секции и разбивку страниц.".into()],
                ..CraftResult::default()
            });
        }
        if engine != Engine::PdfCraft {
            return Err(invalid_data("Неподдерживаемый движок объединения"));
        }
        let scratch = ScratchDir::new(output.parent().expect("staged output"))?;
        let paths = if order.is_empty() {
            inputs
        } else {
            let mut chunks = Vec::new();
            for (index, (source, page)) in order.iter().enumerate() {
                let source = inputs
                    .get(*source)
                    .ok_or_else(|| invalid_data("Неверный индекс документа"))?;
                let part = scratch.path().join(format!("{index}.pdf"));
                self.run(
                    engine,
                    args![
                        "extract",
                        source.as_path(),
                        "--pages",
                        one_based(*page)?,
                        "--out",
                        part.as_path()
                    ],
                    cancel,
                )?;
                chunks.push(part);
            }
            chunks
        };
        if paths.len() == 1 {
            fs::copy(&paths[0], output)?;
            return Ok(CraftResult::default());
        }
        let mut command = args!["combine"];
        command.extend(paths.into_iter().map(OsString::from));
        command.extend(args!["--out", output]);
        self.run(engine, command, cancel).map(|r| warnings(&r))
    }

    fn dispatch(
        &mut self,
        engine: Engine,
        operation: CraftOperation<'_>,
        output: &Path,
        cancel: &Cancellation,
    ) -> io::Result<CraftResult> {
        use CraftOperation::*;
        use Engine::*;
        let extension = output
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let command = match operation {
            Convert { input } => {
                let input = fs::canonicalize(input)?;
                match engine {
                    VectorCraft => args!["--safe-mode", "convert", input, output],
                    WordCraft if extension == "pdf" => args!["convert", input, output, "--strict"],
                    PhotoCraft if extension == "ico" => args![
                        "run",
                        input,
                        "--cmd",
                        "file.automate.fitImage",
                        "--params",
                        r#"{"width":256,"height":256,"dontEnlarge":true}"#,
                        "--out",
                        output
                    ],
                    WordCraft | DeckCraft | GridCraft | PhotoCraft => {
                        args!["convert", input, output]
                    }
                    PdfCraft if extension == "docx" => {
                        return self.pdf_docx(&input, output, cancel)
                    }
                    _ => return Err(invalid_data("Неподдерживаемая конвертация CLI")),
                }
            }
            Render { input, page, dpi } => {
                let input = fs::canonicalize(input)?;
                match engine {
                    VectorCraft => args![
                        "--safe-mode",
                        "convert",
                        input,
                        output,
                        "--artboard",
                        page.to_string()
                    ],
                    WordCraft => args![
                        "render",
                        input,
                        output,
                        "--page",
                        one_based(page)?,
                        "--strict"
                    ],
                    DeckCraft => args!["render", input, "--slide", page.to_string(), output],
                    PdfCraft => args![
                        "render",
                        input,
                        "--page",
                        one_based(page)?,
                        "--dpi",
                        dpi.to_string(),
                        "--out",
                        output
                    ],
                    _ => return Err(invalid_data("Неподдерживаемый экспорт страниц")),
                }
            }
            Text { input } if engine == PdfCraft => {
                let input = fs::canonicalize(input)?;
                let response = self.run(engine, args!["text", input], cancel)?;
                fs::write(output, response.stdout.as_bytes())?;
                return Ok(warnings(&CliOutput {
                    stdout: String::new(),
                    stderr: response.stderr,
                }));
            }
            Extract { input, pages } if engine == PdfCraft => {
                let input = fs::canonicalize(input)?;
                let pages = pages
                    .iter()
                    .map(|page| one_based(*page))
                    .collect::<io::Result<Vec<_>>>()?
                    .join(",");
                args!["extract", input, "--pages", pages, "--out", output]
            }
            Merge { inputs, page_order } => {
                return self.merge(engine, inputs, page_order, output, cancel)
            }
            ApplyFont { input, font_family } if engine == WordCraft => {
                let input = fs::canonicalize(input)?;
                args![
                    "run",
                    "--file",
                    input,
                    "--cmd",
                    "select.all",
                    "--cmd",
                    format!("format.font={}", json!({"name":font_family})),
                    "--save",
                    output
                ]
            }
            Sample if engine == DeckCraft => args!["run", "--sample", "--save", output],
            CompressImage { input, quality } if engine == PhotoCraft => {
                let input = fs::canonicalize(input)?;
                let mut command = args!["convert", input, output];
                if let Some(quality) = quality {
                    command.extend(args!["--quality", quality.to_string()]);
                }
                if matches!(extension.as_str(), "tif" | "tiff") {
                    command.extend(args!["--tiff-compression", "zip", "--tiff-layers"]);
                }
                command
            }
            CompressPdf { input, method } if engine == PdfCraft => {
                return self.pdf_compress(&fs::canonicalize(input)?, output, method, cancel)
            }
            _ => {
                return Err(invalid_data(format!(
                    "{}: операция не поддерживается",
                    engine.id()
                )))
            }
        };
        self.run(engine, command, cancel).map(|r| warnings(&r))
    }
}

fn count_value(value: &Value) -> Option<usize> {
    value
        .as_array()
        .map(Vec::len)
        .or_else(|| value.as_u64().and_then(|n| usize::try_from(n).ok()))
}

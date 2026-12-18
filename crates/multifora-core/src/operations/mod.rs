//! Типизированные запросы, ход выполнения и результаты операций.

pub mod merge;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use crate::{
    files::{FileItem, OperationFile},
    formats::{Category, CompressionKind, Format},
};
use merge::{FileStamp, MergeRequest};

/// Снимок источника и уже опубликованных страниц для продолжения экспорта.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageExportProgress {
    pub source: PathBuf,
    pub source_stamp: FileStamp,
    pub pages: Vec<(usize, PathBuf, FileStamp)>,
}

/// Исходные пути и запрошенные новые имена в порядке обработки.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameRequest {
    pub pairs: Vec<(PathBuf, String)>,
}

impl RenameRequest {
    /// Создаёт запрос для указанных путей в порядке их передачи.
    pub fn for_retry(&self, paths: &[PathBuf]) -> Self {
        let names: HashMap<_, _> = self.pairs.iter().map(|(p, n)| (p, n)).collect();
        Self {
            pairs: paths
                .iter()
                .filter_map(|path| names.get(path).map(|name| (path.clone(), (*name).clone())))
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConversionOutputMode {
    Ask,
    Alongside,
    SourceSubfolder,
    Custom,
}

impl ConversionOutputMode {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Alongside => "alongside",
            Self::SourceSubfolder => "source_subfolder",
            Self::Custom => "custom",
        }
    }

    pub fn directory(self, source: &Path, custom: &Path) -> PathBuf {
        match self {
            Self::Custom if !custom.as_os_str().is_empty() => custom.to_owned(),
            Self::Alongside => source.to_owned(),
            _ => source.join("Конвертированные"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageOutputMode {
    Replace,
    Alongside,
    Custom,
}

impl ImageOutputMode {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Replace => "replace",
            Self::Alongside => "alongside",
            Self::Custom => "custom",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PdfMethod {
    Auto,
    Max,
    Quality,
    Optimize,
}

impl PdfMethod {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Max => "max",
            Self::Quality => "quality",
            Self::Optimize => "optimize",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversionRequest {
    pub conversion_type: Category,
    pub target_format: Format,
    pub output_mode: ConversionOutputMode,
    pub output_dir: PathBuf,
    pub sample: bool,
    pub source_format: Option<Format>,
    pub page_exports: Vec<PageExportProgress>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompressionRequest {
    pub level: u8,
    pub compression_type: CompressionKind,
    pub pdf_method: PdfMethod,
    pub replace_pdf: bool,
    pub image_output_mode: ImageOutputMode,
    pub image_output_dir: PathBuf,
    pub pdf_output_dir: PathBuf,
}

/// Параметры операции, передаваемые фоновому исполнителю.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OperationRequest {
    Rename(RenameRequest),
    Convert(ConversionRequest),
    Compress(CompressionRequest),
    Merge(MergeRequest),
}

impl OperationRequest {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Rename(_) => "rename",
            Self::Convert(_) => "convert",
            Self::Compress(_) => "compress",
            Self::Merge(_) => "merge",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationIssue {
    pub message: String,
    pub path: Option<PathBuf>,
    pub name: Option<String>,
    pub explanation: Option<String>,
    pub retryable: Option<bool>,
    pub page_export: Option<PageExportProgress>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompressionSize {
    pub path: PathBuf,
    pub before: u64,
    pub after: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Cancelled,
    Partial,
    Failed,
    Warning,
    Success,
}

impl Outcome {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Cancelled => "cancelled",
            Self::Partial => "partial",
            Self::Failed => "failed",
            Self::Warning => "warning",
            Self::Success => "success",
        }
    }
}

/// Изменения файлов, замечания и статистика выполненной операции.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct OperationResult {
    pub new_files: Vec<FileItem>,
    pub updated_files: Vec<(OperationFile, PathBuf)>,
    pub errors: Vec<OperationIssue>,
    pub warnings: Vec<OperationIssue>,
    pub cancelled: bool,
    pub compression_sizes: Vec<CompressionSize>,
}

impl OperationResult {
    /// Сводит результат к одному статусу. Отмена имеет приоритет.
    pub fn outcome(&self) -> Outcome {
        if self.cancelled {
            Outcome::Cancelled
        } else if !self.errors.is_empty() {
            if self.new_files.is_empty() && self.updated_files.is_empty() {
                Outcome::Failed
            } else {
                Outcome::Partial
            }
        } else if !self.warnings.is_empty() {
            Outcome::Warning
        } else {
            Outcome::Success
        }
    }
}

pub fn converted_name(name: &str, extension: &str) -> String {
    if extension.is_empty() {
        name.to_owned()
    } else {
        format!("{}{extension}", crate::templates::split_name(name).0)
    }
}

pub fn compressed_name(name: &str, extension: &str) -> String {
    let dot = if extension.is_empty() || extension.starts_with('.') {
        ""
    } else {
        "."
    };
    format!(
        "{}_compressed{dot}{extension}",
        crate::templates::split_name(name).0
    )
}

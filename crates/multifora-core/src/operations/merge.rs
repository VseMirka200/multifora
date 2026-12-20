//! Порядок входных документов и страниц, допустимые форматы результата.

use std::{
    error::Error,
    fmt,
    path::{Path, PathBuf},
};

use crate::formats::{supports_merge, Format};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStamp {
    pub device: u64,
    pub inode: u128,
    pub size: u64,
    pub modified_ns: i128,
}

/// Индексы документа и страницы с отсчётом от нуля.
pub type PageIndex = (usize, usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeFormat {
    Docx,
    Pdf,
}

impl MergeFormat {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Docx => "docx",
            Self::Pdf => "pdf",
        }
    }

    fn from_path(path: &Path) -> Option<Self> {
        match Format::from_path(path)? {
            Format::Docx => Some(Self::Docx),
            Format::Pdf => Some(Self::Pdf),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeRequest {
    pub output_format: MergeFormat,
    pub output_path: PathBuf,
    pub page_order: Vec<PageIndex>,
    pub source_stamps: Vec<FileStamp>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergePlan {
    pub paths: Vec<PathBuf>,
    pub source_stamps: Vec<FileStamp>,
    pub page_order: Vec<PageIndex>,
    pub output_formats: Vec<MergeFormat>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsupportedMergeOutput(pub PathBuf);

impl fmt::Display for UnsupportedMergeOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Формат файла {} не подходит для выбранных документов и страниц",
            self.0.display()
        )
    }
}

impl Error for UnsupportedMergeOutput {}

impl MergePlan {
    /// Использует формат из расширения выходного пути и переносит в запрос
    /// выбранный порядок страниц и снимки входных файлов.
    ///
    /// # Ошибки
    ///
    /// Возвращает [`UnsupportedMergeOutput`], если расширение не подходит для плана.
    pub fn request(&self, output_path: PathBuf) -> Result<MergeRequest, UnsupportedMergeOutput> {
        let output_format = MergeFormat::from_path(&output_path)
            .filter(|format| self.output_formats.contains(format));
        let Some(output_format) = output_format else {
            return Err(UnsupportedMergeOutput(output_path));
        };
        Ok(MergeRequest {
            output_format,
            output_path,
            page_order: self.page_order.clone(),
            source_stamps: self.source_stamps.clone(),
        })
    }
}

/// Исполнитель проверяет снимки документов и доступность указанных страниц.
pub fn plan_merge(
    paths: &[PathBuf],
    page_order: &[PageIndex],
    source_stamps: &[FileStamp],
) -> Option<MergePlan> {
    if paths.len() < 2 || !paths.iter().all(|p| supports_merge(p)) {
        return None;
    }
    let output_formats =
        if page_order.is_empty() && paths.iter().all(|p| Format::Docx.matches_path(p)) {
            vec![MergeFormat::Docx, MergeFormat::Pdf]
        } else {
            vec![MergeFormat::Pdf]
        };
    Some(MergePlan {
        paths: paths.to_vec(),
        source_stamps: source_stamps.to_vec(),
        page_order: page_order.to_vec(),
        output_formats,
    })
}

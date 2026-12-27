//! Правила выбора строк, снимок запроса и проверка подтверждённых исходников.

use multifora_core::{
    files::{
        formats::{route, supports_merge, Category, CompressionKind, Format},
        OperationFile,
    },
    operations::{
        merge::{plan_merge, MergePlan, PageIndex},
        CompressionRequest, ConversionOutputMode, ConversionRequest, ImageOutputMode,
        OperationRequest,
    },
    queue::QueueId,
};
use multifora_platform::filesystem::metadata::{file_stamp, path_identity, PathIdentity};
use std::{io, path::Path, sync::Arc};

use super::super::{invalid, Controller};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Eligibility {
    Convert {
        category: Category,
        source: Option<Format>,
        target: Format,
    },
    Compress(CompressionKind),
}

impl Eligibility {
    fn conversion(req: &ConversionRequest) -> Self {
        Self::Convert {
            category: req.conversion_type,
            source: req.source_format,
            target: req.target_format,
        }
    }
}

pub(in crate::controller) struct EligibleRows {
    selection: Arc<[QueueId]>,
    rule: Eligibility,
    rows: Arc<[QueueId]>,
}

pub struct PreparedOperation {
    pub request: OperationRequest,
    pub files: Vec<OperationFile>,
    pub hidden_checked: usize,
}

pub struct ConfirmedOperation {
    pub(super) prepared: PreparedOperation,
    pub(super) sources: SourceRevisions,
}

pub(super) enum SourceRevisions {
    None,
    Rename(Vec<(std::path::PathBuf, PathIdentity)>),
    Replace(Vec<(std::path::PathBuf, multifora_core::merge::FileStamp)>),
}

impl ConfirmedOperation {
    pub fn capture(prepared: PreparedOperation) -> io::Result<Self> {
        let paths = prepared.files.iter().map(|file| &file.path);
        let sources = match &prepared.request {
            OperationRequest::Rename(_) => SourceRevisions::Rename(
                paths
                    .map(|path| Ok((path.clone(), path_identity(path)?)))
                    .collect::<io::Result<_>>()?,
            ),
            OperationRequest::Compress(req) if req.replaces_source() => SourceRevisions::Replace(
                paths
                    .map(|path| Ok((path.clone(), file_stamp(path)?)))
                    .collect::<io::Result<_>>()?,
            ),
            _ => SourceRevisions::None,
        };
        Ok(Self { prepared, sources })
    }

    pub fn hidden_checked(&self) -> usize {
        self.prepared.hidden_checked
    }
}

impl SourceRevisions {
    pub(super) fn verify(&self) -> io::Result<()> {
        let changed = match self {
            Self::None => None,
            Self::Rename(paths) => paths.iter().find_map(|(path, identity)| {
                (path_identity(path).ok().as_ref() != Some(identity)).then_some(path)
            }),
            Self::Replace(paths) => paths.iter().find_map(|(path, stamp)| {
                (file_stamp(path).ok().as_ref() != Some(stamp)).then_some(path)
            }),
        };
        if let Some(path) = changed {
            return Err(invalid(format!(
                "Исходник изменился после подготовки операции: {}",
                path.display()
            )));
        }
        Ok(())
    }
}

impl PreparedOperation {
    pub fn changes_sources(&self) -> bool {
        match &self.request {
            OperationRequest::Rename(_) => true,
            OperationRequest::Compress(req) => req.replaces_source(),
            _ => false,
        }
    }
}

impl Controller {
    /// Проверяет запрос конвертации и фиксирует выбранные файлы.
    pub fn prepare_conversion(&self, req: ConversionRequest) -> io::Result<PreparedOperation> {
        if req.output_mode == ConversionOutputMode::Ask {
            return Err(invalid("Выберите способ сохранения результатов"));
        }
        if req.output_mode == ConversionOutputMode::Custom && req.output_dir.as_os_str().is_empty()
        {
            return Err(invalid("Выберите папку сохранения"));
        }
        let selection = self.conversion_rows(&req);
        self.prepare_selected(
            OperationRequest::Convert(req),
            selection,
            "Нет подходящих файлов для конвертации",
        )
    }

    pub fn conversion_selection(&self, req: &ConversionRequest) -> (Vec<QueueId>, usize) {
        let (ids, hidden_checked) = self.conversion_rows(req);
        (ids.to_vec(), hidden_checked)
    }

    pub fn conversion_count(&self, req: &ConversionRequest) -> usize {
        self.conversion_rows(req).0.len()
    }

    fn conversion_rows(&self, req: &ConversionRequest) -> (Arc<[QueueId]>, usize) {
        self.eligible_rows(Eligibility::conversion(req), |path| {
            req.route(path).is_some()
        })
    }

    /// Проверяет запрос сжатия и фиксирует выбранные файлы.
    pub fn prepare_compression(&self, req: CompressionRequest) -> io::Result<PreparedOperation> {
        if req.compression_type == CompressionKind::Image
            && req.image_output_mode == ImageOutputMode::Custom
            && req.image_output_dir.as_os_str().is_empty()
        {
            return Err(invalid("Выберите папку сохранения"));
        }
        let selection = self.compression_rows(req.compression_type);
        self.prepare_selected(
            OperationRequest::Compress(req),
            selection,
            "Нет подходящих файлов для сжатия",
        )
    }

    fn prepare_selected(
        &self,
        request: OperationRequest,
        (ids, hidden_checked): (Arc<[QueueId]>, usize),
        empty_message: &str,
    ) -> io::Result<PreparedOperation> {
        let files = ids
            .iter()
            .filter_map(|&id| self.queue.row(id))
            .map(|row| OperationFile::from(&row.item))
            .collect::<Vec<_>>();
        if files.is_empty() {
            return Err(invalid(empty_message));
        }
        Ok(PreparedOperation {
            request,
            files,
            hidden_checked,
        })
    }

    pub fn compression_selection(&self, kind: CompressionKind) -> (Vec<QueueId>, usize) {
        let (ids, hidden_checked) = self.compression_rows(kind);
        (ids.to_vec(), hidden_checked)
    }

    pub fn compression_count(&self, kind: CompressionKind) -> usize {
        self.compression_rows(kind).0.len()
    }

    fn compression_rows(&self, kind: CompressionKind) -> (Arc<[QueueId]>, usize) {
        self.eligible_rows(Eligibility::Compress(kind), |path| kind.supports(path))
    }

    fn eligible_rows(
        &self,
        rule: Eligibility,
        permits: impl Fn(&Path) -> bool,
    ) -> (Arc<[QueueId]>, usize) {
        let (selection, hidden_checked) = self.queue.selected_rows(true, true);
        let mut cached = self.eligible.borrow_mut();
        if let Some(view) = cached
            .as_ref()
            .filter(|view| view.rule == rule && Arc::ptr_eq(&view.selection, &selection))
        {
            return (view.rows.clone(), hidden_checked);
        }
        let rows: Arc<_> = selection
            .iter()
            .copied()
            .filter(|&id| {
                self.queue
                    .row(id)
                    .is_some_and(|row| permits(&row.item.path))
            })
            .collect();
        *cached = Some(EligibleRows {
            selection,
            rule,
            rows: rows.clone(),
        });
        (rows, hidden_checked)
    }

    pub fn merge_plan(
        &self,
        order: &[PageIndex],
    ) -> io::Result<(MergePlan, Vec<OperationFile>, usize)> {
        let (ids, hidden_checked) = self.queue.selected_ids(true, true);
        let files = ids
            .into_iter()
            .filter_map(|id| self.queue.row(id))
            .filter(|row| supports_merge(&row.item.path))
            .map(|row| OperationFile::from(&row.item))
            .collect::<Vec<_>>();
        let paths = files
            .iter()
            .map(|file| file.path.clone())
            .collect::<Vec<_>>();
        let stamps = paths
            .iter()
            .map(|path| file_stamp(path))
            .collect::<io::Result<Vec<_>>>()?;
        let plan = plan_merge(&paths, order, &stamps)
            .ok_or_else(|| invalid("Выберите не менее двух документов PDF или DOCX"))?;
        Ok((plan, files, hidden_checked))
    }

    pub fn compatible_targets(&self, category: Category, source: Option<Format>) -> Vec<Format> {
        if let Some(source) = source {
            return category.compatible_targets(source);
        }
        let (formats, source_count) = self.queue.selected_source_formats();
        category
            .targets()
            .iter()
            .copied()
            .filter(|target| {
                if source_count == 0 {
                    return true;
                }
                formats
                    .iter()
                    .any(|&format| route(format, *target, Some(category)).is_some())
            })
            .collect()
    }
}

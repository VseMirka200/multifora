//! Предпросмотр и исполнитель используют общие правила сравнения путей
//! и разрешения конфликтов. Предпросмотр выполняется без изменений на диске.
use std::{collections::HashMap, ffi::OsString, io};

use jiff::civil::Date;
use multifora_core::{
    files::OperationFile,
    operations::RenameRequest,
    queue::QueueId,
    rename_plan::{RenameInput, RenameIssue},
    templates::{Metadata, RenameRule},
};
use multifora_platform::{
    metadata::RenameMetadataCache,
    rename::{inspect_plan, resolve_plan},
};

use crate::queue::{Queue, RenameTone};

#[derive(Debug, Default)]
pub struct RenamePreview {
    pub request: Option<RenameRequest>,
    pub files: Vec<OperationFile>,
    pub issues: Vec<RenameIssue>,
    pub error: Option<String>,
    pub hidden_checked: usize,
}

impl RenamePreview {
    pub fn can_start(&self) -> bool {
        self.request.is_some()
            && self.error.is_none()
            && !self.issues.iter().any(RenameIssue::blocking)
    }
}

pub fn refresh_rename(
    queue: &mut Queue,
    rule: &RenameRule,
    date: Date,
    cache: &mut RenameMetadataCache,
) -> io::Result<RenamePreview> {
    let input = RenamePreviewInput::from_queue(queue);
    match input.compute(rule, date, cache) {
        Ok(computed) => Ok(computed.apply(queue)),
        Err(error) => {
            queue.reset_previews();
            Err(error)
        }
    }
}

pub struct RenamePreviewInput {
    selected: Vec<(QueueId, OperationFile)>,
    hidden_checked: usize,
}

pub struct ComputedRenamePreview {
    preview: RenamePreview,
    rows: Option<Vec<RenameRow>>,
}

struct RenameRow {
    id: QueueId,
    name: OsString,
    status: String,
    tone: RenameTone,
}

impl ComputedRenamePreview {
    pub fn apply(self, queue: &mut Queue) -> RenamePreview {
        if let Some(rows) = self.rows {
            queue.reset_rename_previews();
            for row in rows {
                if let Some(preview) = queue.preview_mut(row.id) {
                    preview.name = row.name;
                    preview.rename_status = row.status;
                    preview.rename_tone = row.tone;
                }
            }
        } else {
            queue.reset_previews();
        }
        self.preview
    }
}

impl RenamePreviewInput {
    pub fn from_queue(queue: &Queue) -> Self {
        let (selected, hidden_checked) = queue.selected_ids(true, false);
        let selected = selected
            .into_iter()
            .filter_map(|id| {
                queue
                    .row(id)
                    .map(|row| (id, OperationFile::from(&row.item)))
            })
            .collect();
        Self {
            selected,
            hidden_checked,
        }
    }

    pub fn len(&self) -> usize {
        self.selected.len()
    }

    pub fn is_empty(&self) -> bool {
        self.selected.is_empty()
    }

    pub fn compute(
        self,
        rule: &RenameRule,
        date: Date,
        cache: &mut RenameMetadataCache,
    ) -> io::Result<ComputedRenamePreview> {
        let mut result = RenamePreview {
            hidden_checked: self.hidden_checked,
            ..RenamePreview::default()
        };
        let mut inputs = Vec::new();
        let mut ids = Vec::new();
        for (offset, (id, item)) in self.selected.into_iter().enumerate() {
            let Some(name) = item.name.to_str() else {
                result.error = Some("Имя файла не является корректной строкой Unicode".into());
                return Ok(ComputedRenamePreview {
                    preview: result,
                    rows: None,
                });
            };
            let metadata = match rule {
                RenameRule::Custom(template) => {
                    cache.read(&item.path, &template.metadata_fields, item.is_file)
                }
                RenameRule::Standard(_) => Metadata::new(),
            };
            match rule.render(name, item.is_file, offset, date, &metadata) {
                Ok(requested_name) if requested_name != name => {
                    inputs.push(RenameInput {
                        source: item.path.clone(),
                        folder: item.folder.clone(),
                        requested_name,
                    });
                    ids.push(id);
                    result.files.push(item);
                }
                Ok(_) => {}
                Err(error) => {
                    result.error = Some(error.to_string());
                    return Ok(ComputedRenamePreview {
                        preview: result,
                        rows: None,
                    });
                }
            }
        }
        result.issues = inspect_plan(&inputs)?;
        let blocking = result.issues.iter().any(RenameIssue::blocking);
        let issues: HashMap<_, _> = result
            .issues
            .iter()
            .map(|issue| (&issue.source, issue))
            .collect();
        let mut resolved = None;
        if !inputs.is_empty() && !blocking {
            match resolve_plan(&inputs) {
                Ok(targets) => resolved = Some(targets),
                Err(error) => result.error = Some(error.to_string()),
            }
        }
        let rows = ids
            .into_iter()
            .zip(&inputs)
            .enumerate()
            .map(|(index, (id, input))| {
                let name = resolved
                    .as_ref()
                    .and_then(|targets| targets[index].file_name())
                    .map_or_else(
                        || input.requested_name.clone().into(),
                        |name| name.to_owned(),
                    );
                let (status, tone) = match issues.get(&input.source) {
                    Some(issue) if issue.blocking() => (issue.message(), RenameTone::Error),
                    Some(_) => ("Конфликт разрешён".into(), RenameTone::Warning),
                    None => ("Новое имя".into(), RenameTone::Normal),
                };
                RenameRow {
                    id,
                    name,
                    status,
                    tone,
                }
            })
            .collect();
        if let Some(targets) = resolved {
            let pairs = inputs
                .into_iter()
                .zip(targets)
                .map(|(input, target)| {
                    let name = target
                        .file_name()
                        .and_then(|name| name.to_str())
                        .ok_or_else(|| io::Error::other("Invalid resolved name"))?;
                    Ok((input.source, name.to_owned()))
                })
                .collect::<io::Result<Vec<_>>>()?;
            result.request = Some(RenameRequest { pairs });
        }
        Ok(ComputedRenamePreview {
            preview: result,
            rows: Some(rows),
        })
    }
}

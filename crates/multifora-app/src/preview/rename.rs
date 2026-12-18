//! Предпросмотр и исполнитель используют общие правила сравнения путей
//! и разрешения конфликтов. Предпросмотр выполняется без изменений на диске.
use std::{collections::HashMap, io};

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
    queue.reset_previews();
    let (selected, hidden_checked) = queue.selected_ids(true, false);
    let mut result = RenamePreview {
        hidden_checked,
        ..RenamePreview::default()
    };
    let mut inputs = Vec::new();
    let mut ids = Vec::new();
    for (offset, id) in selected.into_iter().enumerate() {
        let row = queue.row(id).expect("selection references a current row");
        let Some(name) = row.item.name.to_str() else {
            result.error = Some("Имя файла не является корректной строкой Unicode".into());
            return Ok(result);
        };
        let metadata = match rule {
            RenameRule::Custom(template) => {
                cache.read(&row.item.path, &template.metadata_fields, row.item.is_file)
            }
            RenameRule::Standard(_) => Metadata::new(),
        };
        match rule.render(name, row.item.is_file, offset, date, &metadata) {
            Ok(requested_name) if requested_name != name => {
                inputs.push(RenameInput {
                    source: row.item.path.clone(),
                    folder: row.item.folder.clone(),
                    requested_name,
                });
                ids.push(id);
                result.files.push(OperationFile::from(&row.item));
            }
            Ok(_) => {}
            Err(error) => {
                result.error = Some(error.to_string());
                return Ok(result);
            }
        }
    }
    result.issues = inspect_plan(&inputs)?;
    let blocking = result.issues.iter().any(RenameIssue::blocking);
    let issues: HashMap<_, _> = result
        .issues
        .iter()
        .map(|issue| (issue.source.clone(), issue))
        .collect();
    let mut resolved = None;
    if !inputs.is_empty() && !blocking {
        match resolve_plan(&inputs) {
            Ok(targets) => resolved = Some(targets),
            Err(error) => result.error = Some(error.to_string()),
        }
    }
    let indices: HashMap<QueueId, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let all: Vec<_> = queue.rows().iter().map(|row| row.id).collect();
    for id in all {
        let row = queue.row_mut(id).expect("row exists");
        let Some(index) = indices.get(&id).copied() else {
            row.preview.rename_status = "Без изменений".into();
            continue;
        };
        row.preview.name = resolved
            .as_ref()
            .and_then(|targets| targets[index].file_name())
            .map_or_else(
                || inputs[index].requested_name.clone().into(),
                |name| name.to_owned(),
            );
        if let Some(issue) = issues.get(&row.item.path) {
            if issue.blocking() {
                row.preview.rename_status = issue.message();
                row.preview.rename_tone = RenameTone::Error;
            } else {
                row.preview.rename_status = "Конфликт разрешён".into();
                row.preview.rename_tone = RenameTone::Warning;
            }
        } else {
            row.preview.rename_status = "Новое имя".into();
        }
    }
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
    Ok(result)
}

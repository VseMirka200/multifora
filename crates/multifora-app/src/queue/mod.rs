//! Очередь хранит строки, их идентификаторы и ключи путей.

pub mod commands;
mod filter;
mod selection;
mod sorting;

pub use filter::{extension_options, Page, QueueFilter, FILE_TYPES};
pub use selection::Counts;
pub use sorting::{Sort, SortColumn};

use multifora_core::{
    files::FileItem, formats::Format, operations::OperationResult, queue::QueueId,
};
use multifora_platform::{
    metadata::read_file_item,
    paths::{normalized_path_key, PathKey},
};
use std::{
    collections::{HashMap, HashSet},
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenameTone {
    Normal,
    Warning,
    Error,
}

#[derive(Debug, Clone)]
pub struct Preview {
    pub name: OsString,
    pub folder: PathBuf,
    pub conversion_target: Option<Format>,
    pub rename_status: String,
    pub rename_tone: RenameTone,
}
impl Preview {
    fn original(item: &FileItem) -> Self {
        Self {
            name: item.name.clone(),
            folder: item.folder.clone(),
            conversion_target: None,
            rename_status: String::new(),
            rename_tone: RenameTone::Normal,
        }
    }

    fn reset(&mut self, item: &FileItem) {
        if self.name != item.name {
            self.name.clone_from(&item.name);
        }
        if self.folder.as_os_str() != item.folder.as_os_str() {
            self.folder.clone_from(&item.folder);
        }
        self.conversion_target = None;
        self.rename_status.clear();
        self.rename_tone = RenameTone::Normal;
    }
}

#[derive(Debug, Clone)]
pub struct Row {
    pub id: QueueId,
    pub item: FileItem,
    pub checked: bool,
    pub preview: Preview,
    pub status: Option<RowStatus>,
}

#[derive(Debug, Clone)]
pub enum RowStatus {
    Done,
    Unchanged(String),
    Warning(String),
    Error(String),
}

#[derive(Debug, Default)]
pub struct Queue {
    rows: Vec<Row>,
    row_indices: HashMap<QueueId, usize>,
    keys: HashSet<PathKey>,
    keys_dirty: bool,
    has_relative_paths: bool,
    next_id: u64,
    visible: selection::VisibleCache,
    pub filter: QueueFilter,
    pub sort: Option<Sort>,
}

impl Queue {
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }
    pub fn row(&self, id: QueueId) -> Option<&Row> {
        self.row_indices
            .get(&id)
            .and_then(|index| self.rows.get(*index))
    }
    pub fn row_mut(&mut self, id: QueueId) -> Option<&mut Row> {
        let index = *self.row_indices.get(&id)?;
        self.keys_dirty = true;
        self.invalidate_visibility();
        self.rows.get_mut(index)
    }

    pub(crate) fn preview_mut(&mut self, id: QueueId) -> Option<&mut Preview> {
        let index = *self.row_indices.get(&id)?;
        self.rows.get_mut(index).map(|row| &mut row.preview)
    }
    pub fn keys(&self) -> &HashSet<PathKey> {
        &self.keys
    }

    pub fn append(&mut self, item: FileItem) -> io::Result<Option<QueueId>> {
        let key = normalized_path_key(&item.path)?;
        if self.keys.contains(&key) {
            return Ok(None);
        }
        let id = QueueId(self.next_id);
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Queue ID exhausted"))?;
        self.keys.insert(key);
        self.has_relative_paths |= item.path.is_relative();
        let preview = Preview::original(&item);
        self.row_indices.insert(id, self.rows.len());
        self.rows.push(Row {
            id,
            item,
            checked: false,
            preview,
            status: None,
        });
        self.invalidate_visibility();
        Ok(Some(id))
    }

    pub fn reset_previews(&mut self) {
        for row in &mut self.rows {
            row.preview.reset(&row.item);
        }
    }

    pub(crate) fn reset_rename_previews(&mut self) {
        for row in &mut self.rows {
            row.preview.reset(&row.item);
            row.preview.rename_status.push_str("Без изменений");
        }
    }

    pub fn remove(&mut self, ids: &HashSet<QueueId>) {
        self.rows.retain(|row| !ids.contains(&row.id));
        self.rebuild_indices();
        self.rebuild_keys();
    }

    pub fn clear(&mut self) {
        self.invalidate_visibility();
        self.rows.clear();
        self.row_indices.clear();
        self.keys.clear();
        self.keys_dirty = false;
        self.has_relative_paths = false;
    }

    fn rebuild_indices(&mut self) {
        self.invalidate_visibility();
        self.row_indices = self
            .rows
            .iter()
            .enumerate()
            .map(|(index, row)| (row.id, index))
            .collect();
    }

    fn rebuild_keys(&mut self) {
        self.invalidate_visibility();
        let mut has_relative_paths = false;
        self.keys = self
            .rows
            .iter()
            .filter_map(|row| {
                has_relative_paths |= row.item.path.is_relative();
                normalized_path_key(&row.item.path).ok()
            })
            .collect();
        self.keys_dirty = false;
        self.has_relative_paths = has_relative_paths;
    }

    /// Сопоставляет результаты с исходными идентификаторами путей до обновления строк.
    /// Это сохраняет отметки при циклическом переименовании и обмене именами.
    pub fn apply_result(&mut self, result: &OperationResult, add_outputs: bool) -> Vec<String> {
        let mut problems = Vec::new();
        let mut statuses: HashMap<&Path, RowStatus> = result
            .completed_inputs
            .iter()
            .map(|path| (path.as_path(), RowStatus::Done))
            .chain(
                result
                    .updated_files
                    .iter()
                    .map(|(file, _)| (file.path.as_path(), RowStatus::Done)),
            )
            .collect();
        for warning in &result.warnings {
            if let Some(path) = &warning.path {
                statuses.insert(path, RowStatus::Warning(warning.message.clone()));
            }
        }
        for size in &result.compression_sizes {
            if size.before == size.after {
                let detail = match statuses.remove(size.path.as_path()) {
                    Some(RowStatus::Warning(detail)) => detail,
                    _ => "Исходный размер сохранён.".into(),
                };
                statuses.insert(&size.path, RowStatus::Unchanged(detail));
            }
        }
        for error in &result.errors {
            if let Some(path) = &error.path {
                statuses.insert(path, RowStatus::Error(error.message.clone()));
            }
        }
        if !statuses.is_empty() {
            for row in &mut self.rows {
                if let Some(status) = statuses.remove(row.item.path.as_path()) {
                    row.status = Some(status);
                }
            }
        }
        if !result.updated_files.is_empty() {
            let mut moved = HashMap::new();
            let mut folders = HashMap::new();
            for (source, target) in &result.updated_files {
                if let Ok(key) = normalized_path_key(&source.path) {
                    if !source.is_file {
                        folders.insert(key.clone(), target);
                    }
                    moved.insert(key, target);
                }
            }
            for row in &mut self.rows {
                let target = normalized_path_key(&row.item.path)
                    .ok()
                    .and_then(|key| moved.get(&key).copied());
                if let Some(target) = target {
                    row.item = read_file_item(target, true).unwrap_or_else(|error| {
                        problems.push(format!("{}: {error}", target.display()));
                        FileItem::from_parts(target.clone(), row.item.is_file, row.item.size)
                    });
                } else if !folders.is_empty() {
                    let relocated = row.item.path.ancestors().skip(1).find_map(|ancestor| {
                        let key = normalized_path_key(ancestor).ok()?;
                        let folder = folders.get(&key)?;
                        Some(folder.join(row.item.path.strip_prefix(ancestor).ok()?))
                    });
                    let Some(target) = relocated else { continue };
                    row.item = FileItem::from_parts(target, row.item.is_file, row.item.size);
                } else {
                    continue;
                }
                self.keys_dirty = true;
                row.preview.reset(&row.item);
            }
        }
        if self.keys_dirty || self.has_relative_paths {
            self.rebuild_keys();
        }
        if add_outputs {
            for item in &result.new_files {
                match self.append(item.clone()) {
                    Ok(Some(id)) => {
                        let row = &mut self.rows[self.row_indices[&id]];
                        row.status = Some(RowStatus::Done);
                    }
                    Ok(None) => {}
                    Err(error) => problems.push(format!("{}: {error}", item.path.display())),
                }
            }
        }
        self.apply_sort();
        problems
    }

    pub fn remove_missing_files(&mut self) -> usize {
        if self.filter.page == Page::Merge {
            return 0;
        }
        let missing: HashSet<_> = self
            .rows
            .iter()
            .filter(|row| row.item.is_file && !row.item.path.is_file())
            .map(|row| row.id)
            .collect();
        self.remove(&missing);
        missing.len()
    }
}

pub fn format_size(bytes: u64) -> String {
    let mut value = bytes as f64;
    let mut unit = "Б";
    for next in ["КБ", "МБ", "ГБ", "ТБ"] {
        if value < 1024.0 {
            break;
        }
        value /= 1024.0;
        unit = next;
    }
    if unit == "Б" {
        format!("{bytes} {unit}")
    } else {
        format!("{value:.2} {unit}")
    }
}

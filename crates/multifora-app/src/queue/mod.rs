//! Очередь хранит все добавленные файлы. Скрытие строки сохраняет её отметку,
//! а идентификатор строки сохраняется при переименовании.

pub mod commands;

use std::{
    collections::{HashMap, HashSet},
    ffi::OsString,
    io,
    path::PathBuf,
};

use multifora_core::{
    files::{natural_sort_key, FileItem, OperationFile},
    formats::{extension, supports_merge, Category, FileType, Format},
    operations::OperationResult,
    queue::{resolve_selection, QueueEntry, QueueId},
    unicode::casefold,
};
use multifora_platform::{
    metadata::read_file_item,
    paths::{normalized_path_key, PathKey},
};

pub const FILE_TYPES: [FileType; 7] = [
    FileType::Document,
    FileType::Presentation,
    FileType::Spreadsheet,
    FileType::Image,
    FileType::Archive,
    FileType::Folder,
    FileType::Other,
];

pub fn extension_options() -> Vec<String> {
    let mut options = Format::ALL
        .iter()
        .flat_map(|format| format.extensions().iter().map(|ext| ext.to_string()))
        .collect::<Vec<_>>();
    options.sort();
    options.dedup();
    options.extend(["__folder__".into(), "__otherext__".into()]);
    options
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Home,
    Rename,
    Convert,
    Compress,
    Merge,
}

impl Page {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Rename => "rename",
            Self::Convert => "convert",
            Self::Compress => "compress",
            Self::Merge => "merge",
        }
    }

    pub fn from_saved(value: &str) -> Self {
        match value {
            "rename" | "Переименование" => Self::Rename,
            "convert" | "Конвертация" => Self::Convert,
            "compress" | "Сжатие" => Self::Compress,
            "merge" | "Объединение" => Self::Merge,
            _ => Self::Home,
        }
    }
}

#[derive(Debug, Clone)]
pub struct QueueFilter {
    pub query: String,
    pub types: HashSet<FileType>,
    pub extensions: HashSet<String>,
    known_extensions: HashSet<String>,
    pub page: Page,
    pub category: Option<Category>,
    pub source: Option<Format>,
}

impl Default for QueueFilter {
    fn default() -> Self {
        let known_extensions: HashSet<_> = extension_options().into_iter().collect();
        Self {
            query: String::new(),
            types: FILE_TYPES.into_iter().collect(),
            extensions: known_extensions.clone(),
            known_extensions,
            page: Page::Home,
            category: None,
            source: None,
        }
    }
}

impl QueueFilter {
    pub fn reset(&mut self) {
        self.query.clear();
        self.types = FILE_TYPES.into_iter().collect();
        self.extensions = self.known_extensions.clone();
    }

    /// Проверяет видимость элемента с учётом текущих фильтров.
    pub fn matches(&self, item: &FileItem, apply_operation: bool) -> bool {
        self.matcher(apply_operation)(item)
    }

    fn matcher(&self, apply_operation: bool) -> impl Fn(&FileItem) -> bool + '_ {
        let query = casefold(self.query.trim());
        let filter_extensions = self.extensions != self.known_extensions;
        move |item| self.matches_prepared(item, apply_operation, &query, filter_extensions)
    }

    fn matches_prepared(
        &self,
        item: &FileItem,
        apply_operation: bool,
        query: &str,
        filter_extensions: bool,
    ) -> bool {
        if apply_operation {
            match self.page {
                Page::Merge if !item.is_file || !supports_merge(&item.path) => return false,
                Page::Convert => {
                    if let Some(category) = self.category {
                        if !item.is_file
                            || !category
                                .sources()
                                .iter()
                                .any(|format| format.matches_path(&item.path))
                        {
                            return false;
                        }
                        if self
                            .source
                            .is_some_and(|format| !format.matches_path(&item.path))
                        {
                            return false;
                        }
                    }
                }
                _ => {}
            }
        }
        if !self.types.contains(&item.file_type) {
            return false;
        }
        if !query.is_empty() && !casefold(&item.name.to_string_lossy()).contains(query) {
            return false;
        }
        if !filter_extensions {
            return true;
        }
        let suffix = if !item.is_file {
            "__folder__"
        } else {
            let suffix = extension(&item.path).unwrap_or("").to_ascii_lowercase();
            if self.known_extensions.contains(&suffix) {
                return self.extensions.contains(&suffix);
            } else {
                "__otherext__"
            }
        };
        self.extensions.contains(suffix)
    }
}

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
}

#[derive(Debug, Clone)]
pub struct Row {
    pub id: QueueId,
    pub item: FileItem,
    pub checked: bool,
    pub preview: Preview,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortColumn {
    Name,
    NewName,
    Type,
    Folder,
}
impl SortColumn {
    pub fn from_index(index: i32) -> Option<Self> {
        match index {
            0 => Some(Self::Name),
            1 => Some(Self::NewName),
            2 => Some(Self::Type),
            3 => Some(Self::Folder),
            _ => None,
        }
    }
    pub const fn index(self) -> i32 {
        match self {
            Self::Name => 0,
            Self::NewName => 1,
            Self::Type => 2,
            Self::Folder => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sort {
    pub column: SortColumn,
    pub descending: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub total: usize,
    pub visible: usize,
    pub checked: usize,
    pub hidden_checked: usize,
    pub checked_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Default)]
pub struct Queue {
    rows: Vec<Row>,
    row_indices: HashMap<QueueId, usize>,
    keys: HashSet<PathKey>,
    next_id: u64,
    pub highlighted: HashSet<QueueId>,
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
        self.rows.get_mut(index)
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
        let preview = Preview::original(&item);
        self.row_indices.insert(id, self.rows.len());
        self.rows.push(Row {
            id,
            item,
            checked: false,
            preview,
        });
        Ok(Some(id))
    }

    pub fn visible_ids(&self, apply_operation: bool) -> Vec<QueueId> {
        let matches = self.filter.matcher(apply_operation);
        self.rows
            .iter()
            .filter(|row| matches(&row.item))
            .map(|row| row.id)
            .collect()
    }

    /// Возвращает выбранные строки для операции и число скрытых отметок.
    pub fn selected_ids(&self, apply_operation: bool, files_only: bool) -> (Vec<QueueId>, usize) {
        let matches = self.filter.matcher(apply_operation);
        resolve_selection(
            self.rows.iter().map(|row| QueueEntry {
                id: row.id,
                is_file: row.item.is_file,
                checked: row.checked,
                visible: matches(&row.item),
            }),
            files_only,
        )
    }

    pub fn selected_files(&self, apply_operation: bool, files_only: bool) -> Vec<OperationFile> {
        let (ids, _) = self.selected_ids(apply_operation, files_only);
        ids.into_iter()
            .filter_map(|id| self.row(id).map(|row| OperationFile::from(&row.item)))
            .collect()
    }

    pub fn set_checked(&mut self, id: QueueId, value: bool) {
        if let Some(row) = self.row_mut(id) {
            row.checked = value;
        }
    }

    pub fn check_visible(&mut self, value: bool) {
        let matches = self.filter.matcher(true);
        for row in &mut self.rows {
            if matches(&row.item) {
                row.checked = value;
            }
        }
    }

    pub fn counts(&self) -> Counts {
        let matches = self.filter.matcher(true);
        let mut counts = Counts {
            total: self.rows.len(),
            ..Counts::default()
        };
        for row in &self.rows {
            let visible = matches(&row.item);
            counts.visible += usize::from(visible);
            counts.total_bytes = counts.total_bytes.saturating_add(row.item.size);
            if row.checked {
                if visible {
                    counts.checked += 1;
                    counts.checked_bytes = counts.checked_bytes.saturating_add(row.item.size);
                } else {
                    counts.hidden_checked += 1;
                }
            }
        }
        counts
    }

    pub fn reset_previews(&mut self) {
        for row in &mut self.rows {
            row.preview = Preview::original(&row.item);
        }
    }

    /// Первое нажатие сортирует по возрастанию, второе — по убыванию.
    /// Третье включает ручной порядок и сохраняет текущую последовательность.
    pub fn toggle_sort(&mut self, column: SortColumn) {
        self.sort = match self.sort {
            Some(sort) if sort.column == column && sort.descending => None,
            Some(sort) if sort.column == column => Some(Sort {
                column,
                descending: true,
            }),
            _ => Some(Sort {
                column,
                descending: false,
            }),
        };
        self.apply_sort();
    }

    pub fn apply_sort(&mut self) {
        let Some(sort) = self.sort else {
            return;
        };
        let page = self.filter.page;
        // Ключи вычисляются один раз для каждой строки, чтобы не повторять свёртку регистра при сравнении.
        self.rows.sort_by_cached_key(|row| {
            let original = || natural_sort_key(&row.item.name.to_string_lossy());
            let path = || casefold(&row.item.path.to_string_lossy());
            let (size, first, second, tie) = match sort.column {
                SortColumn::Name => (0, original(), Vec::new(), path()),
                SortColumn::NewName => (
                    0,
                    natural_sort_key(&row.preview.name.to_string_lossy()),
                    Vec::new(),
                    path(),
                ),
                SortColumn::Type if page == Page::Compress => {
                    (row.item.size, original(), Vec::new(), String::new())
                }
                SortColumn::Type => (
                    0,
                    natural_sort_key(&row.item.type_label()),
                    original(),
                    String::new(),
                ),
                SortColumn::Folder => (
                    0,
                    natural_sort_key(&row.preview.folder.to_string_lossy()),
                    original(),
                    String::new(),
                ),
            };
            // Обратное сравнение ключей сохраняет порядок строк с равными ключами.
            let key = (size, first, second, tie);
            SortKey {
                key,
                descending: sort.descending,
            }
        });
        self.rebuild_indices();
    }

    /// Переставляет видимые строки, сохраняя позиции скрытых.
    /// Проверяет полноту и актуальность перестановки до изменения очереди.
    pub fn reorder_visible(&mut self, order: &[QueueId]) -> bool {
        let matches = self.filter.matcher(true);
        let positions: Vec<_> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| matches(&row.item))
            .map(|(index, _)| index)
            .collect();
        let unique: HashSet<_> = order.iter().copied().collect();
        if positions.len() != order.len()
            || unique.len() != order.len()
            || !positions.iter().all(|&i| unique.contains(&self.rows[i].id))
        {
            return false;
        }
        for (target, &desired) in positions.into_iter().zip(order) {
            let current = self.row_indices[&desired];
            if target != current {
                let displaced = self.rows[target].id;
                self.rows.swap(target, current);
                self.row_indices.insert(desired, target);
                self.row_indices.insert(displaced, current);
            }
        }
        self.sort = None;
        true
    }

    pub fn remove(&mut self, ids: &HashSet<QueueId>) {
        self.rows.retain(|row| !ids.contains(&row.id));
        self.highlighted.retain(|id| !ids.contains(id));
        self.rebuild_indices();
        self.rebuild_keys();
    }

    pub fn clear(&mut self) {
        self.rows.clear();
        self.row_indices.clear();
        self.keys.clear();
        self.highlighted.clear();
    }

    fn rebuild_indices(&mut self) {
        self.row_indices = self
            .rows
            .iter()
            .enumerate()
            .map(|(index, row)| (row.id, index))
            .collect();
    }

    fn rebuild_keys(&mut self) {
        self.keys = self
            .rows
            .iter()
            .filter_map(|row| normalized_path_key(&row.item.path).ok())
            .collect();
    }

    /// Сопоставляет результаты с исходными идентификаторами путей до обновления строк.
    /// Это сохраняет отметки при циклическом переименовании и обмене именами.
    pub fn apply_result(&mut self, result: &OperationResult, add_outputs: bool) -> Vec<String> {
        let mut problems = Vec::new();
        let rows: HashMap<_, _> = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(index, row)| {
                normalized_path_key(&row.item.path)
                    .ok()
                    .map(|key| (key, index))
            })
            .collect();
        for (source, target) in &result.updated_files {
            let Ok(key) = normalized_path_key(&source.path) else {
                continue;
            };
            let Some(index) = rows.get(&key) else {
                continue;
            };
            let row = &mut self.rows[*index];
            match read_file_item(target, true) {
                Ok(item) => row.item = item,
                Err(error) => {
                    // Сохраняем новый путь даже при ошибке чтения метаданных.
                    row.item =
                        FileItem::from_parts(target.clone(), row.item.is_file, row.item.size);
                    problems.push(format!("{}: {error}", target.display()));
                }
            }
            row.preview = Preview::original(&row.item);
        }
        self.rebuild_keys();
        if add_outputs {
            for item in &result.new_files {
                if let Err(error) = self.append(item.clone()) {
                    problems.push(format!("{}: {error}", item.path.display()));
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

#[derive(PartialEq, Eq)]
struct SortKey {
    key: (
        u64,
        Vec<multifora_core::files::NaturalPart>,
        Vec<multifora_core::files::NaturalPart>,
        String,
    ),
    descending: bool,
}
impl Ord for SortKey {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.descending.cmp(&other.descending).then_with(|| {
            let order = self.key.cmp(&other.key);
            if self.descending {
                order.reverse()
            } else {
                order
            }
        })
    }
}
impl PartialOrd for SortKey {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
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

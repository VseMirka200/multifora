//! Фильтры очереди и ограничения видимости для страниц операций.

use multifora_core::{
    files::FileItem,
    formats::{extension, supports_merge, Category, FileType, Format},
    unicode::casefold,
};
use std::{collections::HashSet, sync::LazyLock};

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

static DEFAULT_EXTENSIONS: LazyLock<HashSet<String>> =
    LazyLock::new(|| extension_options().into_iter().collect());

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueFilter {
    pub query: String,
    pub types: HashSet<FileType>,
    pub extensions: HashSet<String>,
    pub page: Page,
    pub category: Option<Category>,
    pub source: Option<Format>,
}

impl Default for QueueFilter {
    fn default() -> Self {
        Self {
            query: String::new(),
            types: FILE_TYPES.into_iter().collect(),
            extensions: DEFAULT_EXTENSIONS.clone(),
            page: Page::Home,
            category: None,
            source: None,
        }
    }
}

impl QueueFilter {
    pub(super) fn same_view(&self, other: &Self, apply_operation: bool) -> bool {
        self.query == other.query
            && self.types == other.types
            && self.extensions == other.extensions
            && (!apply_operation
                || (self.page == other.page
                    && self.category == other.category
                    && self.source == other.source))
    }

    pub fn is_active(&self) -> bool {
        !self.query.trim().is_empty()
            || self.types.len() != FILE_TYPES.len()
            || self.extensions != *DEFAULT_EXTENSIONS
    }

    pub fn reset(&mut self) {
        self.query.clear();
        self.types = FILE_TYPES.into_iter().collect();
        self.extensions.clone_from(&DEFAULT_EXTENSIONS);
    }

    /// Проверяет видимость элемента с учётом текущих фильтров.
    pub fn matches(&self, item: &FileItem, apply_operation: bool) -> bool {
        self.matcher(apply_operation)(item)
    }

    pub(super) fn matcher(&self, apply_operation: bool) -> impl Fn(&FileItem) -> bool + '_ {
        let query = casefold(self.query.trim());
        let filter_extensions = self.extensions != *DEFAULT_EXTENSIONS;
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
                            || !Format::from_path(&item.path)
                                .is_some_and(|format| category.sources().contains(&format))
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
            if DEFAULT_EXTENSIONS.contains(&suffix) {
                return self.extensions.contains(&suffix);
            } else {
                "__otherext__"
            }
        };
        self.extensions.contains(suffix)
    }
}

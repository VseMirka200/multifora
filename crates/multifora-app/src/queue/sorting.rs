//! Стабильная сортировка и ручная перестановка видимых строк.

use super::{Page, Queue};
use multifora_core::{files::natural_sort_key, queue::QueueId, unicode::casefold};
use std::collections::HashSet;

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

impl Queue {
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
        let positions: Vec<_> = self
            .visible_rows(true)
            .iter()
            .map(|id| self.row_indices[id])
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
        self.invalidate_visibility();
        true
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

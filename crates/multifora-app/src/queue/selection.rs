//! Видимый порядок, отметки и кеш производных представлений очереди.

use super::{Queue, QueueFilter};
use multifora_core::{
    files::OperationFile,
    formats::Format,
    queue::{resolve_selection, QueueEntry, QueueId},
};
use std::{
    cell::{RefCell, RefMut},
    collections::HashSet,
    sync::Arc,
};

pub(super) type VisibleCache = RefCell<[Option<VisibleRows>; 2]>;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    pub total: usize,
    pub visible: usize,
    pub checked: usize,
    pub hidden_checked: usize,
    pub checked_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug)]
pub(super) struct VisibleRows {
    filter: QueueFilter,
    ids: Arc<[QueueId]>,
    counts: Option<Counts>,
    selection: [Option<Selection>; 2],
}

type Selection = (Arc<[QueueId]>, usize);

impl Queue {
    pub fn visible_ids(&self, apply_operation: bool) -> Vec<QueueId> {
        self.visible_rows(apply_operation).to_vec()
    }

    /// Возвращает текущий видимый порядок для повторного использования интерфейсом.
    pub fn visible_rows(&self, apply_operation: bool) -> Arc<[QueueId]> {
        self.visible_cache(apply_operation).ids.clone()
    }

    fn visible_cache(&self, apply_operation: bool) -> RefMut<'_, VisibleRows> {
        RefMut::map(self.visible.borrow_mut(), |views| {
            let cached = &mut views[usize::from(apply_operation)];
            if cached
                .as_ref()
                .is_some_and(|view| !view.filter.same_view(&self.filter, apply_operation))
            {
                *cached = None;
            }
            cached.get_or_insert_with(|| {
                let matches = self.filter.matcher(apply_operation);
                VisibleRows {
                    filter: self.filter.clone(),
                    ids: self
                        .rows
                        .iter()
                        .filter(|row| matches(&row.item))
                        .map(|row| row.id)
                        .collect(),
                    counts: None,
                    selection: [None, None],
                }
            })
        })
    }

    pub(super) fn invalidate_visibility(&mut self) {
        *self.visible.get_mut() = [None, None];
    }

    fn invalidate_checks(&mut self) {
        for view in self.visible.get_mut().iter_mut().flatten() {
            view.counts = None;
            view.selection = [None, None];
        }
    }

    /// Возвращает выбранные строки для операции и число скрытых отметок.
    pub fn selected_ids(&self, apply_operation: bool, files_only: bool) -> (Vec<QueueId>, usize) {
        let (selected, hidden) = self.selected_rows(apply_operation, files_only);
        (selected.to_vec(), hidden)
    }

    /// Возвращает общий снимок выбранных строк и число скрытых отметок.
    pub fn selected_rows(
        &self,
        apply_operation: bool,
        files_only: bool,
    ) -> (Arc<[QueueId]>, usize) {
        let mut view = self.visible_cache(apply_operation);
        let index = usize::from(files_only);
        if let Some(selected) = &view.selection[index] {
            return selected.clone();
        }
        let mut visible = view.ids.iter().peekable();
        let (selected, hidden) = resolve_selection(
            self.rows.iter().map(|row| {
                let is_visible = visible.next_if(|&&id| id == row.id).is_some();
                QueueEntry {
                    id: row.id,
                    is_file: row.item.is_file,
                    checked: row.checked,
                    visible: is_visible,
                }
            }),
            files_only,
        );
        let selection = (Arc::from(selected), hidden);
        view.selection[index] = Some(selection.clone());
        selection
    }

    pub fn selected_files(&self, apply_operation: bool, files_only: bool) -> Vec<OperationFile> {
        let (ids, _) = self.selected_rows(apply_operation, files_only);
        ids.iter()
            .filter_map(|&id| self.row(id).map(|row| OperationFile::from(&row.item)))
            .collect()
    }

    pub(crate) fn selected_source_formats(&self) -> (HashSet<Format>, usize) {
        let (ids, _) = self.selected_rows(false, true);
        let formats = ids
            .iter()
            .filter_map(|&id| Format::from_path(&self.row(id)?.item.path))
            .collect();
        (formats, ids.len())
    }

    pub fn set_checked(&mut self, id: QueueId, value: bool) {
        if let Some(row) = self
            .row_indices
            .get(&id)
            .and_then(|&index| self.rows.get_mut(index))
            .filter(|row| row.checked != value)
        {
            row.checked = value;
            self.invalidate_checks();
        }
    }

    pub fn replace_selection(&mut self, ids: impl IntoIterator<Item = QueueId>) {
        let ids: HashSet<_> = ids.into_iter().collect();
        let mut changed = false;
        for row in &mut self.rows {
            let selected = ids.contains(&row.id);
            changed |= row.checked != selected;
            row.checked = selected;
        }
        if changed {
            self.invalidate_checks();
        }
    }

    pub fn check_visible(&mut self, value: bool, apply_operation: bool) {
        let visible = self.visible_rows(apply_operation);
        let mut visible = visible.iter().peekable();
        let mut changed = false;
        for row in &mut self.rows {
            if visible.next_if(|&&id| id == row.id).is_some() && row.checked != value {
                row.checked = value;
                changed = true;
            }
        }
        if changed {
            self.invalidate_checks();
        }
    }

    pub fn counts(&self) -> Counts {
        let mut view = self.visible_cache(true);
        if let Some(counts) = view.counts {
            return counts;
        }
        let mut counts = Counts {
            total: self.rows.len(),
            visible: view.ids.len(),
            ..Counts::default()
        };
        let mut visible = view.ids.iter().peekable();
        for row in &self.rows {
            let visible = visible.next_if(|&&id| id == row.id).is_some();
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
        view.counts = Some(counts);
        counts
    }
}

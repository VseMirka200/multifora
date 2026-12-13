//! Checked rows are independent of highlighted rows and filter visibility.

use std::collections::{HashMap, HashSet};

/// An identity assigned once when an item enters the queue, not its row index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct QueueId(pub u64);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueEntry {
    pub id: QueueId,
    pub is_file: bool,
    pub checked: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct QueueSelection<'a> {
    pub items: Vec<&'a QueueEntry>,
    pub hidden_checked: usize,
}

impl<'a> QueueSelection<'a> {
    pub fn files_only(&self) -> Vec<&'a QueueEntry> {
        self.items
            .iter()
            .copied()
            .filter(|item| item.is_file)
            .collect()
    }
}

/// IDs in the queue must be unique. Visible IDs are in display order; stale
/// IDs are ignored. If any row is checked, even if hidden, only visible checked
/// rows are selected. Otherwise every visible row is selected.
pub fn resolve_selection<'a>(
    queue: &'a [QueueEntry],
    visible_ids: Option<&[QueueId]>,
) -> QueueSelection<'a> {
    let checked: HashSet<_> = queue
        .iter()
        .filter(|row| row.checked)
        .map(|row| row.id)
        .collect();
    let visible: Vec<_> = match visible_ids {
        Some(ids) => {
            let by_id: HashMap<_, _> = queue.iter().map(|row| (row.id, row)).collect();
            ids.iter().filter_map(|id| by_id.get(id).copied()).collect()
        }
        None => queue.iter().collect(),
    };
    if checked.is_empty() {
        return QueueSelection {
            items: visible,
            hidden_checked: 0,
        };
    }
    let items: Vec<_> = visible
        .into_iter()
        .filter(|row| checked.contains(&row.id))
        .collect();
    let visible_checked: HashSet<_> = items.iter().map(|row| row.id).collect();
    QueueSelection {
        items,
        hidden_checked: checked.difference(&visible_checked).count(),
    }
}

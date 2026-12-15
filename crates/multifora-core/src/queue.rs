//! Отметки строк независимы от подсветки и видимости после фильтрации.

/// Идентификатор присваивается при добавлении файла и сохраняется при перестановке.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct QueueId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueueEntry {
    pub id: QueueId,
    pub is_file: bool,
    pub checked: bool,
    pub visible: bool,
}

/// Принимает строки с уникальными идентификаторами в порядке отображения.
/// Скрытые отметки отключают выбор всех видимых строк по умолчанию.
pub fn resolve_selection(
    rows: impl IntoIterator<Item = QueueEntry>,
    files_only: bool,
) -> (Vec<QueueId>, usize) {
    let mut selected = Vec::new();
    let mut any_checked = false;
    let mut hidden_checked = 0;
    for row in rows {
        if row.checked {
            if !any_checked {
                selected.clear();
                any_checked = true;
            }
            if !row.visible {
                hidden_checked += 1;
            }
        }
        if row.visible && (!any_checked || row.checked) && (!files_only || row.is_file) {
            selected.push(row.id);
        }
    }
    (selected, hidden_checked)
}

//! Команды общей очереди и выделение строк.

use super::{open_file, theme, Desktop, Dialog};
use eframe::egui::{self, Vec2};
use multifora_app::queue::Page;
use multifora_core::queue::QueueId;
use std::collections::HashSet;
#[cfg(windows)]
use std::path::PathBuf;

mod gestures;
mod table;
mod toolbar;

pub(super) use gestures::QueueGestures;
use gestures::QueueInput;

impl Desktop {
    pub(super) fn queue_view_ids(&self) -> Vec<QueueId> {
        self.app
            .queue
            .visible_ids(self.app.queue.filter.page == Page::Merge)
    }

    fn removal_selection(&self, visible: &[QueueId]) -> (&'static str, HashSet<QueueId>) {
        let queue = &self.app.queue;
        let highlighted: HashSet<_> = visible
            .iter()
            .copied()
            .filter(|id| queue.highlighted.contains(id))
            .collect();
        if !highlighted.is_empty() {
            return ("Убрать выделенные", highlighted);
        }
        let checked = visible
            .iter()
            .copied()
            .filter(|id| queue.row(*id).is_some_and(|row| row.checked))
            .collect();
        ("Убрать отмеченные", checked)
    }

    pub(super) fn request_queue_removal(&mut self) {
        let (_, ids) = self.removal_selection(&self.queue_view_ids());
        if !ids.is_empty() {
            self.dialog = Some(Dialog::Remove(ids, false, false));
        }
    }

    pub(super) fn remove_queue_rows(&mut self, ids: &HashSet<QueueId>) {
        self.app.queue.remove(ids);
        if self.app.queue.filter.page == Page::Merge {
            self.pages.sync(&self.app, true);
        }
    }

    pub(super) fn visible_highlighted(&self) -> HashSet<QueueId> {
        self.queue_view_ids()
            .into_iter()
            .filter(|id| self.app.queue.highlighted.contains(id))
            .collect()
    }
    fn context_ids(&self, id: QueueId) -> HashSet<QueueId> {
        if self.app.queue.highlighted.contains(&id) {
            self.visible_highlighted()
        } else {
            HashSet::from([id])
        }
    }
    #[cfg(windows)]
    pub(super) fn highlighted_paths(&self) -> Vec<PathBuf> {
        self.queue_view_ids()
            .into_iter()
            .filter(|id| self.app.queue.highlighted.contains(id))
            .filter_map(|id| self.app.queue.row(id))
            .map(|row| row.item.path.clone())
            .collect()
    }
    fn open_queue_file(&mut self, id: QueueId) {
        if let Some(row) = self.app.queue.row(id) {
            if let Err(error) = open_file(&row.item.path) {
                self.error(error);
            }
        }
    }
    pub(super) fn begin_manual_rename(&mut self, id: QueueId) {
        if let Some(row) = self.app.queue.row(id) {
            if let Some(name) = row.item.name.to_str() {
                self.dialog = Some(Dialog::ManualRename(id, name.to_owned()));
            } else {
                self.error("Имя файла не является корректной строкой Unicode.");
            }
        }
    }

    fn select_queue_row(&mut self, ids: &[QueueId], id: QueueId, extend: bool, range: bool) {
        let anchor = self
            .selection_anchor
            .and_then(|id| ids.iter().position(|candidate| *candidate == id));
        if range {
            if let (Some(from), Some(to)) =
                (anchor, ids.iter().position(|candidate| *candidate == id))
            {
                if !extend {
                    self.app.queue.highlighted.clear();
                }
                self.app
                    .queue
                    .highlighted
                    .extend(ids[from.min(to)..=from.max(to)].iter().copied());
                return;
            }
        }
        if !extend {
            self.app.queue.highlighted.clear();
        }
        if !self.app.queue.highlighted.insert(id) && extend {
            self.app.queue.highlighted.remove(&id);
        }
        self.selection_anchor = Some(id);
    }

    pub(super) fn merge_sources(&mut self, ui: &mut egui::Ui, ids: &[QueueId]) {
        let mut input = QueueInput::new(ui);
        let enabled = ui.is_enabled() && !self.app.busy();
        let modifiers = ui.input(|input| input.modifiers);
        let mut selected = None;
        let mut opened = None;
        egui::ScrollArea::vertical()
            .id_salt("merge_sources")
            .show(ui, |ui| {
                input.track_scroll(ui, ui.clip_rect(), self.queue_gesture_active() && enabled);
                for (index, &id) in ids.iter().enumerate() {
                    let Some(row) = self.app.queue.row(id) else {
                        continue;
                    };
                    if index > 0 {
                        ui.separator();
                    }
                    let response = ui
                        .horizontal(|ui| {
                            let mut checked = row.checked;
                            let checkbox =
                                ui.add_enabled(enabled, theme::checkbox(&mut checked, ""));
                            input.checkbox(index, checkbox, row.checked);
                            let name = ui.add_enabled(
                                enabled,
                                file_name_cell(
                                    &row.item.name.to_string_lossy(),
                                    self.app.queue.highlighted.contains(&id),
                                    egui::vec2(ui.available_width(), 0.0),
                                ),
                            );
                            input.file_name(index, &name);
                            if name.double_clicked() {
                                opened = Some(id);
                            } else if name.clicked() && (modifiers.command || modifiers.shift) {
                                selected = Some(id);
                            }
                        })
                        .response;
                    input.row(index, response.rect);
                }
            });
        self.apply_queue_input(ui, ids, input);
        if let Some(id) = selected {
            self.select_queue_row(ids, id, modifiers.command, modifiers.shift);
        }
        if let Some(id) = opened {
            self.open_queue_file(id);
        }
    }
}

fn file_name_cell(name: &str, selected: bool, size: Vec2) -> egui::Button<'_> {
    egui::Button::selectable(selected, (name, egui::Atom::grow()))
        .min_size(size)
        .truncate()
        .sense(egui::Sense::click_and_drag())
}

#[cfg(test)]
mod tests;

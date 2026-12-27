//! Команды общей очереди и выделение строк.

use super::{open_file, theme, Desktop, Dialog};
use eframe::egui::{self, Vec2};
use multifora_app::queue::Page;
use multifora_core::queue::QueueId;
use std::collections::HashSet;
#[cfg(windows)]
use std::path::PathBuf;
use theme::ButtonHint;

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

    fn visible_selection(&self, visible: &[QueueId]) -> HashSet<QueueId> {
        visible
            .iter()
            .copied()
            .filter(|&id| self.queue_row_selected(id))
            .collect()
    }

    fn queue_removal_targets(&self, visible: Vec<QueueId>) -> (HashSet<QueueId>, bool) {
        let selected = self.visible_selection(&visible);
        if selected.is_empty() {
            (visible.into_iter().collect(), false)
        } else {
            (selected, true)
        }
    }

    pub(super) fn request_queue_removal(&mut self) {
        let (ids, _) = self.queue_removal_targets(self.queue_view_ids());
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

    pub(super) fn queue_row_selected(&self, id: QueueId) -> bool {
        self.app.queue.row(id).is_some_and(|row| row.checked)
    }

    pub(super) fn clear_queue_selection(&mut self) {
        let counts = self.app.queue.counts();
        if counts.checked > 0 || counts.hidden_checked > 0 {
            self.app.queue.replace_selection([]);
            self.dirty = true;
        }
        self.selection_anchor = None;
    }
    fn context_ids(&self, id: QueueId) -> HashSet<QueueId> {
        if self.queue_row_selected(id) {
            self.visible_selection(&self.queue_view_ids())
        } else {
            HashSet::from([id])
        }
    }
    #[cfg(windows)]
    pub(super) fn selected_queue_paths(&self) -> Vec<PathBuf> {
        self.queue_view_ids()
            .into_iter()
            .filter_map(|id| self.app.queue.row(id))
            .filter(|row| row.checked)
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
        let position = |id| ids.iter().position(|candidate| *candidate == id);
        if let (true, Some(from), Some(to)) = (
            range,
            self.selection_anchor.and_then(position),
            position(id),
        ) {
            let range = ids[from.min(to)..=from.max(to)].iter().copied();
            if extend {
                for id in range {
                    self.app.queue.set_checked(id, true);
                }
            } else {
                self.app.queue.replace_selection(range);
            }
        } else {
            if extend {
                self.app.queue.set_checked(id, !self.queue_row_selected(id));
            } else {
                self.app.queue.replace_selection([id]);
            }
            self.selection_anchor = Some(id);
        }
        self.dirty = true;
    }

    fn click_queue_row(&mut self, ids: &[QueueId], id: QueueId, modifiers: egui::Modifiers) {
        if !modifiers.command
            && !modifiers.shift
            && self.queue_row_selected(id)
            && !self
                .app
                .queue
                .rows()
                .iter()
                .any(|row| row.checked && row.id != id)
        {
            self.app.queue.set_checked(id, false);
            self.selection_anchor = Some(id);
            self.dirty = true;
        } else {
            self.select_queue_row(ids, id, modifiers.command, modifiers.shift);
        }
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
                ui.spacing_mut().interact_size.y = theme::ROW;
                input.track_scroll(ui, ui.clip_rect(), self.queue_gesture_active() && enabled);
                for (index, &id) in ids.iter().enumerate() {
                    let Some(row) = self.app.queue.row(id) else {
                        continue;
                    };
                    if index > 0 {
                        ui.separator();
                    }
                    let name = row.item.name.to_string_lossy();
                    let response = ui.add_enabled(
                        enabled,
                        file_name_cell(
                            &name,
                            row.checked,
                            egui::vec2(ui.available_width(), theme::ROW),
                        ),
                    );
                    let response = file_name_hint(response, &name);
                    input.drag_row(index, &response);
                    if response.double_clicked()
                        && !modifiers.command
                        && !modifiers.shift
                        && self.selection_anchor == Some(id)
                    {
                        opened = Some(id);
                    } else if response.clicked() {
                        selected = Some(id);
                    }
                    input.row(index, response.rect);
                }
            });
        self.apply_queue_input(ui, ids, input);
        if let Some(id) = selected {
            self.click_queue_row(ids, id, modifiers);
        }
        if let Some(id) = opened {
            self.select_queue_row(ids, id, false, false);
            self.open_queue_file(id);
        }
    }
}

fn file_name_cell(name: &str, selected: bool, size: Vec2) -> egui::Button<'_> {
    egui::Button::selectable(selected, (name, egui::Atom::grow()))
        .min_size(size)
        .truncate()
        .sense(egui::Sense::CLICK | egui::Sense::DRAG)
}

fn file_name_hint(response: egui::Response, name: &str) -> egui::Response {
    if theme::button_hints_disabled(&response.ctx) {
        response.on_hover_text(name)
    } else {
        response.hint(format!("{name}\nОткрыть двойным щелчком."))
    }
}

#[cfg(test)]
mod tests;

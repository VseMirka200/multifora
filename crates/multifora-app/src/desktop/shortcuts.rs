//! Клавиатурные команды основной области, очереди и результатов.

use super::Desktop;
use eframe::egui;
use multifora_app::queue::Page;

pub(super) fn consume_key_press(ctx: &egui::Context, key: egui::Key) -> bool {
    ctx.input_mut(|input| {
        let Some(index) = input.events.iter().position(|event| {
            matches!(
                event,
                egui::Event::Key {
                    key: event_key,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                    ..
                } if *event_key == key
            )
        }) else {
            return false;
        };
        input.events.remove(index);
        true
    })
}

impl Desktop {
    pub(super) fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::O)) {
            if ctx.input(|i| i.modifiers.shift) {
                self.add_folder();
            } else {
                self.add_files();
            }
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::F)) {
            ctx.memory_mut(|m| m.request_focus(egui::Id::unique("queue_search")));
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Space))
            && !self.app.busy()
            && !self.settings
            && !self.help
            && !self.logs
            && !self.results
        {
            let selected = self.visible_highlighted();
            let value = selected
                .iter()
                .any(|id| self.app.queue.row(*id).is_some_and(|row| !row.checked));
            for id in selected {
                self.app.queue.set_checked(id, value);
            }
            self.dirty = true;
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::A)) {
            self.app.queue.highlighted = self.app.queue.visible_ids(true).into_iter().collect();
        }
        if !self.app.busy()
            && !self.settings
            && !self.help
            && !self.results
            && !self.logs
            && consume_key_press(ctx, egui::Key::Enter)
        {
            if self.visible_highlighted().is_empty() {
                if self.launch_state().1 {
                    self.launch();
                }
            } else {
                self.open_highlighted();
            }
        }
        if !self.settings && !self.help && !self.results && !self.logs {
            if self.app.queue.filter.page == Page::Rename
                && self.app.can_undo_rename()
                && ctx.input(|input| {
                    input.events.iter().any(|event| {
                        matches!(
                            event,
                            egui::Event::Key {
                                key: egui::Key::F,
                                pressed: true,
                                repeat: false,
                                modifiers: egui::Modifiers::NONE,
                                ..
                            }
                        )
                    })
                })
            {
                self.undo_rename();
            }
            let key = match self.app.queue.filter.page {
                Page::Rename => Some(egui::Key::F5),
                Page::Convert => Some(egui::Key::F6),
                Page::Compress => Some(egui::Key::F7),
                Page::Merge => Some(egui::Key::F8),
                Page::Home => None,
            };
            if key.is_some_and(|key| ctx.input(|i| i.key_pressed(key))) && self.launch_state().1 {
                self.launch();
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Num1)) {
                self.result_shortcut(false);
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Num2)) {
                self.result_shortcut(true);
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Num3))
                && self.app.last_result.is_some()
            {
                self.results = true;
            }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F2)) && !self.app.busy() {
            let ids: Vec<_> = self
                .app
                .queue
                .visible_ids(true)
                .into_iter()
                .filter(|id| self.app.queue.highlighted.contains(id))
                .collect();
            if let [id] = ids.as_slice() {
                self.begin_manual_rename(*id);
            } else {
                self.error("Выберите один файл для переименования");
            }
        }
        #[cfg(windows)]
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::C)) {
            self.copy_requested = Some(self.highlighted_paths());
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Delete)) && !self.app.busy() {
            self.request_queue_removal();
        }
    }
}

//! Компоновка основной области приложения и панели навигации.

use super::{theme, Desktop};
use eframe::egui::{self, RichText};
use multifora_app::queue::Page;

impl Desktop {
    pub(super) fn show_workspace(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        dialog_open: bool,
    ) {
        if !dialog_open && !self.settings && !self.help && !self.app.busy() {
            let background = ui.interact(
                ui.max_rect(),
                ui.make_persistent_id("workspace_background"),
                egui::Sense::CLICK,
            );
            if background.clicked() {
                self.clear_queue_selection();
            }
        }
        egui::Panel::top("navigation")
            .frame(
                egui::Frame::new()
                    .fill(self.palette.nav)
                    .inner_margin(egui::Margin::symmetric(theme::APP_INSET, 4)),
            )
            .show(ui, |ui| {
                ui.add_enabled_ui(!dialog_open, |ui| self.toolbar(ui));
            });
        self.show_footer(ui, dialog_open);
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(self.palette.window)
                    .inner_margin(egui::Margin {
                        left: theme::APP_INSET,
                        right: theme::APP_INSET,
                        top: theme::SECTION_GAP as i8,
                        bottom: 10,
                    }),
            )
            .show(ui, |ui| {
                ui.add_enabled_ui(!dialog_open, |ui| {
                    if self.settings {
                        ui.scope(|ui| self.settings_ui(ui, ctx));
                        return;
                    }
                    if self.help {
                        ui.scope(|ui| self.support(ui, ctx));
                        return;
                    }
                    let page = self.app.queue.filter.page;
                    if matches!(page, Page::Rename | Page::Convert | Page::Compress) {
                        theme::card(self.palette).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add_enabled_ui(!self.app.busy(), |ui| self.parameters(ui));
                        });
                        ui.add_space(theme::SECTION_GAP - ui.spacing().item_spacing.y);
                    }
                    ui.scope(|ui| self.queue_toolbar(ui));
                    ui.add_space(theme::SECTION_GAP - ui.spacing().item_spacing.y);
                    let merge = page == Page::Merge;
                    let queue_card = theme::card(self.palette).inner_margin(if merge {
                        theme::CARD_INSET
                    } else {
                        0
                    });
                    let height =
                        (ui.available_height() - queue_card.total_margin().sum().y).max(120.0);
                    let queue_rect = if merge {
                        self.show_merge_workspace(ui, height)
                    } else {
                        queue_card
                            .show(ui, |ui| {
                                let width = ui.available_width();
                                let bounds = egui::Rect::from_min_size(
                                    ui.cursor().min,
                                    egui::vec2(width, height),
                                );
                                ui.set_width(width);
                                ui.set_height(height);
                                ui.shrink_clip_rect(bounds);
                                ui.scope_builder(
                                    egui::UiBuilder::new()
                                        .scope_id(egui::Id::unique("shared_file_queue")),
                                    |ui| self.table(ui),
                                );
                            })
                            .response
                            .rect
                    };
                    if !dialog_open && !self.app.busy() {
                        theme::drop_outline(ui, queue_rect, self.palette.accent);
                    }
                });
            });
    }

    fn show_merge_workspace(&mut self, ui: &mut egui::Ui, height: f32) -> egui::Rect {
        let ids = self.app.queue.visible_rows(true);
        ui.horizontal_top(|ui| {
            theme::card(self.palette).show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(176.0);
                    ui.set_height(height);
                    ui.shrink_clip_rect(ui.available_rect_before_wrap());
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("Исходные документы")
                                .size(theme::SECTION_TEXT_SIZE)
                                .strong(),
                        );
                    });
                    ui.add(egui::Separator::default().spacing(theme::GAP));
                    self.merge_sources(ui, &ids);
                });
            });
            theme::card(self.palette)
                .fill(self.palette.nav)
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        ui.set_height(height);
                        ui.shrink_clip_rect(ui.available_rect_before_wrap());
                        if ids.is_empty() {
                            self.empty_queue(ui);
                        } else {
                            self.pages.show(ui, &self.app);
                        }
                    });
                });
        })
        .response
        .rect
    }
}

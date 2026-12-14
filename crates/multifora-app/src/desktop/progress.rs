//! Operation progress presentation, matching the original terminal-style dialog.
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use eframe::egui::{self, Color32, RichText, Vec2};

use super::theme::Palette;

#[derive(Default)]
pub struct ProgressWindow {
    lines: VecDeque<String>,
    last_status: String,
    active: bool,
    cancelling: bool,
    completed_at: Option<Instant>,
    percent: u8,
}

impl ProgressWindow {
    pub fn update(&mut self, running: bool, progress: Option<u8>, status: &str) {
        if running && !self.active {
            self.lines.clear();
            self.last_status.clear();
            self.cancelling = false;
            self.completed_at = None;
            self.percent = 0;
        }
        if running || self.active {
            if status != self.last_status && !status.is_empty() {
                self.lines.push_back(status.to_owned());
                self.last_status = status.to_owned();
                while self.lines.len() > 120 {
                    self.lines.pop_front();
                }
            }
            if let Some(percent) = progress {
                self.percent = percent.min(100);
            }
        }
        if !running && self.active {
            self.completed_at = Some(Instant::now());
        }
        self.active = running;
    }

    pub fn show(&mut self, ctx: &egui::Context, p: Palette) -> bool {
        if !self.active
            && !self
                .completed_at
                .is_some_and(|at| at.elapsed() < Duration::from_millis(1800))
        {
            return false;
        }
        let mut cancel = false;
        let light = !ctx.global_style().visuals.dark_mode;
        let bg = if light {
            Color32::from_rgb(237, 246, 233)
        } else {
            Color32::from_rgb(16, 26, 20)
        };
        let fg = if light {
            Color32::from_rgb(35, 70, 39)
        } else {
            Color32::from_rgb(179, 236, 153)
        };
        egui::Window::new("Ход выполнения")
            .id(egui::Id::unique("operation_progress"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(500.0)
            .show(ctx, |ui| {
                ui.set_width(476.0);
                egui::Frame::new()
                    .fill(bg)
                    .corner_radius(6)
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .stick_to_bottom(true)
                            .max_height(105.0)
                            .min_scrolled_height(105.0)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                for line in &self.lines {
                                    ui.label(RichText::new(line).monospace().color(fg).size(12.0));
                                }
                            });
                    });
                let (rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), 8.0),
                    egui::Sense::hover(),
                );
                ui.painter().rect_filled(rect, 4, p.raised);
                let fill = egui::Rect::from_min_size(
                    rect.min,
                    Vec2::new(
                        rect.width() * f32::from(self.percent) / 100.0,
                        rect.height(),
                    ),
                );
                ui.painter().rect_filled(fill, 4, p.accent);
                ui.horizontal(|ui| {
                    ui.label(format!("{}%", self.percent));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.active {
                            if ui
                                .add_enabled(
                                    !self.cancelling,
                                    egui::Button::new(if self.cancelling {
                                        "Отмена…"
                                    } else {
                                        "Отмена"
                                    }),
                                )
                                .clicked()
                            {
                                self.cancelling = true;
                                cancel = true;
                            }
                        } else if ui.button("Закрыть").clicked() {
                            self.completed_at = None;
                        }
                    });
                });
            });
        if !self.active {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        cancel
    }
}

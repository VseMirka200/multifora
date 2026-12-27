//! Представление хода операции в диалоге с выводом событий.
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use eframe::egui::{self, RichText, Vec2};

use super::theme::{ButtonHint, Palette};

#[derive(Default)]
pub struct ProgressWindow {
    lines: VecDeque<String>,
    active: bool,
    cancelling: bool,
    completed_at: Option<Instant>,
    percent: u8,
}

impl ProgressWindow {
    pub fn update(&mut self, running: bool, progress: Option<u8>, status: &str) {
        if running && !self.active {
            self.lines.clear();
            self.cancelling = false;
            self.completed_at = None;
            self.percent = 0;
        }
        if running || self.active {
            if !status.is_empty() && self.lines.back().is_none_or(|last| last != status) {
                self.lines.push_back(status.to_owned());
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
        egui::Window::new("Ход выполнения")
            .id(egui::Id::unique("operation_progress"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(440.0)
            .show(ctx, |ui| {
                ui.set_width(ui.available_width());
                egui::Frame::new()
                    .fill(p.terminal_bg)
                    .corner_radius(6)
                    .inner_margin(egui::Margin::same(6))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .stick_to_bottom(true)
                            .max_height(96.0)
                            .min_scrolled_height(72.0)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                for line in &self.lines {
                                    ui.label(
                                        RichText::new(line).monospace().color(p.terminal_text),
                                    );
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
                    ui.strong(format!("{}%", self.percent));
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
                                .hint("Запросить остановку текущей операции.")
                                .clicked()
                            {
                                self.cancelling = true;
                                cancel = true;
                            }
                        } else if ui
                            .button("Закрыть")
                            .hint("Закрыть окно хода операции.")
                            .clicked()
                        {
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

#[cfg(test)]
mod tests {
    use super::*;

    // Проверяет хранение последних уникальных статусов и очистку перед следующей операцией.
    #[test]
    fn keeps_only_recent_distinct_statuses_and_resets_for_the_next_operation() {
        let mut window = ProgressWindow::default();
        window.update(true, Some(15), "Подготовка");
        window.update(true, None, "");
        window.update(true, None, "Подготовка");
        assert!(window.lines.iter().map(String::as_str).eq(["Подготовка"]));
        assert_eq!(window.percent, 15);

        for index in 0..120 {
            window.update(true, None, &format!("Шаг {index}"));
        }
        window.update(false, Some(100), "Готово");
        assert_eq!(window.lines.len(), 120);
        assert_eq!(window.lines.front().map(String::as_str), Some("Шаг 1"));
        assert_eq!(window.lines.back().map(String::as_str), Some("Готово"));
        assert_eq!(window.percent, 100);
        assert!(window.completed_at.is_some());

        window.update(true, None, "Готово");
        assert!(window.lines.iter().map(String::as_str).eq(["Готово"]));
        assert_eq!(window.percent, 0);
        assert!(window.completed_at.is_none());
    }
}

//! Порядок обработки кадра, фоновые события и жизненный цикл окна.

use super::{theme, Desktop, Dialog};
use eframe::egui;
use multifora_app::queue::Page;
use std::time::Duration;

impl eframe::App for Desktop {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let context = ui.ctx().clone();
        let ctx = &context;
        if ctx.global_style().visuals.panel_fill != self.palette.window {
            self.palette = theme::apply(ctx, &self.app.settings.theme_mode);
        }
        self.poll_background();
        self.collect_paths(ctx);
        self.update_viewport(ctx);
        let dialog_open = self.dialog.is_some()
            || self.library.active()
            || self.logs
            || self.support_state.about
            || self.support_state.applying()
            || self.closing;
        if !dialog_open && !ctx.egui_wants_keyboard_input() {
            self.handle_shortcuts(ctx);
        }
        self.update_previews();
        self.show_workspace(ui, ctx, dialog_open);
        if !self.support_state.applying() && !self.closing {
            self.show_windows(ctx);
        }
        #[cfg(windows)]
        self.apply_shell_actions(_frame);
        self.schedule_repaint(ctx);
    }
}

impl Desktop {
    fn poll_background(&mut self) {
        let was_busy = self.app.busy();
        let was_operating = self.app.operating();
        let count = self.app.queue.rows().len();
        self.app.poll();
        self.engines.poll();
        if let Some(installer) = self.support_state.poll() {
            if self.app.busy()
                || self.engines.busy()
                || self.path_intake.busy()
                || self.dialog.is_some()
            {
                self.error("Операция выполняется. Повторите обновление после завершения.");
            } else {
                let result = self.save_profile().and_then(|()| {
                    self.support_state
                        .apply(installer, self.app.profile.clone())
                });
                match result {
                    Ok(()) => self.app.status = "Подготовка установки обновления".into(),
                    Err(error) => self.error(error),
                }
            }
        }
        if let Some(result) = self.support_state.applied.take() {
            match result {
                Ok(name) => {
                    self.app.status = format!("Установщик {name} запущен");
                    self.closing = true;
                }
                Err(error) => self.error(error),
            }
        }
        if let Some(status) = self.support_state.status.take() {
            self.app.status = status;
        }
        if was_busy != self.app.busy() || count != self.app.queue.rows().len() {
            self.dirty = true;
        }
        self.progress_window.update(
            self.app.operating() || was_operating,
            self.app.progress,
            &self.app.status,
        );
        if was_operating && !self.app.operating() {
            self.progress_window.update(false, None, &self.app.status);
        }
    }

    fn collect_paths(&mut self, ctx: &egui::Context) {
        if self.dialog.is_none()
            && !self.closing
            && !self.app.busy()
            && !self.support_state.applying()
        {
            if let Some((paths, directories, explorer)) = self.path_intake.poll() {
                self.accept_paths(paths, directories, explorer);
            }
        }
        #[cfg(windows)]
        if self.smoke_frames.is_none() && !self.closing && !self.support_state.applying() {
            self.poll_explorer_import();
        }
        let paths = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|file| file.path().to_path_buf())
                .collect::<Vec<_>>()
        });
        self.receive_paths(paths);
    }

    fn update_viewport(&mut self, ctx: &egui::Context) {
        if self.smoke_frames.is_none() {
            let (inner, maximized, minimized) = ctx.input(|i| {
                (
                    i.viewport().inner_rect,
                    i.viewport().maximized,
                    i.viewport().minimized,
                )
            });
            if let Some(maximized) = maximized {
                self.app.settings.window_maximized = maximized;
            }
            if !self.app.settings.window_maximized && minimized != Some(true) {
                if let Some(rect) =
                    inner.filter(|r| r.is_finite() && r.width() > 200.0 && r.height() > 200.0)
                {
                    self.app.settings.window_pos =
                        Some([rect.min.x.round() as i32, rect.min.y.round() as i32]);
                    self.app.settings.window_size =
                        Some([rect.width().round() as i32, rect.height().round() as i32]);
                }
            }
        }
        if self.closing && !self.app.busy() {
            self.save();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.closing {
            if self.support_state.applying() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            } else if self.app.busy() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.dialog = Some(Dialog::Close);
            } else {
                self.engines.cancel();
                self.support_state.cancel();
                self.save();
            }
        }
    }

    fn update_previews(&mut self) {
        self.poll_rename_preview();
        if self.dirty {
            self.refresh();
        }
        if self.app.queue.filter.page == Page::Merge && !self.app.busy() {
            self.pages.sync(&self.app, false);
            self.pages.poll();
        }
        self.update_compression_estimates();
    }

    fn show_windows(&mut self, ctx: &egui::Context) {
        self.dialog(ctx);
        self.supplemental_windows(ctx);
        if self.progress_window.show(ctx, self.palette) {
            self.app.cancel();
        }
        self.about_window(ctx);
        if self.library.show(ctx, &mut self.app, &mut self.rename) {
            self.dirty = true;
            self.save();
        }
    }

    #[cfg(windows)]
    fn apply_shell_actions(&mut self, frame: &eframe::Frame) {
        if let Some((ids, files, folders)) = self.recycle_requested.take() {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            match frame.window_handle().map(|handle| handle.as_raw()) {
                Ok(RawWindowHandle::Win32(handle)) => {
                    let report = multifora_app::file_commands::remove_selected(
                        &mut self.app.queue,
                        &ids,
                        files,
                        folders,
                        |path| multifora_platform::shell::recycle_path(handle.hwnd.get(), path),
                    );
                    self.app.status = format!(
                        "Убрано из списка: {}; перемещено в корзину: {}.",
                        report.removed, report.recycled
                    );
                    self.dirty = true;
                    if !report.errors.is_empty() {
                        self.error(format!(
                            "Не удалось переместить в корзину. Элементы оставлены в списке:\n{}",
                            report.errors.join("\n")
                        ));
                    }
                }
                _ => self.error("Не удалось получить HWND для операции с корзиной."),
            }
        }
        if let Some(paths) = self.copy_requested.take() {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if !paths.is_empty() {
                match frame.window_handle().map(|handle| handle.as_raw()) {
                    Ok(RawWindowHandle::Win32(handle)) => {
                        match multifora_platform::shell::copy_files_to_clipboard(
                            handle.hwnd.get(),
                            &paths,
                        ) {
                            Ok(count) => self.app.status = format!("Скопировано: {count}"),
                            Err(error) => self.error(error),
                        }
                    }
                    _ => self.error("Не удалось получить HWND для системного буфера обмена."),
                }
            }
        }
    }

    fn schedule_repaint(&mut self, ctx: &egui::Context) {
        if let Some(frames) = &mut self.smoke_frames {
            *frames += 1;
            if *frames >= 3 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if self.dirty
            || self.path_intake.busy()
            || self.rename_preview_task.busy()
            || self.compression_estimates.busy()
            || self.app.busy()
            || self.engines.busy()
            || self.pages.busy()
            || self.support_state.busy()
        {
            ctx.request_repaint_after(Duration::from_millis(30));
        } else if self.smoke_frames.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        #[cfg(windows)]
        if self.smoke_frames.is_none() {
            // Сохраняем опрос резервной файловой очереди Проводника в простое.
            let delay = if self.explorer_import.working() {
                Duration::from_millis(30)
            } else if self.dialog.is_some() || self.app.busy() || self.path_intake.busy() {
                Duration::from_millis(500)
            } else {
                let next = self
                    .explorer_import
                    .deadline()
                    .unwrap_or(self.next_queue_poll);
                next.saturating_duration_since(std::time::Instant::now())
            };
            ctx.request_repaint_after(delay);
        }
    }
}

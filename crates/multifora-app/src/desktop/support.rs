use eframe::egui::{self, RichText, Vec2};
use multifora_platform::{
    updates::{self, Channel, UpdateCheck},
    worker::Cancellation,
};
use std::{
    cmp::Ordering,
    io,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

use super::{theme, Desktop};

struct Job {
    events: Receiver<io::Result<UpdateCheck>>,
    cancel: Cancellation,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

#[derive(Default)]
pub struct Support {
    pub about: bool,
    pub feedback: String,
    pub status: Option<String>,
    release_url: Option<String>,
    job: Option<Job>,
    silent: bool,
}
impl Support {
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    pub fn check(&mut self, silent: bool) -> io::Result<()> {
        if self.busy() {
            if !silent {
                self.silent = false;
                self.feedback = "Проверяем обновления.".into();
            }
            return Ok(());
        }
        let executable = std::env::current_exe()?;
        let channel = Channel::from_executable(&executable).unwrap_or(Channel::Preview);
        let (sender, events) = mpsc::channel();
        let cancel = Cancellation::default();
        let token = cancel.clone();
        thread::Builder::new()
            .name("multifora-update-check".into())
            .spawn(move || {
                let result = updates::check(env!("CARGO_PKG_VERSION"), channel, &token);
                let _ = sender.send(result);
            })?;
        self.silent = silent;
        if !silent {
            self.feedback = "Проверяем обновления.".into();
        }
        self.job = Some(Job { events, cancel });
        Ok(())
    }

    pub fn cancel(&self) {
        if let Some(job) = &self.job {
            job.cancel.cancel();
        }
    }

    pub fn poll(&mut self) {
        let Some(job) = &self.job else { return };
        let result = match job.events.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(io::Error::other("Поток обновления прерван")),
        };
        self.job = None;
        match result {
            Ok(update) => {
                let newer = update.comparison == Some(Ordering::Less);
                let message = newer.then(|| {
                    format!(
                        "Доступно обновление: {} → {}.",
                        update.current, update.latest
                    )
                });
                if newer || !self.silent {
                    self.status = message.clone();
                    self.feedback = message.unwrap_or_else(|| match update.comparison {
                        Some(Ordering::Greater) => format!(
                            "Локальная версия новее выпуска на GitHub: {}.",
                            update.current
                        ),
                        Some(Ordering::Equal) => "Установлена актуальная версия.".into(),
                        _ => format!(
                            "Текущая версия: {}. Выпуск на GitHub: {}.",
                            update.current, update.latest
                        ),
                    });
                }
                self.release_url = if newer { update.release_url } else { None };
            }
            Err(error) if !self.silent => {
                self.feedback = format!("Не удалось проверить обновления. {error}");
            }
            Err(_) => {}
        }
    }
}

impl Desktop {
    pub(super) fn support(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let mut action = None;
        egui::ScrollArea::vertical()
            .id_salt("support_page")
            .show(ui, |ui| {
                let tiles = [
                    ("guide", theme::Icon::Guide, "Руководство"),
                    ("updates", theme::Icon::Updates, "Проверить обновления"),
                    ("document", theme::Icon::Document, "Журнал операций"),
                    ("feedback", theme::Icon::Queue, "Обратная связь"),
                    ("help", theme::Icon::Help, "О программе"),
                ];
                for row in tiles.chunks(3) {
                    ui.columns_const(|columns: &mut [egui::Ui; 3]| {
                        for (column, &(key, icon, title)) in columns.iter_mut().zip(row) {
                            let enabled = key != "updates" || !self.support_state.busy();
                            let response = column
                                .add_enabled_ui(enabled, |ui| {
                                    theme::support_tile(ui, p, icon, title)
                                })
                                .inner;
                            if response.clicked() {
                                action = Some(key);
                            }
                        }
                    });
                    ui.add_space(theme::SECTION_GAP - ui.spacing().item_spacing.y);
                }
                if !self.support_state.feedback.is_empty() {
                    theme::card(p).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(&self.support_state.feedback);
                        if self.support_state.busy() {
                            if ui.button("Отмена").clicked() {
                                self.support_state.cancel();
                            }
                        } else if let Some(url) = &self.support_state.release_url {
                            ui.hyperlink_to("Открыть выпуск на GitHub", url);
                        }
                    });
                }
            });
        match action {
            Some("guide") => ctx.open_url(egui::OpenUrl::new_tab(
                "https://vsemirka200.github.io/multifora/guide/quick-start/",
            )),
            Some("updates") => {
                if let Err(error) = self.support_state.check(false) {
                    self.error(error);
                }
            }
            Some("document") => self.logs = true,
            Some("feedback") => ctx.open_url(egui::OpenUrl::new_tab(
                "https://vsemirka200.github.io/multifora/user/feedback/",
            )),
            Some("help") => self.support_state.about = true,
            _ => {}
        }
    }
    pub(super) fn about_window(&mut self, ctx: &egui::Context) {
        if !self.support_state.about {
            return;
        }
        let mut licenses = false;
        let size = [490.0, 300.0];
        let palette = self.palette;
        let close = theme::dialog(ctx, self.palette, "О программе", size, |ui| {
            ui.vertical_centered(|ui| {
                    if let Some(texture) = theme::app_icon_texture(ui.ctx()) {
                        ui.add(egui::Image::from_texture(&texture).fit_to_exact_size(Vec2::splat(44.0)));
                    }
                    ui.label(RichText::new("Мультифора").heading().strong().color(palette.text));
                    let version = ui.painter().layout_no_wrap(
                        concat!("Версия: ", env!("CARGO_PKG_VERSION")).to_owned(),
                        egui::TextStyle::Small.resolve(ui.style()),
                        palette.muted,
                    );
                    let badge = egui::Frame::new()
                        .fill(palette.surface)
                        .corner_radius(10)
                        .stroke(egui::Stroke::new(1.0, palette.border))
                        .inner_margin(egui::Margin::symmetric(10, 4));
                    ui.allocate_ui_with_layout(
                        version.size() + badge.total_margin().sum(),
                        egui::Layout::top_down(egui::Align::Center),
                        |ui| badge.show(ui, |ui| ui.label(version)),
                    );
                    ui.add_space(theme::FIELD_GAP);
                    ui.label("Мультифора — приложение с открытым исходным кодом для пакетной обработки документов и изображений в Windows.");
                    ui.label("Пакетное переименование · Конвертация · Объединение PDF/DOCX · Сжатие изображений и PDF");
                    ui.label("Конвертация, объединение и сжатие используют CLI, разработанные");
                    ui.allocate_ui_with_layout(
                        [274.0, 0.0].into(),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.label("командой ArtCraft.");
                            licenses = ui.link("Лицензии и авторство").clicked();
                        },
                    );
                });
            ui.horizontal(|ui| {
                let keys = [egui::Key::G, egui::Key::D, egui::Key::C];
                let copy_width = 172.0;
                let other_width =
                    (ui.available_width() - copy_width - 2.0 * ui.spacing().item_spacing.x) / 2.0;
                for (index, label) in ["GitHub (G)", "Документация (D)", "Скопировать версию (C)"]
                    .into_iter()
                    .enumerate()
                {
                    let button = ui.add_sized(
                        [
                            if index == 2 { copy_width } else { other_width },
                            theme::CONTROL,
                        ],
                        egui::Button::new(RichText::new(label).small()),
                    );
                    if button.clicked() || ui.input(|input| input.key_pressed(keys[index])) {
                        match index {
                            0 => ui.ctx().open_url(egui::OpenUrl::new_tab(
                                "https://github.com/VseMirka200/multifora",
                            )),
                            1 => ui.ctx().open_url(egui::OpenUrl::new_tab(
                                "https://vsemirka200.github.io/multifora/",
                            )),
                            _ => ui.ctx().copy_text(
                                concat!("Мультифора ", env!("CARGO_PKG_VERSION")).into(),
                            ),
                        }
                    }
                }
            });
            false
        });
        self.support_state.about = !close;
        if licenses {
            if let Err(error) = super::open_file(
                &self
                    .app
                    .resources
                    .root
                    .join("licenses/Multifora-and-ArtCraft.txt"),
            ) {
                self.error(error);
            }
        }
    }
}

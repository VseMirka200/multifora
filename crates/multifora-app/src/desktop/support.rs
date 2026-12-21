use eframe::egui::{self, RichText, Vec2};
use multifora_platform::{
    profile::Profile,
    updates::{self, Channel, PreparedInstaller, UpdateCheck},
    worker::Cancellation,
};
use std::{
    cmp::Ordering,
    io,
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

use super::{theme, Desktop};

enum Event {
    Check(io::Result<UpdateCheck>),
    Status(String),
    Download(io::Result<PreparedInstaller>),
    Applied(io::Result<String>),
}
struct Job {
    events: Receiver<Event>,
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
    result: Option<UpdateCheck>,
    job: Option<Job>,
    silent: bool,
    applying: bool,
    pub applied: Option<io::Result<String>>,
}
impl Support {
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub fn applying(&self) -> bool {
        self.applying
    }

    pub fn apply(&mut self, installer: PreparedInstaller, profile: Profile) -> io::Result<()> {
        let executable = std::env::current_exe()?;
        let (sender, events) = mpsc::channel();
        let cancel = Cancellation::default();
        thread::Builder::new()
            .name("multifora-update-apply".into())
            .spawn(move || {
                let result = installer.launch(&executable, || {
                    multifora_platform::profile_backup::backup_before_update(&profile).map(drop)
                });
                let _ = sender.send(Event::Applied(result));
            })?;
        self.feedback = "Резервное копирование профиля и проверка установщика".into();
        self.applying = true;
        self.job = Some(Job { events, cancel });
        Ok(())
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
                let _ = sender.send(Event::Check(result));
            })?;
        self.silent = silent;
        if !silent {
            self.feedback = "Проверяем обновления.".into();
        }
        self.job = Some(Job { events, cancel });
        Ok(())
    }
    fn download(&mut self, expected: UpdateCheck, executable: PathBuf) -> io::Result<()> {
        if self.busy() {
            return Ok(());
        }
        let (sender, events) = mpsc::channel();
        let cancel = Cancellation::default();
        let token = cancel.clone();
        thread::Builder::new()
            .name("multifora-update-download".into())
            .spawn(move || {
                let result = updates::prepare(&expected, &executable, &token, &mut |status| {
                    let _ = sender.send(Event::Status(status));
                });
                let _ = sender.send(Event::Download(result));
            })?;
        self.feedback = "Загрузка обновления".into();
        self.job = Some(Job { events, cancel });
        Ok(())
    }
    pub fn cancel(&self) {
        if let Some(job) = &self.job {
            job.cancel.cancel();
        }
    }
    pub fn poll(&mut self) -> Option<PreparedInstaller> {
        let job = self.job.as_ref()?;
        let mut finished = false;
        let mut installer = None;
        for _ in 0..64 {
            match job.events.try_recv() {
                Ok(Event::Check(result)) => {
                    finished = true;
                    match result {
                        Ok(result) => {
                            let newer = result.comparison == Some(Ordering::Less);
                            let message = newer.then(|| {
                                format!(
                                    "Доступно обновление: {} → {}.",
                                    result.current, result.latest
                                )
                            });
                            if newer || !self.silent {
                                self.status = message.clone();
                                self.feedback =
                                    message.unwrap_or_else(|| match result.comparison {
                                        Some(Ordering::Greater) => format!(
                                            "Локальная версия новее выпуска на GitHub: {}.",
                                            result.current
                                        ),
                                        Some(Ordering::Equal) => {
                                            "Установлена актуальная версия.".into()
                                        }
                                        _ => format!(
                                            "Текущая версия: {}. Выпуск на GitHub: {}.",
                                            result.current, result.latest
                                        ),
                                    });
                            }
                            self.result = Some(result);
                        }
                        Err(error) if !self.silent => {
                            self.feedback = format!("Не удалось проверить обновления. {error}")
                        }
                        Err(_) => {}
                    }
                    break;
                }
                Ok(Event::Status(status)) => self.feedback = status,
                Ok(Event::Download(result)) => {
                    finished = true;
                    match result.and_then(|installer| {
                        job.cancel.checkpoint()?;
                        Ok(installer)
                    }) {
                        Ok(value) => installer = Some(value),
                        Err(error) if error.kind() == io::ErrorKind::Interrupted => {
                            self.feedback = "Загрузка обновления отменена.".into();
                        }
                        Err(error) => {
                            self.feedback = format!("Не удалось установить обновление: {error}")
                        }
                    }
                    break;
                }
                Ok(Event::Applied(result)) => {
                    if let Err(error) = &result {
                        self.feedback = format!("Не удалось установить обновление. {error}");
                    }
                    self.applied = Some(result);
                    finished = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.feedback = "Поток обновления прерван".into();
                    if self.applying {
                        self.applied =
                            Some(Err(io::Error::other("Поток подготовки установки прерван")));
                    }
                    finished = true;
                    break;
                }
            }
        }
        if finished {
            self.job = None;
            self.applying = false;
        }
        installer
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
                                .add_enabled_ui(enabled, |ui| theme::support_tile(ui, p, icon, title))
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
                            if !self.support_state.applying() && ui.button("Отмена").clicked() {
                                self.support_state.cancel();
                            }
                            return;
                        }
                        let Some(result) = self.support_state.result.as_ref().filter(|result| {
                            result.comparison == Some(Ordering::Less)
                        }) else {
                            return;
                        };
                        if let Some(url) = &result.release_url {
                            ui.hyperlink_to("Открыть выпуск на GitHub", url);
                        }
                        if !result.installer_available() || !updates::publisher_configured() {
                            return;
                        }
                        let Ok(exe) = std::env::current_exe() else {
                            return;
                        };
                        if Channel::installed(&exe).is_some()
                            && ui
                                .add_enabled(!self.app.busy() && !self.engines.busy(), egui::Button::new("Установить обновление"))
                                .clicked()
                        {
                            let choice = rfd::MessageDialog::new()
                                .set_title("Установка обновления")
                                .set_description(format!(
                                    "Скачать проверенный установщик {} с GitHub и запустить установку?",
                                    result.latest
                                ))
                                .set_buttons(rfd::MessageButtons::YesNo)
                                .show();
                            if choice == rfd::MessageDialogResult::Yes {
                                if let Err(error) = self.support_state.download(result.clone(), exe) {
                                    self.error(error);
                                }
                            }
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

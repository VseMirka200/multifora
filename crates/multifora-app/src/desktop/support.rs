use eframe::egui::{self, RichText, Vec2};
use multifora_platform::{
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
}
impl Support {
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub fn check(&mut self, silent: bool) -> io::Result<()> {
        if self.busy() {
            if !silent {
                self.silent = false;
            }
            return Ok(());
        }
        let executable = std::env::current_exe()?;
        let channel = Channel::installed(&executable).unwrap_or(Channel::Preview);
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
                            let message = match result.comparison {
                                Some(Ordering::Less) => format!(
                                    "Доступно обновление: {} → {}.",
                                    result.current, result.latest
                                ),
                                Some(Ordering::Greater) => {
                                    format!("Локальная версия новее GitHub: {}", result.current)
                                }
                                Some(Ordering::Equal) => {
                                    format!("У вас актуальная версия: {}", result.current)
                                }
                                None => format!(
                                    "Проверка завершена. Текущая: {}, GitHub: {}",
                                    result.current, result.latest
                                ),
                            };
                            if !self.silent || result.comparison == Some(Ordering::Less) {
                                self.status = Some(message.clone());
                            }
                            if !self.silent {
                                self.feedback = message;
                                if result.comparison == Some(Ordering::Less) {
                                    if !result.installer_available {
                                        self.feedback.push_str(" Для этой версии пока нет Rust-установщика того же канала с контрольной суммой.");
                                    } else if std::env::current_exe()
                                        .ok()
                                        .and_then(|path| Channel::installed(&path))
                                        .is_none()
                                    {
                                        self.feedback.push_str(" Автоматическое обновление доступно в установленной Windows-версии.");
                                    }
                                }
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
                    match result {
                        Ok(value) => installer = Some(value),
                        Err(error) => {
                            self.feedback = format!("Не удалось установить обновление: {error}")
                        }
                    }
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.feedback = "Поток обновления прерван".into();
                    finished = true;
                    break;
                }
            }
        }
        if finished {
            self.job = None;
        }
        installer
    }
}

impl Desktop {
    pub(super) fn support(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.palette;
        let mut action = None;
        egui::ScrollArea::vertical().id_salt("support_page").show(ui,|ui|{
            for (key,title,description) in [
                ("guide","Руководство","Настройка операций и обработка файлов."),
                ("updates","Проверить обновления","Посмотреть, доступна ли новая версия."),
                ("save","Журнал операций","Посмотреть ход операций и сообщения об ошибках."),
                ("feedback","Обратная связь","Сообщить об ошибке, задать вопрос или предложить улучшение."),
                ("help","О программе","Версия и сведения о проекте."),
            ]{
                let enabled=key!="updates"||!self.support_state.busy();
                let response=ui.add_enabled_ui(enabled,|ui|theme::support_card(ui,p,key,title,description)).inner;
                if response.clicked(){action=Some(key);}
                if key=="updates"&&!self.support_state.feedback.is_empty(){
                    theme::card(p).show(ui,|ui|{
                        ui.label(&self.support_state.feedback);
                        if self.support_state.busy(){
                            if ui.button("Отмена").clicked(){self.support_state.cancel();}
                        }else if let Some(result)=self.support_state.result.clone(){
                            if result.installer_available&&result.comparison==Some(Ordering::Less){
                                if let Ok(exe)=std::env::current_exe(){
                                    if Channel::installed(&exe).is_some()&&ui.add_enabled(!self.app.busy(),egui::Button::new("Установить обновление")).clicked(){
                                        let choice=rfd::MessageDialog::new().set_title("Установка обновления").set_description(format!("Скачать проверенный установщик {} с GitHub и запустить установку?",result.latest)).set_buttons(rfd::MessageButtons::YesNo).show();
                                        if choice==rfd::MessageDialogResult::Yes{
                                            if let Err(error)=self.support_state.download(result,exe){self.error(error);}
                                        }
                                    }
                                }
                            }
                        }
                    });
                }
                ui.add_space(8.0);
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
            Some("save") => self.logs = true,
            Some("feedback") => ctx.open_url(egui::OpenUrl::new_tab(
                "https://forms.yandex.ru/u/6b14fb6828697b3a35ce6c2a/",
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
        let size = [510.0, 340.0];
        let palette = self.palette;
        let rows = self.app.queue.rows().len();
        let close = theme::dialog(
            ctx,
            self.palette,
            "О программе",
            size,
            |ui| {
                ui.add_space(12.0);
                ui.allocate_ui_with_layout([ui.available_width(), 264.0].into(), egui::Layout::top_down(egui::Align::Center), |ui| {
                    ui.add(egui::Image::new(egui::include_image!("../../../../assets/icon.ico")).fit_to_exact_size(Vec2::splat(52.0)));
                    ui.label(RichText::new("Мультифора").size(22.0).strong().color(palette.text));
                    egui::Frame::new().fill(palette.surface).corner_radius(10)
                        .stroke(egui::Stroke::new(1.0_f32, palette.border))
                        .inner_margin(egui::Margin::symmetric(10, 4))
                        .show(ui, |ui| ui.add(egui::Label::new(RichText::new(concat!("Версия: ", env!("CARGO_PKG_VERSION"))).size(13.0).color(palette.muted)).wrap_mode(egui::TextWrapMode::Extend)));
                    ui.add_space(8.0);
                    ui.label("Мультифора — приложение с открытым исходным кодом для пакетной обработки документов и изображений в Windows.");
                    ui.separator();
                    ui.label("Пакетное переименование · Конвертация · Объединение PDF/DOCX · Сжатие изображений и PDF");
                    ui.add_space(4.0);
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
                        (ui.available_width() - copy_width - 2.0 * ui.spacing().item_spacing.x)
                            / 2.0;
                    for (index, label) in
                        ["GitHub (G)", "Документация (D)", "Скопировать версию (C)"]
                            .into_iter()
                            .enumerate()
                    {
                        let button = ui.add_sized(
                            [
                                if index == 2 { copy_width } else { other_width },
                                theme::CONTROL,
                            ],
                            egui::Button::new(RichText::new(label).size(13.0)),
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
            },
            |ctx| super::visual::capture_dialog(&mut self.capture, ctx, "about", rows),
        );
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

mod dialogs;
#[cfg(windows)]
mod explorer_import;
mod layout;
mod library;
mod motion;
mod operation;
mod pages;
mod parameters;
mod progress;
mod queue;
mod rename;
mod results;
mod settings;
mod support;
mod theme;
mod windows;

use std::{collections::HashSet, path::PathBuf, time::Duration};

use eframe::egui::{self, Align, Layout, RichText};
use jiff::Zoned;
use multifora_app::{
    controller::{refresh_compression_preview, refresh_conversion_preview, Controller, FolderMode},
    queue::Page,
    rename_preview::{refresh_rename, RenamePreview},
};
use multifora_core::{
    formats::{known_extensions, Category, CompressionKind, Format},
    operations::{ConversionOutputMode, ImageOutputMode},
    queue::QueueId,
};
use multifora_platform::metadata::RenameMetadataCache;

use dialogs::Dialog;
use library::Library;
use pages::Pages;
use parameters::DEFAULT_COMPRESSION_PRESET;
use rename::RenameEditor;
use theme::Palette;

pub struct Desktop {
    app: Controller,
    palette: Palette,
    rename: RenameEditor,
    library: Library,
    pages: Pages,
    preview: RenamePreview,
    cache: RenameMetadataCache,
    category: Option<Category>,
    source: Option<Format>,
    target: Option<Format>,
    conversion_mode: ConversionOutputMode,
    conversion_path: String,
    compression_kind: CompressionKind,
    compression_preset: usize,
    image_mode: ImageOutputMode,
    image_path: String,
    pdf_mode: ImageOutputMode,
    pdf_path: String,
    dialog: Option<Dialog>,
    settings: bool,
    settings_page: usize,
    engines: multifora_app::engine_settings::EngineSettings,
    engines_opened: bool,
    help: bool,
    support_state: support::Support,
    logs: bool,
    log_snapshot: Option<String>,
    results: bool,
    result_paths: Option<Vec<PathBuf>>,
    result_technical: bool,
    progress_window: progress::ProgressWindow,
    collapsed: bool,
    dirty: bool,
    selection_anchor: Option<QueueId>,
    closing: bool,
    smoke_frames: Option<u32>,
    #[cfg(windows)]
    copy_requested: Option<Vec<PathBuf>>,
    #[cfg(windows)]
    recycle_requested: Option<(HashSet<QueueId>, bool, bool)>,
    #[cfg(windows)]
    server: Option<multifora_platform::ipc::LocalFileServer>,
    #[cfg(windows)]
    explorer_import: explorer_import::ExplorerImport,
    #[cfg(windows)]
    next_queue_poll: std::time::Instant,
}

impl Desktop {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        mut app: Controller,
        startup: Vec<PathBuf>,
        smoke: bool,
    ) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        theme::install_fonts(&cc.egui_ctx);
        let palette = theme::apply(&cc.egui_ctx, &app.settings.theme_mode);
        let rename = RenameEditor::restore(app.settings.template_session.as_ref());
        if app.queue.filter.page == Page::Home {
            app.queue.filter.page = Page::Rename;
        }
        let conversion_mode = match app.settings.conversion_output_mode.as_str() {
            "alongside" => ConversionOutputMode::Alongside,
            "source_subfolder" => ConversionOutputMode::SourceSubfolder,
            "custom" => ConversionOutputMode::Custom,
            _ => ConversionOutputMode::Ask,
        };
        let image_mode = match app.settings.image_compression_output_mode.as_str() {
            "replace" => ImageOutputMode::Replace,
            "custom" => ImageOutputMode::Custom,
            _ => ImageOutputMode::Alongside,
        };
        let conversion_path = app.settings.conversion_output_path.clone();
        let image_path = app.settings.image_compression_output_path.clone();
        #[cfg(windows)]
        let server = if smoke {
            None
        } else {
            match multifora_platform::ipc::LocalFileServer::start(app.profile.clone()) {
                Ok(server) => Some(server),
                Err(error) => {
                    app.log(&format!("IPC: {error}"), "ERROR");
                    None
                }
            }
        };
        let mut result = Self {
            app,
            palette,
            rename,
            library: Library::default(),
            pages: Pages::default(),
            preview: RenamePreview::default(),
            cache: RenameMetadataCache::default(),
            category: None,
            source: None,
            target: None,
            conversion_mode,
            conversion_path,
            compression_kind: CompressionKind::Image,
            compression_preset: DEFAULT_COMPRESSION_PRESET,
            image_mode,
            image_path,
            pdf_mode: ImageOutputMode::Alongside,
            pdf_path: String::new(),
            dialog: None,
            settings: false,
            settings_page: 0,
            engines: Default::default(),
            engines_opened: false,
            help: false,
            support_state: Default::default(),
            logs: false,
            log_snapshot: None,
            results: false,
            result_paths: None,
            result_technical: false,
            progress_window: progress::ProgressWindow::default(),
            collapsed: false,
            dirty: true,
            selection_anchor: None,
            closing: false,
            smoke_frames: smoke.then_some(0),
            #[cfg(windows)]
            copy_requested: None,
            #[cfg(windows)]
            recycle_requested: None,
            #[cfg(windows)]
            server,
            #[cfg(windows)]
            explorer_import: explorer_import::ExplorerImport::default(),
            #[cfg(windows)]
            next_queue_poll: std::time::Instant::now(),
        };
        if !smoke && result.app.settings.auto_update_engines {
            if let Err(error) = result.engines.start(
                result.app.resources.clone(),
                multifora_app::engine_settings::Action::AutoUpdate,
            ) {
                result.engines.feedback = error.to_string();
            }
        }
        if !smoke && result.app.settings.auto_check_updates {
            if let Err(error) = result.support_state.check(true) {
                result.app.log(&error.to_string(), "WARN");
            }
        }
        #[cfg(windows)]
        if !smoke {
            result
                .explorer_import
                .extend(startup, std::time::Instant::now());
        } else {
            result.receive_paths(startup);
        }
        #[cfg(not(windows))]
        result.receive_paths(startup);
        result
    }
    fn error(&mut self, error: impl ToString) {
        let message = error.to_string();
        self.app.log(&message, "ERROR");
        self.dialog = Some(Dialog::Message("Ошибка".into(), message));
    }
    fn receive_paths(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        if paths.iter().any(|path| path.is_dir()) {
            // Пока открыто другое окно, оставляем входные пути на диске.
            // Это сохраняет текущее подтверждение операции при запуске из Проводника.
            if self.dialog.is_some() {
                if let Err(error) =
                    multifora_platform::ipc::enqueue_files(&self.app.profile, &paths)
                {
                    self.app.log(&error.to_string(), "ERROR");
                }
            } else {
                self.dialog = Some(Dialog::Folders(paths));
            }
        } else if let Err(error) = self.app.import(paths, FolderMode::Folder) {
            self.error(error);
        }
        self.dirty = true;
    }
    fn add_files(&mut self) {
        let extensions = known_extensions()
            .into_iter()
            .map(|ext| ext.trim_start_matches('.'))
            .collect::<Vec<_>>();
        if let Some(paths) = rfd::FileDialog::new()
            .set_title("Добавить файлы")
            .add_filter("Поддерживаемые файлы", &extensions)
            .pick_files()
        {
            self.receive_paths(paths);
        }
    }
    fn add_folder(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Добавить папку")
            .pick_folder()
        {
            self.receive_paths(vec![path]);
        }
    }
    fn refresh(&mut self) {
        if self.app.queue.filter.page == Page::Convert && self.category.is_none() {
            let formats = self
                .app
                .queue
                .selected_files(false, true)
                .iter()
                .map(|file| Format::from_path(&file.path))
                .collect::<Option<HashSet<_>>>();
            if let Some(formats) = formats.filter(|formats| !formats.is_empty()) {
                let mut categories = Category::ALL.into_iter().filter(|category| {
                    formats
                        .iter()
                        .all(|format| category.sources().contains(format))
                });
                if let (Some(category), None) = (categories.next(), categories.next()) {
                    self.category = Some(category);
                    if formats.len() == 1 {
                        self.source = formats.iter().copied().next();
                    }
                    if self.source == Some(Format::Pdf) {
                        self.target = Some(Format::Docx);
                    }
                }
            }
        }
        self.app.queue.filter.category = self.category;
        self.app.queue.filter.source = self.source;
        match self.app.queue.filter.page {
            Page::Rename => {
                self.preview = match self.rename.typed() {
                    Ok(rule) => refresh_rename(
                        &mut self.app.queue,
                        &rule,
                        Zoned::now().date(),
                        &mut self.cache,
                    )
                    .unwrap_or_else(|error| RenamePreview {
                        error: Some(error.to_string()),
                        ..Default::default()
                    }),
                    Err(error) => {
                        self.app.queue.reset_previews();
                        RenamePreview {
                            error: Some(error),
                            ..Default::default()
                        }
                    }
                };
            }
            Page::Convert => {
                if let Some(request) = self.conversion() {
                    refresh_conversion_preview(&mut self.app.queue, &request);
                } else {
                    self.app.queue.reset_previews();
                }
            }
            Page::Compress => {
                let request = self.compression();
                refresh_compression_preview(&mut self.app.queue, &request);
            }
            _ => self.app.queue.reset_previews(),
        }
        self.dirty = false;
    }
    fn set_page(&mut self, page: Page) {
        if page != Page::Merge {
            self.pages.clear();
        }
        self.app.queue.filter.page = page;
        self.settings = false;
        self.help = false;
        self.dirty = true;
        self.save();
    }
    fn save(&mut self) {
        if let Err(error) = self.save_profile() {
            self.app.status = error.to_string();
        }
    }
    fn save_profile(&mut self) -> std::io::Result<()> {
        self.app.settings.template_session = Some(self.rename.session());
        self.app.settings.conversion_output_mode = self.conversion_mode.id().into();
        self.app.settings.conversion_output_path = self.conversion_path.clone();
        self.app.settings.image_compression_output_mode = self.image_mode.id().into();
        self.app.settings.image_compression_output_path = self.image_path.clone();
        self.app.save_settings()
    }
    fn result_action(&mut self, action: results::Action) {
        match action {
            results::Action::Open(path) => {
                if let Err(error) = open_file(&path) {
                    self.error(error);
                }
            }
            results::Action::All(paths) => self.result_paths = Some(paths),
        }
    }
    fn undo_rename(&mut self) {
        if let Err(error) = self.app.undo_rename() {
            self.error(error);
        }
    }

    fn result_shortcut(&mut self, folders: bool) {
        let paths = self
            .app
            .last_result
            .as_ref()
            .map(|result| results::paths(result, folders))
            .unwrap_or_default();
        match paths.as_slice() {
            [] => {}
            [path] => self.result_action(results::Action::Open(path.clone())),
            _ => self.result_paths = Some(paths),
        }
    }
}

fn consume_key_press(ctx: &egui::Context, key: egui::Key) -> bool {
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

fn open_file(path: &std::path::Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        multifora_platform::shell::open_path(path)
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map(|_| ())
    }
}

impl eframe::App for Desktop {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let context = ui.ctx().clone();
        let ctx = &context;
        if ctx.global_style().visuals.panel_fill != self.palette.window {
            self.palette = theme::apply(ctx, &self.app.settings.theme_mode);
        }
        let was_busy = self.app.busy();
        let was_operating = self.app.operating();
        let count = self.app.queue.rows().len();
        self.app.poll();
        self.engines.poll();
        if let Some(installer) = self.support_state.poll() {
            if self.app.busy() {
                self.error("Операция выполняется. Повторите обновление после завершения.");
            } else {
                let result = self
                    .save_profile()
                    .and_then(|()| {
                        multifora_platform::profile_backup::backup_before_update(&self.app.profile)
                    })
                    .and_then(|_| std::env::current_exe())
                    .and_then(|exe| installer.launch(&exe));
                match result {
                    Ok(name) => {
                        self.app.status = format!("Установщик {name} запущен");
                        self.closing = true;
                    }
                    Err(error) => self.error(error),
                }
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
        #[cfg(windows)]
        if self.smoke_frames.is_none() && !self.closing {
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
            if self.app.busy() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.dialog = Some(Dialog::Close);
            } else {
                self.engines.cancel();
                self.support_state.cancel();
                self.save();
            }
        }
        let dialog_open =
            self.dialog.is_some() || self.library.active() || self.logs || self.support_state.about;
        if !dialog_open && !ctx.egui_wants_keyboard_input() {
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
                if key.is_some_and(|key| ctx.input(|i| i.key_pressed(key))) && self.launch_state().1
                {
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
                self.request_queue_removal(self.app.queue.visible_ids(true), false);
            }
        }
        if self.dirty {
            self.refresh();
        }
        if self.app.queue.filter.page == Page::Merge && !self.app.busy() {
            self.pages.sync(&self.app, false);
            self.pages.poll();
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
                    if !self.collapsed
                        && !matches!(self.app.queue.filter.page, Page::Merge | Page::Home)
                    {
                        theme::card(self.palette).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add_enabled_ui(!self.app.busy(), |ui| self.parameters(ui));
                        });
                        ui.add_space(theme::SECTION_GAP - ui.spacing().item_spacing.y);
                    }
                    ui.scope(|ui| self.queue_toolbar(ui));
                    ui.add_space(theme::SECTION_GAP - ui.spacing().item_spacing.y);
                    let footer_height = self.footer_controls_height(ui)
                        + ui.text_style_height(&egui::TextStyle::Small)
                        + theme::GAP
                        + 2.0 * ui.spacing().item_spacing.y;
                    let merge = self.app.queue.filter.page == Page::Merge;
                    let queue_card = theme::card(self.palette).inner_margin(if merge {
                        theme::CARD_INSET
                    } else {
                        0
                    });
                    let queue_spacing = queue_card.total_margin().sum().y + theme::SECTION_GAP;
                    let height = (ui.available_height() - footer_height - queue_spacing).max(120.0);
                    let queue_rect = if merge {
                        let ids = self.app.queue.visible_ids(true);
                        ui.horizontal_top(|ui| {
                            theme::card(self.palette).show(ui, |ui| {
                                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                    ui.set_width(176.0);
                                    ui.set_height(height);
                                    ui.label(
                                        RichText::new("Исходные документы")
                                            .size(theme::SECTION_TEXT_SIZE)
                                            .strong(),
                                    );
                                    let (selected, _) = self.app.queue.selected_ids(true, true);
                                    ui.label(
                                        RichText::new(format!("В работу: {}", selected.len()))
                                            .small()
                                            .color(self.palette.muted),
                                    );
                                    egui::ScrollArea::vertical().id_salt("merge_sources").show(
                                        ui,
                                        |ui| {
                                            let mut changes = Vec::new();
                                            for (index, row) in ids
                                                .iter()
                                                .filter_map(|&id| self.app.queue.row(id))
                                                .enumerate()
                                            {
                                                if index > 0 {
                                                    ui.separator();
                                                }
                                                let mut checked = row.checked;
                                                if ui
                                                    .add_enabled(
                                                        !self.app.busy(),
                                                        theme::checkbox(
                                                            &mut checked,
                                                            row.item.name.to_string_lossy(),
                                                        ),
                                                    )
                                                    .changed()
                                                {
                                                    changes.push((row.id, checked));
                                                }
                                            }
                                            for (id, checked) in changes {
                                                self.app.queue.set_checked(id, checked);
                                                self.dirty = true;
                                            }
                                        },
                                    );
                                })
                            });
                            theme::card(self.palette)
                                .fill(self.palette.nav)
                                .show(ui, |ui| {
                                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.set_height(height);
                                        if ids.is_empty() {
                                            self.table(ui);
                                        } else {
                                            self.pages.show(ui, &self.app);
                                        }
                                    })
                                })
                                .response
                                .rect
                        })
                        .inner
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
                                self.table(ui);
                            })
                            .response
                            .rect
                    };
                    if !dialog_open && !self.app.busy() {
                        theme::drop_outline(ui, queue_rect, self.palette.accent);
                    }
                    ui.add_space(theme::SECTION_GAP - ui.spacing().item_spacing.y);
                    ui.scope(|ui| self.footer(ui));
                });
            });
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
        #[cfg(windows)]
        if let Some((ids, files, folders)) = self.recycle_requested.take() {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            match _frame.window_handle().map(|handle| handle.as_raw()) {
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
        #[cfg(windows)]
        if let Some(paths) = self.copy_requested.take() {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if !paths.is_empty() {
                match _frame.window_handle().map(|handle| handle.as_raw()) {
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
        if let Some(frames) = &mut self.smoke_frames {
            *frames += 1;
            if *frames >= 3 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if self.app.busy() || self.engines.busy() || self.pages.busy() || self.support_state.busy()
        {
            ctx.request_repaint_after(Duration::from_millis(30));
        } else if self.smoke_frames.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        #[cfg(windows)]
        if self.smoke_frames.is_none() {
            // Сохраняем опрос резервной файловой очереди Проводника в простое.
            let delay = if self.dialog.is_some() {
                Duration::from_millis(500)
            } else {
                let next = self
                    .explorer_import
                    .deadline()
                    .map_or(self.next_queue_poll, |deadline| {
                        deadline.min(self.next_queue_poll)
                    });
                next.saturating_duration_since(std::time::Instant::now())
            };
            ctx.request_repaint_after(delay);
        }
    }
}

#[cfg(test)]
mod tests;

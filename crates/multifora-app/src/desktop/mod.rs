mod compression_estimate;
mod dialogs;
#[cfg(windows)]
mod explorer_import;
mod frame;
mod layout;
mod motion;
mod operation;
mod pages;
mod parameters;
mod path_intake;
mod progress;
mod queue;
mod rename;
mod results;
mod settings;
mod shortcuts;
mod support;
mod theme;
mod windows;
mod workspace;

use std::{collections::HashSet, path::PathBuf};

use multifora_app::{
    controller::{refresh_compression_preview, refresh_conversion_preview, Controller, FolderMode},
    queue::Page,
    rename_preview::RenamePreview,
};
use multifora_core::{
    formats::{known_extensions, Category, CompressionKind, Format},
    operations::{ConversionOutputMode, ImageOutputMode},
    queue::QueueId,
};
use multifora_platform::metadata::RenameMetadataCache;

use dialogs::Dialog;
use pages::Pages;
use parameters::DEFAULT_COMPRESSION_PRESET;
use rename::{library::Library, preview::Task, RenameEditor};
use shortcuts::consume_key_press;
use theme::Palette;

pub struct Desktop {
    app: Controller,
    palette: Palette,
    rename: RenameEditor,
    library: Library,
    pages: Pages,
    preview: RenamePreview,
    cache: RenameMetadataCache,
    rename_preview_task: Task,
    path_intake: path_intake::PathIntake,
    category: Option<Category>,
    source: Option<Format>,
    target: Option<Format>,
    conversion_mode: ConversionOutputMode,
    conversion_path: String,
    compression_kind: CompressionKind,
    inferred_compression_kind: Option<CompressionKind>,
    compression_preset: usize,
    compression_estimates: compression_estimate::Estimates,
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
    dirty: bool,
    selection_anchor: Option<QueueId>,
    queue_gestures: queue::QueueGestures,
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
        theme::set_button_hints_disabled(&cc.egui_ctx, app.settings.disable_button_hints);
        let palette = theme::apply(&cc.egui_ctx, &app.settings.theme_mode);
        let rename = RenameEditor::restore(app.settings.template_session.as_ref());
        if app.queue.filter.page == Page::Home {
            app.queue.filter.page = Page::Rename;
        }
        let conversion_mode = app.settings.conversion_mode();
        let image_mode = app.settings.image_output_mode();
        let conversion_path = app.settings.conversion_output_path.clone();
        let image_path = app.settings.image_compression_output_path.clone();
        #[cfg(windows)]
        let server = if smoke {
            None
        } else {
            match multifora_platform::ipc::LocalFileServer::start_persistent(app.profile.clone()) {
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
            rename_preview_task: Task::default(),
            path_intake: path_intake::PathIntake::default(),
            category: None,
            source: None,
            target: None,
            conversion_mode,
            conversion_path,
            compression_kind: CompressionKind::Image,
            inferred_compression_kind: None,
            compression_preset: DEFAULT_COMPRESSION_PRESET,
            compression_estimates: compression_estimate::Estimates::default(),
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
            dirty: true,
            selection_anchor: None,
            queue_gestures: queue::QueueGestures::default(),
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
        #[cfg(windows)]
        if !smoke {
            if let Err(error) =
                multifora_platform::ipc::enqueue_files(&result.app.profile, &startup)
            {
                result.app.log(&error.to_string(), "WARNING");
                result
                    .explorer_import
                    .extend(startup, std::time::Instant::now());
            }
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
        self.path_intake.submit(paths);
    }
    fn accept_paths(&mut self, paths: Vec<PathBuf>, kinds: path_intake::PathKinds, explorer: bool) {
        if kinds.folders {
            self.dialog = Some(Dialog::Folders {
                paths,
                explorer,
                has_files: kinds.files,
            });
        } else {
            self.start_path_import(paths, FolderMode::Folder, explorer);
        }
    }

    fn start_path_import(&mut self, paths: Vec<PathBuf>, mode: FolderMode, explorer: bool) {
        self.dirty = true;
        #[cfg(windows)]
        if explorer {
            match self.app.import_with_receipt(paths, mode) {
                Ok(receipt) => self.explorer_import.set_receipt(receipt),
                Err(error) => {
                    self.explorer_import.defer();
                    self.error(format!("{error}. Заявка сохранена для следующего запуска."));
                }
            }
            return;
        }
        #[cfg(not(windows))]
        let _ = explorer;
        if let Err(error) = self.app.import(paths, mode) {
            self.error(error);
        }
    }
    fn add_files(&mut self) {
        let extensions = known_extensions()
            .into_iter()
            .map(|ext| ext.trim_start_matches('.'))
            .collect::<Vec<_>>();
        if let Some(paths) = rfd::FileDialog::new()
            .set_title("Добавить файлы")
            .add_filter("Поддерживаемые файлы", &extensions)
            .add_filter("Все файлы", &["*"])
            .pick_files()
        {
            self.start_path_import(paths, FolderMode::Folder, false);
        }
    }
    fn add_folder(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Добавить папку")
            .pick_folder()
        {
            self.accept_paths(
                vec![path],
                path_intake::PathKinds {
                    folders: true,
                    files: false,
                },
                false,
            );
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
            Page::Rename if !self.app.scanning() => self.refresh_rename_preview(),
            Page::Rename => {}
            Page::Convert => {
                if let Some(request) = self.conversion() {
                    refresh_conversion_preview(&mut self.app.queue, &request);
                } else {
                    self.app.queue.reset_previews();
                }
            }
            Page::Compress => {
                self.infer_compression_kind();
                let request = self.compression();
                refresh_compression_preview(&mut self.app.queue, &request);
            }
            _ => self.app.queue.reset_previews(),
        }
        self.dirty = false;
    }
    fn set_page(&mut self, page: Page) {
        self.queue_gestures.cancel();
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

#[cfg(test)]
mod tests;

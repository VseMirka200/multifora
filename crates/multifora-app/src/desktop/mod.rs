mod library;
mod pages;
mod rename;
mod theme;

use std::{collections::HashSet, path::PathBuf, time::Duration};

use chrono::Local;
use eframe::egui::{self, Align, ComboBox, Layout, RichText, Vec2};
use egui_extras::{Column, TableBuilder};
use multifora_app::{
    controller::{
        format_size, refresh_compression_preview, refresh_conversion_preview, source_formats,
        Controller, FolderMode, PreparedOperation,
    },
    queue::{extension_options, Page, RenameTone, SortColumn, FILE_TYPES},
    rename_preview::{refresh_rename, RenamePreview},
};
use multifora_core::{
    formats::{known_extensions, supports_image_quality, Category, CompressionKind, Format},
    operations::{
        CompressionRequest, ConversionOutputMode, ConversionRequest, ImageOutputMode,
        OperationRequest, PdfMethod,
    },
    queue::QueueId,
};
use multifora_platform::metadata::RenameMetadataCache;

use library::Library;
use pages::Pages;
use rename::RenameEditor;
use theme::{Palette, ACTION, ROW};

enum Dialog {
    Message(String, String),
    Folders(Vec<PathBuf>),
    Confirm(Option<PreparedOperation>, String),
    Remove(HashSet<QueueId>, bool, bool),
    ManualRename(QueueId, String),
    Close,
}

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
    quality: u8,
    pdf_method: PdfMethod,
    image_mode: ImageOutputMode,
    image_path: String,
    pdf_mode: ImageOutputMode,
    pdf_path: String,
    dialog: Option<Dialog>,
    settings: bool,
    help: bool,
    logs: bool,
    results: bool,
    collapsed: bool,
    dirty: bool,
    closing: bool,
    smoke_frames: Option<u32>,
    #[cfg(windows)]
    copy_requested: Option<Vec<PathBuf>>,
    #[cfg(windows)]
    recycle_requested: Option<(HashSet<QueueId>, bool, bool)>,
    #[cfg(windows)]
    server: Option<multifora_platform::ipc::LocalFileServer>,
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
            quality: 85,
            pdf_method: PdfMethod::Auto,
            image_mode,
            image_path,
            pdf_mode: ImageOutputMode::Alongside,
            pdf_path: String::new(),
            dialog: None,
            settings: false,
            help: false,
            logs: false,
            results: false,
            collapsed: false,
            dirty: true,
            closing: false,
            smoke_frames: smoke.then_some(0),
            #[cfg(windows)]
            copy_requested: None,
            #[cfg(windows)]
            recycle_requested: None,
            #[cfg(windows)]
            server,
            #[cfg(windows)]
            next_queue_poll: std::time::Instant::now(),
        };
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
            // If another modal is open, keep the input on disk; do not overwrite
            // an operation confirmation with a new Explorer arrival.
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
    fn conversion(&self, sample: bool) -> Option<ConversionRequest> {
        Some(ConversionRequest {
            conversion_type: self.category?,
            target_format: self.target?,
            output_mode: self.conversion_mode,
            output_dir: PathBuf::from(&self.conversion_path),
            sample,
            source_format: self.source,
            page_exports: Vec::new(),
        })
    }
    fn compression(&self) -> CompressionRequest {
        CompressionRequest {
            level: self.quality,
            compression_type: self.compression_kind,
            pdf_method: self.pdf_method,
            replace_pdf: self.pdf_mode == ImageOutputMode::Replace,
            image_output_mode: self.image_mode,
            image_output_dir: PathBuf::from(&self.image_path),
            pdf_output_dir: if self.pdf_mode == ImageOutputMode::Custom {
                PathBuf::from(&self.pdf_path)
            } else {
                PathBuf::new()
            },
        }
    }
    fn refresh(&mut self) {
        self.app.queue.filter.category = self.category;
        self.app.queue.filter.source = self.source;
        match self.app.queue.filter.page {
            Page::Rename => {
                self.preview = match self.rename.typed() {
                    Ok(rule) => refresh_rename(
                        &mut self.app.queue,
                        &rule,
                        Local::now().date_naive(),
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
                if let Some(request) = self.conversion(false) {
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
        self.app.settings.template_session = Some(self.rename.session());
        self.app.settings.conversion_output_mode = self.conversion_mode.id().into();
        self.app.settings.conversion_output_path = self.conversion_path.clone();
        self.app.settings.image_compression_output_mode = self.image_mode.id().into();
        self.app.settings.image_compression_output_path = self.image_path.clone();
        if let Err(error) = self.app.save_settings() {
            self.app.status = error.to_string();
        }
    }
    fn confirm(&mut self, prepared: PreparedOperation, message: String) {
        if !prepared.changes_sources()
            && (self.app.settings.disable_warning_dialogs
                || self.app.settings.skip_copy_confirmations)
        {
            if let Err(error) = self.app.start(prepared) {
                self.error(error);
            }
        } else {
            self.dialog = Some(Dialog::Confirm(Some(prepared), message));
        }
    }
    fn launch(&mut self, sample: bool) {
        if self.app.busy() {
            return;
        }
        if self.dirty {
            self.refresh();
        }
        match self.app.queue.filter.page {
            Page::Rename => {
                if !self.preview.can_start() {
                    return;
                }
                let request = self.preview.request.clone().expect("validated preview");
                let message = format!(
                    "Изменятся имена {} файлов или папок в их исходных папках.",
                    request.pairs.len()
                );
                self.confirm(
                    PreparedOperation {
                        request: OperationRequest::Rename(request),
                        files: self.preview.files.clone(),
                        hidden_checked: self.preview.hidden_checked,
                    },
                    message,
                );
            }
            Page::Convert => {
                let Some(mut req) = self.conversion(sample) else {
                    return;
                };
                if req.output_mode == ConversionOutputMode::Ask {
                    let choice = rfd::MessageDialog::new()
                        .set_title("Куда сохранить результаты")
                        .set_description(
                            "Сохранить рядом с исходниками? Выберите «Нет», чтобы указать папку.",
                        )
                        .set_buttons(rfd::MessageButtons::YesNoCancel)
                        .show();
                    match choice {
                        rfd::MessageDialogResult::Yes => {
                            req.output_mode = ConversionOutputMode::Alongside
                        }
                        rfd::MessageDialogResult::No => {
                            let Some(folder) = rfd::FileDialog::new()
                                .set_title("Папка результатов")
                                .pick_folder()
                            else {
                                return;
                            };
                            req.output_mode = ConversionOutputMode::Custom;
                            req.output_dir = folder;
                        }
                        _ => return,
                    }
                }
                match self.app.prepare_conversion(req) {
                    Ok(p) => {
                        let message = format!("Конвертировать файлов: {}?", p.files.len());
                        self.confirm(p, message);
                    }
                    Err(error) => self.error(error),
                }
            }
            Page::Compress => match self.app.prepare_compression(self.compression()) {
                Ok(p) => {
                    let message = format!(
                        "Сжать файлов: {}?{}",
                        p.files.len(),
                        if p.changes_sources() {
                            "\nИсходные файлы будут заменены только меньшими результатами."
                        } else {
                            ""
                        }
                    );
                    self.confirm(p, message);
                }
                Err(error) => self.error(error),
            },
            Page::Merge => {
                self.pages.sync(&self.app, true);
                let order = match self.pages.order_for(&self.app) {
                    Ok(order) => order,
                    Err(error) => {
                        self.error(error);
                        return;
                    }
                };
                match self.app.merge_plan(&order) {
                    Ok((plan, files, hidden_checked)) => {
                        if !self.pages.matches_plan(&plan) {
                            self.error("Исходные файлы изменились. Обновите предпросмотр.");
                            return;
                        }
                        let mut dialog = rfd::FileDialog::new()
                            .set_title("Куда сохранить объединенный документ");
                        if let Some(first) = files.first() {
                            dialog = dialog.set_directory(&first.folder);
                        }
                        let ext = plan.output_formats[0].id();
                        for format in &plan.output_formats {
                            dialog = dialog.add_filter(format.id().to_uppercase(), &[format.id()]);
                        }
                        let Some(mut path) = dialog
                            .set_file_name(format!("Объединенный_документ.{ext}"))
                            .save_file()
                        else {
                            return;
                        };
                        if path.extension().is_none() {
                            path.set_extension(ext);
                        }
                        if path.exists() {
                            self.error(
                                "Выберите новое имя: существующие файлы не перезаписываются.",
                            );
                            return;
                        }
                        match plan.request(path) {
                            Ok(request) => {
                                let message = format!(
                                    "Объединить документы в {}?\n{}",
                                    request.output_format.id().to_uppercase(),
                                    request.output_path.display()
                                );
                                self.confirm(
                                    PreparedOperation {
                                        request: OperationRequest::Merge(request),
                                        files,
                                        hidden_checked,
                                    },
                                    message,
                                );
                            }
                            Err(error) => self.error(error),
                        }
                    }
                    Err(error) => self.error(error),
                }
            }
            Page::Home => {}
        }
    }
    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (page, icon, label) in [
                (Page::Rename, "rename", "Переименование"),
                (Page::Convert, "convert", "Конвертация"),
                (Page::Compress, "compress", "Сжатие"),
                (Page::Merge, "merge", "Объединение"),
            ] {
                let selected = self.app.queue.filter.page == page && !self.settings && !self.help;
                let response = ui
                    .scope(|ui| {
                        if selected {
                            ui.visuals_mut().widgets.inactive.bg_fill = self.palette.selection;
                            ui.visuals_mut().widgets.inactive.fg_stroke.color = self.palette.accent;
                        }
                        theme::icon_button(ui, icon, label)
                    })
                    .inner;
                if response.double_clicked() && page != Page::Merge {
                    self.collapsed = !self.collapsed;
                }
                if response.clicked() {
                    self.set_page(page);
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::icon_button(ui, "help", "Справка").clicked() {
                    self.help = !self.help;
                    self.settings = false;
                }
                if theme::icon_button(ui, "settings", "Настройки").clicked() {
                    self.settings = !self.settings;
                    self.help = false;
                }
            });
        });
    }
    fn parameters(&mut self, ui: &mut egui::Ui) {
        match self.app.queue.filter.page {
            Page::Rename => {
                if self.rename.show(ui) {
                    self.dirty = true;
                    self.save();
                }
                ui.horizontal(|ui| {
                    if ui.button("Сохранить").clicked() {
                        self.library.begin_save(&self.rename, &self.app);
                    }
                    if ui.button("Шаблоны").clicked() {
                        self.library.open = true;
                    }
                });
                if let Some(error) = &self.preview.error {
                    ui.colored_label(self.palette.error, error);
                } else {
                    ui.colored_label(
                        self.palette.muted,
                        "Предпросмотр обновляется автоматически.",
                    );
                }
            }
            Page::Convert => {
                ui.horizontal_wrapped(|ui| {
                    ui.vertical(|ui| {
                        ui.label("Тип файла");
                        let old = self.category;
                        ComboBox::from_id_salt("category")
                            .selected_text(self.category.map_or("Выберите тип", Category::label))
                            .show_ui(ui, |ui| {
                                for category in Category::ALL {
                                    ui.selectable_value(
                                        &mut self.category,
                                        Some(category),
                                        category.label(),
                                    );
                                }
                            });
                        if old != self.category {
                            self.source = None;
                            self.target = None;
                            self.dirty = true;
                        }
                    });
                    if let Some(category) = self.category {
                        let sources = source_formats(&self.app.queue, category);
                        ui.vertical(|ui| {
                            ui.label("Исходный формат");
                            let old = self.source;
                            ComboBox::from_id_salt("source")
                                .selected_text(self.source.map_or("Все подходящие", Format::label))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut self.source, None, "Все подходящие");
                                    for format in sources {
                                        ui.selectable_value(
                                            &mut self.source,
                                            Some(format),
                                            format.label(),
                                        );
                                    }
                                });
                            if old != self.source {
                                self.target = None;
                                self.dirty = true;
                            }
                        });
                        let targets = self.app.compatible_targets(category, self.source);
                        ui.vertical(|ui| {
                            ui.label("Целевой формат");
                            ComboBox::from_id_salt("target")
                                .selected_text(self.target.map_or("Выберите формат", Format::label))
                                .show_ui(ui, |ui| {
                                    for format in targets {
                                        if ui
                                            .selectable_value(
                                                &mut self.target,
                                                Some(format),
                                                format.label(),
                                            )
                                            .changed()
                                        {
                                            self.dirty = true;
                                        }
                                    }
                                });
                        });
                    }
                    ui.vertical(|ui| {
                        ui.label("Сохранение");
                        ComboBox::from_id_salt("conversion_output")
                            .selected_text(conversion_label(self.conversion_mode))
                            .show_ui(ui, |ui| {
                                for mode in [
                                    ConversionOutputMode::Ask,
                                    ConversionOutputMode::Alongside,
                                    ConversionOutputMode::SourceSubfolder,
                                    ConversionOutputMode::Custom,
                                ] {
                                    if ui
                                        .selectable_value(
                                            &mut self.conversion_mode,
                                            mode,
                                            conversion_label(mode),
                                        )
                                        .changed()
                                    {
                                        self.dirty = true;
                                    }
                                }
                            });
                    });
                });
                if self.conversion_mode == ConversionOutputMode::Custom
                    && folder_field(ui, &mut self.conversion_path)
                {
                    self.dirty = true;
                }
            }
            Page::Compress => {
                ui.horizontal_wrapped(|ui| {
                    ui.vertical(|ui| {
                        ui.label("Тип файлов");
                        ui.horizontal(|ui| {
                            for (kind, label) in [
                                (CompressionKind::Image, "Изображения"),
                                (CompressionKind::Pdf, "PDF документы"),
                            ] {
                                if ui
                                    .selectable_value(&mut self.compression_kind, kind, label)
                                    .changed()
                                {
                                    self.dirty = true;
                                }
                            }
                        });
                    });
                    if self.compression_kind == CompressionKind::Image {
                        let files = self.app.queue.selected_files(true, true);
                        let lossy = files.is_empty()
                            || files.iter().any(|file| supports_image_quality(&file.path));
                        ui.vertical(|ui| {
                            ui.label("Сжатие изображений");
                            if lossy {
                                ui.horizontal(|ui| {
                                    for q in [40, 65, 85, 95] {
                                        if ui
                                            .selectable_value(&mut self.quality, q, format!("{q}%"))
                                            .changed()
                                        {
                                            self.dirty = true;
                                        }
                                    }
                                });
                            } else {
                                ui.label("Автоматически");
                            }
                        });
                    } else {
                        ui.vertical(|ui| {
                            ui.label("Метод сжатия PDF");
                            ui.horizontal(|ui| {
                                for (method, label) in [
                                    (PdfMethod::Auto, "Авто"),
                                    (PdfMethod::Max, "Максимум"),
                                    (PdfMethod::Quality, "Качество"),
                                    (PdfMethod::Optimize, "Оптимизация"),
                                ] {
                                    if ui
                                        .selectable_value(&mut self.pdf_method, method, label)
                                        .changed()
                                    {
                                        self.dirty = true;
                                    }
                                }
                            });
                        });
                    }
                    let mode = if self.compression_kind == CompressionKind::Image {
                        &mut self.image_mode
                    } else {
                        &mut self.pdf_mode
                    };
                    ui.vertical(|ui| {
                        ui.label("Сохранение");
                        ComboBox::from_id_salt("compression_output")
                            .selected_text(image_label(*mode))
                            .show_ui(ui, |ui| {
                                for choice in [
                                    ImageOutputMode::Replace,
                                    ImageOutputMode::Alongside,
                                    ImageOutputMode::Custom,
                                ] {
                                    if ui
                                        .selectable_value(mode, choice, image_label(choice))
                                        .changed()
                                    {
                                        self.dirty = true;
                                    }
                                }
                            });
                    });
                });
                if self.compression_kind == CompressionKind::Image
                    && self.image_mode == ImageOutputMode::Custom
                    && folder_field(ui, &mut self.image_path)
                {
                    self.dirty = true;
                }
                if self.compression_kind == CompressionKind::Pdf
                    && self.pdf_mode == ImageOutputMode::Custom
                    && folder_field(ui, &mut self.pdf_path)
                {
                    self.dirty = true;
                }
            }
            Page::Merge => {
                ui.label("Объединение PDF и DOCX в порядке очереди.");
            }
            Page::Home => {}
        }
    }
    fn queue_toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if theme::icon_button(ui, "add-file", "Добавить файлы").clicked() {
                self.add_files();
            }
            if theme::icon_button(ui, "add-folder", "Добавить папку").clicked() {
                self.add_folder();
            }
            if ui
                .add_enabled(
                    !self.app.queue.highlighted.is_empty() && !self.app.busy(),
                    egui::Button::new("Убрать"),
                )
                .clicked()
            {
                self.dialog = Some(Dialog::Remove(self.visible_highlighted(), false, false));
            }
            let search = ui.add(
                egui::TextEdit::singleline(&mut self.app.queue.filter.query)
                    .id(egui::Id::new("queue_search"))
                    .hint_text("Поиск по имени")
                    .desired_width(150.0),
            );
            if search.changed() {
                self.dirty = true;
            }
            ui.menu_button("Расширения", |ui| {
                let options = extension_options();
                if ui.button("Снять все отметки").clicked() {
                    self.app.queue.filter.extensions.clear();
                    self.dirty = true;
                }
                if ui.button("Вернуть все отметки").clicked() {
                    self.app.queue.filter.extensions = options.iter().cloned().collect();
                    self.dirty = true;
                }
                egui::ScrollArea::vertical()
                    .max_height(340.0)
                    .show(ui, |ui| {
                        for option in options {
                            let mut checked = self.app.queue.filter.extensions.contains(&option);
                            let label = match option.as_str() {
                                "__folder__" => "Папки".into(),
                                "__otherext__" => "Другое".into(),
                                _ => option.trim_start_matches('.').to_uppercase(),
                            };
                            if ui.checkbox(&mut checked, label).changed() {
                                if checked {
                                    self.app.queue.filter.extensions.insert(option);
                                } else {
                                    self.app.queue.filter.extensions.remove(&option);
                                }
                                self.dirty = true;
                            }
                        }
                    });
            });
            ui.menu_button("Все типы", |ui| {
                for (kind, label) in FILE_TYPES.into_iter().zip([
                    "Документы",
                    "Презентации",
                    "Таблицы",
                    "Изображения",
                    "Архивы",
                    "Папки",
                    "Другое",
                ]) {
                    let mut checked = self.app.queue.filter.types.contains(&kind);
                    if ui.checkbox(&mut checked, label).changed() {
                        if checked {
                            self.app.queue.filter.types.insert(kind);
                        } else {
                            self.app.queue.filter.types.remove(&kind);
                        }
                        self.dirty = true;
                    }
                }
            });
            if ui
                .add_enabled(
                    !self.app.queue.rows().is_empty() && !self.app.busy(),
                    egui::Button::new("Очистить"),
                )
                .clicked()
            {
                self.dialog = Some(Dialog::Remove(
                    self.app.queue.rows().iter().map(|row| row.id).collect(),
                ));
            }
        });
    }
    fn visible_highlighted(&self) -> HashSet<QueueId> {
        self.app.queue.visible_ids(true).into_iter()
            .filter(|id| self.app.queue.highlighted.contains(id))
            .collect()
    }
    fn context_ids(&self, id: QueueId) -> HashSet<QueueId> {
        if self.app.queue.highlighted.contains(&id) {
            self.visible_highlighted()
        } else {
            HashSet::from([id])
        }
    }
    fn highlighted_paths(&self) -> Vec<PathBuf> {
        self.app
            .queue
            .visible_ids(true)
            .into_iter()
            .filter(|id| self.app.queue.highlighted.contains(id))
            .filter_map(|id| self.app.queue.row(id))
            .map(|row| row.item.path.clone())
            .collect()
    }
    fn open_highlighted(&mut self) {
        let mut opened = 0;
        for path in self.highlighted_paths() {
            match open_file(&path) {
                Ok(()) => {
                    opened += 1;
                    self.app
                        .log(&format!("Открыт файл: {}", path.display()), "INFO");
                }
                Err(error) => self.app.log(
                    &format!("Ошибка открытия {}: {error}", path.display()),
                    "ERROR",
                ),
            }
        }
        if opened > 0 {
            self.app.status = format!("Открыто: {opened}");
        }
    }
    fn begin_manual_rename(&mut self, id: QueueId) {
        if let Some(row) = self.app.queue.row(id) {
            if let Some(name) = row.item.name.to_str() {
                self.dialog = Some(Dialog::ManualRename(id, name.to_owned()));
            } else {
                self.error("Имя файла не является корректной строкой Unicode.");
            }
        }
    }
    fn table(&mut self, ui: &mut egui::Ui) {
        let ids = self.app.queue.visible_ids(true);
        if ids.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space((ui.available_height() * 0.35).max(16.0));
                ui.heading(if self.app.queue.rows().is_empty() {
                    "Добавьте файлы"
                } else {
                    "Нет подходящих файлов"
                });
                ui.label(if self.app.queue.rows().is_empty() {
                    "Перетащите файлы или папки сюда"
                } else {
                    "Измените параметры фильтра"
                });
                if self.app.queue.rows().is_empty() {
                    if ui.button("Добавить файлы").clicked() {
                        self.add_files();
                    }
                    if ui.button("Добавить папку").clicked() {
                        self.add_folder();
                    }
                } else if ui.button("Сбросить фильтры").clicked() {
                    self.app.queue.filter.reset();
                    self.dirty = true;
                }
            });
            return;
        }
        let rename = self.app.queue.filter.page == Page::Rename;
        let compress = self.app.queue.filter.page == Page::Compress;
        let merge = self.app.queue.filter.page == Page::Merge;
        let mut actions = Vec::new();
        let mut sort = None;
        let mut all = self
            .app
            .queue
            .rows()
            .iter()
            .filter(|row| ids.contains(&row.id))
            .all(|row| row.checked);
        let mut check_all = None;
        let mut builder = TableBuilder::new(ui)
            .striped(true)
            .resizable(true)
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(Column::exact(36.0));
        if merge {
            builder = builder.column(Column::exact(48.0));
        }
        builder = builder.column(Column::initial(220.0).at_least(100.0));
        if rename {
            builder = builder.column(Column::initial(220.0).at_least(100.0));
        }
        builder = builder
            .column(Column::initial(100.0).at_least(70.0))
            .column(Column::remainder().at_least(100.0));
        if rename {
            builder = builder.column(Column::initial(145.0).at_least(90.0));
        }
        builder
            .header(ROW, |mut header| {
                header.col(|ui| {
                    if ui.checkbox(&mut all, "").changed() {
                        check_all = Some(all);
                    }
                });
                if merge {
                    header.col(|ui| {
                        ui.label("№");
                    });
                }
                header.col(|ui| {
                    if ui
                        .button(if rename {
                            "Старое имя"
                        } else {
                            "Имя файла"
                        })
                        .clicked()
                    {
                        sort = Some(SortColumn::Name);
                    }
                });
                if rename {
                    header.col(|ui| {
                        if ui.button("Новое имя").clicked() {
                            sort = Some(SortColumn::NewName);
                        }
                    });
                }
                header.col(|ui| {
                    if ui
                        .button(if compress {
                            "Размер"
                        } else {
                            "Тип файла"
                        })
                        .clicked()
                    {
                        sort = Some(SortColumn::Type);
                    }
                });
                header.col(|ui| {
                    if ui
                        .button(if rename {
                            "Исходная папка"
                        } else {
                            "Папка"
                        })
                        .clicked()
                    {
                        sort = Some(SortColumn::Folder);
                    }
                });
                if rename {
                    header.col(|ui| {
                        ui.label("Статус");
                    });
                }
            })
            .body(|body| {
                body.rows(ROW, ids.len(), |mut row| {
                    let index = row.index();
                    let id = ids[index];
                    let entry = self.app.queue.row(id).expect("visible row");
                    row.col(|ui| {
                        let mut checked = entry.checked;
                        if ui.checkbox(&mut checked, "").changed() {
                            actions.push(RowAction::Check(id, checked));
                        }
                    });
                    if merge {
                        row.col(|ui| {
                            ui.label((index + 1).to_string());
                        });
                    }
                    row.col(|ui| {
                        let response = ui.selectable_label(
                            self.app.queue.highlighted.contains(&id),
                            entry.item.name.to_string_lossy(),
                        );
                        if response.clicked() {
                            actions.push(RowAction::Select(id, ui.input(|i| i.modifiers.command)));
                        }
                        if response.double_clicked() {
                            actions.push(RowAction::Open(id));
                        }
                        response.context_menu(|ui| {
                            if ui.button("Открыть").clicked() {
                                actions.push(RowAction::Open(id));
                                ui.close_menu();
                            }
                            if ui.button("Переименовать (F2)").clicked() {
                                actions.push(RowAction::Rename(id));
                                ui.close_menu();
                            }
                            #[cfg(windows)]
                            if ui.button("Копировать файлы").clicked() {
                                actions.push(RowAction::Copy(id));
                                ui.close_menu();
                            }
                            if ui.button("Убрать из списка").clicked() {
                                actions.push(RowAction::Remove(id));
                                ui.close_menu();
                            }
                            if ui.button("Выше").clicked() {
                                actions.push(RowAction::Move(index, -1));
                                ui.close_menu();
                            }
                            if ui.button("Ниже").clicked() {
                                actions.push(RowAction::Move(index, 1));
                                ui.close_menu();
                            }
                        });
                    });
                    if rename {
                        row.col(|ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(entry.preview.name.to_string_lossy())
                                        .color(self.palette.accent),
                                )
                                .truncate(),
                            );
                        });
                    }
                    row.col(|ui| {
                        let label = if compress {
                            format_size(entry.item.size)
                        } else if let Some(target) = entry.preview.conversion_target {
                            format!("{} → {}", entry.item.type_label(), target.label())
                        } else {
                            entry.item.type_label()
                        };
                        ui.label(label);
                    });
                    row.col(|ui| {
                        ui.add(egui::Label::new(entry.preview.folder.to_string_lossy()).truncate())
                            .on_hover_text(entry.preview.folder.to_string_lossy());
                    });
                    if rename {
                        row.col(|ui| {
                            let color = match entry.preview.rename_tone {
                                RenameTone::Normal => self.palette.muted,
                                RenameTone::Warning => self.palette.warning,
                                RenameTone::Error => self.palette.error,
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&entry.preview.rename_status).color(color),
                                )
                                .truncate(),
                            );
                        });
                    }
                })
            });
        if self.app.busy() {
            return;
        }
        if let Some(value) = check_all {
            self.app.queue.check_visible(value);
            self.dirty = true;
        }
        if let Some(column) = sort {
            self.app.queue.toggle_sort(column);
            self.dirty = true;
            self.save();
        }
        for action in actions {
            match action {
                RowAction::Check(id, value) => {
                    self.app.queue.set_checked(id, value);
                    self.dirty = true;
                }
                RowAction::Select(id, extend) => {
                    if !extend {
                        self.app.queue.highlighted.clear();
                    }
                    if !self.app.queue.highlighted.insert(id) && extend {
                        self.app.queue.highlighted.remove(&id);
                    }
                }
                RowAction::Rename(id) => self.begin_manual_rename(id),
                #[cfg(windows)]
                RowAction::Copy(id) => {
                    if self.app.queue.highlighted.contains(&id) {
                        self.copy_requested = Some(self.highlighted_paths());
                    } else if let Some(row) = self.app.queue.row(id) {
                        self.copy_requested = Some(vec![row.item.path.clone()]);
                    }
                }
                RowAction::Remove(id) => self.dialog = Some(Dialog::Remove(self.context_ids(id), false, false)),
                RowAction::Open(id) => {
                    if let Some(row) = self.app.queue.row(id) {
                        let path = row.item.path.clone();
                        if let Err(error) = open_file(&path) {
                            self.error(error);
                        }
                    }
                }
                RowAction::Move(index, delta) => {
                    let target = index as isize + delta;
                    if target >= 0 && (target as usize) < ids.len() {
                        let mut order = ids.clone();
                        order.swap(index, target as usize);
                        self.app.queue.reorder_visible(&order);
                        self.dirty = true;
                    }
                }
            }
        }
    }
    fn footer(&mut self, ui: &mut egui::Ui) {
        let counts = self.app.queue.counts();
        ui.horizontal(|ui| {
            ui.label(format!(
                "Всего: {} · Видно: {} · Отмечено: {} · {}",
                counts.total,
                counts.visible,
                counts.checked,
                format_size(counts.total_bytes)
            ));
            if counts.hidden_checked > 0 {
                ui.colored_label(
                    self.palette.warning,
                    format!("Скрыто отмеченных: {}", counts.hidden_checked),
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (label, enabled) = match self.app.queue.filter.page {
                    Page::Rename => ("Переименовать", self.preview.can_start()),
                    Page::Convert => (
                        "Конвертировать",
                        self.target.is_some() && self.category.is_some() && counts.visible > 0,
                    ),
                    Page::Compress => ("Сжать файлы", counts.visible > 0),
                    Page::Merge => (
                        "Объединить",
                        self.app.queue.selected_files(true, true).len() >= 2,
                    ),
                    Page::Home => ("Обработка", false),
                };
                let button = egui::Button::new(RichText::new(label).color(self.palette.on_accent))
                    .fill(self.palette.accent)
                    .min_size(Vec2::new(145.0, ACTION));
                if ui
                    .add_enabled(enabled && !self.app.busy(), button)
                    .clicked()
                {
                    self.launch(false);
                }
                if self.app.queue.filter.page == Page::Convert
                    && ui
                        .add_enabled(
                            enabled && !self.app.busy(),
                            egui::Button::new("Пробный файл"),
                        )
                        .clicked()
                {
                    self.launch(true);
                }
                if self.app.last_result.is_some() && ui.button("Результаты").clicked() {
                    self.results = true;
                }
            });
        });
        if let Some(progress) = self.app.progress {
            ui.horizontal(|ui| {
                ui.add(egui::ProgressBar::new(f32::from(progress) / 100.0).show_percentage());
                if ui.button("Отмена").clicked() {
                    self.app.cancel();
                }
            });
        }
        ui.colored_label(self.palette.muted, &self.app.status);
    }
    fn settings_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.heading("Основные настройки");
        let before = self.app.settings.clone();
        ui.horizontal(|ui| {
            ui.label("Тема");
            for (id, label) in [
                ("system", "Системная"),
                ("dark", "Тёмная"),
                ("light", "Светлая"),
            ] {
                ui.selectable_value(&mut self.app.settings.theme_mode, id.into(), label);
            }
        });
        ui.checkbox(
            &mut self.app.settings.disable_warning_dialogs,
            "Отключить предупреждения",
        );
        ui.checkbox(
            &mut self.app.settings.skip_copy_confirmations,
            "Не спрашивать подтверждение создания копий",
        );
        ui.separator();
        ui.heading("Очередь файлов");
        ui.checkbox(
            &mut self.app.settings.auto_clear_enabled,
            "Автоматически очищать очередь",
        );
        for (id, label) in [
            ("rename", "Переименование"),
            ("convert", "Конвертация"),
            ("compress", "Сжатие"),
            ("merge", "Объединение"),
        ] {
            let mut value = self
                .app
                .settings
                .auto_clear_by_operation
                .get(id)
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            if ui.checkbox(&mut value, label).changed() {
                self.app
                    .settings
                    .auto_clear_by_operation
                    .insert(id.into(), value.into());
            }
        }
        #[cfg(windows)]
        {
            use multifora_platform::shell;
            ui.separator();
            ui.heading("Интеграция Windows");
            if let Ok(exe) = std::env::current_exe() {
                let installed = shell::is_context_menu_registered(&exe, true).unwrap_or(false);
                if ui
                    .button(if installed {
                        "Удалить пункт Проводника"
                    } else {
                        "Добавить пункт Проводника"
                    })
                    .clicked()
                {
                    let result = if installed {
                        shell::unregister_context_menu()
                    } else {
                        shell::register_context_menu(&exe, None).map(|_| ())
                    };
                    match result {
                        Ok(()) => self.app.settings.windows_context_menu = !installed,
                        Err(error) => self.error(error),
                    }
                }
                for (location, label) in [
                    (
                        shell::ShortcutLocation::Desktop,
                        "Создать ярлык на рабочем столе",
                    ),
                    (
                        shell::ShortcutLocation::StartMenu,
                        "Создать ярлык в меню «Пуск»",
                    ),
                ] {
                    if ui.button(label).clicked() {
                        match shell::shortcut_path(location)
                            .and_then(|path| shell::write_shortcut(&path, &exe, None))
                        {
                            Ok(()) => self.app.status = "Ярлык создан".into(),
                            Err(error) => self.error(error),
                        }
                    }
                }
            }
        }
        if before.theme_mode != self.app.settings.theme_mode {
            self.palette = theme::apply(ctx, &self.app.settings.theme_mode);
        }
        if before != self.app.settings {
            self.save();
        }
    }
    fn support(&mut self, ui: &mut egui::Ui) {
        ui.heading("Мультифора");
        ui.label(format!("Версия: {}", env!("CARGO_PKG_VERSION")));
        ui.label("Пакетное переименование · Конвертация · Объединение PDF/DOCX · Сжатие изображений и PDF");
        ui.hyperlink_to(
            "Руководство",
            "https://vsemirka200.github.io/multifora/guide/quick-start/",
        );
        ui.hyperlink_to("GitHub", "https://github.com/VseMirka200/multifora");
        ui.hyperlink_to(
            "Обратная связь",
            "https://forms.yandex.ru/u/6b14fb6828697b3a35ce6c2a/",
        );
        if ui.button("Журнал операций").clicked() {
            self.logs = true;
        }
    }
    fn dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let mut keep = true;
        let title = match &dialog {
            Dialog::Message(title, _) => title.clone(),
            Dialog::Folders(_) => "Добавление папки".into(),
            Dialog::Confirm(_, _) => "Подтверждение".into(),
            Dialog::Remove(_, _, _) => "Удаление из списка".into(),
            Dialog::ManualRename(_, _) => "Переименование".into(),
            Dialog::Close => "Закрытие приложения".into(),
        };
        egui::Window::new(title).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER,[0.0,0.0]).show(ctx,|ui|{
            ui.set_max_width(500.0);
            match &mut dialog{
                Dialog::Message(_,message)=>{ui.label(message.as_str());if ui.button("Закрыть").clicked(){keep=false;}}
                Dialog::Folders(paths)=>{
                    ui.label("Добавьте саму папку для переименования или файлы из неё и всех вложенных папок.");
                    for (mode,label) in [(FolderMode::Folder,"Добавить папку"),(FolderMode::Contents,"Добавить содержимое папок"),(FolderMode::SkipFolders,"Отмена")]{
                        if ui.button(label).clicked(){if let Err(error)=self.app.import(std::mem::take(paths),mode){self.error(error);}keep=false;self.dirty=true;}
                    }
                }
                Dialog::Confirm(prepared,message)=>{
                    ui.label(message.as_str());
                    if let Some(p)=prepared.as_ref(){if p.hidden_checked>0{ui.colored_label(self.palette.warning,format!("Скрытые отмеченные элементы не участвуют: {}",p.hidden_checked));}}
                    ui.horizontal(|ui|{
                        if ui.button("Подтвердить").clicked(){if let Some(p)=prepared.take(){if let Err(error)=self.app.start(p){self.error(error);}}keep=false;}
                        if ui.button("Отмена").clicked(){keep=false;}
                    });
                }
                Dialog::Remove(ids, files, folders) => {
                    ui.label(format!("Убрать элементы из списка ({})?", ids.len()));
                    ui.label("По умолчанию файлы и папки останутся на диске.");
                    #[cfg(windows)]
                    {
                        ui.checkbox(files, "Переместить файлы в корзину");
                        ui.checkbox(folders, "Переместить папки и всё их содержимое в корзину");
                        if *folders {
                            ui.colored_label(self.palette.warning, "В корзину будут перемещены папки вместе с вложенными файлами.");
                        }
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Убрать из списка").clicked() {
                            #[cfg(windows)]
                            if *files || *folders {
                                self.recycle_requested = Some((ids.clone(), *files, *folders));
                            } else {
                                self.app.queue.remove(ids);
                            }
                            #[cfg(not(windows))]
                            {
                                let _ = (files, folders);
                                self.app.queue.remove(ids);
                            }
                            self.dirty = true;
                            keep = false;
                        }
                        if ui.button("Отмена").clicked() {
                            keep = false;
                        }
                    });
                }
                Dialog::ManualRename(id,name)=>{
                    ui.label("Новое имя:");
                    ui.text_edit_singleline(name);
                    ui.horizontal(|ui|{
                        if ui.button("Переименовать").clicked(){
                            match multifora_app::file_commands::manual_rename(&mut self.app.queue,*id,name){
                                Ok(warnings)=>{
                                    for warning in warnings{self.app.log(&warning,"WARN");}
                                    self.app.status="Переименовано".into();self.dirty=true;
                                }
                                Err(error)=>self.error(error),
                            }
                            keep=false;
                        }
                        if ui.button("Отмена").clicked(){keep=false;}
                    });
                }
                Dialog::Close=>{
                    ui.label("Выполняется операция. Отменить её и закрыть Мультифору после завершения?");
                    ui.horizontal(|ui|{
                        if ui.button("Отменить операцию и закрыть").clicked(){self.app.request_close();self.closing=true;keep=false;}
                        if ui.button("Продолжить работу").clicked(){keep=false;}
                    });
                }
            }
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            keep = false;
        }
        if keep && self.dialog.is_none() {
            self.dialog = Some(dialog);
        }
    }
    fn supplemental_windows(&mut self, ctx: &egui::Context) {
        if self.logs {
            let mut open = self.logs;
            egui::Window::new("Журнал операций")
                .open(&mut open)
                .default_size([700.0, 430.0])
                .show(ctx, |ui| {
                    let mut text = self.app.journal_text();
                    egui::ScrollArea::vertical()
                        .max_height(350.0)
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(&mut text)
                                    .font(egui::TextStyle::Monospace)
                                    .interactive(false)
                                    .desired_width(f32::INFINITY),
                            );
                        });
                    ui.horizontal(|ui| {
                        if ui.button("Копировать").clicked() {
                            ctx.copy_text(text);
                        }
                        if ui.button("Сохранить").clicked() {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("Текст", &["txt"])
                                .set_file_name("multifora_logs.txt")
                                .save_file()
                            {
                                if let Err(error) = self.app.export_journal(&path) {
                                    self.error(error);
                                }
                            }
                        }
                    });
                });
            self.logs = open;
        }
        if self.results {
            let mut open = self.results;
            let mut retry = false;
            egui::Window::new("Результаты операции")
                .open(&mut open)
                .default_size([650.0, 350.0])
                .show(ctx, |ui| {
                    if let Some(result) = &self.app.last_result {
                        ui.colored_label(
                            if result.errors.is_empty()
                                && result.warnings.is_empty()
                                && !result.cancelled
                            {
                                self.palette.success
                            } else {
                                self.palette.text
                            },
                            format!(
                                "Новых файлов: {} · Обновлено: {}",
                                result.new_files.len(),
                                result.updated_files.len()
                            ),
                        );
                        ui.label(format!(
                            "Ошибок: {} · Предупреждений: {}",
                            result.errors.len(),
                            result.warnings.len()
                        ));
                        egui::ScrollArea::vertical()
                            .max_height(230.0)
                            .show(ui, |ui| {
                                for issue in &result.errors {
                                    ui.colored_label(
                                        self.palette.error,
                                        format!(
                                            "{}: {}",
                                            issue.name.as_deref().unwrap_or("Ошибка"),
                                            issue.message
                                        ),
                                    );
                                    if let Some(explanation) = &issue.explanation {
                                        ui.label(explanation);
                                    }
                                }
                                for issue in &result.warnings {
                                    ui.colored_label(self.palette.warning, &issue.message);
                                }
                                for item in &result.new_files {
                                    ui.label(item.path.display().to_string());
                                }
                                for size in &result.compression_sizes {
                                    ui.label(format!(
                                        "{}: {} → {}",
                                        size.path.display(),
                                        format_size(size.before),
                                        format_size(size.after)
                                    ));
                                }
                            });
                        if ui
                            .add_enabled(
                                !result.errors.is_empty() && !self.app.busy(),
                                egui::Button::new("Повторить"),
                            )
                            .clicked()
                        {
                            retry = true;
                        }
                    }
                });
            self.results = open;
            if retry {
                match self.app.retry() {
                    Ok(p) => {
                        self.results = false;
                        let message = format!("Повторить обработку файлов ({})?", p.files.len());
                        self.confirm(p, message);
                    }
                    Err(error) => self.error(error),
                }
            }
        }
    }
}

enum RowAction {
    Check(QueueId, bool),
    Select(QueueId, bool),
    Open(QueueId),
    Rename(QueueId),
    #[cfg(windows)]
    Copy(QueueId),
    Remove(QueueId),
    Move(usize, isize),
}
fn conversion_label(mode: ConversionOutputMode) -> &'static str {
    match mode {
        ConversionOutputMode::Ask => "Спрашивать",
        ConversionOutputMode::Alongside => "Рядом с исходниками",
        ConversionOutputMode::SourceSubfolder => "В подпапку",
        ConversionOutputMode::Custom => "Выбрать папку",
    }
}
fn image_label(mode: ImageOutputMode) -> &'static str {
    match mode {
        ImageOutputMode::Replace => "Заменить",
        ImageOutputMode::Alongside => "Рядом с исходниками",
        ImageOutputMode::Custom => "Выбрать папку",
    }
}
fn folder_field(ui: &mut egui::Ui, path: &mut String) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        changed |= ui
            .add(
                egui::TextEdit::singleline(path)
                    .hint_text("Папка сохранения")
                    .desired_width((ui.available_width() - 110.0).max(100.0)),
            )
            .changed();
        if ui.button("Обзор…").clicked() {
            if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                *path = folder.to_string_lossy().into_owned();
                changed = true;
            }
        }
    });
    changed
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
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let was_busy = self.app.busy();
        let count = self.app.queue.rows().len();
        self.app.poll();
        if was_busy != self.app.busy() || count != self.app.queue.rows().len() {
            self.dirty = true;
        }
        if was_busy && !self.app.busy() && self.app.last_result.is_some() {
            self.results = true;
        }
        #[cfg(windows)]
        if self.smoke_frames.is_none() {
            let mut paths = Vec::new();
            if let Some(server) = &self.server {
                while let Ok(batch) = server.files.try_recv() {
                    paths.extend(batch);
                }
                while let Ok(error) = server.errors.try_recv() {
                    self.app.log(&error, "WARNING");
                }
            }
            if self.dialog.is_none() && std::time::Instant::now() >= self.next_queue_poll {
                self.next_queue_poll = std::time::Instant::now() + Duration::from_millis(350);
                match multifora_platform::ipc::drain_queued_files(&self.app.profile) {
                    Ok(batch) => paths.extend(batch),
                    Err(error) => self.app.log(&error.to_string(), "WARNING"),
                }
            }
            self.receive_paths(paths);
        }
        let paths = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|file| file.path.clone())
                .collect::<Vec<_>>()
        });
        self.receive_paths(paths);
        if self.closing && !self.app.busy() {
            self.save();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.closing {
            if self.app.busy() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.dialog = Some(Dialog::Close);
            } else {
                self.save();
            }
        }
        if self.dialog.is_none() && !self.library.active() && !ctx.wants_keyboard_input() {
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::O)) {
                if ctx.input(|i| i.modifiers.shift) {
                    self.add_folder();
                } else {
                    self.add_files();
                }
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::F)) {
                ctx.memory_mut(|m| m.request_focus(egui::Id::new("queue_search")));
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::A)) {
                self.app.queue.highlighted = self.app.queue.visible_ids(true).into_iter().collect();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Enter)) && !self.app.busy() {
                self.open_highlighted();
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
            if ctx.input(|i| i.key_pressed(egui::Key::Delete))
                && !self.app.busy()
                && !self.app.queue.highlighted.is_empty()
            {
                self.dialog = Some(Dialog::Remove(self.visible_highlighted(), false, false));
            }
        }
        if self.dirty {
            self.refresh();
        }
        if self.app.queue.filter.page == Page::Merge && !self.app.busy() {
            self.pages.sync(&self.app, false);
            self.pages.poll(ctx);
        }
        egui::TopBottomPanel::top("navigation")
            .frame(
                egui::Frame::new()
                    .fill(self.palette.nav)
                    .inner_margin(egui::Margin::symmetric(16, 6)),
            )
            .show(ctx, |ui| {
                ui.add_enabled_ui(self.dialog.is_none() && !self.library.active(), |ui| {
                    self.toolbar(ui)
                });
            });
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(self.palette.window)
                    .inner_margin(egui::Margin::symmetric(16, 8)),
            )
            .show(ctx, |ui| {
                ui.add_enabled_ui(self.dialog.is_none() && !self.library.active(), |ui| {
                    if self.settings {
                        self.settings_ui(ui, ctx);
                        return;
                    }
                    if self.help {
                        self.support(ui);
                        return;
                    }
                    if !self.collapsed || self.app.queue.filter.page == Page::Merge {
                        theme::card(self.palette).show(ui, |ui| {
                            ui.add_enabled_ui(!self.app.busy(), |ui| self.parameters(ui));
                        });
                        ui.add_space(8.0);
                    }
                    self.queue_toolbar(ui);
                    ui.add_space(8.0);
                    let height = (ui.available_height() - 84.0).max(120.0);
                    theme::card(self.palette).show(ui, |ui| {
                        ui.set_height(height);
                        if self.app.queue.filter.page == Page::Merge {
                            ui.columns(2, |columns| {
                                columns[0].heading("Исходные документы");
                                let ids = self.app.queue.visible_ids(true);
                                egui::ScrollArea::vertical().id_salt("merge_sources").show(
                                    &mut columns[0],
                                    |ui| {
                                        let mut changes = Vec::new();
                                        for id in ids {
                                            if let Some(row) = self.app.queue.row(id) {
                                                let mut checked = row.checked;
                                                if ui
                                                    .add_enabled(
                                                        !self.app.busy(),
                                                        egui::Checkbox::new(
                                                            &mut checked,
                                                            row.item.name.to_string_lossy(),
                                                        ),
                                                    )
                                                    .changed()
                                                {
                                                    changes.push((id, checked));
                                                }
                                            }
                                        }
                                        for (id, checked) in changes {
                                            self.app.queue.set_checked(id, checked);
                                            self.dirty = true;
                                        }
                                    },
                                );
                                self.pages.show(&mut columns[1], &self.app);
                            });
                        } else {
                            self.table(ui);
                        }
                    });
                    ui.add_space(8.0);
                    theme::card(self.palette).show(ui, |ui| self.footer(ui));
                });
            });
        self.dialog(ctx);
        self.supplemental_windows(ctx);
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
                        &mut self.app.queue, &ids, files, folders,
                        |path| multifora_platform::shell::recycle_path(handle.hwnd.get(), path),
                    );
                    self.app.status = format!("Убрано из списка: {}; перемещено в корзину: {}.", report.removed, report.recycled);
                    self.dirty = true;
                    if !report.errors.is_empty() {
                        self.error(format!("Не удалось переместить в корзину. Элементы оставлены в списке:\n{}", report.errors.join("\n")));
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
        ctx.request_repaint_after(Duration::from_millis(if self.app.busy() {
            30
        } else {
            200
        }));
    }
}

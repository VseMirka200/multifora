mod library;
mod motion;
mod pages;
mod progress;
mod rename;
mod results;
mod settings;
mod support;
mod theme;

use std::{collections::HashSet, path::PathBuf, time::Duration};

use eframe::egui::{self, Align, Layout, RichText, Vec2};
use egui_extras::{Column, TableBuilder};
use jiff::Zoned;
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
use rename::{RenameEditor, TemplateAction};
use theme::{Palette, ACTION};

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
    fn conversion(&self) -> Option<ConversionRequest> {
        Some(ConversionRequest {
            conversion_type: self.category?,
            target_format: self.target?,
            output_mode: self.conversion_mode,
            output_dir: PathBuf::from(&self.conversion_path),
            sample: false,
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
    fn confirm(&mut self, prepared: PreparedOperation, mut message: String) {
        let pdf_to_word = matches!(
            &prepared.request,
            OperationRequest::Convert(request) if request.target_format == Format::Docx
        ) && prepared
            .files
            .iter()
            .any(|file| Format::Pdf.matches_path(&file.path));
        if pdf_to_word {
            message.push_str(
                "\n\nПри преобразовании PDF в Word оформление может измениться. Проверьте текст, таблицы и расположение изображений после конвертации.",
            );
        }
        if !pdf_to_word && !prepared.changes_sources() && self.app.settings.skip_copy_confirmations
        {
            if let Err(error) = self.app.start(prepared) {
                self.error(error);
            }
        } else {
            self.dialog = Some(Dialog::Confirm(Some(prepared), message));
        }
    }
    fn launch(&mut self) {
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
                let Some(mut req) = self.conversion() else {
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
                if req.output_mode == ConversionOutputMode::Custom
                    && req.output_dir.as_os_str().is_empty()
                {
                    let Some(folder) = rfd::FileDialog::new()
                        .set_title("Папка результатов")
                        .pick_folder()
                    else {
                        return;
                    };
                    req.output_dir = folder;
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
        const OPERATIONS: [(Page, theme::Icon, &str); 4] = [
            (Page::Rename, theme::Icon::Rename, "Переименование"),
            (Page::Convert, theme::Icon::Convert, "Конвертация"),
            (Page::Compress, theme::Icon::Compress, "Сжатие"),
            (Page::Merge, theme::Icon::Merge, "Объединение"),
        ];
        let selected = if self.help {
            Some(5)
        } else if self.settings {
            Some(4)
        } else {
            OPERATIONS
                .iter()
                .position(|(page, _, _)| *page == self.app.queue.filter.page)
        };

        let style = theme::NavigationStyle::Toolbar;
        theme::navigation(ui, self.palette, style, |ui| {
            let buttons = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    let operations = std::array::from_fn(|index| {
                        let (_, icon, label) = OPERATIONS[index];
                        theme::navigation_button(
                            ui,
                            self.palette,
                            icon,
                            label,
                            selected == Some(index),
                            style,
                        )
                    });
                    let (settings, help) = ui
                        .with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let help = theme::navigation_button(
                                ui,
                                self.palette,
                                theme::Icon::Help,
                                "Справка",
                                self.help,
                                style,
                            );
                            let settings = theme::navigation_button(
                                ui,
                                self.palette,
                                theme::Icon::Settings,
                                "Настройки",
                                self.settings,
                                style,
                            );
                            (settings, help)
                        })
                        .inner;
                    let [rename, convert, compress, merge] = operations;
                    [rename, convert, compress, merge, settings, help]
                })
                .inner;

            let underlines = buttons.each_ref().map(|(_, underline)| *underline);
            let buttons = buttons.map(|(response, _)| response);
            let keyboard =
                theme::arrow_selection(ui, &buttons, egui::Key::ArrowLeft, egui::Key::ArrowRight);
            let clicked = buttons.iter().position(egui::Response::clicked);
            let mut active = selected;
            if let Some(index) = keyboard.or(clicked) {
                if let Some(&(page, _, _)) = OPERATIONS.get(index) {
                    if page != Page::Merge && buttons[index].double_clicked() {
                        self.collapsed = !self.collapsed;
                    }
                    self.set_page(page);
                    active = Some(index);
                } else {
                    let open = active != Some(index) || keyboard.is_some();
                    self.settings = open && index == 4;
                    self.help = open && index == 5;
                    active = if open {
                        Some(index)
                    } else {
                        OPERATIONS
                            .iter()
                            .position(|(page, _, _)| *page == self.app.queue.filter.page)
                    };
                }
            }
            active.and_then(|index| underlines[index])
        });
    }
    fn parameters(&mut self, ui: &mut egui::Ui) {
        match self.app.queue.filter.page {
            Page::Rename => {
                let previous_rule = self.rename.rule.clone();
                let (changed, action) = self.rename.show(ui);
                if changed {
                    if self.rename.rule != previous_rule {
                        self.library.rule_changed();
                    }
                    self.dirty = true;
                    self.save();
                }
                match action {
                    Some(TemplateAction::Save) => self.library.begin_save(&self.rename, &self.app),
                    Some(TemplateAction::Manage) => self.library.begin_manage(),
                    None => {}
                }
                if let Some(error) = &self.preview.error {
                    ui.colored_label(self.palette.error, error);
                }
            }
            Page::Convert => {
                ui.columns_const(|[category_ui, source_ui, target_ui, output_ui]| {
                    category_ui.vertical(|ui| {
                        theme::field_label(ui, "Тип файла");
                        let old = self.category;
                        theme::combo_box("category", ui.available_width())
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
                    source_ui.vertical(|ui| {
                        theme::field_label(ui, "Исходный формат");
                        let old = self.source;
                        ui.add_enabled_ui(self.category.is_some(), |ui| {
                            theme::combo_box("source", ui.available_width())
                                .selected_text(self.source.map_or(
                                    if self.category.is_some() {
                                        "Все подходящие"
                                    } else {
                                        "Выберите формат"
                                    },
                                    Format::label,
                                ))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut self.source, None, "Все подходящие");
                                    for format in self.category.into_iter().flat_map(|category| {
                                        source_formats(&self.app.queue, category)
                                    }) {
                                        ui.selectable_value(
                                            &mut self.source,
                                            Some(format),
                                            format.label(),
                                        );
                                    }
                                })
                        });
                        if old != self.source {
                            self.target = None;
                            self.dirty = true;
                        }
                    });
                    target_ui.vertical(|ui| {
                        theme::field_label(ui, "Целевой формат");
                        ui.add_enabled_ui(self.category.is_some(), |ui| {
                            theme::combo_box("target", ui.available_width())
                                .selected_text(
                                    self.target
                                        .map_or("Выберите формат", conversion_target_label),
                                )
                                .show_ui(ui, |ui| {
                                    for format in self.category.into_iter().flat_map(|category| {
                                        self.app.compatible_targets(category, self.source)
                                    }) {
                                        if ui
                                            .selectable_value(
                                                &mut self.target,
                                                Some(format),
                                                conversion_target_label(format),
                                            )
                                            .changed()
                                        {
                                            self.dirty = true;
                                        }
                                    }
                                })
                        });
                    });
                    output_ui.vertical(|ui| {
                        theme::field_label(ui, "Способ сохранения");
                        theme::combo_box("conversion_output", ui.available_width())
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
                if folder_field(
                    ui,
                    "conversion_folder",
                    &mut self.conversion_path,
                    self.conversion_mode == ConversionOutputMode::Custom,
                ) {
                    self.dirty = true;
                }
            }
            Page::Compress => {
                let width = ui.available_width() - 2.0 * ui.spacing().item_spacing.x;
                let kind_width = (width * 0.26).floor();
                let method_width = (width * 0.47).floor();
                let output_width = width - kind_width - method_width;
                let height = ui.text_style_height(&egui::TextStyle::Small)
                    + ui.spacing().item_spacing.y
                    + theme::CONTROL;
                let layout = Layout::top_down(Align::Min);
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(Vec2::new(kind_width, height), layout, |ui| {
                        theme::field_label(ui, "Тип файлов");
                        let kinds = [CompressionKind::Image, CompressionKind::Pdf];
                        let selected = usize::from(self.compression_kind == CompressionKind::Pdf);
                        if let Some(index) =
                            theme::segmented(ui, &["Изображения", "PDF документы"], selected)
                        {
                            self.compression_kind = kinds[index];
                            self.dirty = true;
                        }
                    });
                    ui.allocate_ui_with_layout(Vec2::new(method_width, height), layout, |ui| {
                        theme::field_label(ui, "Параметры сжатия");
                        let image = self.compression_kind == CompressionKind::Image;
                        if image {
                            let files = self.app.queue.selected_files(true, true);
                            if !files.is_empty()
                                && !files.iter().any(|file| supports_image_quality(&file.path))
                            {
                                ui.allocate_ui_with_layout(
                                    Vec2::new(ui.available_width(), theme::CONTROL),
                                    Layout::left_to_right(Align::Center),
                                    |ui| ui.label("Автоматически"),
                                );
                                return;
                            }
                        }
                        let presets = [
                            ("Авто", 65, PdfMethod::Auto),
                            ("Максимум", 40, PdfMethod::Max),
                            ("Качество", 95, PdfMethod::Quality),
                            ("Оптимизация", 85, PdfMethod::Optimize),
                        ];
                        let selected = presets
                            .iter()
                            .position(|&(_, quality, method)| {
                                if image {
                                    quality == self.quality
                                } else {
                                    method == self.pdf_method
                                }
                            })
                            .unwrap_or(0);
                        let labels = presets.map(|(label, _, _)| label);
                        let selector = ui.scope(|ui| theme::segmented(ui, &labels, selected));
                        if image {
                            selector.response.on_hover_ui(|ui| {
                                for (label, quality, _) in presets {
                                    ui.label(format!("{label} ({quality}%)"));
                                }
                            });
                        }
                        if let Some(index) = selector.inner {
                            let (_, quality, method) = presets[index];
                            if image {
                                self.quality = quality;
                            } else {
                                self.pdf_method = method;
                            }
                            self.dirty = true;
                        }
                    });
                    let mode = if self.compression_kind == CompressionKind::Image {
                        &mut self.image_mode
                    } else {
                        &mut self.pdf_mode
                    };
                    ui.allocate_ui_with_layout(Vec2::new(output_width, height), layout, |ui| {
                        theme::field_label(ui, "Способ сохранения");
                        theme::combo_box("compression_output", ui.available_width())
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
                let (mode, path) = match self.compression_kind {
                    CompressionKind::Image => (self.image_mode, &mut self.image_path),
                    CompressionKind::Pdf => (self.pdf_mode, &mut self.pdf_path),
                };
                if folder_field(
                    ui,
                    "compression_folder",
                    path,
                    mode == ImageOutputMode::Custom,
                ) {
                    self.dirty = true;
                }
            }
            Page::Merge | Page::Home => {}
        }
    }
    fn queue_toolbar(&mut self, ui: &mut egui::Ui) {
        const FILTER_WIDTH: f32 = 144.0;
        ui.horizontal(|ui| {
            let selected_extensions = self.app.queue.filter.extensions.len();
            let extension_label = if selected_extensions == extension_options().len() {
                "Расширения".to_owned()
            } else {
                format!("Расширения: {selected_extensions}")
            };
            let selected_types = self.app.queue.filter.types.len();
            let types_label = if selected_types == FILE_TYPES.len() {
                "Все типы".to_owned()
            } else {
                format!("Типы: {selected_types}")
            };
            let extensions_button = theme::popup_button(ui, extension_label, FILTER_WIDTH);
            let types_button = theme::popup_button(ui, types_label, FILTER_WIDTH);
            let clear_width = theme::icon_button_width(ui, "Очистить");
            let filters_width =
                2.0 * FILTER_WIDTH + clear_width + 3.0 * ui.spacing().item_spacing.x;
            let search_width = (ui.available_width() - filters_width).max(96.0);
            let search = ui.add_sized(
                [search_width, theme::CONTROL],
                egui::TextEdit::singleline(&mut self.app.queue.filter.query)
                    .id(egui::Id::unique("queue_search"))
                    .margin(egui::Margin {
                        left: 32,
                        right: 8,
                        top: 4,
                        bottom: 4,
                    })
                    .hint_text("Поиск по имени"),
            );
            theme::paint_icon(
                ui,
                theme::Icon::Search,
                search.rect.left_center() + egui::vec2(16.0, 0.0),
                16.0,
            );
            if search.changed() {
                self.dirty = true;
            }
            let extensions = ui.add(extensions_button);
            let viewport = ui.ctx().content_rect();
            let space_below = viewport.bottom() - extensions.rect.bottom();
            let space_above = extensions.rect.top() - viewport.top();
            let frame = egui::Frame::popup(ui.style());
            let frame_height = frame.total_margin().sum().y;
            const MAX_EXTENSION_LIST_HEIGHT: f32 = 300.0;
            let preferred_height = MAX_EXTENSION_LIST_HEIGHT
                + 2.0 * (theme::CONTROL + ui.spacing().item_spacing.y)
                + frame_height;
            let (align, popup_height) =
                if space_below >= preferred_height || space_below >= space_above {
                    (egui::emath::RectAlign::BOTTOM_END, space_below)
                } else {
                    (egui::emath::RectAlign::TOP_END, space_above)
                };
            egui::Popup::menu(&extensions)
                .align(align)
                .align_alternatives(&[])
                .frame(frame)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    let top = ui.cursor().top();
                    let options = extension_options();
                    if theme::icon_button(ui, theme::Icon::ClearSelection, "Снять все отметки")
                        .clicked()
                    {
                        self.app.queue.filter.extensions.clear();
                        self.dirty = true;
                    }
                    if theme::icon_button(ui, theme::Icon::SelectAll, "Вернуть все отметки")
                        .clicked()
                    {
                        self.app.queue.filter.extensions = options.iter().cloned().collect();
                        self.dirty = true;
                    }
                    let actions_height = ui.cursor().top() - top;
                    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                    egui::ScrollArea::vertical()
                        .max_height(
                            (popup_height - frame_height - actions_height)
                                .clamp(0.0, MAX_EXTENSION_LIST_HEIGHT),
                        )
                        .show(ui, |ui| {
                            for option in options {
                                let mut checked =
                                    self.app.queue.filter.extensions.contains(&option);
                                let label = match option.as_str() {
                                    "__folder__" => "Папки".into(),
                                    "__otherext__" => "Другое".into(),
                                    _ => option.trim_start_matches('.').to_uppercase(),
                                };
                                if ui.add(theme::checkbox(&mut checked, label)).changed() {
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
            theme::paint_popup_indicator(ui, &extensions);
            let (types, _) = egui::menu::MenuButton::from_button(types_button).ui(ui, |ui| {
                if ui
                    .add_enabled(
                        selected_types > 0,
                        theme::icon_text_button(
                            ui,
                            theme::Icon::ClearSelection,
                            "Снять все отметки",
                        ),
                    )
                    .clicked()
                {
                    self.app.queue.filter.types.clear();
                    self.dirty = true;
                }
                if ui
                    .add_enabled(
                        selected_types < FILE_TYPES.len(),
                        theme::icon_text_button(ui, theme::Icon::SelectAll, "Вернуть все отметки"),
                    )
                    .clicked()
                {
                    self.app.queue.filter.types = FILE_TYPES.into_iter().collect();
                    self.dirty = true;
                }
                ui.separator();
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
                    if ui.add(theme::checkbox(&mut checked, label)).changed() {
                        if checked {
                            self.app.queue.filter.types.insert(kind);
                        } else {
                            self.app.queue.filter.types.remove(&kind);
                        }
                        self.dirty = true;
                    }
                }
            });
            theme::paint_popup_indicator(ui, &types);
            if ui
                .add_enabled(
                    !self.app.queue.rows().is_empty() && !self.app.busy(),
                    theme::icon_text_button(ui, theme::Icon::Remove, "Очистить")
                        .min_size(Vec2::new(clear_width, theme::CONTROL)),
                )
                .clicked()
            {
                self.dialog = Some(Dialog::Remove(
                    self.app.queue.rows().iter().map(|row| row.id).collect(),
                    false,
                    false,
                ));
            }
        });
    }
    fn visible_highlighted(&self) -> HashSet<QueueId> {
        self.app
            .queue
            .visible_ids(true)
            .into_iter()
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
    fn empty_queue(&mut self, ui: &mut egui::Ui) {
        let empty = self.app.queue.rows().is_empty();
        let unsupported = !empty && !self.app.queue.visible_ids(false).is_empty();
        let height = ui.available_height().clamp(72.0, 132.0);
        let width = ui.available_width().min(440.0);
        ui.add_space(((ui.available_height() - height) / 2.0).max(0.0));
        ui.vertical_centered(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(width, height),
                Layout::top_down(Align::Center),
                |ui| {
                    egui::Frame::new()
                        .inner_margin(egui::Margin::same(theme::DIALOG_INSET))
                        .show(ui, |ui| {
                            ui.set_width((width - 2.0 * f32::from(theme::DIALOG_INSET)).max(1.0));
                            ui.vertical_centered(|ui| {
                                if empty && height >= 112.0 {
                                    theme::empty_queue_icon(ui);
                                }
                                ui.label(
                                    RichText::new(if empty {
                                        if self.app.queue.filter.page == Page::Merge {
                                            "Перетащите PDF или DOCX сюда"
                                        } else {
                                            "Перетащите файлы или папки сюда"
                                        }
                                    } else if unsupported {
                                        "Нет файлов, подходящих для этой операции"
                                    } else {
                                        "Нет файлов, соответствующих фильтрам"
                                    })
                                    .strong()
                                    .color(self.palette.text),
                                );
                                ui.add_space(theme::FIELD_GAP);
                                if empty {
                                    ui.horizontal(|ui| {
                                        const ADD_FILES: &str = "Добавить файлы";
                                        const ADD_FOLDER: &str = "Добавить папку";
                                        let buttons = theme::icon_button_width(ui, ADD_FILES)
                                            + theme::icon_button_width(ui, ADD_FOLDER)
                                            + ui.spacing().item_spacing.x;
                                        ui.add_space(
                                            (ui.available_width() - buttons).max(0.0) / 2.0,
                                        );
                                        if theme::primary_icon_button(
                                            ui,
                                            self.palette,
                                            theme::Icon::AddFile,
                                            ADD_FILES,
                                        )
                                        .clicked()
                                        {
                                            self.add_files();
                                        }
                                        if theme::icon_button(
                                            ui,
                                            theme::Icon::AddFolder,
                                            ADD_FOLDER,
                                        )
                                        .clicked()
                                        {
                                            self.add_folder();
                                        }
                                    });
                                } else if unsupported {
                                    if theme::icon_button(
                                        ui,
                                        theme::Icon::Queue,
                                        "Показать общую очередь",
                                    )
                                    .clicked()
                                    {
                                        self.set_page(Page::Home);
                                    }
                                } else if ui.button("Сбросить фильтры").clicked() {
                                    self.app.queue.filter.reset();
                                    self.dirty = true;
                                }
                            });
                        });
                },
            );
        });
    }

    fn table(&mut self, ui: &mut egui::Ui) {
        let ids = self.app.queue.visible_ids(true);
        if ids.is_empty() && matches!(self.app.queue.filter.page, Page::Merge | Page::Home) {
            self.empty_queue(ui);
            return;
        }
        let convert = self.app.queue.filter.page == Page::Convert;

        let rename = self.app.queue.filter.page == Page::Rename;
        let compress = self.app.queue.filter.page == Page::Compress;
        let merge = self.app.queue.filter.page == Page::Merge;
        let mut actions = Vec::new();
        let mut sort = None;
        let mut all = !ids.is_empty()
            && ids
                .iter()
                .all(|id| self.app.queue.row(*id).is_some_and(|row| row.checked));
        let mut check_all = None;
        const ORDER_WIDTH: f32 = 36.0;
        const CHECK_WIDTH: f32 = 36.0;
        const CHECK_INSET: f32 = (CHECK_WIDTH - theme::CHECKBOX_SIZE) / 2.0;
        const ROW_HEIGHT: f32 = 32.0;
        let spacing = ui.spacing().item_spacing.x;
        let header_rect = egui::Rect::from_min_size(
            ui.cursor().min,
            egui::vec2(ui.available_width(), ROW_HEIGHT),
        );
        ui.painter().rect_filled(
            header_rect,
            egui::CornerRadius {
                nw: 6,
                ne: 6,
                ..egui::CornerRadius::ZERO
            },
            self.palette.raised,
        );
        let row_spacing = ui.spacing().item_spacing.y;
        ui.spacing_mut().item_spacing.y = 0.0;
        let resize_stroke = ui.visuals().widgets.noninteractive.bg_stroke;
        ui.visuals_mut().widgets.noninteractive.bg_stroke = egui::Stroke::NONE;
        let mut builder = TableBuilder::new(ui)
            .id_salt(self.app.queue.filter.page.id())
            .striped(true)
            .resizable(!rename && !ids.is_empty())
            .cell_layout(Layout::left_to_right(Align::Center).with_cross_justify(true))
            .min_scrolled_height(0.0)
            .vscroll(!ids.is_empty())
            .column(Column::exact(CHECK_WIDTH).resizable(false));
        if merge {
            builder = builder.column(Column::exact(ORDER_WIDTH).resizable(false));
        }
        if rename {
            builder = builder.columns(Column::remainder().at_least(100.0).clip(true), 5);
        } else {
            let gaps = if merge { 4.0 } else { 3.0 };
            let details_width = if convert {
                144.0
            } else if compress {
                88.0
            } else {
                96.0
            };
            let path_width = header_rect.width()
                - CHECK_WIDTH
                - if merge { ORDER_WIDTH } else { 0.0 }
                - gaps * spacing
                - details_width;
            builder = builder
                .column(
                    Column::initial(path_width * 0.57)
                        .at_least(100.0)
                        .clip(true),
                )
                .column(Column::initial(details_width).at_least(70.0).clip(true))
                .column(Column::remainder().at_least(100.0).clip(true));
        }
        builder
            .header(ROW_HEIGHT, |mut header| {
                header.col(|ui| {
                    ui.add_space(CHECK_INSET);
                    if ui
                        .add_enabled(!ids.is_empty(), theme::checkbox(&mut all, ""))
                        .changed()
                    {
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
                        .add(table_heading(
                            self.palette,
                            if rename {
                                "Старое имя"
                            } else {
                                "Имя файла"
                            },
                        ))
                        .clicked()
                    {
                        sort = Some(SortColumn::Name);
                    }
                });
                if rename {
                    header.col(|ui| {
                        if ui.add(table_heading(self.palette, "Новое имя")).clicked() {
                            sort = Some(SortColumn::NewName);
                        }
                    });
                }
                header.col(|ui| {
                    if ui
                        .add(table_heading(
                            self.palette,
                            if compress {
                                "Размер"
                            } else if convert {
                                "Формат → результат"
                            } else {
                                "Тип файла"
                            },
                        ))
                        .clicked()
                    {
                        sort = Some(SortColumn::Type);
                    }
                });
                header.col(|ui| {
                    if ui
                        .add(table_heading(self.palette, "Исходная папка"))
                        .clicked()
                    {
                        sort = Some(SortColumn::Folder);
                    }
                });
                if rename {
                    header.col(|ui| {
                        ui.label(RichText::new("Статус").strong().color(self.palette.text));
                    });
                }
            })
            .body(|body| {
                body.rows(ROW_HEIGHT, ids.len(), |mut row| {
                    let index = row.index();
                    let id = ids[index];
                    let entry = self.app.queue.row(id).expect("visible row");
                    row.col(|ui| {
                        ui.add_space(CHECK_INSET);
                        let mut checked = entry.checked;
                        if ui.add(theme::checkbox(&mut checked, "")).changed() {
                            actions.push(RowAction::Check(id, checked));
                        }
                    });
                    if merge {
                        row.col(|ui| {
                            ui.label((index + 1).to_string());
                        });
                    }
                    row.col(|ui| {
                        ui.spacing_mut().button_padding.x = 0.0;
                        let name = entry.item.name.to_string_lossy();
                        let selected = self.app.queue.highlighted.contains(&id);
                        let widgets = &mut ui.visuals_mut().widgets;
                        let hovered = widgets.hovered;
                        widgets.hovered = widgets.inactive;
                        if !selected {
                            widgets.hovered.weak_bg_fill = egui::Color32::TRANSPARENT;
                            widgets.hovered.bg_stroke.color = egui::Color32::TRANSPARENT;
                        }
                        let response =
                            ui.add(egui::Button::selectable(selected, name.as_ref()).truncate());
                        ui.visuals_mut().widgets.hovered = hovered;
                        if response.clicked() {
                            let modifiers = ui.input(|i| i.modifiers);
                            actions.push(RowAction::Select(id, modifiers.command, modifiers.shift));
                        }
                        if response.double_clicked() {
                            actions.push(RowAction::Open(id));
                        }
                        response.context_menu(|ui| {
                            if ui.button("Открыть").clicked() {
                                actions.push(RowAction::Open(id));
                                ui.close();
                            }
                            if ui.button("Переименовать (F2)").clicked() {
                                actions.push(RowAction::Rename(id));
                                ui.close();
                            }
                            #[cfg(windows)]
                            if ui.button("Копировать файлы").clicked() {
                                actions.push(RowAction::Copy(id));
                                ui.close();
                            }
                            if ui.button("Убрать из списка").clicked() {
                                actions.push(RowAction::Remove(id));
                                ui.close();
                            }
                            if ui.button("Выше").clicked() {
                                actions.push(RowAction::Move(index, -1));
                                ui.close();
                            }
                            if ui.button("Ниже").clicked() {
                                actions.push(RowAction::Move(index, 1));
                                ui.close();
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
        ui.visuals_mut().widgets.noninteractive.bg_stroke = resize_stroke;
        ui.spacing_mut().item_spacing.y = row_spacing;
        if ids.is_empty() {
            self.empty_queue(ui);
        }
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
                RowAction::Select(id, extend, range) => {
                    let anchor = self
                        .selection_anchor
                        .and_then(|id| ids.iter().position(|candidate| *candidate == id));
                    if range {
                        if let (Some(from), Some(to)) =
                            (anchor, ids.iter().position(|candidate| *candidate == id))
                        {
                            if !extend {
                                self.app.queue.highlighted.clear();
                            }
                            self.app
                                .queue
                                .highlighted
                                .extend(ids[from.min(to)..=from.max(to)].iter().copied());
                            continue;
                        }
                    }
                    if !extend {
                        self.app.queue.highlighted.clear();
                    }
                    if !self.app.queue.highlighted.insert(id) && extend {
                        self.app.queue.highlighted.remove(&id);
                    }
                    self.selection_anchor = Some(id);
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
                RowAction::Remove(id) => {
                    self.dialog = Some(Dialog::Remove(self.context_ids(id), false, false))
                }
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
    fn launch_state(&self) -> (&'static str, bool) {
        let counts = self.app.queue.counts();
        let (label, ready) = match self.app.queue.filter.page {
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
        (label, ready && !self.app.busy())
    }
    fn footer_controls_height(&self, ui: &egui::Ui) -> f32 {
        let spacing = ui.spacing().item_spacing.y;
        let result_height = if self.app.last_result.is_some() {
            ui.text_style_height(&egui::TextStyle::Body) + spacing
        } else {
            0.0
        };
        let status_height = if !self.app.status_for_footer().is_empty()
            || self.app.queue.counts().hidden_checked > 0
        {
            ui.text_style_height(&egui::TextStyle::Small) + spacing
        } else {
            0.0
        };
        ACTION + status_height + result_height
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        let counts = self.app.queue.counts();
        let in_work = if counts.checked + counts.hidden_checked == 0 {
            counts.visible
        } else {
            counts.checked
        };
        ui.small(format!("В работу: {in_work} {}", file_count_label(in_work)));
        ui.add(egui::Separator::default().spacing(theme::GAP));

        let icon = match self.app.queue.filter.page {
            Page::Rename => theme::Icon::Rename,
            Page::Convert => theme::Icon::Convert,
            Page::Compress => theme::Icon::Compress,
            Page::Merge => theme::Icon::Merge,
            Page::Home => {
                self.footer_info(ui);
                return;
            }
        };
        let (label, enabled) = self.launch_state();
        let label = format!("{label} (Enter)");
        let action_width = theme::icon_button_width(ui, &label);
        let height = self.footer_controls_height(ui);
        let info_width =
            (ui.available_width() - action_width - ui.spacing().item_spacing.x).max(0.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(info_width, height),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_min_width(info_width);
                    self.footer_info(ui);
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(action_width, height),
                Layout::right_to_left(Align::Center),
                |ui| {
                    let button = theme::primary_button(ui, self.palette, icon, label, enabled)
                        .min_size(Vec2::new(action_width, ACTION));
                    if ui.add_enabled(enabled, button).clicked() {
                        self.launch();
                    }
                },
            );
        });
    }

    fn footer_info(&mut self, ui: &mut egui::Ui) {
        let hidden_checked = self.app.queue.counts().hidden_checked;
        let status = self.app.status_for_footer();
        if hidden_checked > 0 || !status.is_empty() {
            let line_height = ui.text_style_height(&egui::TextStyle::Small);
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), line_height),
                Layout::left_to_right(Align::Center),
                |ui| {
                    if hidden_checked > 0 {
                        ui.label(
                            RichText::new(format!("Скрыто отмеченных: {hidden_checked}"))
                                .small()
                                .color(self.palette.warning),
                        );
                    }
                    if !status.is_empty() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(status).small().color(self.palette.muted),
                            )
                            .truncate(),
                        )
                        .on_hover_text(status);
                    }
                },
            );
        }
        if let Some(result) = &self.app.last_result {
            let summary = results::summary(result);
            ui.add(egui::Label::new(&summary).truncate())
                .on_hover_text(summary);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let files = self
                .app
                .last_result
                .as_ref()
                .map(|result| results::paths(result, false))
                .unwrap_or_default();
            let folders = self
                .app
                .last_result
                .as_ref()
                .map(|result| results::paths(result, true))
                .unwrap_or_default();
            if let Some(action) = results::path_button(ui, "Открыть (Ctrl+1)", &files) {
                self.result_action(action);
            }
            if let Some(action) = results::path_button(ui, "Папка результата (Ctrl+2)", &folders)
            {
                self.result_action(action);
            }
            if ui
                .add_enabled(
                    self.app.last_result.is_some(),
                    theme::icon_text_button(ui, theme::Icon::Help, "Подробности (Ctrl+3)")
                        .min_size(Vec2::new(0.0, ACTION))
                        .frame(false),
                )
                .clicked()
            {
                self.results = true;
            }
            if self.app.queue.filter.page == Page::Rename
                && ui
                    .add_enabled(
                        self.app.can_undo_rename(),
                        egui::Button::new("Откатить (F)")
                            .min_size(Vec2::new(0.0, ACTION))
                            .frame(false),
                    )
                    .on_disabled_hover_text("Доступно после переименования")
                    .on_hover_text("Вернуть исходные имена последнего переименования")
                    .clicked()
            {
                self.undo_rename();
            }
        });
    }
    fn dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let escape = consume_key_press(ctx, egui::Key::Escape);
        if escape && !matches!(&dialog, Dialog::Folders(_)) {
            return;
        }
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
                Dialog::Message(_, message) => {
                    ui.label(message.as_str());
                    if ui.button("Закрыть (Enter / Esc)").clicked()
                        || consume_key_press(ui.ctx(), egui::Key::Enter)
                    {
                        keep = false;
                    }
                }
                Dialog::Folders(paths)=>{
                    ui.label("Добавьте саму папку для переименования или файлы из неё и всех вложенных папок.");
                    let folder = ui.button("Добавить папку (Enter)").clicked();
                    let contents = ui.button("Добавить содержимое папок (2)").clicked();
                    let cancel = ui.button("Отмена (Esc)").clicked();
                    let mode = if cancel || escape {
                        Some(FolderMode::SkipFolders)
                    } else if contents || consume_key_press(ui.ctx(), egui::Key::Num2) {
                        Some(FolderMode::Contents)
                    } else if folder || consume_key_press(ui.ctx(), egui::Key::Enter) {
                        Some(FolderMode::Folder)
                    } else {
                        None
                    };
                    if let Some(mode) = mode {
                        if let Err(error) = self.app.import(std::mem::take(paths), mode) {
                            self.error(error);
                        }
                        keep = false;
                        self.dirty = true;
                    }
                }
                Dialog::Confirm(prepared,message)=>{
                    ui.label(message.as_str());
                    if let Some(p)=prepared.as_ref(){if p.hidden_checked>0{ui.colored_label(self.palette.warning,format!("Скрытые отмеченные элементы не участвуют: {}",p.hidden_checked));}}
                    ui.horizontal(|ui| {
                        let confirm = ui.button("Подтвердить (Enter)").clicked();
                        let cancel = ui.button("Отмена (Esc)").clicked();
                        if cancel {
                            keep = false;
                        } else if confirm || consume_key_press(ui.ctx(), egui::Key::Enter) {
                            if let Some(operation) = prepared.take() {
                                if let Err(error) = self.app.start(operation) {
                                    self.error(error);
                                }
                            }
                            keep = false;
                        }
                    });
                }
                Dialog::Remove(ids, files, folders) => {
                    ui.label(format!("Убрать элементы из списка ({})?", ids.len()));
                    ui.label("По умолчанию файлы и папки останутся на диске.");
                    #[cfg(windows)]
                    {
                        ui.add(theme::checkbox(files, "Переместить файлы в корзину"));
                        ui.add(theme::checkbox(
                            folders,
                            "Переместить папки и всё их содержимое в корзину",
                        ));
                        if *folders {
                            ui.colored_label(self.palette.warning, "В корзину будут перемещены папки вместе с вложенными файлами.");
                        }
                    }
                    ui.horizontal(|ui| {
                        let remove = ui.button("Убрать из списка (Enter)").clicked();
                        let cancel = ui.button("Отмена (Esc)").clicked();
                        if cancel {
                            keep = false;
                        } else if remove || consume_key_press(ui.ctx(), egui::Key::Enter) {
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
                    });
                }
                Dialog::ManualRename(id,name)=>{
                    ui.label("Новое имя:");
                    ui.add(egui::TextEdit::singleline(name).return_key(None));
                    ui.horizontal(|ui|{
                        let rename = ui.button("Переименовать (Enter)").clicked();
                        let cancel = ui.button("Отмена (Esc)").clicked();
                        if cancel {
                            keep = false;
                        } else if rename || consume_key_press(ui.ctx(), egui::Key::Enter) {
                            match self.app.manual_rename(*id,name){
                                Ok(())=>self.dirty=true,
                                Err(error)=>self.error(error),
                            }
                            keep=false;
                        }
                    });
                }
                Dialog::Close=>{
                    ui.label("Выполняется операция. Выберите действие перед закрытием.");
                    ui.horizontal(|ui|{
                        let wait = ui.button("Дождаться завершения (Enter)").clicked();
                        let stop = ui.button("Отменить операцию и закрыть (2)").clicked();
                        let resume = ui.button("Продолжить работу (Esc)").clicked();
                        if resume {
                            keep = false;
                        } else if stop || consume_key_press(ui.ctx(), egui::Key::Num2) {
                            self.app.request_close();
                            self.closing = true;
                            keep = false;
                        } else if wait || consume_key_press(ui.ctx(), egui::Key::Enter) {
                            self.closing = true;
                            keep = false;
                        }
                    });
                }
            }
        });
        if keep && self.dialog.is_none() {
            self.dialog = Some(dialog);
        }
    }
    fn supplemental_windows(&mut self, ctx: &egui::Context) {
        if self.logs {
            let text = self
                .log_snapshot
                .get_or_insert_with(|| self.app.journal_text());
            let mut export = false;
            let close = theme::dialog(
                ctx,
                self.palette,
                "Журнал операций",
                [720.0, 440.0],
                |ui| {
                    ui.label(
                        RichText::new("Журнал операций")
                            .heading()
                            .strong()
                            .color(self.palette.text),
                    );
                    ui.label(
                        RichText::new("Ход операций и сообщения об ошибках")
                            .small()
                            .color(self.palette.muted),
                    );
                    ui.add_space(theme::FIELD_GAP);
                    egui::Frame::new()
                        .fill(self.palette.nav)
                        .stroke(egui::Stroke::new(1.0_f32, self.palette.border))
                        .corner_radius(4)
                        .inner_margin(4)
                        .show(ui, |ui| {
                            let height = (ui.available_height() - 45.0).max(100.0);
                            let width = ui.available_width();
                            egui::ScrollArea::vertical()
                                .max_height(height)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    let mut view = text.as_str();
                                    ui.add_sized(
                                        [width, height],
                                        egui::TextEdit::multiline(&mut view)
                                            .font(egui::TextStyle::Monospace)
                                            .frame(egui::Frame::NONE)
                                            .margin(0)
                                            .hint_text("Журнал пока пуст."),
                                    );
                                });
                        });
                    ui.separator();
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        export = theme::primary_icon_button(
                            ui,
                            self.palette,
                            theme::Icon::Save,
                            "Сохранить журнал (S)",
                        )
                        .clicked()
                            || ui.input(|input| {
                                !input.modifiers.command && input.key_pressed(egui::Key::S)
                            });
                        ui.button("Закрыть (Esc)").clicked()
                    })
                    .inner
                },
            );
            if close {
                self.logs = false;
                self.log_snapshot = None;
            }
            if export {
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
        }
        if self.results {
            let mut open = self.results;
            let mut retry = false;
            egui::Window::new("Результаты операции")
                .open(&mut open)
                .default_size([820.0, 540.0])
                .show(ctx, |ui| {
                    if let Some(result) = &self.app.last_result {
                        results::details(ui, self.palette, result, self.result_technical);
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.add(theme::checkbox(
                                &mut self.result_technical,
                                "Технические подробности",
                            ));
                            if ui.button("Копировать").clicked() {
                                ctx.copy_text(format!("{result:#?}"));
                            }
                            if ui
                                .add_enabled(
                                    result.errors.iter().any(|error| {
                                        error.path.is_some() && error.retryable != Some(false)
                                    }) && self.app.last_request.is_some()
                                        && !self.app.busy(),
                                    egui::Button::new("Повторить"),
                                )
                                .clicked()
                            {
                                retry = true;
                            }
                        });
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
        if let Some(paths) = self.result_paths.take() {
            let mut open = true;
            let mut selected = None;
            egui::Window::new("Результаты")
                .id(egui::Id::unique("result_paths"))
                .open(&mut open)
                .default_width(650.0)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(400.0)
                        .show(ui, |ui| {
                            for path in &paths {
                                if ui.link(path.display().to_string()).clicked() {
                                    selected = Some(path.clone());
                                }
                            }
                        });
                });
            if open {
                self.result_paths = Some(paths);
            }
            if let Some(path) = selected {
                self.result_action(results::Action::Open(path));
            }
        }
    }
}

enum RowAction {
    Check(QueueId, bool),
    Select(QueueId, bool, bool),
    Open(QueueId),
    Rename(QueueId),
    #[cfg(windows)]
    Copy(QueueId),
    Remove(QueueId),
    Move(usize, isize),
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

fn table_heading(palette: theme::Palette, label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).strong().color(palette.text)).frame(false)
}

fn file_count_label(count: usize) -> &'static str {
    match (count % 10, count % 100) {
        (1, tail) if tail != 11 => "файл",
        (2..=4, tail) if !(12..=14).contains(&tail) => "файла",
        _ => "файлов",
    }
}

fn conversion_target_label(format: Format) -> &'static str {
    if format == Format::Docx {
        "DOCX (Word)"
    } else {
        format.label()
    }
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
fn folder_field(ui: &mut egui::Ui, id: &str, path: &mut String, visible: bool) -> bool {
    let progress = motion::target(
        ui.ctx(),
        ui.make_persistent_id(id),
        f32::from(visible),
        0.220,
        motion::ease_in_out,
        |from, to, t| egui::lerp(from..=to, t),
    );
    if progress <= 0.0 {
        return false;
    }
    let height = ui.text_style_height(&egui::TextStyle::Small)
        + theme::CONTROL
        + ui.spacing().item_spacing.y;
    let (clip, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height * progress),
        egui::Sense::hover(),
    );
    let content =
        egui::Rect::from_min_max(egui::pos2(clip.left(), clip.bottom() - height), clip.max);
    let mut field = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(content));
    field.set_clip_rect(ui.clip_rect().intersect(clip));
    field
        .add_enabled_ui(visible && progress == 1.0, |ui| {
            theme::field_label(ui, "Папка сохранения:");
            folder_picker(ui, path)
        })
        .inner
}

fn folder_picker(ui: &mut egui::Ui, path: &mut String) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        const BROWSE: &str = "Выбрать папку";
        let button_width = theme::icon_button_width(ui, BROWSE);
        let field_width = ui.available_width() - button_width - ui.spacing().item_spacing.x;
        changed |= ui
            .add_sized(
                [field_width.max(0.0), theme::CONTROL],
                egui::TextEdit::singleline(path).hint_text("Выберите папку сохранения"),
            )
            .changed();
        if theme::icon_button(ui, theme::Icon::Folder, BROWSE).clicked() {
            let mut dialog = rfd::FileDialog::new().set_title(BROWSE);
            if std::path::Path::new(path).is_dir() {
                dialog = dialog.set_directory(path.as_str());
            }
            if let Some(folder) = dialog.pick_folder() {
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
                self.next_queue_poll = std::time::Instant::now() + Duration::from_millis(500);
                match multifora_platform::ipc::drain_queued_files(&self.app.profile) {
                    Ok(batch) => {
                        paths.extend(batch.paths);
                        for error in batch.errors {
                            self.app.log(&error.to_string(), "WARNING");
                        }
                    }
                    Err(error) => self.app.log(&error.to_string(), "WARNING"),
                }
            }
            self.receive_paths(paths);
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
                self.next_queue_poll
                    .saturating_duration_since(std::time::Instant::now())
            };
            ctx.request_repaint_after(delay);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_confirmation_requires_a_fresh_enter_press() {
        let ctx = egui::Context::default();
        let scratch =
            multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
        let profile = multifora_platform::profile::Profile::from_home(scratch.path());
        let resources = multifora_app::controller::Resources {
            root: scratch.path().to_path_buf(),
            engine_cache: scratch.path().to_path_buf(),
        };
        let mut controller = Controller::open(profile, resources).unwrap();
        controller.queue.filter.page = Page::Rename;
        let source = scratch.path().join("input.pdf");
        std::fs::write(&source, b"example").unwrap();
        controller
            .queue
            .append(multifora_platform::metadata::read_file_item(&source, true).unwrap())
            .unwrap();
        let mut desktop = Desktop::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            controller,
            vec![],
            true,
        );
        desktop.rename.rule = "Добавить текст".into();
        desktop.rename.data.insert("text".into(), "new-".into());
        desktop
            .rename
            .data
            .insert("position".into(), "start".into());
        desktop.refresh();
        let mut frame = eframe::Frame::_new_kittest();
        let mut render = |desktop: &mut Desktop, events| {
            let mut output = ctx.run_pass(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(900.0, 550.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| ctx.root_ui(|ui| eframe::App::ui(desktop, ui, &mut frame)),
            );
            output.textures_delta.clear();
        };
        let enter = |pressed| egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        render(&mut desktop, vec![]);
        render(&mut desktop, vec![enter(true)]);
        assert!(matches!(desktop.dialog, Some(Dialog::Confirm(Some(_), _))));
        assert!(!desktop.app.operating());
        render(&mut desktop, vec![enter(true)]);
        assert!(matches!(desktop.dialog, Some(Dialog::Confirm(Some(_), _))));
        assert!(!desktop.app.operating());
        render(&mut desktop, vec![enter(false), enter(true)]);
        assert!(desktop.dialog.is_none());
        assert!(desktop.app.operating());
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while desktop.app.operating() {
            assert!(std::time::Instant::now() < deadline);
            desktop.app.poll();
            std::thread::sleep(Duration::from_millis(5));
        }
        let renamed = scratch.path().join("new-input.pdf");
        assert_eq!(std::fs::read(&renamed).unwrap(), b"example");

        let id = desktop.app.queue.rows()[0].id;
        desktop.dialog = Some(Dialog::Remove(HashSet::from([id]), false, false));
        render(
            &mut desktop,
            vec![
                enter(false),
                egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        assert!(desktop.dialog.is_none());
        assert!(desktop.app.queue.row(id).is_some());

        desktop.dialog = Some(Dialog::Remove(HashSet::from([id]), false, false));
        render(&mut desktop, vec![enter(true)]);
        assert!(desktop.dialog.is_none());
        assert!(desktop.app.queue.row(id).is_none());
        assert_eq!(std::fs::read(renamed).unwrap(), b"example");
    }

    #[test]
    fn conversion_infers_docx_and_only_unambiguous_input_types() {
        let ctx = egui::Context::default();
        let scratch =
            multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
        let profile = multifora_platform::profile::Profile::from_home(scratch.path());
        let resources = multifora_app::controller::Resources {
            root: scratch.path().to_path_buf(),
            engine_cache: scratch.path().to_path_buf(),
        };
        let mut controller = Controller::open(profile, resources).unwrap();
        controller.queue.filter.page = Page::Convert;
        let mut desktop = Desktop::new(
            &eframe::CreationContext::_new_kittest(ctx),
            controller,
            vec![],
            true,
        );
        for (paths, category, source) in [
            (
                &["first.docx", "second.DOCX"][..],
                Some(Category::Document),
                Some(Format::Docx),
            ),
            (
                &["first.docx", "second.odt"][..],
                Some(Category::Document),
                None,
            ),
            (&["first.docx", "second.png"][..], None, None),
            (&["first.html"][..], None, None),
        ] {
            desktop.app.queue.clear();
            desktop.category = None;
            desktop.source = None;
            for path in paths {
                desktop
                    .app
                    .queue
                    .append(multifora_core::files::FileItem::from_parts(
                        scratch.path().join(path),
                        true,
                        0,
                    ))
                    .unwrap();
            }
            desktop.refresh();
            assert_eq!((desktop.category, desktop.source), (category, source));
        }
    }

    #[test]
    fn pdf_queue_defaults_to_word_and_requires_confirmation() {
        let ctx = egui::Context::default();
        let scratch =
            multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
        let profile = multifora_platform::profile::Profile::from_home(scratch.path());
        let resources = multifora_app::controller::Resources {
            root: scratch.path().to_path_buf(),
            engine_cache: scratch.path().to_path_buf(),
        };
        let mut controller = Controller::open(profile, resources).unwrap();
        controller.queue.filter.page = Page::Convert;
        let pdf = scratch.path().join("input.pdf");
        let row_id = controller
            .queue
            .append(multifora_core::files::FileItem::from_parts(pdf, true, 0))
            .unwrap()
            .unwrap();
        let mut desktop = Desktop::new(
            &eframe::CreationContext::_new_kittest(ctx),
            controller,
            vec![],
            true,
        );
        desktop.conversion_mode = ConversionOutputMode::Alongside;
        desktop.refresh();
        let request = desktop.conversion().unwrap();
        assert_eq!(request.conversion_type, Category::Document);
        assert_eq!(request.source_format, Some(Format::Pdf));
        assert_eq!(request.target_format, Format::Docx);
        assert_eq!(
            desktop
                .app
                .queue
                .row(row_id)
                .unwrap()
                .preview
                .conversion_target,
            Some(Format::Docx)
        );
        let prepared = desktop.app.prepare_conversion(request).unwrap();
        assert_eq!(prepared.files.len(), 1);
        desktop.app.settings.skip_copy_confirmations = true;
        desktop.confirm(prepared, "Конвертировать файл?".into());
        assert!(matches!(
            desktop.dialog.as_ref(),
            Some(Dialog::Confirm(Some(_), message))
                if message.contains("оформление может измениться")
        ));

        desktop.target = Some(Format::Png);
        desktop.refresh();
        assert_eq!(desktop.conversion().unwrap().target_format, Format::Png);
    }

    #[test]
    fn extension_menu_stays_below_the_button_when_the_list_needs_to_shrink() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let scratch =
            multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
        let profile = multifora_platform::profile::Profile::from_home(scratch.path());
        let resources = multifora_app::controller::Resources {
            root: scratch.path().to_path_buf(),
            engine_cache: scratch.path().to_path_buf(),
        };
        let mut desktop = Desktop::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            Controller::open(profile, resources).unwrap(),
            vec![],
            true,
        );
        let mut render = |events| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 550.0),
                )),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_pass(input, |ctx| {
                ctx.root_ui(|ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        ui.add_space(240.0);
                        desktop.queue_toolbar(ui);
                    });
                });
            });
            output.textures_delta.clear();
            output.platform_output.accesskit_update.unwrap().nodes
        };
        let (button, node) = render(vec![])
            .into_iter()
            .find(|(_, node)| node.label() == Some("Расширения"))
            .unwrap();
        let button_bounds = node.bounds().unwrap();
        render(vec![egui::Event::AccessKitActionRequest(
            egui::accesskit::ActionRequest {
                action: egui::accesskit::Action::Click,
                target_tree: egui::accesskit::TreeId::ROOT,
                target_node: button,
                data: None,
            },
        )]);
        let nodes = render(vec![]);
        let commands = nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Снять все отметки"))
            .and_then(|(_, node)| node.bounds())
            .unwrap();
        assert!(commands.y0 >= button_bounds.y1 && commands.y1 <= 550.0);
        assert!(commands.x1 <= button_bounds.x1);
    }

    #[test]
    fn queue_toolbar_buttons_fit_at_minimum_window_width() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let scratch =
            multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
        let profile = multifora_platform::profile::Profile::from_home(scratch.path());
        let resources = multifora_app::controller::Resources {
            root: scratch.path().to_path_buf(),
            engine_cache: scratch.path().to_path_buf(),
        };
        let mut controller = Controller::open(profile, resources).unwrap();
        for index in 0..64 {
            let path = scratch.path().join(format!("file-{index:02}.txt"));
            controller
                .queue
                .append(multifora_core::files::FileItem::from_parts(path, true, 0))
                .unwrap();
        }
        let mut desktop = Desktop::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            controller,
            vec![],
            true,
        );
        let render = |desktop: &mut Desktop, time| {
            let input = egui::RawInput {
                time: Some(time),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 550.0),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_pass(input, |ctx| {
                ctx.root_ui(|ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        desktop.queue_toolbar(ui);
                        desktop.table(ui);
                    });
                });
            });
            output.textures_delta.clear();
            output.platform_output.accesskit_update.unwrap().nodes
        };
        render(&mut desktop, 0.0);
        let nodes = render(&mut desktop, 0.01);
        let bounds = |nodes: &[(egui::accesskit::NodeId, egui::accesskit::Node)], label| {
            nodes
                .iter()
                .find(|(_, node)| node.label() == Some(label))
                .and_then(|(_, node)| node.bounds())
                .unwrap_or_else(|| panic!("Missing control: {label}"))
        };
        let clear = bounds(&nodes, "Очистить");
        let types = bounds(&nodes, "Все типы");
        let extensions = bounds(&nodes, "Расширения");
        assert!(!nodes
            .iter()
            .any(|(_, node)| matches!(node.label(), Some("Добавить файлы" | "Добавить папку"))));
        assert!(clear.x0 - types.x1 >= f64::from(theme::GAP) - 1.0);
        assert!(clear.x1 <= 900.0);
        assert_eq!(types.width(), extensions.width());

        desktop.app.queue.filter.extensions.clear();
        desktop.app.queue.filter.types.clear();
        let nodes = render(&mut desktop, 0.02);
        assert_eq!(bounds(&nodes, "Типы: 0"), types);
        assert_eq!(bounds(&nodes, "Расширения: 0"), extensions);

        desktop
            .app
            .queue
            .filter
            .extensions
            .extend(extension_options().into_iter().take(12));
        desktop.app.queue.filter.types.insert(FILE_TYPES[0]);
        let nodes = render(&mut desktop, 0.03);
        assert_eq!(bounds(&nodes, "Типы: 1"), types);
        assert_eq!(bounds(&nodes, "Расширения: 12"), extensions);
    }

    #[test]
    fn empty_operation_pages_keep_the_queue_and_actions_visible() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let root = multifora_platform::filesystem::ScratchDir::new(&std::env::temp_dir()).unwrap();
        let profile = multifora_platform::profile::Profile::from_home(root.path());
        let resources = multifora_app::controller::Resources {
            root: root.path().to_path_buf(),
            engine_cache: root.path().to_path_buf(),
        };
        let controller = Controller::open(profile, resources).unwrap();
        let mut desktop = Desktop::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            controller,
            vec![],
            true,
        );
        let mut frame = eframe::Frame::_new_kittest();

        for (page, heading, action) in [
            (Page::Rename, "Старое имя", "Переименовать (Enter)"),
            (
                Page::Convert,
                "Формат → результат",
                "Конвертировать (Enter)",
            ),
            (Page::Compress, "Размер", "Сжать файлы (Enter)"),
            (Page::Merge, "Исходные документы", "Объединить (Enter)"),
        ] {
            desktop.set_page(page);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 550.0),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_pass(input.clone(), |ctx| {
                ctx.root_ui(|ui| eframe::App::ui(&mut desktop, ui, &mut frame));
            });
            assert!(
                output.shapes.iter().any(|item| matches!(
                    &item.shape, egui::Shape::Rect(badge)
                        if badge.fill == desktop.palette.raised
                            && badge.rect.size() == egui::vec2(52.0, 42.0)
                )),
                "{page:?}: missing compact empty-queue badge"
            );
            assert!(
                !output.shapes.iter().any(|item| matches!(
                    &item.shape, egui::Shape::LineSegment { points: [top, bottom], .. }
                        if (top.x - bottom.x).abs() < 0.1 && (top.y - bottom.y).abs() > 100.0
                )),
                "{page:?}: resize guides cross the empty queue"
            );
            output.textures_delta.clear();
            let nodes = output.platform_output.accesskit_update.unwrap().nodes;
            let bounds = |label| {
                nodes
                    .iter()
                    .find(|(_, node)| node.label().or_else(|| node.value()) == Some(label))
                    .and_then(|(_, node)| node.bounds())
                    .unwrap_or_else(|| panic!("Missing control: {label}"))
            };
            let heading = bounds(heading);
            if page == Page::Rename {
                let columns = [
                    heading,
                    bounds("Новое имя"),
                    bounds("Тип файла"),
                    bounds("Исходная папка"),
                    bounds("Статус"),
                ];
                let width = columns[1].x0 - columns[0].x0;
                assert!(width > 0.0);
                for pair in columns.windows(2) {
                    assert!(
                        (pair[1].x0 - pair[0].x0 - width).abs() <= 1.0,
                        "{columns:?}"
                    );
                }
            }
            let add = bounds("Добавить файлы");
            let in_work = bounds("В работу: 0 файлов");
            let launch = bounds(action);
            assert!(heading.y1 < add.y0 && add.y1 < launch.y0);
            assert!(add.y1 < in_work.y0 && in_work.y1 < launch.y0);
            assert!(
                launch.x1 <= 900.0 && launch.y1 <= 550.0,
                "{page:?}: {launch:?}"
            );
            if page == Page::Compress {
                let labels = [
                    "Изображения",
                    "PDF документы",
                    "Авто",
                    "Максимум",
                    "Качество",
                    "Оптимизация",
                    "Способ сохранения",
                ];
                let expected = labels.map(bounds);
                desktop.compression_kind = CompressionKind::Pdf;
                let mut output = ctx.run_pass(input, |ctx| {
                    ctx.root_ui(|ui| eframe::App::ui(&mut desktop, ui, &mut frame));
                });
                output.textures_delta.clear();
                let nodes = output.platform_output.accesskit_update.unwrap().nodes;
                let actual = labels.map(|label| {
                    nodes
                        .iter()
                        .find(|(_, node)| node.label().or_else(|| node.value()) == Some(label))
                        .and_then(|(_, node)| node.bounds())
                        .unwrap_or_else(|| panic!("Missing control: {label}"))
                });
                assert_eq!(expected, actual);
            }
        }

        let input = |events| egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 550.0),
            )),
            events,
            ..Default::default()
        };
        let mut render = |events| {
            let mut output = ctx.run_pass(input(events), |ctx| {
                ctx.root_ui(|ui| eframe::App::ui(&mut desktop, ui, &mut frame));
            });
            output.textures_delta.clear();
            output.platform_output.accesskit_update.unwrap().nodes
        };
        let merge = render(vec![])
            .into_iter()
            .find(|(_, node)| node.label() == Some("Объединение"))
            .unwrap()
            .0;
        render(vec![egui::Event::AccessKitActionRequest(
            egui::accesskit::ActionRequest {
                action: egui::accesskit::Action::Focus,
                target_tree: egui::accesskit::TreeId::ROOT,
                target_node: merge,
                data: None,
            },
        )]);
        render(vec![egui::Event::Key {
            key: egui::Key::ArrowLeft,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        assert_eq!(desktop.app.queue.filter.page, Page::Compress);

        desktop.help = true;
        let mut render_help = |events| {
            let mut output = ctx.run_pass(input(events), |ctx| {
                ctx.root_ui(|ui| eframe::App::ui(&mut desktop, ui, &mut frame));
            });
            output.textures_delta.clear();
            output.platform_output
        };
        let feedback = render_help(vec![])
            .accesskit_update
            .unwrap()
            .nodes
            .into_iter()
            .find(|(_, node)| node.label() == Some("Обратная связь"))
            .unwrap()
            .0;
        let output = render_help(vec![egui::Event::AccessKitActionRequest(
            egui::accesskit::ActionRequest {
                action: egui::accesskit::Action::Click,
                target_tree: egui::accesskit::TreeId::ROOT,
                target_node: feedback,
                data: None,
            },
        )]);
        assert!(output.commands.iter().any(|command| matches!(
            command,
            egui::OutputCommand::OpenUrl(link)
                if link.url == "https://vsemirka200.github.io/multifora/user/feedback/"
        )));
    }
}

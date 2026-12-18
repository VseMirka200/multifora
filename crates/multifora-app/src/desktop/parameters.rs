use std::path::PathBuf;

use eframe::egui::{self, Align, Layout, Vec2};
use multifora_app::{controller::source_formats, queue::Page};
use multifora_core::{
    formats::{Category, CompressionKind, Format},
    operations::{
        CompressionRequest, ConversionOutputMode, ConversionRequest, ImageOutputMode, PdfMethod,
    },
};

use super::{motion, rename::TemplateAction, theme, Desktop};

const COMPRESSION_PRESETS: [(&str, u8, PdfMethod); 4] = [
    ("Авто", 65, PdfMethod::Auto),
    ("Максимум", 40, PdfMethod::Max),
    ("Качество", 95, PdfMethod::Quality),
    ("Оптимизация", 85, PdfMethod::Optimize),
];
pub(super) const DEFAULT_COMPRESSION_PRESET: usize = 3; // Оптимизация

impl Desktop {
    pub(super) fn conversion(&self) -> Option<ConversionRequest> {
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
    pub(super) fn compression(&self) -> CompressionRequest {
        let (_, level, pdf_method) = COMPRESSION_PRESETS[self.compression_preset];
        CompressionRequest {
            level,
            compression_type: self.compression_kind,
            pdf_method,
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
    pub(super) fn parameters(&mut self, ui: &mut egui::Ui) {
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
                        let labels = COMPRESSION_PRESETS.map(|(label, _, _)| label);
                        let selector =
                            ui.scope(|ui| theme::segmented(ui, &labels, self.compression_preset));
                        if self.compression_kind == CompressionKind::Image {
                            selector.response.on_hover_ui(|ui| {
                                for (label, quality, _) in COMPRESSION_PRESETS {
                                    ui.label(format!("{label} ({quality}%)"));
                                }
                                ui.label("Для PNG и TIFF параметры выбираются автоматически.");
                            });
                        }
                        if let Some(index) = selector.inner {
                            self.compression_preset = index;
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

#[cfg(test)]
mod tests {
    use super::*;
    use multifora_app::controller::Controller;

    #[test]
    fn compression_preset_is_shared_when_switching_file_types() {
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
        controller.queue.filter.page = Page::Compress;
        controller
            .queue
            .append(multifora_core::files::FileItem::from_parts(
                scratch.path().join("input.png"),
                true,
                0,
            ))
            .unwrap();
        let mut desktop = Desktop::new(
            &eframe::CreationContext::_new_kittest(ctx.clone()),
            controller,
            vec![],
            true,
        );
        let render = |desktop: &mut Desktop, events| {
            let mut output = ctx.run_pass(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(900.0, 550.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| ctx.root_ui(|ui| desktop.parameters(ui)),
            );
            output.textures_delta.clear();
            output.platform_output.accesskit_update.unwrap().nodes
        };

        for (label, kind, level, method) in [
            ("Максимум", CompressionKind::Image, 40, PdfMethod::Max),
            ("PDF документы", CompressionKind::Pdf, 40, PdfMethod::Max),
            ("Качество", CompressionKind::Pdf, 95, PdfMethod::Quality),
            (
                "Изображения",
                CompressionKind::Image,
                95,
                PdfMethod::Quality,
            ),
        ] {
            let (button, _) = render(&mut desktop, vec![])
                .into_iter()
                .find(|(_, node)| node.label() == Some(label))
                .unwrap();
            render(
                &mut desktop,
                vec![egui::Event::AccessKitActionRequest(
                    egui::accesskit::ActionRequest {
                        action: egui::accesskit::Action::Click,
                        target_tree: egui::accesskit::TreeId::ROOT,
                        target_node: button,
                        data: None,
                    },
                )],
            );
            let request = desktop.compression();
            assert_eq!(request.compression_type, kind);
            assert_eq!(request.level, level);
            assert_eq!(request.pdf_method, method);
        }
    }
}

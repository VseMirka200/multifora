use std::path::PathBuf;

use super::theme::ButtonHint;
use eframe::egui::{self, Align, Layout, Vec2};
use multifora_app::{controller::source_formats, queue::Page};
use multifora_core::{
    formats::{Category, CompressionKind, Format},
    operations::{
        CompressionRequest, ConversionOutputMode, ConversionRequest, ImageOutputMode, PdfMethod,
    },
};

use super::{motion, rename::TemplateAction, theme, Desktop};

struct CompressionPreset {
    label: &'static str,
    image_quality: u8,
    pdf_method: PdfMethod,
    image_description: &'static str,
    pdf_description: &'static str,
}

impl CompressionPreset {
    fn tooltip(&self, kind: CompressionKind) -> String {
        match kind {
            CompressionKind::Image => format!(
                "{} Качество JPEG и WebP — {}%. Для PNG и TIFF параметры подбираются автоматически.",
                self.image_description, self.image_quality
            ),
            CompressionKind::Pdf => self.pdf_description.into(),
        }
    }
}

const COMPRESSION_PRESETS: [CompressionPreset; 4] = [
    CompressionPreset {
        label: "Авто",
        image_quality: 65,
        pdf_method: PdfMethod::Auto,
        image_description: "Баланс размера и качества.",
        pdf_description: "Умеренно снижает разрешение и качество изображений в PDF.",
    },
    CompressionPreset {
        label: "Максимум",
        image_quality: 40,
        pdf_method: PdfMethod::Max,
        image_description: "Меньше размер, сильнее потери качества.",
        pdf_description: "Сильнее снижает разрешение и качество изображений в PDF.",
    },
    CompressionPreset {
        label: "Качество",
        image_quality: 95,
        pdf_method: PdfMethod::Quality,
        image_description: "Высокое качество, сжатие слабее.",
        pdf_description:
            "Сжимает цветные и серые изображения методом ZIP с сохранением разрешения.",
    },
    CompressionPreset {
        label: "Оптимизация",
        image_quality: 85,
        pdf_method: PdfMethod::Optimize,
        image_description: "Умеренное сжатие с приоритетом качества.",
        pdf_description:
            "Оптимизирует PDF с сохранением разрешения и исходного способа сжатия изображений.",
    },
];
pub(super) const DEFAULT_COMPRESSION_PRESET: usize = 0; // Авто

impl Desktop {
    pub(super) fn infer_compression_kind(&mut self) {
        let queue = &self.app.queue;
        let (selection, _) = queue.selected_rows(true, true);
        let mut kinds = selection.iter().filter_map(|&id| {
            let path = &queue.row(id)?.item.path;
            [CompressionKind::Image, CompressionKind::Pdf]
                .into_iter()
                .find(|kind| kind.supports(path))
        });
        let inferred = kinds
            .next()
            .filter(|kind| kinds.all(|other| other == *kind));
        if inferred != self.inferred_compression_kind {
            self.compression_kind = inferred.unwrap_or(self.compression_kind);
            self.inferred_compression_kind = inferred;
        }
    }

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
        let preset = &COMPRESSION_PRESETS[self.compression_preset];
        CompressionRequest {
            level: preset.image_quality,
            compression_type: self.compression_kind,
            pdf_method: preset.pdf_method,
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
                let response = self.rename.show(ui);
                if response.changed {
                    if response.rule_changed {
                        self.library.rule_changed();
                    }
                    self.dirty = true;
                    self.save();
                }
                match response.action {
                    Some(TemplateAction::Save) => self.library.begin_save(&self.rename, &self.app),
                    Some(TemplateAction::Manage) => self.library.begin_manage(),
                    None => {}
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
            Page::Compress => self.compression_parameters(ui),
            Page::Merge | Page::Home => {}
        }
    }

    fn compression_parameters(&mut self, ui: &mut egui::Ui) {
        let width = ui.available_width() - 2.0 * ui.spacing().item_spacing.x;
        let kind_width = (width * 0.26).floor();
        let method_width = (width * 0.47).floor() + 16.0;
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
                if let Some(index) = theme::segmented_with_tooltips(
                    ui,
                    &["Изображения", "PDF"],
                    selected,
                    &[
                        "Настроить сжатие изображений.",
                        "Настроить сжатие документов PDF.",
                    ],
                ) {
                    self.compression_kind = kinds[index];
                    self.dirty = true;
                }
            });
            ui.allocate_ui_with_layout(Vec2::new(method_width, height), layout, |ui| {
                theme::field_label(ui, "Режим сжатия");
                let labels = COMPRESSION_PRESETS.each_ref().map(|preset| preset.label);
                let tooltips = COMPRESSION_PRESETS
                    .each_ref()
                    .map(|preset| preset.tooltip(self.compression_kind));
                if let Some(index) =
                    theme::segmented_with_tooltips(ui, &labels, self.compression_preset, &tooltips)
                {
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
        let button_width = theme::button_width(ui, BROWSE);
        let field_width = ui.available_width() - button_width - ui.spacing().item_spacing.x;
        changed |= ui
            .add_sized(
                [field_width.max(0.0), theme::CONTROL],
                theme::text_input(path, field_width.max(0.0))
                    .hint_text("Выберите папку сохранения"),
            )
            .changed();
        if ui
            .add(theme::text_button(BROWSE))
            .hint("Выбрать папку для сохранения результатов.")
            .clicked()
        {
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

    // Проверяет сохранение режима сжатия при переключении между типами файлов.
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
        controller
            .queue
            .append(multifora_core::files::FileItem::from_parts(
                scratch.path().join("input.pdf"),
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
        let render = |desktop: &mut Desktop, events, time| {
            let mut output = ctx.run_pass(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(900.0, 550.0),
                    )),
                    events,
                    time: Some(time),
                    ..Default::default()
                },
                |ctx| ctx.root_ui(|ui| desktop.parameters(ui)),
            );
            output.textures_delta.clear();
            let tooltip_shown = output.shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text().starts_with("Меньше размер"))
            });
            (
                output.platform_output.accesskit_update.unwrap().nodes,
                tooltip_shown,
            )
        };

        let target = render(&mut desktop, vec![], 0.0)
            .0
            .into_iter()
            .find(|(_, node)| node.label() == Some("Максимум"))
            .and_then(|(_, node)| node.bounds())
            .unwrap();
        let pointer = egui::pos2(
            ((target.x0 + target.x1) / 2.0) as f32,
            ((target.y0 + target.y1) / 2.0) as f32,
        );
        assert!(!render(&mut desktop, vec![egui::Event::PointerMoved(pointer)], 0.1).1);
        assert!(!render(&mut desktop, vec![], 0.2).1);
        render(&mut desktop, vec![], 0.8);
        assert!(render(&mut desktop, vec![], 0.82).1);

        let mut time = 1.0;
        for (label, kind, level, method) in [
            ("Максимум", CompressionKind::Image, 40, PdfMethod::Max),
            ("PDF", CompressionKind::Pdf, 40, PdfMethod::Max),
            ("Качество", CompressionKind::Pdf, 95, PdfMethod::Quality),
            (
                "Изображения",
                CompressionKind::Image,
                95,
                PdfMethod::Quality,
            ),
        ] {
            let (button, _) = render(&mut desktop, vec![egui::Event::PointerGone], time)
                .0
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
                time + 0.01,
            );
            desktop.refresh();
            let request = desktop.compression();
            assert_eq!(request.compression_type, kind);
            assert_eq!(request.level, level);
            assert_eq!(request.pdf_method, method);
            assert_eq!(desktop.launch_state().2, 1);
            time += 0.1;
        }
    }
}

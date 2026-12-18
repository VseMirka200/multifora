use std::{collections::HashSet, path::PathBuf};

use eframe::egui::{self, Align, Layout, RichText, Vec2};
use egui_extras::{Column, TableBuilder};
use multifora_app::{
    controller::format_size,
    queue::{extension_options, Page, RenameTone, SortColumn, FILE_TYPES},
};
use multifora_core::queue::QueueId;

use super::{open_file, theme, Desktop, Dialog};

impl Desktop {
    pub(super) fn queue_toolbar(&mut self, ui: &mut egui::Ui) {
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
            let visible = self.app.queue.visible_ids(true);
            if ui
                .add_enabled(
                    !visible.is_empty() && !self.app.busy(),
                    theme::icon_text_button(ui, theme::Icon::Remove, "Очистить")
                        .min_size(Vec2::new(clear_width, theme::CONTROL)),
                )
                .clicked()
            {
                self.request_queue_removal(visible, true);
            }
        });
    }

    pub(super) fn request_queue_removal(
        &mut self,
        visible: Vec<QueueId>,
        all_visible_if_unselected: bool,
    ) {
        let queue = &self.app.queue;
        let mut ids: HashSet<_> = visible
            .iter()
            .copied()
            .filter(|id| queue.highlighted.contains(id))
            .collect();
        if ids.is_empty() {
            ids.extend(
                visible
                    .iter()
                    .copied()
                    .filter(|id| queue.row(*id).is_some_and(|row| row.checked)),
            );
        }
        if ids.is_empty() && all_visible_if_unselected {
            ids.extend(visible);
        }
        if !ids.is_empty() {
            self.dialog = Some(Dialog::Remove(ids, false, false));
        }
    }

    pub(super) fn remove_queue_rows(&mut self, ids: &HashSet<QueueId>) {
        self.app.queue.remove(ids);
        if self.app.queue.filter.page == Page::Merge {
            self.pages.sync(&self.app, true);
        }
    }

    pub(super) fn visible_highlighted(&self) -> HashSet<QueueId> {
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
    pub(super) fn highlighted_paths(&self) -> Vec<PathBuf> {
        self.app
            .queue
            .visible_ids(true)
            .into_iter()
            .filter(|id| self.app.queue.highlighted.contains(id))
            .filter_map(|id| self.app.queue.row(id))
            .map(|row| row.item.path.clone())
            .collect()
    }
    pub(super) fn open_highlighted(&mut self) {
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
    pub(super) fn begin_manual_rename(&mut self, id: QueueId) {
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

    pub(super) fn table(&mut self, ui: &mut egui::Ui) {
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

fn table_heading(palette: theme::Palette, label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).strong().color(palette.text)).frame(false)
}

#[cfg(test)]
mod tests;

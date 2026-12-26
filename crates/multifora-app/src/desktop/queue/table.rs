//! Виртуализированная таблица файлов, её колонки и действия строк.

use super::{file_name_cell, file_name_hint, theme, Desktop, Dialog, QueueInput};
use eframe::egui::{self, Align, Layout, RichText, Vec2};
use egui_extras::{Column, TableBuilder};
use multifora_app::{
    controller::format_size,
    queue::{Page, RenameTone, RowStatus, SortColumn},
};
use multifora_core::queue::QueueId;
use theme::ButtonHint;

const WARNING_STATUS: &str = "Предупреждение";

const COLUMNS: [(&str, Option<SortColumn>, f32); 6] = [
    ("Старое имя", Some(SortColumn::Name), 3.0),
    ("Новое имя", Some(SortColumn::NewName), 3.0),
    ("Тип файла", Some(SortColumn::Type), 1.0),
    ("Размер файла", Some(SortColumn::Size), 1.0),
    ("Исходная папка", Some(SortColumn::Folder), 3.0),
    ("Статус", None, 1.0),
];

impl Desktop {
    pub(in crate::desktop) fn empty_queue(&mut self, ui: &mut egui::Ui) {
        let empty = self.app.queue.rows().is_empty();
        let merge = self.app.queue.filter.page == Page::Merge;
        let unsupported = merge && !empty && !self.app.queue.visible_rows(false).is_empty();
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
                                        if merge {
                                            "Перетащите PDF или DOCX сюда"
                                        } else {
                                            "Перетащите файлы или папки сюда"
                                        }
                                    } else if unsupported {
                                        "Нет документов, подходящих для объединения"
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
                                        .shortcut_hint(
                                            "Выбрать файлы и добавить их в очередь.",
                                            "Ctrl+O",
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
                                        .shortcut_hint(
                                            "Выбрать папку для добавления.",
                                            "Ctrl+Shift+O",
                                        )
                                        .clicked()
                                        {
                                            self.add_folder();
                                        }
                                    });
                                } else if unsupported {
                                    if ui
                                        .button("Показать общую очередь")
                                        .hint("Показать все файлы и папки в очереди.")
                                        .clicked()
                                    {
                                        self.set_page(Page::Home);
                                    }
                                } else if ui
                                    .button("Сбросить фильтры")
                                    .hint("Показать строки, скрытые поиском и фильтрами.")
                                    .clicked()
                                {
                                    self.app.queue.filter.reset();
                                    self.dirty = true;
                                }
                            });
                        });
                },
            );
        });
    }

    pub(in crate::desktop) fn table(&mut self, ui: &mut egui::Ui) {
        ui.scope(|ui| {
            ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
            ui.style_mut().interaction.selectable_labels = false;
            self.show_table(ui);
        });
    }

    fn show_table(&mut self, ui: &mut egui::Ui) {
        let ids = self.app.queue.visible_rows(false);
        let page = self.app.queue.filter.page;
        let compression_preset = (self.compression_kind, self.compression_preset);
        let modifiers = ui.input(|input| input.modifiers);
        let mut actions = Vec::new();
        let mut input = QueueInput::new(ui);
        let ui_enabled = ui.is_enabled() && !self.app.busy();
        let can_hover = ui_enabled && ui.input(|input| input.pointer.has_pointer());
        let hover_id = ui.make_persistent_id("file_queue_hovered_row");
        let previous_hover = ui.data(|data| data.get_temp::<Option<QueueId>>(hover_id).flatten());
        let mut hovered_row = None;
        let mut sort = None;
        let table_style = ui.visuals().table;
        let cell_padding = egui::Margin {
            left: theme::CARD_INSET,
            right: theme::CARD_INSET,
            ..table_style.cell_margin
        };
        let cell_margin = cell_padding.sum();
        let header_height = ui.text_style_height(&egui::TextStyle::Button)
            + 2.0 * f32::from(theme::CARD_INSET)
            - cell_margin.y;
        let inset = table_style.outer_stroke.width;
        let header_outer_height = header_height + cell_margin.y + table_style.header_stroke.width;
        let rows_height = ids.len() as f32 * (theme::ROW + cell_margin.y)
            + ids.len().saturating_sub(1) as f32 * table_style.row_stroke.width;
        let body_height = (ui.available_height() - header_outer_height - 2.0 * inset).max(0.0);
        let scrolls = rows_height > body_height;
        let header_rect = egui::Rect::from_min_size(
            ui.cursor().min,
            egui::vec2(ui.available_width(), header_outer_height + inset),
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
        let scroll_width = if scrolls {
            ui.spacing().scroll.allocated_width()
        } else {
            0.0
        };
        let available_width = (header_rect.width()
            - 2.0 * inset
            - scroll_width
            - COLUMNS.len() as f32 * cell_margin.x)
            .floor()
            .max(0.0);
        let (mut widths, minimums) = queue_column_widths(ui, available_width);
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut table = TableBuilder::new(ui)
            .id_salt("file_queue")
            .striped(true)
            .cell_margin(cell_padding)
            .sense(egui::Sense::CLICK | egui::Sense::DRAG)
            .cell_layout(Layout::left_to_right(Align::Center).with_cross_justify(true))
            .min_scrolled_height(0.0)
            .vscroll(scrolls);
        for width in widths {
            table = table.column(Column::exact(width).clip(true));
        }
        table
            .header(header_height, |mut header| {
                for (title, column, _) in COLUMNS {
                    header.col(|ui| {
                        if let Some(column) = column {
                            if ui
                                .add(table_heading(self.palette, title))
                                .hint("Отсортировать очередь по этой колонке.")
                                .clicked()
                            {
                                sort = Some(column);
                            }
                        } else {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(title).strong().color(self.palette.text),
                                )
                                .truncate(),
                            );
                        }
                    });
                }
            })
            .body(|mut body| {
                let bounds = body.max_rect();
                input.track_scroll(
                    body.ui_mut(),
                    bounds,
                    self.queue_gesture_active() && ui_enabled,
                );
                body.rows(theme::ROW, ids.len(), |mut row| {
                    let index = row.index();
                    let id = ids[index];
                    let entry = self.app.queue.row(id).expect("visible row");
                    row.set_hovered(can_hover && previous_hover == Some(id));
                    row.set_selected(entry.checked);
                    let mut name_response = None;
                    row.col(|ui| {
                        ui.spacing_mut().interact_size.y = theme::ROW;
                        ui.spacing_mut().button_padding.x = 0.0;
                        let name = entry.item.name.to_string_lossy();
                        name_response = Some(file_name_hint(
                            ui.add(
                                file_name_cell(name.as_ref(), entry.checked, ui.available_size())
                                    .frame(false),
                            ),
                            &name,
                        ));
                    });
                    row.col(|ui| {
                        let name = entry.preview.name.to_string_lossy();
                        let color = if entry.preview.name == entry.item.name {
                            self.palette.muted
                        } else {
                            self.palette.accent
                        };
                        ui.add(
                            egui::Label::new(RichText::new(name.as_ref()).color(color)).truncate(),
                        )
                        .on_hover_text(name);
                    });
                    row.col(|ui| {
                        let mut format = entry.item.type_label();
                        if let Some(target) = entry
                            .preview
                            .conversion_target
                            .filter(|_| page == Page::Convert)
                        {
                            format.push_str(" → ");
                            format.push_str(target.label());
                        }
                        ui.add(egui::Label::new(format).truncate());
                    });
                    row.col(|ui| {
                        if !entry.item.is_file {
                            return;
                        }
                        let original = format_size(entry.item.size);
                        let estimate = self
                            .compression_estimates
                            .measurement_for(compression_preset, id, &entry.item)
                            .filter(|_| page == Page::Compress);
                        match estimate {
                            Some(Ok((before, after))) => {
                                let saved = before.saturating_sub(*after);
                                let percent = if *before == 0 {
                                    0.0
                                } else {
                                    100.0 * saved as f64 / *before as f64
                                };
                                let label =
                                    format!("{} → ≈{}", format_size(*before), format_size(*after));
                                ui.add(egui::Label::new(&label).truncate())
                                    .on_hover_text(format!("{label} · Экономия ≈{percent:.1}%"));
                            }
                            Some(Err(error)) => {
                                ui.add(egui::Label::new(format!("{original} · —")).truncate())
                                    .on_hover_text(format!("Оценка недоступна: {error}"));
                            }
                            None if page == Page::Compress
                                && self.compression_estimates.busy()
                                && compression_preset.0.supports(&entry.item.path) =>
                            {
                                ui.add(egui::Label::new(format!("{original} → …")).truncate())
                                    .on_hover_text("Выполняется оценка сжатия");
                            }
                            _ => {
                                ui.add(egui::Label::new(original).truncate());
                            }
                        }
                    });
                    row.col(|ui| {
                        let folder = entry.item.folder.to_string_lossy();
                        let response = ui.add(egui::Label::new(folder.as_ref()).truncate());
                        if matches!(page, Page::Convert | Page::Compress)
                            && entry.preview.folder != entry.item.folder
                        {
                            response.on_hover_ui(|ui| {
                                ui.label("Исходная папка");
                                ui.label(folder);
                                ui.label("Папка результата");
                                ui.label(entry.preview.folder.to_string_lossy());
                            });
                        } else {
                            response.on_hover_text(folder);
                        }
                    });
                    row.col(|ui| {
                        let (status, detail, color) = match &entry.status {
                            Some(RowStatus::Done) => ("Готово", "Готово", self.palette.success),
                            Some(RowStatus::Unchanged(detail)) => {
                                ("Без изменений", detail.as_str(), self.palette.muted)
                            }
                            Some(RowStatus::Warning(detail)) => {
                                (WARNING_STATUS, detail.as_str(), self.palette.warning)
                            }
                            Some(RowStatus::Error(detail)) => {
                                ("Ошибка", detail.as_str(), self.palette.error)
                            }
                            None if page == Page::Rename
                                && !entry.preview.rename_status.is_empty() =>
                            {
                                let color = match entry.preview.rename_tone {
                                    RenameTone::Normal => self.palette.muted,
                                    RenameTone::Warning => self.palette.warning,
                                    RenameTone::Error => self.palette.error,
                                };
                                let status = entry.preview.rename_status.as_str();
                                (status, status, color)
                            }
                            _ => return,
                        };
                        ui.add(egui::Label::new(RichText::new(status).color(color)).truncate())
                            .on_hover_text(detail);
                    });
                    let response = row.response() | name_response.expect("name cell response");
                    // A nested file button can own hover while the pointer is still in the row.
                    if can_hover && response.container_contains_pointer() {
                        hovered_row = Some(id);
                    }
                    input.row(index, response.rect);
                    input.drag_row(index, &response);
                    if response.double_clicked()
                        && !modifiers.command
                        && !modifiers.shift
                        && self.selection_anchor == Some(id)
                    {
                        actions.push(RowAction::Select(id));
                        actions.push(RowAction::Open(id));
                    } else if response.clicked() {
                        actions.push(RowAction::Click(id));
                    }
                    response.context_menu(|ui| {
                        if ui
                            .button("Открыть")
                            .hint("Открыть файл в связанной программе.")
                            .clicked()
                        {
                            actions.push(RowAction::Open(id));
                            ui.close();
                        }
                        if ui
                            .button("Переименовать")
                            .shortcut_hint("Ввести новое имя для этого файла.", "F2")
                            .clicked()
                        {
                            actions.push(RowAction::Rename(id));
                            ui.close();
                        }
                        #[cfg(windows)]
                        if ui
                            .button("Копировать файлы")
                            .shortcut_hint(
                                "Скопировать файлы, чтобы вставить их в Проводнике.",
                                "Ctrl+C для выделенных файлов",
                            )
                            .clicked()
                        {
                            actions.push(RowAction::Copy(id));
                            ui.close();
                        }
                        if ui
                            .button("Убрать из списка")
                            .hint("Открыть подтверждение удаления строк из очереди.")
                            .clicked()
                        {
                            actions.push(RowAction::Remove(id));
                            ui.close();
                        }
                        if ui
                            .button("Выше")
                            .hint("Переместить строку на одну позицию вверх.")
                            .clicked()
                        {
                            actions.push(RowAction::Move(index, -1));
                            ui.close();
                        }
                        if ui
                            .button("Ниже")
                            .hint("Переместить строку на одну позицию вниз.")
                            .clicked()
                        {
                            actions.push(RowAction::Move(index, 1));
                            ui.close();
                        }
                    });
                })
            });
        if hovered_row != previous_hover {
            ui.data_mut(|data| data.insert_temp(hover_id, hovered_row));
            ui.ctx().request_repaint();
        }
        ui.spacing_mut().item_spacing.y = row_spacing;
        resize_queue_columns(
            ui,
            header_rect.shrink(inset),
            cell_margin.x,
            &mut widths,
            minimums,
        );
        let width_id = ui.make_persistent_id("file_queue_widths");
        ui.data_mut(|data| data.insert_temp(width_id, (available_width, widths)));
        if ids.is_empty() {
            self.empty_queue(ui);
        }
        self.apply_queue_input(ui, &ids, input);
        if self.app.busy() {
            return;
        }
        if let Some(column) = sort {
            self.app.queue.toggle_sort(column);
            self.dirty = true;
            self.save();
        }
        for action in actions {
            match action {
                RowAction::Click(id) => self.click_queue_row(&ids, id, modifiers),
                RowAction::Select(id) => self.select_queue_row(&ids, id, false, false),
                RowAction::Rename(id) => self.begin_manual_rename(id),
                #[cfg(windows)]
                RowAction::Copy(id) => {
                    if self.queue_row_selected(id) {
                        self.copy_requested = Some(self.selected_queue_paths());
                    } else if let Some(row) = self.app.queue.row(id) {
                        self.copy_requested = Some(vec![row.item.path.clone()]);
                    }
                }
                RowAction::Remove(id) => {
                    self.dialog = Some(Dialog::Remove(self.context_ids(id), false, false))
                }
                RowAction::Open(id) => self.open_queue_file(id),
                RowAction::Move(index, delta) => {
                    let target = index as isize + delta;
                    if target >= 0 && (target as usize) < ids.len() {
                        let mut order = ids.to_vec();
                        order.swap(index, target as usize);
                        self.app.queue.reorder_visible(&order, false);
                        self.dirty = true;
                    }
                }
            }
        }
    }
}

fn queue_column_widths(
    ui: &egui::Ui,
    available: f32,
) -> ([f32; COLUMNS.len()], [f32; COLUMNS.len()]) {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let mut minimums = ui.fonts_mut(|fonts| {
        COLUMNS.map(|(title, sort, _)| {
            let sample = if sort.is_some() {
                title
            } else {
                WARNING_STATUS
            };
            fonts
                .layout_no_wrap(sample.to_owned(), font.clone(), egui::Color32::WHITE)
                .size()
                .x
                .ceil()
                + 12.0
        })
    });
    let minimum_total = minimums.iter().sum::<f32>();
    let scale = (available / minimum_total).min(1.0);
    minimums.iter_mut().for_each(|width| *width *= scale);

    let width_id = ui.make_persistent_id("file_queue_widths");
    let saved = ui.data_mut(|data| data.get_temp::<(f32, [f32; COLUMNS.len()])>(width_id));
    let widths = saved
        .filter(|(budget, widths)| {
            *budget == available
                && widths
                    .iter()
                    .zip(minimums)
                    .all(|(&width, min)| width >= min)
        })
        .map_or_else(
            || {
                let extra = (available - minimum_total).max(0.0);
                let total_weight = COLUMNS.iter().map(|(_, _, weight)| weight).sum::<f32>();
                std::array::from_fn(|index| {
                    minimums[index] + extra * COLUMNS[index].2 / total_weight
                })
            },
            |(_, widths)| widths,
        );
    (widths, minimums)
}

fn resize_queue_columns(
    ui: &egui::Ui,
    header: egui::Rect,
    column_margin: f32,
    widths: &mut [f32; COLUMNS.len()],
    minimums: [f32; COLUMNS.len()],
) {
    let mut x = header.left();
    let grab_radius = ui.style().interaction.resize_grab_radius_side;
    for index in 0..widths.len() - 1 {
        x += widths[index] + column_margin;
        let grip =
            egui::Rect::from_x_y_ranges((x - grab_radius)..=(x + grab_radius), header.y_range());
        let id = ui.make_persistent_id(("file_queue_column_grip", index));
        let response = ui.interact(grip, id, egui::Sense::DRAG);
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
        }
        if response.dragged_by(egui::PointerButton::Primary) {
            if let Some(pointer) = response.interact_pointer_pos() {
                let shrink = (widths[index] - minimums[index]).max(0.0);
                let grow = (widths[index + 1] - minimums[index + 1]).max(0.0);
                let delta = (pointer.x - x).clamp(-shrink, grow);
                if delta != 0.0 {
                    widths[index] += delta;
                    widths[index + 1] -= delta;
                    ui.ctx().request_repaint();
                    x += delta;
                }
            }
        }
        if response.hovered() || response.dragged() {
            ui.painter()
                .vline(x, header.y_range(), ui.visuals().widgets.hovered.bg_stroke);
        }
    }
}

enum RowAction {
    Click(QueueId),
    Select(QueueId),
    Open(QueueId),
    Rename(QueueId),
    #[cfg(windows)]
    Copy(QueueId),
    Remove(QueueId),
    Move(usize, isize),
}

fn table_heading(palette: theme::Palette, label: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(label).strong().color(palette.text))
        .frame(false)
        .truncate()
}

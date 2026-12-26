//! Панель очереди, поиск, фильтры и действия над выделенными строками.

use super::{theme, Desktop, Dialog};
use eframe::egui::{self, RichText, Vec2};
use multifora_app::queue::{extension_options, FILE_TYPES};
use std::collections::HashSet;
use theme::ButtonHint;

fn filter_options<T: Eq + std::hash::Hash + Clone>(
    ui: &mut egui::Ui,
    title: &str,
    selected: &mut HashSet<T>,
    choices: impl IntoIterator<Item = (T, impl Into<String>)>,
) -> bool {
    let choices: Vec<_> = choices.into_iter().collect();
    theme::field_label(ui, title);
    let mut changed = false;
    if ui
        .add(theme::text_button("Снять все отметки"))
        .hint("Исключить все варианты из этого фильтра.")
        .clicked()
    {
        selected.clear();
        changed = true;
    }
    if ui
        .add(theme::text_button("Вернуть все отметки"))
        .hint("Включить все варианты этого фильтра.")
        .clicked()
    {
        selected.extend(choices.iter().map(|(value, _)| value.clone()));
        changed = true;
    }
    ui.separator();
    for (value, label) in choices {
        let mut checked = selected.contains(&value);
        if ui.add(theme::checkbox(&mut checked, label)).changed() {
            if checked {
                selected.insert(value);
            } else {
                selected.remove(&value);
            }
            changed = true;
        }
    }
    changed
}

fn remove_selected_label(count: usize) -> String {
    format!("Убрать выделенные ({count})")
}

impl Desktop {
    pub(in crate::desktop) fn queue_toolbar(&mut self, ui: &mut egui::Ui) {
        const FILTER_WIDTH: f32 = 108.0;
        ui.horizontal(|ui| {
            let total = self.app.queue.rows().len();
            let filter_active = self.app.queue.filter.is_active();
            let remove_width = theme::button_width(ui, &remove_selected_label(total));
            let reset_width = 88.0;
            let count_width = ui.fonts_mut(|fonts| {
                fonts
                    .layout_no_wrap(
                        format!("{total} из {total}"),
                        egui::TextStyle::Small.resolve(ui.style()),
                        self.palette.muted,
                    )
                    .size()
                    .x
            });
            let spacing = ui.spacing().item_spacing.x;
            let mut controls_width = FILTER_WIDTH + remove_width + 2.0 * spacing;
            if filter_active {
                controls_width += count_width + reset_width + 2.0 * spacing;
            }
            let search_width = (ui.available_width() - controls_width).max(64.0);
            let search = ui.add_sized(
                [search_width, theme::CONTROL],
                theme::text_input(&mut self.app.queue.filter.query, search_width)
                    .id(egui::Id::unique("queue_search"))
                    .margin(egui::Margin {
                        left: 32,
                        ..theme::INPUT_MARGIN
                    })
                    .hint_text("Поиск по имени"),
            );
            theme::paint_icon(
                ui,
                theme::Icon::Search,
                search.rect.left_center() + egui::vec2(16.0, 0.0),
                16.0,
            );
            self.dirty |= search.changed();
            search.on_hover_text("Найти файлы и папки по имени.\n(Ctrl+F)");

            let filters = ui.add_sized(
                [FILTER_WIDTH, theme::CONTROL],
                theme::dropdown_button("Фильтры"),
            );
            self.queue_filters(
                ui,
                &filters.hint("Ограничить список по типу файлов и расширению."),
            );

            let mut visible = self.queue_view_ids();
            if filter_active {
                ui.add_sized(
                    [count_width, theme::CONTROL],
                    egui::Label::new(
                        RichText::new(format!("{} из {total}", visible.len()))
                            .small()
                            .color(self.palette.muted),
                    ),
                );
                if ui
                    .add_sized([reset_width, theme::CONTROL], egui::Button::new("Сбросить"))
                    .hint("Очистить поиск и восстановить все фильтры.")
                    .clicked()
                {
                    self.app.queue.filter.reset();
                    self.dirty = true;
                    visible = self.queue_view_ids();
                }
            }

            let (ids, selected_only) = self.queue_removal_targets(visible);
            let count = ids.len();
            let (label, description) = if selected_only {
                (
                    remove_selected_label(count),
                    "Убрать видимые выделенные строки из очереди.",
                )
            } else if count == 0 {
                (
                    "Убрать из списка".to_owned(),
                    "Нет видимых строк, которые можно убрать.",
                )
            } else if self.app.queue.filter.is_active() || count < total {
                (
                    format!("Убрать найденные ({count})"),
                    "Убрать строки, показанные в текущем списке.",
                )
            } else {
                (
                    format!("Убрать все ({count})"),
                    "Убрать все строки из очереди после подтверждения.",
                )
            };
            if ui
                .add_enabled(
                    !ids.is_empty() && !self.app.busy(),
                    theme::text_button(label).min_size(Vec2::new(remove_width, theme::CONTROL)),
                )
                .shortcut_hint(description, "Delete")
                .clicked()
            {
                self.dialog = Some(Dialog::Remove(ids, false, false));
            }
        });
    }

    fn queue_filters(&mut self, ui: &egui::Ui, response: &egui::Response) {
        const MAX_HEIGHT: f32 = 300.0;
        let viewport = ui.ctx().content_rect();
        let below = viewport.bottom() - response.rect.bottom();
        let above = response.rect.top() - viewport.top();
        let frame = egui::Frame::popup(ui.style());
        let margin = frame.total_margin().sum().y;
        let (align, space) = if below >= MAX_HEIGHT + margin || below >= above {
            (egui::emath::RectAlign::BOTTOM_END, below)
        } else {
            (egui::emath::RectAlign::TOP_END, above)
        };
        egui::Popup::menu(response)
            .align(align)
            .align_alternatives(&[])
            .frame(frame)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(344.0);
                ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                egui::ScrollArea::vertical()
                    .max_height((space - margin).clamp(0.0, MAX_HEIGHT))
                    .show(ui, |ui| {
                        ui.columns_const(|[types, extensions]| {
                            let filter = &mut self.app.queue.filter;
                            self.dirty |= filter_options(
                                types,
                                "Типы",
                                &mut filter.types,
                                FILE_TYPES.into_iter().zip([
                                    "Документы",
                                    "Презентации",
                                    "Таблицы",
                                    "Изображения",
                                    "Архивы",
                                    "Папки",
                                    "Другое",
                                ]),
                            );
                            self.dirty |= filter_options(
                                extensions,
                                "Расширения",
                                &mut filter.extensions,
                                extension_options().into_iter().map(|option| {
                                    let label = match option.as_str() {
                                        "__folder__" => "Папки".into(),
                                        "__otherext__" => "Другое".into(),
                                        _ => option.trim_start_matches('.').to_uppercase(),
                                    };
                                    (option, label)
                                }),
                            );
                        });
                    });
            });
    }
}

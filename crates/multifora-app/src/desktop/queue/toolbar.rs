//! Панель очереди, поиск, фильтры и действия над отмеченными строками.

use super::{theme, Desktop, Dialog};
use eframe::egui::{self, RichText, Vec2};
use multifora_app::queue::{extension_options, FILE_TYPES};
use std::collections::HashSet;

fn filter_options<T: Eq + std::hash::Hash + Clone>(
    ui: &mut egui::Ui,
    title: &str,
    selected: &mut HashSet<T>,
    choices: impl IntoIterator<Item = (T, impl Into<String>)>,
) -> bool {
    let choices: Vec<_> = choices.into_iter().collect();
    theme::field_label(ui, title);
    let mut changed = false;
    if theme::icon_button(ui, theme::Icon::ClearSelection, "Снять все отметки").clicked()
    {
        selected.clear();
        changed = true;
    }
    if theme::icon_button(ui, theme::Icon::SelectAll, "Вернуть все отметки").clicked()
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

impl Desktop {
    pub(in crate::desktop) fn queue_toolbar(&mut self, ui: &mut egui::Ui) {
        const FILTER_WIDTH: f32 = 108.0;
        ui.horizontal(|ui| {
            let total = self.app.queue.rows().len();
            let filter_active = self.app.queue.filter.is_active();
            let remove_width = [
                "Убрать выделенные",
                "Убрать отмеченные",
                "Убрать найденные",
                "Убрать все",
            ]
            .into_iter()
            .map(|label| theme::icon_button_width(ui, &format!("{label} ({total})")))
            .fold(0.0, f32::max);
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
            self.dirty |= search.changed();

            let filters = ui.add(theme::popup_button(ui, "Фильтры".into(), FILTER_WIDTH));
            theme::paint_popup_indicator(ui, &filters);
            self.queue_filters(ui, &filters);

            let mut visible = self.app.queue.visible_ids(true);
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
                    .clicked()
                {
                    self.app.queue.filter.reset();
                    self.dirty = true;
                    visible = self.app.queue.visible_ids(true);
                }
            }

            let (mut label, mut ids) = self.removal_selection(&visible);
            if ids.is_empty() && !visible.is_empty() {
                label = if self.app.queue.filter.is_active() || visible.len() < total {
                    "Убрать найденные"
                } else {
                    "Убрать все"
                };
                ids.extend(visible);
            }
            let label = if ids.is_empty() {
                "Убрать из списка".to_owned()
            } else {
                format!("{label} ({})", ids.len())
            };
            if ui
                .add_enabled(
                    !ids.is_empty() && !self.app.busy(),
                    theme::icon_text_button(ui, theme::Icon::Remove, label)
                        .min_size(Vec2::new(remove_width, theme::CONTROL)),
                )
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

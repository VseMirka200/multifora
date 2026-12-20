//! Действия с результатами, уникальные пути вывода и таблица подробностей.
use std::{
    borrow::Cow,
    collections::HashSet,
    path::{Path, PathBuf},
};

use eframe::egui::{self, RichText};
use multifora_app::controller::format_size;
use multifora_core::operations::OperationResult;

use super::theme::{self, Palette};

pub fn paths(result: &OperationResult, folders: bool) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    result
        .new_files
        .iter()
        .map(|file| file.path.as_path())
        .chain(result.updated_files.iter().map(|(_, path)| path.as_path()))
        .filter_map(|path| if folders { path.parent() } else { Some(path) })
        .filter(|path| seen.insert(path.to_path_buf()))
        .map(Path::to_path_buf)
        .collect()
}

pub enum Action {
    Open(PathBuf),
    All(Vec<PathBuf>),
}

pub fn path_button(ui: &mut egui::Ui, label: &str, paths: &[PathBuf]) -> Option<Action> {
    let button = theme::icon_text_button(ui, theme::Icon::Folder, label)
        .min_size(egui::vec2(0.0, theme::ACTION))
        .frame(false);
    match paths {
        [] => {
            ui.add_enabled(false, button);
            None
        }
        [path] => ui
            .add(button)
            .on_hover_text(path.display().to_string())
            .clicked()
            .then(|| Action::Open(path.clone())),
        _ => {
            let mut action = None;
            egui::menu::MenuButton::from_button(button).ui(ui, |ui| {
                for path in paths.iter().take(12) {
                    if ui
                        .button(
                            path.file_name()
                                .unwrap_or(path.as_os_str())
                                .to_string_lossy(),
                        )
                        .on_hover_text(path.display().to_string())
                        .clicked()
                    {
                        action = Some(Action::Open(path.clone()));
                        ui.close();
                    }
                }
                if paths.len() > 12 && ui.button("Показать все").clicked() {
                    action = Some(Action::All(paths.to_vec()));
                    ui.close();
                }
            });
            action
        }
    }
}

pub fn summary(result: Option<&OperationResult>) -> Cow<'static, str> {
    let Some(result) = result else {
        return "Новых файлов: 0 · Обновлено: 0 · Ошибок: 0 · Предупреждений: 0".into();
    };
    let saved: u64 = result
        .compression_sizes
        .iter()
        .map(|item| item.before.saturating_sub(item.after))
        .sum();
    let mut text = format!(
        "Новых файлов: {} · Обновлено: {} · Ошибок: {} · Предупреждений: {}",
        result.new_files.len(),
        result.updated_files.len(),
        result.errors.len(),
        result.warnings.len()
    );
    if !result.compression_sizes.is_empty() {
        text.push_str(&format!(" · Экономия: {}", format_size(saved)));
    }
    text.into()
}

pub fn details(ui: &mut egui::Ui, p: Palette, result: &OperationResult, technical: bool) {
    ui.columns_const(|columns: &mut [egui::Ui; 4]| {
        for (column, (name, value, color)) in columns.iter_mut().zip([
            ("Новых файлов", result.new_files.len(), p.success),
            ("Обновлено", result.updated_files.len(), p.success),
            ("Ошибок", result.errors.len(), p.error),
            ("Предупреждений", result.warnings.len(), p.warning),
        ]) {
            egui::Frame::new()
                .fill(p.raised)
                .corner_radius(6)
                .inner_margin(egui::Margin::same(10))
                .show(column, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(egui::Label::new(RichText::new(name).small().color(p.muted)).truncate());
                    ui.add(
                        egui::Label::new(
                            RichText::new(value.to_string())
                                .heading()
                                .color(color)
                                .strong(),
                        )
                        .truncate(),
                    );
                });
        }
    });
    ui.add_space(8.0);
    egui::ScrollArea::both().max_height(380.0).show(ui, |ui| {
        egui::Grid::new("result_detail_grid")
            .striped(true)
            .min_col_width(90.0)
            .spacing([16.0, 8.0])
            .show(ui, |ui| {
                for label in ["Файл", "Статус", "Сообщение"] {
                    ui.strong(label);
                }
                ui.end_row();
                for (issues, label, color) in [
                    (&result.errors, "Ошибка", p.error),
                    (&result.warnings, "Предупреждение", p.warning),
                ] {
                    for issue in issues {
                        ui.label(
                            issue
                                .name
                                .clone()
                                .or_else(|| {
                                    issue.path.as_ref().map(|path| path.display().to_string())
                                })
                                .unwrap_or_default(),
                        );
                        ui.colored_label(color, label);
                        ui.vertical(|ui| {
                            ui.label(&issue.message);
                            if let Some(explanation) = &issue.explanation {
                                ui.label(explanation);
                            }
                            if technical {
                                ui.monospace(format!("{issue:#?}"));
                            }
                        });
                        ui.end_row();
                    }
                }
                for path in paths(result, false) {
                    ui.label(path.display().to_string());
                    ui.colored_label(p.success, "Готово");
                    ui.label("Результат сохранён");
                    ui.end_row();
                }
                for size in &result.compression_sizes {
                    ui.label(size.path.display().to_string());
                    ui.label("Размер");
                    ui.label(format!(
                        "{} → {}",
                        format_size(size.before),
                        format_size(size.after)
                    ));
                    ui.end_row();
                }
            });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use multifora_core::operations::OperationResult;

    // Проверяет отсутствие путей в пустом результате.
    #[test]
    fn empty_result_has_no_paths() {
        assert!(paths(&OperationResult::default(), false).is_empty());
        assert!(paths(&OperationResult::default(), true).is_empty());
    }
}

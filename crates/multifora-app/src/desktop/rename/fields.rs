//! Поля стандартных правил переименования.

use eframe::egui;
use multifora_core::templates::DateChoice;
use serde_json::{json, Map, Value};

use super::theme;

pub(super) fn text(
    ui: &mut egui::Ui,
    data: &mut Map<String, Value>,
    key: &str,
    label: &str,
    placeholder: &str,
    limit: usize,
) -> bool {
    let mut value = data
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    ui.vertical(|ui| {
        let label = theme::field_label(ui, label);
        let mut edit = egui::TextEdit::singleline(&mut value)
            .id_salt(key)
            .align(egui::Align2::LEFT_CENTER)
            .char_limit(limit);
        // В egui даже пустая подсказка влияет на позицию курсора.
        if !placeholder.is_empty() {
            edit = edit.hint_text(placeholder);
        }
        if ui
            .add_sized([ui.available_width(), theme::CONTROL], edit)
            .labelled_by(label.id)
            .changed()
            && data.get(key).and_then(Value::as_str) != Some(value.as_str())
        {
            data.insert(key.into(), Value::String(value));
            true
        } else {
            false
        }
    })
    .inner
}

pub(super) fn number(
    ui: &mut egui::Ui,
    data: &mut Map<String, Value>,
    key: &str,
    label: &str,
    range: std::ops::RangeInclusive<i64>,
    input_frame: bool,
) -> bool {
    let mut value = data[key].as_i64().unwrap_or(*range.start());
    let previous = value;
    ui.vertical(|ui| {
        let field_label = theme::field_label(ui, label);
        let palette = theme::Palette::new(!ui.visuals().dark_mode);
        let frame = input_frame.then(|| ui.painter().add(egui::Shape::Noop));
        let value_size = egui::vec2(ui.available_width(), theme::CONTROL);
        let response = ui.allocate_ui_with_layout(
            value_size,
            egui::Layout::top_down_justified(egui::Align::Min),
            |ui| {
                if input_frame {
                    let visuals = ui.visuals_mut();
                    visuals.text_edit_bg_color = Some(egui::Color32::TRANSPARENT);
                    // Рамку рисуем сами, а цвет обводки egui использует и для выделенного текста.
                    visuals.selection.stroke.width = 0.0;
                    for widget in [
                        &mut visuals.widgets.inactive,
                        &mut visuals.widgets.hovered,
                        &mut visuals.widgets.active,
                    ] {
                        widget.weak_bg_fill = egui::Color32::TRANSPARENT;
                        widget.bg_stroke.color = egui::Color32::TRANSPARENT;
                    }
                }
                ui.add(
                    egui::DragValue::new(&mut value)
                        .range(range.clone())
                        .speed(1.0)
                        .clip_text(true)
                        .min_size(value_size),
                )
                .labelled_by(field_label.id)
            },
        );
        if let Some(frame) = frame {
            let border = if response.inner.has_focus() {
                palette.accent
            } else {
                palette.border
            };
            ui.painter().set(
                frame,
                egui::epaint::RectShape::new(
                    response.response.rect,
                    4,
                    palette.nav,
                    egui::Stroke::new(1.0, border),
                    egui::StrokeKind::Inside,
                ),
            );
        }
        if response.response.contains_pointer() && ui.is_enabled() {
            let steps = ui.input_mut(|input| {
                let steps = input
                    .events
                    .iter()
                    .filter_map(|event| match event {
                        egui::Event::MouseWheel {
                            delta,
                            source: egui::MouseWheelSource::Wheel | egui::MouseWheelSource::Unknown,
                            modifiers,
                            ..
                        } if *modifiers == egui::Modifiers::NONE
                            && delta.y.abs() > delta.x.abs() =>
                        {
                            Some(delta.y.signum() as i64)
                        }
                        _ => None,
                    })
                    .sum::<i64>();
                if steps != 0 {
                    input.smooth_scroll_delta.y = 0.0;
                }
                steps
            });
            if steps != 0 {
                value = value
                    .saturating_add(steps)
                    .clamp(*range.start(), *range.end());
                ui.ctx().request_repaint();
            }
        }
    });
    if value != previous {
        data.insert(key.into(), json!(value));
    }
    value != previous
}

pub(super) fn choice_buttons<const N: usize>(
    ui: &mut egui::Ui,
    label: &str,
    data: &mut Map<String, Value>,
    key: &str,
    options: &[(&str, &str); N],
) -> bool {
    let selected = options
        .iter()
        .position(|(value, _)| data[key].as_str() == Some(value))
        .unwrap_or(0);
    theme::field_label(ui, label);
    if let Some(index) = theme::segmented(ui, &options.map(|(_, text)| text), selected) {
        if data[key].as_str() != Some(options[index].0) {
            data.insert(key.into(), json!(options[index].0));
            return true;
        }
    }
    false
}

pub(super) fn date(ui: &mut egui::Ui, data: &mut Map<String, Value>, label: &str) -> bool {
    let selected = DateChoice::from_index(data["date_format"].as_i64().unwrap_or(0));
    let mut changed = false;
    let label = theme::field_label(ui, label);
    egui::ComboBox::from_id_salt("rename_date_format")
        .width(ui.available_width())
        .selected_text(selected.example())
        .show_ui(ui, |ui| {
            for (index, format) in DateChoice::ALL.into_iter().enumerate() {
                if ui
                    .selectable_label(format == selected, format.example())
                    .clicked()
                {
                    if data["date_format"].as_u64() != Some(index as u64) {
                        data.insert("date_format".into(), json!(index));
                        changed = true;
                    }
                    ui.close();
                }
            }
        })
        .response
        .labelled_by(label.id);
    changed
}

//! Нормализация JSON-профиля Multifora без зависимостей от интерфейса.
use crate::{
    files::decimal_digit,
    operations::{ConversionOutputMode, ImageOutputMode},
    template_library::normalize_saved_templates,
};
use serde_json::{json, Map, Value};

pub const AUTO_CLEAR_OPERATIONS: [&str; 4] = ["rename", "convert", "merge", "compress"];
pub const TAB_IDS: [&str; 5] = ["home", "rename", "convert", "compress", "merge"];

#[derive(Debug, Clone, PartialEq)]
pub struct SavedSettings {
    pub auto_clear_enabled: bool,
    pub disable_warning_dialogs: bool,
    pub disable_button_hints: bool,
    pub skip_copy_confirmations: bool,
    pub skip_operation_confirmations: bool,
    pub windows_context_menu: bool,
    pub desktop_shortcut: bool,
    pub start_menu_shortcut: bool,
    pub auto_update_engines: bool,
    pub sort_descending: bool,
    pub window_maximized: bool,
    pub theme_mode: String,
    pub conversion_output_mode: String,
    pub conversion_output_path: String,
    pub image_compression_output_mode: String,
    pub image_compression_output_path: String,
    pub operations_tab_label: String,
    pub main_splitter_sizes: Option<[i32; 2]>,
    pub window_pos: Option<[i32; 2]>,
    pub window_size: Option<[i32; 2]>,
    pub operations_tab_index: Option<i32>,
    pub sort_column: Option<i32>,
    pub auto_clear_by_operation: Map<String, Value>,
    pub custom_templates: Map<String, Value>,
    pub template_session: Option<Map<String, Value>>,
    pub window_geometry: Option<String>,
}

impl SavedSettings {
    pub fn conversion_mode(&self) -> ConversionOutputMode {
        match self.conversion_output_mode.as_str() {
            "alongside" => ConversionOutputMode::Alongside,
            "source_subfolder" => ConversionOutputMode::SourceSubfolder,
            "custom" => ConversionOutputMode::Custom,
            _ => ConversionOutputMode::Ask,
        }
    }

    pub fn image_output_mode(&self) -> ImageOutputMode {
        match self.image_compression_output_mode.as_str() {
            "replace" => ImageOutputMode::Replace,
            "custom" => ImageOutputMode::Custom,
            _ => ImageOutputMode::Alongside,
        }
    }

    pub fn auto_clear_for(&self, operation: &str) -> bool {
        self.auto_clear_by_operation
            .get(operation)
            .and_then(Value::as_bool)
            .unwrap_or_default()
    }

    pub fn set_auto_clear_for(&mut self, operation: &str, enabled: bool) {
        self.auto_clear_by_operation
            .insert(operation.to_owned(), Value::Bool(enabled));
    }
}

fn truth(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(v) => *v,
        Value::Number(v) => v.as_f64().is_some_and(|v| v != 0.0),
        Value::String(v) => !v.is_empty(),
        Value::Array(v) => !v.is_empty(),
        Value::Object(v) => !v.is_empty(),
    }
}

fn text_or(value: &Value, fallback: &str) -> String {
    if !truth(value) {
        return fallback.into();
    }
    match value {
        Value::Bool(true) => "True".into(),
        Value::String(s) => s.trim().into(),
        other => other.to_string(),
    }
}

fn integer(value: &Value) -> Option<i32> {
    match value {
        Value::Bool(b) => Some(i32::from(*b)),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i32::try_from(i).ok()
            } else {
                let v = n.as_f64()?.trunc();
                (v >= f64::from(i32::MIN) && v <= f64::from(i32::MAX)).then_some(v as i32)
            }
        }
        Value::String(s) => {
            let mut chars = s.trim().chars().peekable();
            let mut normalized = String::new();
            if chars.peek().is_some_and(|c| matches!(c, '+' | '-')) {
                normalized.push(chars.next()?);
            }
            let mut previous_digit = false;
            for c in chars {
                if c == '_' && previous_digit {
                    previous_digit = false;
                } else {
                    normalized.push(decimal_digit(c)?);
                    previous_digit = true;
                }
            }
            if !previous_digit {
                return None;
            }
            normalized.parse().ok()
        }
        _ => None,
    }
}

fn pair(value: &Value) -> Option<[i32; 2]> {
    let a = value.as_array()?;
    if a.len() != 2 {
        return None;
    }
    Some([integer(&a[0])?, integer(&a[1])?])
}

fn valid(value: String, allowed: &[&str], fallback: &str) -> String {
    if allowed.contains(&value.as_str()) {
        value
    } else {
        fallback.into()
    }
}

impl Default for SavedSettings {
    fn default() -> Self {
        normalize_settings(&Map::new())
    }
}

/// Читает настройки профиля, учитывая прежние представления и значения по умолчанию.
pub fn normalize_settings(data: &Map<String, Value>) -> SavedSettings {
    let null = Value::Null;
    let get = |key: &str| data.get(key).unwrap_or(&null);
    let operation_values = get("auto_clear_by_operation").as_object();
    let legacy = truth(get("auto_clear"));
    let auto_clear_by_operation = AUTO_CLEAR_OPERATIONS
        .into_iter()
        .map(|op| {
            let enabled =
                operation_values.map_or(legacy, |values| values.get(op).is_some_and(truth));
            (op.to_owned(), Value::Bool(enabled))
        })
        .collect();
    let auto_clear_enabled = data.get("auto_clear_enabled").map_or_else(
        || operation_values.map_or(legacy, |values| values.values().any(truth)),
        truth,
    );
    let mut tab_label = match get("operations_tab_id").as_str() {
        Some(id) if TAB_IDS.contains(&id) => id.to_owned(),
        _ => text_or(get("operations_tab_label"), ""),
    };
    let mut tab_index = if tab_label.is_empty() {
        integer(get("operations_tab_index"))
    } else {
        None
    };
    if tab_label.is_empty() {
        tab_label = match tab_index {
            Some(0) => "Переименование",
            Some(1) => "Конвертация",
            Some(2) => "Объединение",
            Some(3) => "Сжатие",
            _ => "",
        }
        .into();
        if !tab_label.is_empty()
            || tab_index == Some(4)
            || (tab_index.is_none() && data.contains_key("operations_tab_label"))
        {
            tab_index = Some(0);
        }
    }
    let sort = get("file_list_view_state").as_object();
    let sort_value = |key| sort.and_then(|m| m.get(key)).unwrap_or(&null);
    SavedSettings {
        auto_clear_enabled,
        auto_clear_by_operation,
        disable_warning_dialogs: truth(get("disable_warning_dialogs")),
        disable_button_hints: get("disable_button_hints") == &Value::Bool(true),
        skip_copy_confirmations: get("skip_copy_confirmations") == &Value::Bool(true),
        skip_operation_confirmations: get("skip_operation_confirmations") == &Value::Bool(true),
        windows_context_menu: truth(get("windows_context_menu")),
        desktop_shortcut: truth(get("desktop_shortcut")),
        start_menu_shortcut: truth(get("start_menu_shortcut")),
        auto_update_engines: get("auto_update_engines") == &Value::Bool(true),
        window_maximized: truth(get("window_maximized")),
        theme_mode: valid(
            text_or(get("theme_mode"), "system").to_lowercase(),
            &["system", "dark", "light"],
            "system",
        ),
        conversion_output_mode: valid(
            text_or(get("conversion_output_mode"), ""),
            &["ask", "alongside", "source_subfolder", "custom"],
            "ask",
        ),
        conversion_output_path: text_or(get("conversion_output_path"), ""),
        image_compression_output_mode: valid(
            text_or(get("image_compression_output_mode"), ""),
            &["replace", "alongside", "custom"],
            "alongside",
        ),
        image_compression_output_path: text_or(get("image_compression_output_path"), ""),
        operations_tab_label: tab_label,
        operations_tab_index: tab_index,
        main_splitter_sizes: pair(get("main_splitter_sizes")).map(|p| p.map(|x| x.max(1))),
        template_session: get("template_session").as_object().cloned(),
        custom_templates: normalize_saved_templates(get("custom_templates")),
        sort_column: integer(sort_value("sort_column")),
        sort_descending: sort_value("sort_order").as_str() == Some("descending"),
        window_geometry: get("window_geometry")
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        window_pos: pair(get("window_pos")),
        window_size: pair(get("window_size")).filter(|p| p[0] > 0 && p[1] > 0),
    }
}

impl SavedSettings {
    pub fn normalized_json(&self) -> Value {
        let mut settings = json!({
            "auto_clear_enabled": self.auto_clear_enabled,
            "disable_warning_dialogs": self.disable_warning_dialogs,
            "skip_copy_confirmations": self.skip_copy_confirmations,
            "windows_context_menu": self.windows_context_menu,
            "desktop_shortcut": self.desktop_shortcut,
            "start_menu_shortcut": self.start_menu_shortcut,
            "auto_update_engines": self.auto_update_engines,
            "sort_descending": self.sort_descending,
            "window_maximized": self.window_maximized,
            "theme_mode": self.theme_mode,
            "conversion_output_mode": self.conversion_output_mode,
            "conversion_output_path": self.conversion_output_path,
            "image_compression_output_mode": self.image_compression_output_mode,
            "image_compression_output_path": self.image_compression_output_path,
            "operations_tab_label": self.operations_tab_label,
            "main_splitter_sizes": self.main_splitter_sizes,
            "window_pos": self.window_pos,
            "window_size": self.window_size,
            "operations_tab_index": self.operations_tab_index,
            "sort_column": self.sort_column,
            "auto_clear_by_operation": self.auto_clear_by_operation,
            "custom_templates": self.custom_templates,
            "template_session": self.template_session,
            "window_geometry": self.window_geometry,
        });
        if self.skip_operation_confirmations {
            settings["skip_operation_confirmations"] = Value::Bool(true);
        }
        if self.disable_button_hints {
            settings["disable_button_hints"] = Value::Bool(true);
        }
        settings
    }

    /// При записи сохраняет неизвестные поля JSON и прежнюю схему сортировки.
    pub fn profile_json(&self, previous: &Map<String, Value>) -> Map<String, Value> {
        let mut result = previous.clone();
        result.remove("auto_check_updates");
        result.remove("skip_operation_confirmations");
        result.remove("disable_button_hints");
        let Value::Object(mut values) = self.normalized_json() else {
            unreachable!("normalized settings are an object")
        };
        values.remove("sort_column");
        values.remove("sort_descending");
        result.extend(values);
        result.insert(
            "operations_tab_id".into(),
            if TAB_IDS.contains(&self.operations_tab_label.as_str()) {
                json!(self.operations_tab_label)
            } else {
                Value::Null
            },
        );
        result.insert(
            "file_list_view_state".into(),
            json!({
                "sort_column": self.sort_column,
                "sort_order": if self.sort_descending { "descending" } else { "ascending" }
            }),
        );
        result
    }
}

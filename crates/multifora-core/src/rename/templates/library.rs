//! Поддержка существующих библиотек шаблонов JSON. Порядок шаблонов
//! в интерфейсе сохраняется благодаря параметру preserve_order у serde_json.

use serde_json::{json, Map, Value};

use crate::{
    templates::{CUSTOM_RENAME_RULE, NUMBERING_MODES, RENAME_RULES},
    unicode::casefold,
};

pub type TemplateLibrary = Map<String, Value>;

/// Возвращает начальные поля известного правила в формате профиля.
pub fn default_rename_data(rule: &str) -> Map<String, Value> {
    let value = match rule {
        "Добавить текст" => json!({"position":"start","text":"префикс_"}),
        "Удалить символы" => json!({"position":"start","count":1}),
        "Удалить определенный текст" => json!({"remove_text":""}),
        "Заменить текст другим" => json!({"find":"","replace":""}),
        "Изменить регистр" => json!({"case_mode":"lower"}),
        "Нумерация" => {
            json!({"numbering_mode":NUMBERING_MODES[0],"start":1,"step":1,"digits":3,"separator":"_","prefix":"фото_","date_format":0})
        }
        "Дата в начале названия" => json!({"date_format":0}),
        CUSTOM_RENAME_RULE => json!({"template":"фото_{num:03d}_{date}_{name}"}),
        _ => return Map::new(),
    };
    match value {
        Value::Object(data) => data,
        _ => Map::new(),
    }
}

/// Приводит прежние имена и поля правил к формату текущей версии.
pub fn migrate_rename_rule(
    rule: &str,
    mut data: Map<String, Value>,
) -> (String, Map<String, Value>) {
    let mut rule = rule.to_owned();
    let legacy = match casefold(&rule).as_str() {
        "добавить текст в начало" => Some((
            "Добавить текст",
            "start",
            "text",
            "prefix",
            Value::from("префикс_"),
        )),
        "добавить текст в конец" => Some((
            "Добавить текст",
            "end",
            "text",
            "suffix",
            Value::from("_суффикс"),
        )),
        "удалить символы с начала" => Some((
            "Удалить символы",
            "start",
            "count",
            "remove_start",
            Value::from(1),
        )),
        "удалить символы с конца" => Some((
            "Удалить символы",
            "end",
            "count",
            "remove_end",
            Value::from(1),
        )),
        _ => None,
    };
    if let Some((name, position, field, old_field, default)) = legacy {
        let value = data.remove(old_field).unwrap_or(default);
        data = Map::new();
        data.insert("position".into(), Value::from(position));
        data.insert(field.into(), value);
        rule = name.into();
    }
    let mut folded = casefold(&rule);
    for mode in NUMBERING_MODES {
        if folded == casefold(mode) {
            rule = "Нумерация".into();
            folded.clear();
            folded.push_str("нумерация");
            data.insert("numbering_mode".into(), Value::from(mode));
            break;
        }
    }
    if let Some(name) = RENAME_RULES
        .into_iter()
        .find(|name| casefold(name) == folded)
    {
        rule = name.into();
        data.retain(|key, value| match key.as_str() {
            "position" | "text" | "remove_text" | "find" | "replace" | "case_mode"
            | "numbering_mode" | "separator" | "prefix" | "template" => value.is_string(),
            "count" | "start" | "step" | "digits" | "date_format" => {
                value.as_i64().is_some_and(|n| i32::try_from(n).is_ok())
            }
            _ => true,
        });
    }
    (rule, data)
}

pub fn normalize_saved_templates(value: &Value) -> TemplateLibrary {
    let mut templates = Map::new();
    let Some(source) = value.as_object() else {
        return templates;
    };
    for (name, payload) in source {
        if name.trim().is_empty() {
            continue;
        }
        let Some(payload) = payload.as_object() else {
            continue;
        };
        let Some(data) = payload.get("data").and_then(Value::as_object) else {
            continue;
        };
        let rule = match payload.get("type") {
            Some(Value::String(rule)) => rule.as_str(),
            None | Some(Value::Null) if data.get("template").is_some_and(Value::is_string) => {
                CUSTOM_RENAME_RULE
            }
            _ => continue,
        };
        if rule.trim().is_empty() {
            continue;
        }
        let (rule, data) = migrate_rename_rule(rule.trim(), data.clone());
        let mut item = Map::new();
        item.insert("type".into(), Value::from(rule));
        item.insert("data".into(), Value::Object(data));
        if let Some(created) = payload.get("created").and_then(Value::as_str) {
            item.insert("created".into(), Value::from(created));
        }
        templates.insert(name.clone(), Value::Object(item));
    }
    templates
}

pub fn matching_name<'a>(templates: &'a TemplateLibrary, name: &str) -> Option<&'a str> {
    let key = casefold(name.trim());
    templates
        .keys()
        .find(|name| casefold(name.trim()) == key)
        .map(String::as_str)
}

/// Импортирует шаблоны в порядке файла и добавляет суффикс « (2)» при совпадении имён без учёта регистра.
pub fn import_templates(templates: &mut TemplateLibrary, imported: TemplateLibrary) {
    for (name, template) in imported {
        let mut candidate = name.clone();
        let mut suffix = 2;
        while matching_name(templates, &candidate).is_some() {
            candidate = format!("{name} ({suffix})");
            suffix += 1;
        }
        templates.insert(candidate, template);
    }
}

pub fn rename_template(templates: &mut TemplateLibrary, old: &str, new: &str) -> bool {
    let new = new.trim();
    if new.is_empty()
        || new == old
        || !templates.contains_key(old)
        || matching_name(templates, new).is_some_and(|name| name != old)
    {
        return false;
    }
    *templates = std::mem::take(templates)
        .into_iter()
        .map(|(key, value)| (if key == old { new.to_owned() } else { key }, value))
        .collect();
    true
}

pub fn delete_template(templates: &mut TemplateLibrary, name: &str) -> bool {
    templates.shift_remove(name).is_some()
}

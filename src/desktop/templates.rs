use multifora::rename::{Case, Rule, Template};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::io;

pub(super) fn merge(
    templates: &mut Map<String, Value>,
    imported: Map<String, Value>,
) -> io::Result<usize> {
    let mut keys: BTreeSet<_> = templates
        .keys()
        .map(|name| name.trim().to_lowercase())
        .collect();
    let mut added = 0;
    for (name, entry) in imported {
        let name = name.trim();
        if name.is_empty() || name.contains('\0') || preset(&entry).is_none() {
            continue;
        }
        let mut candidate = name.to_owned();
        let mut suffix = 2;
        while !keys.insert(candidate.to_lowercase()) {
            candidate = format!("{name} ({suffix})");
            suffix += 1;
        }
        templates.insert(candidate, entry);
        added += 1;
    }
    if added == 0 {
        return Err(io::Error::other("В файле нет поддерживаемых шаблонов"));
    }
    Ok(added)
}

pub(super) struct Preset {
    pub mode: usize,
    pub values: [String; 3],
    pub numbering: Option<NumberingMode>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NumberingMode {
    Simple,
    Prefix,
    Date,
}

pub(super) fn name(value: &str) -> io::Result<&str> {
    let value = value.trim();
    if value.is_empty() || value.chars().any(char::is_control) || value.encode_utf16().count() > 120
    {
        return Err(io::Error::other(
            "Введите название шаблона длиной от 1 до 120 символов",
        ));
    }
    Ok(value)
}

pub(super) fn capture(rule: &Rule, mask: &str) -> io::Result<Value> {
    let (kind, data) = match rule {
        Rule::Template(_) => ("Пользовательский шаблон", json!({"template": mask})),
        Rule::Add { text, end } => (
            "Добавить текст",
            json!({"text": text, "position": if *end {"end"} else {"start"}}),
        ),
        Rule::RemoveCharacters { count, end } => (
            "Удалить символы",
            json!({"count": count, "position": if *end {"end"} else {"start"}}),
        ),
        Rule::Replace { find, replacement } => (
            "Заменить текст другим",
            json!({"find": find, "replace": replacement}),
        ),
        Rule::Case(case) => (
            "Изменить регистр",
            json!({"case_mode": match case {
                Case::Lower => "lower", Case::Upper => "upper", Case::Title => "title", Case::Sentence => "sentence", Case::Swap => "swap",
            }}),
        ),
        Rule::Sequence {
            start,
            step,
            digits,
            prefix,
            separator,
            keep_name,
        } => (
            "Нумерация",
            json!({
                "start": start, "step": step, "digits": digits, "prefix": prefix, "separator": separator,
                "numbering_mode": if *keep_name {"Простая нумерация"} else {"Нумерация с префиксом"},
            }),
        ),
        Rule::DatedSequence {
            start,
            step,
            digits,
            day_first,
        } => (
            "Нумерация",
            json!({
                "start": start, "step": step, "digits": digits, "numbering_mode": "Нумерация с датой", "date_format": u8::from(*day_first)
            }),
        ),
        Rule::Date { day_first } => (
            "Дата в начале названия",
            json!({"date_format": u8::from(*day_first)}),
        ),
    };
    let stored = json!({"type": kind, "data": data});
    if preset(&stored).is_none() {
        return Err(io::Error::other(
            "Параметры шаблона вне поддерживаемого диапазона",
        ));
    }
    Ok(stored)
}

pub(super) fn preset(entry: &Value) -> Option<Preset> {
    let data = entry.get("data")?.as_object()?;
    let text = |key| data.get(key)?.as_str();
    let integer = |key| data.get(key)?.as_i64();
    let kind = entry["type"]
        .as_str()
        .unwrap_or("Пользовательский шаблон")
        .trim()
        .to_lowercase();
    let one = |mode, value: &str| Preset {
        mode,
        values: [value.to_owned(), String::new(), String::new()],
        numbering: None,
    };
    match kind.as_str() {
        "пользовательский шаблон" => {
            let mask = text("template")?;
            Template::parse(mask).ok()?;
            Some(one(0, mask))
        }
        "добавить текст" => Some(one(
            if text("position") == Some("end") {
                2
            } else {
                1
            },
            text("text")?,
        )),
        "добавить текст в начало" => {
            Some(one(1, text("prefix").unwrap_or("префикс_")))
        }
        "добавить текст в конец" => {
            Some(one(2, text("suffix").unwrap_or("_суффикс")))
        }
        "удалить символы" => Some(one(
            if text("position") == Some("end") {
                4
            } else {
                3
            },
            &integer("count")?.max(0).to_string(),
        )),
        "удалить символы с начала" => Some(one(
            3,
            &integer("remove_start").unwrap_or(1).max(0).to_string(),
        )),
        "удалить символы с конца" => Some(one(
            4,
            &integer("remove_end").unwrap_or(1).max(0).to_string(),
        )),
        "удалить определенный текст" => Some(one(5, text("remove_text")?)),
        "заменить текст другим" => Some(Preset {
            mode: 6,
            numbering: None,
            values: [
                text("find")?.to_owned(),
                text("replace")?.to_owned(),
                String::new(),
            ],
        }),
        "изменить регистр" => Some(one(7, text("case_mode")?)),
        "дата в начале названия" => Some(one(
            9,
            if integer("date_format") == Some(1) {
                "dmy"
            } else {
                "ymd"
            },
        )),
        "нумерация" | "простая нумерация" | "нумерация с префиксом" | "нумерация с датой" =>
        {
            let numbering = text("numbering_mode")
                .map(str::to_lowercase)
                .unwrap_or(kind);
            let (start, step, digits) = (integer("start")?, integer("step")?, integer("digits")?);
            if !(1..=32).contains(&digits) {
                return None;
            }
            let numbering = match numbering.as_str() {
                "нумерация с датой" => NumberingMode::Date,
                "нумерация с префиксом" => NumberingMode::Prefix,
                _ => NumberingMode::Simple,
            };
            let prefix = match numbering {
                NumberingMode::Date if integer("date_format") == Some(1) => "dmy",
                NumberingMode::Date => "ymd",
                _ => text("prefix").unwrap_or(""),
            };
            Some(Preset {
                mode: 8,
                numbering: Some(numbering),
                values: [
                    format!("{start},{step},{digits}"),
                    prefix.to_owned(),
                    text("separator").unwrap_or("_").to_owned(),
                ],
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn import_keeps_existing_template_and_accepts_legacy_data() {
        let mut library = json!({"Работа": {"data": {"template": "{name}"}}})
            .as_object()
            .unwrap()
            .clone();
        let imported = json!({
            "работа": {"data": {"template": "{name:upper}"}},
            "Добавление": {"type": "Добавить текст в конец", "data": {"suffix": "_копия"}},
            "Ошибочный": {"data": {"template": "{unknown}"}}
        });
        assert_eq!(
            merge(&mut library, imported.as_object().unwrap().clone()).unwrap(),
            2
        );
        assert!(library.contains_key("работа (2)"));
        assert!(!library.contains_key("Ошибочный"));
        assert_eq!(preset(&library["Добавление"]).unwrap().mode, 2);
    }

    #[test]
    fn saved_numbering_restores_its_prefix_and_parameters() {
        let rule = Rule::Sequence {
            start: 4,
            step: 2,
            digits: 3,
            prefix: "Фото-".into(),
            separator: "_".into(),
            keep_name: true,
        };
        let restored = preset(&capture(&rule, "").unwrap()).unwrap();
        assert_eq!(restored.mode, 8);
        assert_eq!(restored.values, ["4,2,3", "Фото-", "_"]);
        assert_eq!(name("  Работа  ").unwrap(), "Работа");
        assert!(name("Строка\nразрыва").is_err());
    }
}

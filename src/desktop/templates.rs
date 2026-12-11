use multifora::rename::Template;
use serde_json::{Map, Value};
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
            let prefix = text("prefix").unwrap_or("");
            let separator = text("separator").unwrap_or("_");
            if numbering == "простая нумерация" {
                return Some(Preset {
                    mode: 8,
                    values: [
                        format!("{start},{step},{digits}"),
                        String::new(),
                        separator.to_owned(),
                    ],
                });
            }
            if !(1..=999_999_999).contains(&start)
                || !(1..=999_999_999).contains(&step)
                || !(1..=32).contains(&digits)
            {
                return None;
            }
            let prefix = if numbering == "нумерация с датой" {
                if integer("date_format") == Some(1) {
                    "{date:dmy}_".to_owned()
                } else {
                    "{date}_".to_owned()
                }
            } else {
                prefix.replace('{', "{{").replace('}', "}}")
            };
            Some(one(
                0,
                &format!("{prefix}{{num:start={start},step={step},digits={digits}}}"),
            ))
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
}

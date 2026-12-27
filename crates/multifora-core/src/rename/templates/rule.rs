//! Типизированное правило и чтение параметров сессии.

use jiff::civil::Date;
use serde_json::{Map, Value};

use super::{
    error,
    library::{default_rename_data, migrate_rename_rule},
    parse_custom_template, CaseMode, CustomTemplate, DateChoice, Metadata, NumberOptions,
    NumberingMode, Position, StandardRule, TemplateError, CUSTOM_RENAME_RULE,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenameRule {
    Standard(StandardRule),
    Custom(CustomTemplate),
}

impl RenameRule {
    /// Собирает правило из параметров профиля или редактора.
    /// Сначала нормализует старые поля, затем заполняет пропуски значениями по умолчанию.
    pub fn from_data(rule: &str, data: &Map<String, Value>) -> Result<Self, TemplateError> {
        let (rule, data) = migrate_rename_rule(rule, data.clone());
        let mut parameters = default_rename_data(&rule);
        parameters.extend(data);
        let text = |key| {
            parameters
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
        };
        let int = |key| {
            parameters
                .get(key)
                .and_then(Value::as_i64)
                .unwrap_or_default()
        };
        let position = if text("position") == "end" {
            Position::End
        } else {
            Position::Start
        };
        let date_index = int("date_format");
        let standard = match rule.as_str() {
            "Добавить текст" => StandardRule::Add {
                position,
                text: text("text").to_owned(),
            },
            "Удалить символы" => StandardRule::RemoveChars {
                position,
                count: int("count").clamp(1, 100) as usize,
            },
            "Удалить определенный текст" => {
                StandardRule::RemoveText(text("remove_text").to_owned())
            }
            "Заменить текст другим" => StandardRule::Replace {
                find: text("find").to_owned(),
                replacement: text("replace").to_owned(),
            },
            "Изменить регистр" => {
                StandardRule::Case(CaseMode::from_id(text("case_mode")).unwrap_or(CaseMode::Lower))
            }
            "Дата в начале названия" => {
                StandardRule::DatePrefix(DateChoice::from_index(date_index))
            }
            "Нумерация" => {
                let mode = match text("numbering_mode") {
                    "Нумерация с префиксом" => NumberingMode::Prefix {
                        prefix: text("prefix").to_owned(),
                    },
                    "Нумерация с датой" => {
                        NumberingMode::Date(DateChoice::from_index(date_index))
                    }
                    _ => NumberingMode::Simple {
                        separator: text("separator").chars().take(5).collect(),
                    },
                };
                StandardRule::Numbering {
                    mode,
                    options: NumberOptions {
                        start: int("start").clamp(1, 9999) as u64,
                        step: int("step").clamp(1, 100) as u64,
                        digits: int("digits").clamp(1, 6) as usize,
                    },
                }
            }
            CUSTOM_RENAME_RULE => {
                return Ok(Self::Custom(parse_custom_template(text("template"))?))
            }
            _ => return Err(error(format!("Неизвестное правило «{rule}»."))),
        };
        Ok(Self::Standard(standard))
    }

    /// Вычисляет имя для выбранного объекта. Смещение в очереди начинается с нуля.
    pub fn render(
        &self,
        name: &str,
        is_file: bool,
        offset: usize,
        today: Date,
        metadata: &Metadata,
    ) -> Result<String, TemplateError> {
        match self {
            Self::Standard(rule) => rule.render_item(name, is_file, offset, today),
            Self::Custom(template) => template.render_item(name, is_file, offset, today, metadata),
        }
    }
}

//! Правила именования файлов и разбор пользовательских масок.

mod custom;
mod formatting;
pub mod library;
mod rule;
mod standard;

use std::{error::Error, fmt};

pub use crate::files::names::split_name;
pub use custom::{parse_custom_template, CustomTemplate, Metadata, MetadataField};
pub use formatting::{apply_case_mode, get_date_format, CaseMode, DateChoice};
pub use rule::RenameRule;
pub use standard::{NumberOptions, NumberingMode, Position, StandardRule};

pub const CUSTOM_RENAME_RULE: &str = "Пользовательский шаблон";
pub const RENAME_RULES: [&str; 8] = [
    "Добавить текст",
    "Удалить символы",
    "Удалить определенный текст",
    "Заменить текст другим",
    "Изменить регистр",
    "Нумерация",
    "Дата в начале названия",
    CUSTOM_RENAME_RULE,
];
pub const NUMBERING_MODES: [&str; 3] = [
    "Простая нумерация",
    "Нумерация с префиксом",
    "Нумерация с датой",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateError(pub String);

impl fmt::Display for TemplateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl Error for TemplateError {}

fn error(message: impl Into<String>) -> TemplateError {
    TemplateError(message.into())
}

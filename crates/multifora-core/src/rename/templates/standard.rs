//! Встроенные правила и вычисление порядковых номеров.

use jiff::civil::Date;

use super::{apply_case_mode, error, split_name, CaseMode, DateChoice, TemplateError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    Start,
    End,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NumberingMode {
    Simple { separator: String },
    Prefix { prefix: String },
    Date(DateChoice),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NumberOptions {
    pub start: u64,
    pub step: u64,
    pub digits: usize,
}

impl Default for NumberOptions {
    fn default() -> Self {
        Self {
            start: 1,
            step: 1,
            digits: 3,
        }
    }
}

impl NumberOptions {
    /// Вычисляет номер без дополнения нулями и возвращает ошибку при переполнении.
    pub fn number(self, offset: usize) -> Result<u64, TemplateError> {
        let offset = u64::try_from(offset).map_err(|_| error("Слишком большой номер."))?;
        self.step
            .checked_mul(offset)
            .and_then(|n| self.start.checked_add(n))
            .ok_or_else(|| error("Слишком большой номер."))
    }

    fn render(self, offset: usize) -> Result<String, TemplateError> {
        if !(1..=32).contains(&self.digits) {
            return Err(error("Недопустимая ширина номера."));
        }
        Ok(format!(
            "{:0width$}",
            self.number(offset)?,
            width = self.digits
        ))
    }
}

/// Встроенное правило, доступное без пользовательской маски.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StandardRule {
    Add {
        position: Position,
        text: String,
    },
    RemoveChars {
        position: Position,
        count: usize,
    },
    RemoveText(String),
    Replace {
        find: String,
        replacement: String,
    },
    Case(CaseMode),
    DatePrefix(DateChoice),
    Numbering {
        mode: NumberingMode,
        options: NumberOptions,
    },
}

impl StandardRule {
    /// Строит имя файла. Нумерация использует смещение от нуля.
    pub fn render(&self, name: &str, offset: usize, today: Date) -> Result<String, TemplateError> {
        self.render_item(name, true, offset, today)
    }

    pub(super) fn render_item(
        &self,
        name: &str,
        is_file: bool,
        offset: usize,
        today: Date,
    ) -> Result<String, TemplateError> {
        let (stem, suffix) = if is_file {
            split_name(name)
        } else {
            (name, "")
        };
        let result = match self {
            Self::Add {
                position: Position::Start,
                text,
            } => format!("{text}{name}"),
            Self::Add {
                position: Position::End,
                text,
            } => format!("{stem}{text}{suffix}"),
            Self::RemoveChars { position, count } => {
                let length = stem.chars().count();
                if length <= *count {
                    name.to_owned()
                } else {
                    let shortened: String = match position {
                        Position::Start => stem.chars().skip(*count).collect(),
                        Position::End if *count == 0 => String::new(),
                        Position::End => stem.chars().take(length - count).collect(),
                    };
                    format!("{shortened}{suffix}")
                }
            }
            Self::RemoveText(text) if !text.is_empty() => name.replace(text, ""),
            Self::Replace { find, replacement } if !find.is_empty() => {
                name.replace(find, replacement)
            }
            Self::RemoveText(_) | Self::Replace { .. } => name.to_owned(),
            Self::Case(mode) => format!("{}{suffix}", apply_case_mode(stem, *mode)),
            Self::DatePrefix(choice) => format!("{}_{name}", choice.render(today)),
            Self::Numbering { mode, options } => {
                let number = options.render(offset)?;
                match mode {
                    NumberingMode::Simple { separator } => format!("{number}{separator}{name}"),
                    NumberingMode::Prefix { prefix } => format!("{prefix}{number}{suffix}"),
                    NumberingMode::Date(choice) => {
                        format!("{}_{number}{suffix}", choice.render(today))
                    }
                }
            }
        };
        Ok(result)
    }
}

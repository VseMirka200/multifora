//! Правила именования файлов и разбор пользовательских масок.

pub mod library;

use std::{collections::BTreeSet, error::Error, fmt};

use jiff::civil::Date;
use serde_json::{Map, Value};

use crate::unicode::casefold;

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

pub fn split_name(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if !name[..dot].bytes().all(|b| b == b'.') => name.split_at(dot),
        _ => (name, ""),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaseMode {
    Lower,
    Upper,
    Title,
    Sentence,
    Swap,
}

impl CaseMode {
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "lower" => Some(Self::Lower),
            "upper" => Some(Self::Upper),
            "title" => Some(Self::Title),
            "sentence" => Some(Self::Sentence),
            "swap" => Some(Self::Swap),
            _ => None,
        }
    }
}

fn push_title(ch: char, output: &mut String) {
    let title = unicode_case_mapping::to_titlecase(ch);
    if title[0] == 0 {
        output.push(ch);
    } else {
        output.extend(
            title
                .into_iter()
                .filter(|n| *n != 0)
                .filter_map(char::from_u32),
        );
    }
}

fn cased(ch: char) -> bool {
    ch.is_lowercase() || ch.is_uppercase() || ch.to_lowercase().ne(ch.to_uppercase())
}

/// Преобразование всей строки сохраняет контекстную форму конечной сигмы.
pub fn apply_case_mode(value: &str, mode: CaseMode) -> String {
    match mode {
        CaseMode::Lower => value.to_lowercase(),
        CaseMode::Upper => value.to_uppercase(),
        CaseMode::Sentence => {
            if let Some((index, first)) = value
                .char_indices()
                .find(|(_, ch)| ch.to_lowercase().ne(ch.to_uppercase()))
            {
                let mut out = value[..index].to_owned();
                push_title(first, &mut out);
                let lower = value[index..].to_lowercase();
                let skip = first.to_lowercase().count();
                out.extend(lower.chars().skip(skip));
                out
            } else {
                value.to_owned()
            }
        }
        CaseMode::Title | CaseMode::Swap => {
            let lower = value.to_lowercase();
            let mut lowered = lower.chars();
            let mut out = String::new();
            let mut previous_cased = false;
            for ch in value.chars() {
                let count = ch.to_lowercase().count();
                let segment: String = lowered.by_ref().take(count).collect();
                match mode {
                    CaseMode::Title if previous_cased => out.push_str(&segment),
                    CaseMode::Title => push_title(ch, &mut out),
                    CaseMode::Swap if ch.is_uppercase() => out.push_str(&segment),
                    CaseMode::Swap if ch.is_lowercase() => out.extend(ch.to_uppercase()),
                    _ => out.push(ch),
                }
                previous_cased = cased(ch);
            }
            out
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    Start,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateChoice {
    Iso,
    DayFirst,
    Compact,
    Bracketed,
    DayFirstUnderscores,
    DayFirstDots,
    YearFirstDots,
}

impl DateChoice {
    pub const ALL: [Self; 7] = [
        Self::Iso,
        Self::DayFirst,
        Self::Compact,
        Self::Bracketed,
        Self::DayFirstUnderscores,
        Self::DayFirstDots,
        Self::YearFirstDots,
    ];

    pub fn from_index(index: i64) -> Self {
        usize::try_from(index)
            .ok()
            .and_then(|index| Self::ALL.get(index).copied())
            .unwrap_or(Self::Iso)
    }

    pub const fn example(self) -> &'static str {
        match self {
            Self::Iso => "2024-01-15",
            Self::DayFirst => "15-01-2024",
            Self::Compact => "20240115",
            Self::Bracketed => "[2024-01-15]",
            Self::DayFirstUnderscores => "15_01_2024",
            Self::DayFirstDots => "15.01.2024",
            Self::YearFirstDots => "2024.01.15",
        }
    }

    pub const fn specifier(self) -> &'static str {
        match self {
            Self::Iso => "",
            Self::DayFirst => "dmy",
            Self::Compact => "compact",
            Self::Bracketed => "bracketed",
            Self::DayFirstUnderscores => "dmy_underscore",
            Self::DayFirstDots => "dmy_dot",
            Self::YearFirstDots => "ymd_dot",
        }
    }

    fn from_spec(spec: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|format| format.specifier() == spec)
    }

    fn render(self, date: Date) -> String {
        date.strftime(match self {
            Self::Iso => "%Y-%m-%d",
            Self::DayFirst => "%d-%m-%Y",
            Self::Compact => "%Y%m%d",
            Self::Bracketed => "[%Y-%m-%d]",
            Self::DayFirstUnderscores => "%d_%m_%Y",
            Self::DayFirstDots => "%d.%m.%Y",
            Self::YearFirstDots => "%Y.%m.%d",
        })
        .to_string()
    }
    fn render_metadata(self, date: &str) -> Result<String, TemplateError> {
        if self == Self::Iso || date.is_empty() {
            return Ok(date.to_owned());
        }
        let date = date
            .parse::<Date>()
            .map_err(|_| error(format!("Недопустимая дата «{date}».")))?;
        Ok(self.render(date))
    }
}

pub fn get_date_format(label: &str) -> &'static str {
    for (example, pattern) in [
        ("2024-01-15_", "%Y-%m-%d_"),
        ("15-01-2024_", "%d-%m-%Y_"),
        ("[2024-01-15]_", "[%Y-%m-%d]_"),
        ("20240115_", "%Y%m%d_"),
        ("20240115", "%Y%m%d"),
        ("15_01_2024", "%d_%m_%Y"),
        ("15-01-2024", "%d-%m-%Y"),
    ] {
        if label.contains(example) {
            return pattern;
        }
    }
    "%Y-%m-%d"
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
    pub fn render(&self, name: &str, offset: usize, today: Date) -> Result<String, TemplateError> {
        let (stem, suffix) = split_name(name);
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MetadataField {
    Created,
    Modified,
    FileDate,
    ExifDate,
    Width,
    Height,
    Parent,
    Size,
}

impl MetadataField {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Modified => "modified",
            Self::FileDate => "file_date",
            Self::ExifDate => "exif_date",
            Self::Width => "width",
            Self::Height => "height",
            Self::Parent => "parent",
            Self::Size => "size",
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        match id {
            "created" => Some(Self::Created),
            "modified" => Some(Self::Modified),
            "file_date" => Some(Self::FileDate),
            "exif_date" => Some(Self::ExifDate),
            "width" => Some(Self::Width),
            "height" => Some(Self::Height),
            "parent" => Some(Self::Parent),
            "size" => Some(Self::Size),
            _ => None,
        }
    }

    fn is_date(self) -> bool {
        matches!(
            self,
            Self::Created | Self::Modified | Self::FileDate | Self::ExifDate
        )
    }

    pub fn is_image(self) -> bool {
        matches!(self, Self::ExifDate | Self::Width | Self::Height)
    }
}

pub type Metadata = std::collections::BTreeMap<MetadataField, String>;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Literal(String),
    Name(Option<CaseMode>),
    Extension,
    Number(usize),
    Date(DateChoice),
    Metadata(MetadataField, DateChoice),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomTemplate {
    parts: Vec<Part>,
    pub numbering: NumberOptions,
    pub metadata_fields: BTreeSet<MetadataField>,
}

impl CustomTemplate {
    pub fn render(
        &self,
        stem: &str,
        extension: &str,
        offset: usize,
        date: Date,
        metadata: &Metadata,
    ) -> Result<String, TemplateError> {
        let number = self.numbering.number(offset)?;
        let mut result = String::new();
        let today = date.strftime("%Y-%m-%d").to_string();
        let mut has_extension = false;
        for part in &self.parts {
            match part {
                Part::Literal(value) => result.push_str(value),
                Part::Name(None) => result.push_str(stem),
                Part::Name(Some(mode)) => result.push_str(&apply_case_mode(stem, *mode)),
                Part::Extension => {
                    has_extension = true;
                    result.push_str(extension.strip_prefix('.').unwrap_or(extension));
                }
                Part::Number(width) => result.push_str(&format!("{number:0width$}")),
                Part::Date(format) => result.push_str(&format.render_metadata(&today)?),
                Part::Metadata(field, format) => {
                    let value = metadata.get(field).map(String::as_str).unwrap_or("");
                    result.push_str(&format.render_metadata(value)?);
                }
            }
        }
        if result.trim().is_empty() {
            return Err(error("Шаблон создаёт пустое имя."));
        }
        if !extension.is_empty()
            && has_extension
            && casefold(&result).ends_with(&casefold(extension))
        {
            return Ok(result);
        }
        result.push_str(extension);
        Ok(result)
    }

    pub fn render_item(
        &self,
        name: &str,
        is_file: bool,
        offset: usize,
        date: Date,
        metadata: &Metadata,
    ) -> Result<String, TemplateError> {
        let (stem, extension) = if is_file {
            split_name(name)
        } else {
            (name, "")
        };
        self.render(stem, extension, offset, date, metadata)
    }
}

fn parse_ascii_integer(value: &str, max_digits: usize, max: u64) -> Option<u64> {
    if value.is_empty() || value.len() > max_digits || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok().filter(|n| (1..=max).contains(n))
}

fn number_width(value: &str) -> Option<usize> {
    let width = value.strip_suffix('d')?;
    // Формат счётчика допускает необязательный ноль и одну или две цифры ASCII.
    let width = if width.len() == 3 {
        width.strip_prefix('0')?
    } else {
        width
    };
    parse_ascii_integer(width, 2, 32).map(|n| n as usize)
}

fn number_options(spec: &str) -> Result<NumberOptions, TemplateError> {
    let mut options = NumberOptions::default();
    for part in spec.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let accepted = if let Some((key, value)) = part.split_once('=') {
            match key.trim() {
                "fmt" => number_width(value.trim()).map(|n| options.digits = n),
                "digits" | "width" => {
                    parse_ascii_integer(value.trim(), 9, 32).map(|n| options.digits = n as usize)
                }
                "start" => {
                    parse_ascii_integer(value.trim(), 9, 999_999_999).map(|n| options.start = n)
                }
                "step" => {
                    parse_ascii_integer(value.trim(), 9, 999_999_999).map(|n| options.step = n)
                }
                _ => None,
            }
        } else {
            number_width(part).map(|n| options.digits = n)
        };
        if accepted.is_none() {
            return Err(error(format!("Недопустимый параметр нумерации «{part}».")));
        }
    }
    Ok(options)
}

fn number_field(field: &str) -> Option<&str> {
    let rest = field.strip_prefix("num")?;
    if rest.is_empty() {
        Some("")
    } else if rest.starts_with([',', ' ']) {
        Some(rest.trim_start_matches([',', ' ']))
    } else {
        None
    }
}

fn parse_field(
    raw: &str,
    numbering: &mut Option<NumberOptions>,
    metadata: &mut BTreeSet<MetadataField>,
) -> Result<Part, TemplateError> {
    let (field, spec) = raw.split_once(':').unwrap_or((raw, ""));
    if field.contains('!') {
        return Err(error(format!(
            "Недопустимое поле «{{{field}}}» в маске имени."
        )));
    }
    if let Some(inline) = number_field(field) {
        let combined = [inline, spec]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(",");
        let options = number_options(&combined)?;
        let first = numbering.get_or_insert(options);
        return Ok(Part::Number(if combined.is_empty() {
            first.digits
        } else {
            options.digits
        }));
    }
    let invalid_spec = || {
        error(format!(
            "Недопустимый формат поля «{{{field}:{spec}}}» в маске имени."
        ))
    };
    match field {
        "name" => {
            let mode = match spec {
                "" => None,
                "lower" | "upper" | "title" => CaseMode::from_id(spec),
                _ => return Err(invalid_spec()),
            };
            Ok(Part::Name(mode))
        }
        "ext" if spec.is_empty() => Ok(Part::Extension),
        "ext" => Err(invalid_spec()),
        "date" => Ok(Part::Date(
            DateChoice::from_spec(spec).ok_or_else(invalid_spec)?,
        )),
        _ => {
            let field = MetadataField::from_id(field)
                .ok_or_else(|| error(format!("Недопустимое поле «{{{field}}}» в маске имени.")))?;
            if !field.is_date() && !spec.is_empty() {
                return Err(invalid_spec());
            }
            let format = DateChoice::from_spec(spec).ok_or_else(invalid_spec)?;
            metadata.insert(field);
            Ok(Part::Metadata(field, format))
        }
    }
}

pub fn parse_custom_template(pattern: &str) -> Result<CustomTemplate, TemplateError> {
    if pattern.trim().is_empty() {
        return Err(error("Введите маску имени."));
    }
    let braces = || error("Проверьте фигурные скобки в маске имени.");
    let mut parts = Vec::new();
    let mut literal = String::new();
    let mut chars = pattern.chars().peekable();
    let mut numbering = None;
    let mut metadata_fields = BTreeSet::new();
    while let Some(ch) = chars.next() {
        match ch {
            '{' | '}' if chars.peek() == Some(&ch) => {
                chars.next();
                literal.push(ch);
            }
            '}' => return Err(braces()),
            '{' => {
                if !literal.is_empty() {
                    parts.push(Part::Literal(std::mem::take(&mut literal)));
                }
                let mut raw = String::new();
                loop {
                    match chars.next() {
                        Some('}') => break,
                        Some('{') | None => return Err(braces()),
                        Some(ch) => raw.push(ch),
                    }
                }
                parts.push(parse_field(&raw, &mut numbering, &mut metadata_fields)?);
            }
            _ => literal.push(ch),
        }
    }
    if !literal.is_empty() {
        parts.push(Part::Literal(literal));
    }
    Ok(CustomTemplate {
        parts,
        numbering: numbering.unwrap_or_default(),
        metadata_fields,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenameRule {
    Standard(StandardRule),
    Custom(CustomTemplate),
}

impl RenameRule {
    /// Создаёт типизированные параметры для восстановления в интерфейсе.
    /// Прежние имена и параметры правил предварительно нормализует библиотека шаблонов.
    pub fn from_data(rule: &str, data: &Map<String, Value>) -> Result<Self, TemplateError> {
        let (rule, data) = crate::template_library::migrate_rename_rule(rule, data.clone());
        let text = |key: &str, default: &str| {
            data.get(key)
                .and_then(Value::as_str)
                .unwrap_or(default)
                .to_owned()
        };
        let int =
            |key: &str, default: i64| data.get(key).and_then(Value::as_i64).unwrap_or(default);
        let position = if text("position", "start") == "end" {
            Position::End
        } else {
            Position::Start
        };
        let date_index = int("date_format", 0);
        let standard = match rule.as_str() {
            "Добавить текст" => StandardRule::Add {
                position,
                text: text("text", "префикс_"),
            },
            "Удалить символы" => StandardRule::RemoveChars {
                position,
                count: int("count", 1).clamp(1, 100) as usize,
            },
            "Удалить определенный текст" => {
                StandardRule::RemoveText(text("remove_text", ""))
            }
            "Заменить текст другим" => StandardRule::Replace {
                find: text("find", ""),
                replacement: text("replace", ""),
            },
            "Изменить регистр" => StandardRule::Case(
                CaseMode::from_id(&text("case_mode", "lower")).unwrap_or(CaseMode::Lower),
            ),
            "Дата в начале названия" => {
                StandardRule::DatePrefix(DateChoice::from_index(date_index))
            }
            "Нумерация" => {
                let mode = match text("numbering_mode", NUMBERING_MODES[0]).as_str() {
                    "Нумерация с префиксом" => NumberingMode::Prefix {
                        prefix: text("prefix", "фото_"),
                    },
                    "Нумерация с датой" => {
                        NumberingMode::Date(DateChoice::from_index(date_index))
                    }
                    _ => NumberingMode::Simple {
                        separator: text("separator", "_").chars().take(5).collect(),
                    },
                };
                StandardRule::Numbering {
                    mode,
                    options: NumberOptions {
                        start: int("start", 1).clamp(1, 9999) as u64,
                        step: int("step", 1).clamp(1, 100) as u64,
                        digits: int("digits", 3).clamp(1, 6) as usize,
                    },
                }
            }
            CUSTOM_RENAME_RULE => {
                return Ok(Self::Custom(parse_custom_template(&text(
                    "template",
                    "фото_{num:03d}_{date}_{name}",
                ))?))
            }
            _ => return Err(error(format!("Неизвестное правило «{rule}»."))),
        };
        Ok(Self::Standard(standard))
    }

    pub fn render(
        &self,
        name: &str,
        is_file: bool,
        offset: usize,
        today: Date,
        metadata: &Metadata,
    ) -> Result<String, TemplateError> {
        match self {
            Self::Standard(rule) => rule.render(name, offset, today),
            Self::Custom(template) => template.render_item(name, is_file, offset, today, metadata),
        }
    }
}

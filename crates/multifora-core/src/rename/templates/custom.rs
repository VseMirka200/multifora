//! Разбор маски и вычисление имени на основе метаданных.

use std::collections::BTreeSet;

use jiff::civil::Date;

use super::{
    apply_case_mode, error, split_name, CaseMode, DateChoice, NumberOptions, TemplateError,
};
use crate::unicode::casefold;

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

/// Разобранная маска с настройками счётчика и набором требуемых метаданных.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomTemplate {
    parts: Vec<Part>,
    pub numbering: NumberOptions,
    pub metadata_fields: BTreeSet<MetadataField>,
}

impl CustomTemplate {
    /// Подставляет значения полей. Расширение сохраняется в итоговом имени.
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

/// Проверяет синтаксис маски и собирает поля, которые потребуются при вычислении имени.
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

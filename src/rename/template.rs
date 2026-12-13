use super::invalid;
use chrono::NaiveDate;
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

#[derive(Clone, Copy, Debug)]
pub enum Case {
    Lower,
    Upper,
    Title,
    Sentence,
    Swap,
}

#[derive(Debug)]
pub enum Rule {
    Add {
        text: String,
        end: bool,
    },
    RemoveCharacters {
        count: usize,
        end: bool,
    },
    Replace {
        find: String,
        replacement: String,
    },
    Case(Case),
    Sequence {
        start: i64,
        step: i64,
        digits: usize,
        prefix: String,
        separator: String,
        keep_name: bool,
    },
    DatedSequence {
        start: i64,
        step: i64,
        digits: usize,
        day_first: bool,
    },
    Date {
        day_first: bool,
    },
    Template(Template),
}

fn number(start: i64, step: i64, offset: usize) -> io::Result<i64> {
    i64::try_from(offset)
        .ok()
        .and_then(|offset| step.checked_mul(offset))
        .and_then(|delta| start.checked_add(delta))
        .ok_or_else(|| invalid("Номер выходит за допустимый диапазон"))
}

fn change_case(value: &str, mode: Case) -> String {
    match mode {
        Case::Lower => return value.to_lowercase(),
        Case::Upper => return value.to_uppercase(),
        _ => {}
    }
    let mut result = String::new();
    let mut previous_cased = false;
    for ch in value.chars() {
        let cased = ch.is_lowercase() || ch.is_uppercase();
        let uppercase = match mode {
            Case::Title | Case::Sentence => !previous_cased,
            Case::Swap => ch.is_lowercase(),
            _ => unreachable!(),
        };
        if uppercase {
            result.extend(ch.to_uppercase());
        } else {
            result.extend(ch.to_lowercase());
        }
        previous_cased = cased || (matches!(mode, Case::Sentence) && previous_cased);
    }
    result
}

impl Rule {
    pub fn render(
        &self,
        name: &str,
        offset: usize,
        today: NaiveDate,
        metadata: &BTreeMap<String, String>,
    ) -> io::Result<String> {
        super::validate_name(name)?;
        let stem = Path::new(name)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or(name);
        let suffix = &name[stem.len()..];
        match self {
            Self::Add { text, end: true } => Ok(format!("{stem}{text}{suffix}")),
            Self::Add { text, end: false } => Ok(format!("{text}{name}")),
            Self::RemoveCharacters { count, end } => {
                let length = stem.chars().count();
                if *count >= length {
                    return Ok(name.to_owned());
                }
                let kept: String = if *end {
                    stem.chars().take(length - count).collect()
                } else {
                    stem.chars().skip(*count).collect()
                };
                Ok(format!("{kept}{suffix}"))
            }
            Self::Replace { find, replacement } if !find.is_empty() => {
                Ok(name.replace(find, replacement))
            }
            Self::Replace { .. } => Ok(name.to_owned()),
            Self::Case(mode) => Ok(format!("{}{suffix}", change_case(stem, *mode))),
            Self::Sequence {
                start,
                step,
                digits,
                prefix,
                separator,
                keep_name,
            } => {
                let number = sequence_number(*start, *step, *digits, offset)?;
                let rest = if *keep_name { name } else { suffix };
                Ok(format!("{prefix}{number}{separator}{rest}"))
            }
            Self::DatedSequence {
                start,
                step,
                digits,
                day_first,
            } => {
                let number = sequence_number(*start, *step, *digits, offset)?;
                let format = if *day_first { "%d-%m-%Y" } else { "%Y-%m-%d" };
                Ok(format!("{}_{number}{suffix}", today.format(format)))
            }
            Self::Date { day_first } => {
                let format = if *day_first { "%d-%m-%Y" } else { "%Y-%m-%d" };
                Ok(format!("{}_{name}", today.format(format)))
            }
            Self::Template(template) => template.render(stem, suffix, offset, today, metadata),
        }
    }
}

fn sequence_number(start: i64, step: i64, digits: usize, offset: usize) -> io::Result<String> {
    if !(1..=32).contains(&digits) {
        return Err(invalid("Ширина номера должна быть от 1 до 32"));
    }
    let number = number(start, step, offset)?;
    Ok(format!("{number:0digits$}"))
}

#[derive(Debug)]
enum Part {
    Literal(String),
    Field(String, String),
    Number(usize),
}

#[derive(Debug)]
pub struct Template {
    parts: Vec<Part>,
    start: i64,
    step: i64,
}

const METADATA: &[&str] = &[
    "created",
    "modified",
    "file_date",
    "exif_date",
    "width",
    "height",
    "parent",
    "size",
];
const DATES: &[&str] = &["date", "created", "modified", "file_date", "exif_date"];

impl Template {
    pub fn parse(pattern: &str) -> io::Result<Self> {
        if pattern.trim().is_empty() {
            return Err(invalid("Введите маску имени"));
        }
        let mut parts = Vec::new();
        let mut literal = String::new();
        let mut chars = pattern.chars().peekable();
        let mut numbering = None;
        while let Some(ch) = chars.next() {
            match ch {
                '{' | '}' if chars.next_if_eq(&ch).is_some() => literal.push(ch),
                '}' => return Err(invalid("Проверьте фигурные скобки в маске имени")),
                '{' => {
                    if !literal.is_empty() {
                        parts.push(Part::Literal(std::mem::take(&mut literal)));
                    }
                    let mut field = String::new();
                    loop {
                        match chars.next() {
                            Some('}') => break,
                            Some(ch) if ch != '{' => field.push(ch),
                            _ => return Err(invalid("Проверьте фигурные скобки в маске имени")),
                        }
                    }
                    let (name, spec) = field.split_once(':').unwrap_or((&field, ""));
                    let (base, options) = name.split_once([',', ' ']).unwrap_or((name, ""));
                    if base == "num" {
                        let description = [options, spec].join(",");
                        let current = number_options(&description)?;
                        let first = numbering.get_or_insert(current);
                        let digits = if options.is_empty() && spec.is_empty() {
                            first.2
                        } else {
                            current.2
                        };
                        parts.push(Part::Number(digits));
                    } else if (matches!(name, "name" | "date" | "ext") || METADATA.contains(&name))
                        && (spec.is_empty()
                            || (name == "name" && matches!(spec, "lower" | "upper" | "title"))
                            || (DATES.contains(&name) && matches!(spec, "compact" | "dmy")))
                    {
                        parts.push(Part::Field(name.to_owned(), spec.to_owned()));
                    } else {
                        return Err(invalid(format!(
                            "Недопустимое поле или формат «{{{field}}}»"
                        )));
                    }
                }
                _ => literal.push(ch),
            }
        }
        if !literal.is_empty() {
            parts.push(Part::Literal(literal));
        }
        let (start, step, _) = numbering.unwrap_or((1, 1, 3));
        Ok(Self { parts, start, step })
    }

    pub fn metadata_fields(&self) -> impl Iterator<Item = &str> {
        self.parts.iter().filter_map(|part| match part {
            Part::Field(field, _) if METADATA.contains(&field.as_str()) => Some(field.as_str()),
            _ => None,
        })
    }

    fn render(
        &self,
        stem: &str,
        suffix: &str,
        offset: usize,
        today: NaiveDate,
        metadata: &BTreeMap<String, String>,
    ) -> io::Result<String> {
        let mut uses_extension = false;
        let mut result = String::new();
        let today = today.to_string();
        for part in &self.parts {
            match part {
                Part::Literal(literal) => result.push_str(literal),
                Part::Number(width) => {
                    let number = number(self.start, self.step, offset)?;
                    result.push_str(&format!("{number:0width$}"));
                }
                Part::Field(field, spec) => {
                    let value = match field.as_str() {
                        "name" => stem,
                        "date" => &today,
                        "ext" => {
                            uses_extension = true;
                            suffix.strip_prefix('.').unwrap_or(suffix)
                        }
                        _ => metadata.get(field).map_or("", String::as_str),
                    };
                    let rendered = match spec.as_str() {
                        "lower" => value.to_lowercase(),
                        "upper" => value.to_uppercase(),
                        "title" => change_case(value, Case::Title),
                        "compact" | "dmy" if !value.is_empty() => {
                            NaiveDate::parse_from_str(value, "%Y-%m-%d")
                                .map_err(|error| invalid(error.to_string()))?
                                .format(if spec == "compact" {
                                    "%Y%m%d"
                                } else {
                                    "%d-%m-%Y"
                                })
                                .to_string()
                        }
                        _ => value.to_owned(),
                    };
                    result.push_str(&rendered);
                }
            }
        }
        if result.trim().is_empty() {
            return Err(invalid("Шаблон создаёт пустое имя"));
        }
        if !uses_extension || !result.to_lowercase().ends_with(&suffix.to_lowercase()) {
            result.push_str(suffix);
        }
        Ok(result)
    }
}

fn number_options(spec: &str) -> io::Result<(i64, i64, usize)> {
    let (mut start, mut step, mut digits) = (1, 1, 3);
    for option in spec
        .split(',')
        .map(str::trim)
        .filter(|option| !option.is_empty())
    {
        let (key, value) = option.split_once('=').unwrap_or(("fmt", option));
        let key = key.trim();
        let value = value.trim();
        let input = if key == "fmt" {
            value.strip_suffix('d').unwrap_or("")
        } else {
            value
        };
        let maximum = if matches!(key, "start" | "step") {
            999_999_999
        } else {
            32
        };
        let parsed = input
            .parse::<i64>()
            .ok()
            .filter(|n| (1..=maximum).contains(n));
        match (key, parsed) {
            ("start", Some(n)) => start = n,
            ("step", Some(n)) => step = n,
            ("width" | "digits" | "fmt", Some(n)) => digits = n as usize,
            _ => {
                return Err(invalid(format!(
                    "Недопустимый параметр нумерации «{option}»"
                )));
            }
        }
    }
    Ok((start, step, digits))
}

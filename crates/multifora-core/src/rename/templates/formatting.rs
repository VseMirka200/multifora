//! Преобразование регистра Unicode и форматы дат.

use jiff::civil::Date;

use super::{error, TemplateError};

/// Режим изменения регистра имени.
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

/// Применяет выбранный режим регистра ко всей строке.
/// При понижении регистра сохраняет контекстную форму греческой сигмы.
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

/// Форматы даты для префикса, нумерации и полей маски.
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

    pub(super) fn from_spec(spec: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|format| format.specifier() == spec)
    }

    pub(super) fn render(self, date: Date) -> String {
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
    pub(super) fn render_metadata(self, date: &str) -> Result<String, TemplateError> {
        if self == Self::Iso || date.is_empty() {
            return Ok(date.to_owned());
        }
        let date = date
            .parse::<Date>()
            .map_err(|_| error(format!("Недопустимая дата «{date}».")))?;
        Ok(self.render(date))
    }
}

/// Возвращает формат даты по подписи из прежних настроек.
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

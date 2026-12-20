//! Правила проверки имён файлов Windows.
//! Коллизии путей проверяет файловый адаптер.

pub mod plan;
pub mod templates;

use std::{error::Error, fmt};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowsNameError {
    EmptyOrSpecial,
    ForbiddenCharacter,
    TrailingSpaceOrDot,
    TooLong,
    Reserved,
}

impl fmt::Display for WindowsNameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::EmptyOrSpecial => "пустое или служебное имя",
            Self::ForbiddenCharacter => "имя содержит запрещённые Windows символы",
            Self::TrailingSpaceOrDot => "имя оканчивается пробелом или точкой",
            Self::TooLong => "имя длиннее 255 кодовых единиц UTF-16",
            Self::Reserved => "имя зарезервировано Windows",
        })
    }
}

impl Error for WindowsNameError {}

/// Проверяет ограничения Win32 на отдельный компонент пути.
/// На конкретном томе может действовать более строгий предел.
pub fn validate_windows_name(name: &str) -> Result<(), WindowsNameError> {
    use WindowsNameError::*;
    if name.is_empty() || matches!(name, "." | "..") {
        return Err(EmptyOrSpecial);
    }
    if name.chars().any(|c| {
        c <= '\u{001f}' || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
    }) {
        return Err(ForbiddenCharacter);
    }
    if name.ends_with([' ', '.']) {
        return Err(TrailingSpaceOrDot);
    }
    if name.encode_utf16().count() > 255 {
        return Err(TooLong);
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches([' ', '.']);
    let stem = stem.to_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"))
            .is_some_and(|suffix| {
                matches!(
                    suffix,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
    {
        return Err(Reserved);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Проверяет ограничения Windows на зарезервированные имена и длину в единицах UTF-16.
    #[test]
    fn validates_device_names_and_utf16_length() {
        for name in ["COM¹.txt", "lpt²", "LPT³.txt"] {
            assert_eq!(validate_windows_name(name), Err(WindowsNameError::Reserved));
        }
        assert!(validate_windows_name(&format!("{}x", "😀".repeat(127))).is_ok());
        assert_eq!(
            validate_windows_name(&"😀".repeat(128)),
            Err(WindowsNameError::TooLong)
        );
    }
}

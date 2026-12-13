//! Windows filename validation from services/rename_validation.py.
//! This is the pure name rule; path collisions require the filesystem adapter.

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
            Self::TooLong => "имя длиннее 255 символов",
            Self::Reserved => "имя зарезервировано Windows",
        })
    }
}

impl Error for WindowsNameError {}

/// Keep the baseline's validation order and Unicode scalar count. Filesystem
/// constraints, including UTF-16 limits, must also be enforced at publication.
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
    if name.chars().count() > 255 {
        return Err(TooLong);
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches([' ', '.']);
    let stem = stem.to_uppercase();
    let bytes = stem.as_bytes();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (bytes.len() == 4
            && matches!(&bytes[..3], b"COM" | b"LPT")
            && (b'1'..=b'9').contains(&bytes[3]))
    {
        return Err(Reserved);
    }
    Ok(())
}

//! File snapshots and natural ordering. Paths stay as native OsString/PathBuf.

use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
};

use crate::{formats::FileType, unicode::casefold};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileItem {
    pub path: PathBuf,
    pub name: OsString,
    pub folder: PathBuf,
    pub size: u64,
    pub is_file: bool,
    pub file_type: FileType,
}

impl FileItem {
    pub fn from_parts(path: PathBuf, is_file: bool, size: u64) -> Self {
        let name = path.file_name().unwrap_or_else(|| OsStr::new("")).to_owned();
        let folder = path.parent().unwrap_or_else(|| Path::new("")).to_owned();
        let file_type = FileType::from_path(&path, is_file);
        Self {
            path, name, folder, size: if is_file { size } else { 0 }, is_file, file_type,
        }
    }

    pub fn source_folder(&self) -> &Path {
        if self.is_file { &self.folder } else { &self.path }
    }

    pub fn type_label(&self) -> String {
        if !self.is_file {
            return "Папка".into();
        }
        let name = self.name.to_string_lossy();
        let (_, suffix) = crate::templates::split_name(&name);
        if suffix.is_empty() {
            "Файл".into()
        } else {
            suffix[1..].to_uppercase()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationFile {
    pub path: PathBuf,
    pub name: OsString,
    pub folder: PathBuf,
    pub is_file: bool,
    pub file_type: FileType,
}

impl From<&FileItem> for OperationFile {
    fn from(item: &FileItem) -> Self {
        Self {
            path: item.path.clone(), name: item.name.clone(), folder: item.folder.clone(),
            is_file: item.is_file, file_type: item.file_type,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum NaturalPart {
    // Decimal integer with unbounded precision. Leading zeros are ignored.
    Number(usize, String),
    Text(String),
}

// Unicode decimal digits are contiguous groups of ten. Table obtained from
// the Unicode Nd property, not the broader numeric/isdigit category.
const DECIMAL_ZEROES: &[u32] = &[
    0x30,
    0x660,
    0x6f0,
    0x7c0,
    0x966,
    0x9e6,
    0xa66,
    0xae6,
    0xb66,
    0xbe6,
    0xc66,
    0xce6,
    0xd66,
    0xde6,
    0xe50,
    0xed0,
    0xf20,
    0x1040,
    0x1090,
    0x17e0,
    0x1810,
    0x1946,
    0x19d0,
    0x1a80,
    0x1a90,
    0x1b50,
    0x1bb0,
    0x1c40,
    0x1c50,
    0xa620,
    0xa8d0,
    0xa900,
    0xa9d0,
    0xa9f0,
    0xaa50,
    0xabf0,
    0xff10,
    0x104a0,
    0x10d30,
    0x10d40,
    0x11066,
    0x110f0,
    0x11136,
    0x111d0,
    0x112f0,
    0x11450,
    0x114d0,
    0x11650,
    0x116c0,
    0x116d0,
    0x116da,
    0x11730,
    0x118e0,
    0x11950,
    0x11bf0,
    0x11c50,
    0x11d50,
    0x11da0,
    0x11de0,
    0x11f50,
    0x16130,
    0x16a60,
    0x16ac0,
    0x16b50,
    0x16d70,
    0x1ccf0,
    0x1d7ce,
    0x1d7d8,
    0x1d7e2,
    0x1d7ec,
    0x1d7f6,
    0x1e140,
    0x1e2f0,
    0x1e4f0,
    0x1e5f1,
    0x1e950,
    0x1fbf0,
];

fn decimal_digit(ch: char) -> Option<char> {
    let code = u32::from(ch);
    let index = DECIMAL_ZEROES.partition_point(|zero| *zero <= code).checked_sub(1)?;
    let value = code - DECIMAL_ZEROES[index];
    (value < 10).then(|| char::from(b'0' + value as u8))
}

/// Mirrors Python re.split(r"(\d+)") and int(part), including empty text
/// segments and decimal digits outside ASCII.
pub fn natural_sort_key(value: &str) -> Vec<NaturalPart> {
    let mut parts = Vec::new();
    let mut text = String::new();
    let mut digits = String::new();
    let push_number = |parts: &mut Vec<NaturalPart>, digits: &mut String| {
        let significant = digits.trim_start_matches('0');
        parts.push(NaturalPart::Number(significant.len(), significant.to_owned()));
        digits.clear();
    };
    for ch in value.chars() {
        if let Some(digit) = decimal_digit(ch) {
            if digits.is_empty() {
                parts.push(NaturalPart::Text(casefold(&text)));
                text.clear();
            }
            digits.push(digit);
        } else {
            if !digits.is_empty() {
                push_number(&mut parts, &mut digits);
            }
            text.push(ch);
        }
    }
    if !digits.is_empty() {
        push_number(&mut parts, &mut digits);
    }
    parts.push(NaturalPart::Text(casefold(&text)));
    parts
}

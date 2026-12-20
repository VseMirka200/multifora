//! Типы файлов очереди, дополнительные расширения и фильтры открытия.

use super::{ascii_lowercase, extension, Category, Format};
use std::{collections::BTreeSet, path::Path, sync::LazyLock};

const DOCUMENT_EXTRA: &[&str] = &[".tex", ".xml"];
const PRESENTATION_EXTRA: &[&str] = &[".deckcraft", ".odp", ".pot", ".potx", ".pps", ".ppsx"];
const SPREADSHEET_EXTRA: &[&str] = &[".json", ".xlsb"];
const IMAGE_EXTRA: &[&str] = &[
    ".af",
    ".afdesign",
    ".afphoto",
    ".afpub",
    ".ait",
    ".avif",
    ".bw",
    ".cin",
    ".dds",
    ".dpx",
    ".drawcraft",
    ".exr",
    ".fit",
    ".fits",
    ".fts",
    ".hdr",
    ".icb",
    ".icns",
    ".ico",
    ".iff",
    ".ilbm",
    ".j2c",
    ".j2k",
    ".jp2",
    ".jpc",
    ".jpf",
    ".jpx",
    ".jxl",
    ".kra",
    ".ora",
    ".pam",
    ".pbm",
    ".pcraft",
    ".pcx",
    ".pdd",
    ".pdn",
    ".pfm",
    ".pgm",
    ".pnm",
    ".pns",
    ".ppm",
    ".ps",
    ".psb",
    ".psd",
    ".pxr",
    ".qoi",
    ".rgb",
    ".rgba",
    ".rle",
    ".sgi",
    ".targa",
    ".tga",
    ".vctemplate",
    ".vda",
    ".vectorcraft",
    ".vst",
    ".xbm",
    ".xcf",
];
const ARCHIVE_EXTENSIONS: &[&str] = &[".zip", ".rar", ".7z", ".tar", ".gz"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileType {
    Document,
    Presentation,
    Spreadsheet,
    Image,
    Archive,
    Folder,
    Other,
}

impl FileType {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Document => "document",
            Self::Presentation => "presentation",
            Self::Spreadsheet => "spreadsheet",
            Self::Image => "image",
            Self::Archive => "archive",
            Self::Folder => "folder",
            Self::Other => "other",
        }
    }

    pub const fn category(self) -> Option<Category> {
        match self {
            Self::Document => Some(Category::Document),
            Self::Presentation => Some(Category::Presentation),
            Self::Spreadsheet => Some(Category::Spreadsheet),
            Self::Image => Some(Category::Image),
            _ => None,
        }
    }

    pub fn from_path(path: &Path, is_file: bool) -> Self {
        if !is_file {
            return Self::Folder;
        }
        let Some(suffix) = extension(path) else {
            return Self::Other;
        };
        let format = Format::from_extension(suffix);
        for (kind, extra) in [
            (Self::Document, DOCUMENT_EXTRA),
            (Self::Presentation, PRESENTATION_EXTRA),
            (Self::Spreadsheet, SPREADSHEET_EXTRA),
            (Self::Image, IMAGE_EXTRA),
            (Self::Archive, ARCHIVE_EXTENSIONS),
        ] {
            if extra.iter().any(|e| e.eq_ignore_ascii_case(suffix))
                || kind
                    .category()
                    .is_some_and(|c| format.is_some_and(|f| c.sources().contains(&f)))
            {
                return kind;
            }
        }
        Self::Other
    }
}

static KNOWN_EXTENSIONS: LazyLock<BTreeSet<&'static str>> = LazyLock::new(|| {
    Format::ALL
        .iter()
        .flat_map(|format| format.extensions().iter().copied())
        .chain(
            [
                DOCUMENT_EXTRA,
                PRESENTATION_EXTRA,
                SPREADSHEET_EXTRA,
                IMAGE_EXTRA,
                ARCHIVE_EXTENSIONS,
            ]
            .into_iter()
            .flatten()
            .copied(),
        )
        .collect()
});

pub fn known_extensions() -> BTreeSet<&'static str> {
    KNOWN_EXTENSIONS.clone()
}

/// Проверяет расширение с точкой без учёта регистра ASCII.
pub fn is_known_extension(suffix: &str) -> bool {
    KNOWN_EXTENSIONS.contains(ascii_lowercase(suffix).as_ref())
}

pub fn file_dialog_filter() -> String {
    fn patterns(extensions: impl IntoIterator<Item = &'static str>) -> String {
        extensions
            .into_iter()
            .map(|ext| format!("*{ext}"))
            .collect::<Vec<_>>()
            .join(" ")
    }
    let mut groups = vec![format!(
        "Поддерживаемые файлы ({})",
        patterns(known_extensions())
    )];
    groups.extend(
        Category::ALL
            .into_iter()
            .map(|c| format!("{} ({})", c.label(), patterns(c.extensions()))),
    );
    groups.join(";;")
}

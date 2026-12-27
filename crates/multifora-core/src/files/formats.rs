//! Реестр расширений и публичный интерфейс правил форматов.

use std::{borrow::Cow, collections::HashMap, path::Path, sync::LazyLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    Ppt,
    Pptx,
    Doc,
    Docx,
    Pdf,
    Odt,
    Rtf,
    Txt,
    Html,
    Md,
    Xls,
    Xlsx,
    Xlsm,
    Ods,
    Csv,
    Tsv,
    Jpg,
    Jpeg,
    Png,
    Webp,
    Bmp,
    Tiff,
    Gif,
    Ico,
    Svg,
    Svgz,
    Ai,
    Eps,
    Dxf,
    Emf,
    Wmf,
    Heic,
    Heif,
}

impl Format {
    pub const ALL: [Self; 33] = [
        Self::Ppt,
        Self::Pptx,
        Self::Doc,
        Self::Docx,
        Self::Pdf,
        Self::Odt,
        Self::Rtf,
        Self::Txt,
        Self::Html,
        Self::Md,
        Self::Xls,
        Self::Xlsx,
        Self::Xlsm,
        Self::Ods,
        Self::Csv,
        Self::Tsv,
        Self::Jpg,
        Self::Jpeg,
        Self::Png,
        Self::Webp,
        Self::Bmp,
        Self::Tiff,
        Self::Gif,
        Self::Ico,
        Self::Svg,
        Self::Svgz,
        Self::Ai,
        Self::Eps,
        Self::Dxf,
        Self::Emf,
        Self::Wmf,
        Self::Heic,
        Self::Heif,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Ppt => "PPT",
            Self::Pptx => "PPTX",
            Self::Doc => "DOC",
            Self::Docx => "DOCX",
            Self::Pdf => "PDF",
            Self::Odt => "ODT",
            Self::Rtf => "RTF",
            Self::Txt => "TXT",
            Self::Html => "HTML",
            Self::Md => "MD",
            Self::Xls => "XLS",
            Self::Xlsx => "XLSX",
            Self::Xlsm => "XLSM",
            Self::Ods => "ODS",
            Self::Csv => "CSV",
            Self::Tsv => "TSV",
            Self::Jpg => "JPG",
            Self::Jpeg => "JPEG",
            Self::Png => "PNG",
            Self::Webp => "WEBP",
            Self::Bmp => "BMP",
            Self::Tiff => "TIFF",
            Self::Gif => "GIF",
            Self::Ico => "ICO",
            Self::Svg => "SVG",
            Self::Svgz => "SVGZ",
            Self::Ai => "AI",
            Self::Eps => "EPS",
            Self::Dxf => "DXF",
            Self::Emf => "EMF",
            Self::Wmf => "WMF",
            Self::Heic => "HEIC",
            Self::Heif => "HEIF",
        }
    }

    pub const fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Ppt => &[".ppt"],
            Self::Pptx => &[".pptx"],
            Self::Doc => &[".doc"],
            Self::Docx => &[".docx"],
            Self::Pdf => &[".pdf"],
            Self::Odt => &[".odt"],
            Self::Rtf => &[".rtf"],
            Self::Txt => &[".txt"],
            Self::Html => &[".html", ".htm"],
            Self::Md => &[".md"],
            Self::Xls => &[".xls"],
            Self::Xlsx => &[".xlsx"],
            Self::Xlsm => &[".xlsm"],
            Self::Ods => &[".ods"],
            Self::Csv => &[".csv"],
            Self::Tsv => &[".tsv"],
            Self::Jpg => &[".jpg", ".jpe"],
            Self::Jpeg => &[".jpeg", ".jfif"],
            Self::Png => &[".png"],
            Self::Webp => &[".webp"],
            Self::Bmp => &[".bmp", ".dib"],
            Self::Tiff => &[".tif", ".tiff"],
            Self::Gif => &[".gif"],
            Self::Ico => &[".ico"],
            Self::Svg => &[".svg"],
            Self::Svgz => &[".svgz"],
            Self::Ai => &[".ai"],
            Self::Eps => &[".eps", ".epsf"],
            Self::Dxf => &[".dxf"],
            Self::Emf => &[".emf"],
            Self::Wmf => &[".wmf"],
            Self::Heic => &[".heic"],
            Self::Heif => &[".heif", ".hif"],
        }
    }

    /// Поиск суффиксов удаляет пробелы по краям метки и учитывает регистр.
    pub fn from_label(label: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.label() == label.trim())
    }

    pub const fn suffix(self) -> &'static str {
        match self {
            Self::Tiff => ".tiff",
            _ => self.extensions()[0],
        }
    }

    pub fn from_path(path: &Path) -> Option<Self> {
        Self::from_extension(extension(path)?)
    }

    fn from_extension(suffix: &str) -> Option<Self> {
        FORMATS_BY_EXTENSION
            .get(ascii_lowercase(suffix).as_ref())
            .copied()
    }

    pub fn matches_path(self, path: &Path) -> bool {
        Self::from_path(path) == Some(self)
    }
}

static FORMATS_BY_EXTENSION: LazyLock<HashMap<&'static str, Format>> = LazyLock::new(|| {
    let mut formats = HashMap::new();
    for format in Format::ALL {
        for &suffix in format.extensions() {
            formats.entry(suffix).or_insert(format);
        }
    }
    formats
});

fn ascii_lowercase(value: &str) -> Cow<'_, str> {
    if value.bytes().any(|byte| byte.is_ascii_uppercase()) {
        Cow::Owned(value.to_ascii_lowercase())
    } else {
        Cow::Borrowed(value)
    }
}

/// Возвращает расширение с точкой. Начальные точки считаются частью имени.
/// Разделители ASCII ищутся в исходном представлении пути, без преобразования в Unicode.
/// Завершающий разделитель каталога исключает трактовку пути как имени файла.
pub fn extension(path: &Path) -> Option<&str> {
    let bytes = path.as_os_str().as_encoded_bytes();
    let name = bytes
        .rsplit(|b| *b == b'/' || (cfg!(windows) && *b == b'\\'))
        .next()?;
    let dot = name.iter().rposition(|b| *b == b'.')?;
    if name[..dot].iter().all(|b| *b == b'.') {
        return None;
    }
    std::str::from_utf8(&name[dot..]).ok()
}

pub fn suffix_for_format(label: &str) -> &'static str {
    Format::from_label(label).map_or("", Format::suffix)
}

pub fn matches_format(path: &Path, label: &str) -> bool {
    Format::from_label(label).is_some_and(|format| format.matches_path(path))
}

mod classification;
mod routing;

pub use classification::{file_dialog_filter, is_known_extension, known_extensions, FileType};
pub use routing::{
    route, route_for_path, supports_image_quality, supports_merge, Category, CompressionKind,
    Engine, Route, RouteOperation,
};

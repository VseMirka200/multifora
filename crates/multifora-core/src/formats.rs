//! Format registry and Craft routing ported from app/domain and the conversion UI.

use std::{collections::BTreeSet, path::Path};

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
    pub const ALL: [Self; 32] = [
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

    /// The original suffix lookup trims the label but does not uppercase it.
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
        let suffix = extension(path)?;
        Self::ALL.into_iter().find(|f| {
            f.extensions()
                .iter()
                .any(|e| e.eq_ignore_ascii_case(suffix))
        })
    }

    pub fn matches_path(self, path: &Path) -> bool {
        Self::from_path(path) == Some(self)
    }
}

/// The suffix including its separating dot. Leading dots are part of the name.
/// Inspect only ASCII delimiters in the platform's encoded path; never lossy-convert
/// the whole path. This also avoids treating a trailing directory separator as a file.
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

const DOCUMENT_INPUTS: &[Format] = &[
    Format::Doc,
    Format::Docx,
    Format::Odt,
    Format::Rtf,
    Format::Html,
    Format::Md,
    Format::Txt,
    Format::Pdf,
];
const DOCUMENT_TARGETS: &[Format] = &[
    Format::Docx,
    Format::Odt,
    Format::Rtf,
    Format::Html,
    Format::Md,
    Format::Txt,
    Format::Pdf,
    Format::Png,
    Format::Svg,
    Format::Jpg,
    Format::Jpeg,
    Format::Tiff,
    Format::Webp,
    Format::Bmp,
];
const WORD_INPUTS: &[Format] = &[
    Format::Doc,
    Format::Docx,
    Format::Odt,
    Format::Rtf,
    Format::Html,
    Format::Md,
    Format::Txt,
];
const WORD_OUTPUTS: &[Format] = &[
    Format::Docx,
    Format::Odt,
    Format::Rtf,
    Format::Html,
    Format::Md,
    Format::Txt,
    Format::Pdf,
    Format::Png,
];
const DECK_INPUTS: &[Format] = &[Format::Ppt, Format::Pptx];
const DECK_OUTPUTS: &[Format] = &[
    Format::Pptx,
    Format::Pdf,
    Format::Png,
    Format::Jpg,
    Format::Jpeg,
];
const GRID_INPUTS: &[Format] = &[
    Format::Xls,
    Format::Xlsx,
    Format::Xlsm,
    Format::Ods,
    Format::Csv,
    Format::Tsv,
    Format::Html,
];
const GRID_OUTPUTS: &[Format] = &[
    Format::Xlsx,
    Format::Csv,
    Format::Tsv,
    Format::Html,
    Format::Pdf,
];
const PHOTO_INPUTS: &[Format] = &[
    Format::Jpg,
    Format::Jpeg,
    Format::Png,
    Format::Webp,
    Format::Bmp,
    Format::Tiff,
    Format::Gif,
    Format::Heic,
    Format::Heif,
];
const PHOTO_OUTPUTS: &[Format] = &[
    Format::Jpg,
    Format::Jpeg,
    Format::Png,
    Format::Webp,
    Format::Bmp,
    Format::Tiff,
    Format::Gif,
    Format::Pdf,
];
const VECTOR_FORMATS: &[Format] = &[
    Format::Svg,
    Format::Svgz,
    Format::Ai,
    Format::Eps,
    Format::Dxf,
    Format::Emf,
    Format::Wmf,
];
const IMAGE_INPUTS: &[Format] = &[
    Format::Jpg,
    Format::Jpeg,
    Format::Png,
    Format::Webp,
    Format::Bmp,
    Format::Tiff,
    Format::Gif,
    Format::Heic,
    Format::Heif,
    Format::Svg,
    Format::Svgz,
    Format::Ai,
    Format::Eps,
    Format::Dxf,
    Format::Emf,
    Format::Wmf,
];
const IMAGE_TARGETS: &[Format] = &[
    Format::Jpg,
    Format::Jpeg,
    Format::Png,
    Format::Webp,
    Format::Bmp,
    Format::Tiff,
    Format::Gif,
    Format::Pdf,
    Format::Svg,
    Format::Svgz,
    Format::Ai,
    Format::Eps,
    Format::Dxf,
    Format::Emf,
    Format::Wmf,
];
const PDF_IMAGE_OUTPUTS: &[Format] = &[
    Format::Png,
    Format::Jpg,
    Format::Jpeg,
    Format::Tiff,
    Format::Webp,
    Format::Bmp,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    Document,
    Image,
    Presentation,
    Spreadsheet,
}

impl Category {
    pub const ALL: [Self; 4] = [
        Self::Document,
        Self::Image,
        Self::Presentation,
        Self::Spreadsheet,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Document => "auto_document",
            Self::Image => "auto_image",
            Self::Presentation => "presentation",
            Self::Spreadsheet => "spreadsheet",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Document => "Документы",
            Self::Image => "Изображения",
            Self::Presentation => "Презентации",
            Self::Spreadsheet => "Таблицы",
        }
    }

    pub fn from_label(label: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.label() == label.trim())
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.id() == id)
    }

    pub const fn sources(self) -> &'static [Format] {
        match self {
            Self::Document => DOCUMENT_INPUTS,
            Self::Image => IMAGE_INPUTS,
            Self::Presentation => DECK_INPUTS,
            Self::Spreadsheet => GRID_INPUTS,
        }
    }

    pub const fn targets(self) -> &'static [Format] {
        match self {
            Self::Document => DOCUMENT_TARGETS,
            Self::Image => IMAGE_TARGETS,
            Self::Presentation => DECK_OUTPUTS,
            Self::Spreadsheet => GRID_OUTPUTS,
        }
    }

    pub fn compatible_targets(self, source: Format) -> Vec<Format> {
        if !self.sources().contains(&source) {
            return Vec::new();
        }
        self.targets()
            .iter()
            .copied()
            .filter(|target| route(source, *target, Some(self)).is_some())
            .collect()
    }

    pub fn extensions(self) -> impl Iterator<Item = &'static str> {
        self.sources()
            .iter()
            .flat_map(|format| format.extensions().iter().copied())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Engine {
    PdfCraft,
    WordCraft,
    DeckCraft,
    GridCraft,
    PhotoCraft,
    VectorCraft,
}

impl Engine {
    pub const fn id(self) -> &'static str {
        match self {
            Self::PdfCraft => "pdfcraft",
            Self::WordCraft => "wordcraft",
            Self::DeckCraft => "deckcraft",
            Self::GridCraft => "gridcraft",
            Self::PhotoCraft => "photocraft",
            Self::VectorCraft => "vectorcraft",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RouteOperation {
    Convert,
    RenderPages,
    Text,
}

impl RouteOperation {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Convert => "convert",
            Self::RenderPages => "render_pages",
            Self::Text => "text",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Route {
    pub engine: Engine,
    pub operation: RouteOperation,
}

impl Route {
    const fn new(engine: Engine, operation: RouteOperation) -> Self {
        Self { engine, operation }
    }

    const fn convert(engine: Engine) -> Self {
        Self::new(engine, RouteOperation::Convert)
    }

    const fn render(engine: Engine) -> Self {
        Self::new(engine, RouteOperation::RenderPages)
    }
}

/// Preserve routing precedence, especially HTML's document/spreadsheet overlap.
pub fn route(source: Format, target: Format, category: Option<Category>) -> Option<Route> {
    use Category::*;
    use Engine::*;
    use Format::*;

    if source == target || matches!((source, target), (Jpg, Jpeg) | (Jpeg, Jpg)) {
        return None;
    }

    if matches!(category, None | Some(Spreadsheet))
        && GRID_INPUTS.contains(&source)
        && GRID_OUTPUTS.contains(&target)
        && (category == Some(Spreadsheet)
            || !WORD_INPUTS.contains(&source)
            || !WORD_OUTPUTS.contains(&target))
    {
        return Some(Route::convert(GridCraft));
    }

    if matches!(category, None | Some(Presentation))
        && DECK_INPUTS.contains(&source)
        && DECK_OUTPUTS.contains(&target)
    {
        return Some(if target == Png {
            Route::render(DeckCraft)
        } else {
            Route::convert(DeckCraft)
        });
    }

    if matches!(category, None | Some(Document)) {
        if source == Pdf {
            match target {
                Docx => return Some(Route::convert(PdfCraft)),
                Svg => return Some(Route::render(VectorCraft)),
                Txt => return Some(Route::new(PdfCraft, RouteOperation::Text)),
                _ if PDF_IMAGE_OUTPUTS.contains(&target) => {
                    return Some(Route::render(PdfCraft));
                }
                _ => {}
            }
        }
        if WORD_INPUTS.contains(&source) && WORD_OUTPUTS.contains(&target) {
            return Some(if target == Png {
                Route::render(WordCraft)
            } else {
                Route::convert(WordCraft)
            });
        }
    }

    if matches!(category, None | Some(Image)) {
        if (source == Svg && (VECTOR_FORMATS.contains(&target) || PHOTO_OUTPUTS.contains(&target)))
            || (VECTOR_FORMATS.contains(&source) && target == Svg)
        {
            return Some(Route::convert(VectorCraft));
        }
        if PHOTO_INPUTS.contains(&source) && PHOTO_OUTPUTS.contains(&target) {
            return Some(Route::convert(PhotoCraft));
        }
    }
    None
}

pub fn route_for_path(path: &Path, target: Format, category: Option<Category>) -> Option<Route> {
    route(Format::from_path(path)?, target, category)
}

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
        let format = Format::from_path(path);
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

pub fn known_extensions() -> BTreeSet<&'static str> {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompressionKind {
    Image,
    Pdf,
}

pub fn supports_image_quality(path: &Path) -> bool {
    matches!(
        Format::from_path(path),
        Some(Format::Jpg | Format::Jpeg | Format::Webp)
    )
}

impl CompressionKind {
    pub fn supports(self, path: &Path) -> bool {
        match self {
            Self::Pdf => Format::Pdf.matches_path(path),
            Self::Image => {
                supports_image_quality(path)
                    || matches!(Format::from_path(path), Some(Format::Png | Format::Tiff))
            }
        }
    }
}

pub fn supports_merge(path: &Path) -> bool {
    matches!(Format::from_path(path), Some(Format::Pdf | Format::Docx))
}

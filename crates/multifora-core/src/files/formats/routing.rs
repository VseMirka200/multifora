//! Категории конвертации, маршруты ArtCraft и поддержка операций.

use super::Format;
use std::path::Path;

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
    Format::Ico,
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
    Format::Ico,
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
    Format::Ico,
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
    Format::Ico,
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

/// Порядок проверок важен для HTML, который входит в две категории.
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
        if (source, target) == (Svg, Ico) {
            return Some(Route::convert(PhotoCraft));
        }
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
        let format = Format::from_path(path);
        match self {
            Self::Pdf => format == Some(Format::Pdf),
            Self::Image => matches!(
                format,
                Some(Format::Jpg | Format::Jpeg | Format::Webp | Format::Png | Format::Tiff)
            ),
        }
    }
}

pub fn supports_merge(path: &Path) -> bool {
    matches!(Format::from_path(path), Some(Format::Pdf | Format::Docx))
}

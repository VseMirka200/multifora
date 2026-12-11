use std::path::Path;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Family {
    Document,
    Spreadsheet,
    Presentation,
    Image,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Engine {
    Pdf,
    Word,
    Grid,
    Deck,
    Photo,
    Vector,
}

impl Engine {
    pub const ALL: [Self; 6] = [
        Self::Pdf,
        Self::Word,
        Self::Grid,
        Self::Deck,
        Self::Photo,
        Self::Vector,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Pdf => "pdfcraft",
            Self::Word => "wordcraft",
            Self::Grid => "gridcraft",
            Self::Deck => "deckcraft",
            Self::Photo => "photocraft",
            Self::Vector => "vectorcraft",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Route {
    Convert(Engine),
    Pages(Engine),
    Text,
}

const FORMATS: &[(&str, &[&str])] = &[
    ("PPT", &["ppt"]),
    ("PPTX", &["pptx"]),
    ("DOC", &["doc"]),
    ("DOCX", &["docx"]),
    ("PDF", &["pdf"]),
    ("ODT", &["odt"]),
    ("RTF", &["rtf"]),
    ("TXT", &["txt"]),
    ("HTML", &["html", "htm"]),
    ("MD", &["md"]),
    ("XLS", &["xls"]),
    ("XLSX", &["xlsx"]),
    ("XLSM", &["xlsm"]),
    ("ODS", &["ods"]),
    ("CSV", &["csv"]),
    ("TSV", &["tsv"]),
    ("JPG", &["jpg", "jpe"]),
    ("JPEG", &["jpeg", "jfif"]),
    ("PNG", &["png"]),
    ("WEBP", &["webp"]),
    ("BMP", &["bmp", "dib"]),
    ("TIFF", &["tiff", "tif"]),
    ("GIF", &["gif"]),
    ("SVG", &["svg"]),
    ("SVGZ", &["svgz"]),
    ("AI", &["ai"]),
    ("EPS", &["eps", "epsf"]),
    ("DXF", &["dxf"]),
    ("EMF", &["emf"]),
    ("WMF", &["wmf"]),
    ("HEIC", &["heic"]),
    ("HEIF", &["heif", "hif"]),
];
const WORD_INPUT: &[&str] = &["DOC", "DOCX", "ODT", "RTF", "HTML", "MD", "TXT"];
const WORD_OUTPUT: &[&str] = &["DOCX", "ODT", "RTF", "HTML", "MD", "TXT", "PDF", "PNG"];
const GRID_INPUT: &[&str] = &["XLS", "XLSX", "XLSM", "ODS", "CSV", "TSV", "HTML"];
const GRID_OUTPUT: &[&str] = &["XLSX", "CSV", "TSV", "HTML", "PDF"];
const DECK_INPUT: &[&str] = &["PPT", "PPTX"];
const DECK_OUTPUT: &[&str] = &["PPTX", "PDF", "PNG", "JPG", "JPEG"];
const PHOTO: &[&str] = &["JPG", "JPEG", "PNG", "WEBP", "BMP", "TIFF", "GIF"];
const VECTOR: &[&str] = &["SVG", "SVGZ", "AI", "EPS", "DXF", "EMF", "WMF"];
const PDF_IMAGES: &[&str] = &["PNG", "JPG", "JPEG", "TIFF", "WEBP", "BMP"];

pub fn for_path(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?;
    FORMATS.iter().find_map(|&(format, suffixes)| {
        suffixes
            .iter()
            .any(|suffix| suffix.eq_ignore_ascii_case(extension))
            .then_some(format)
    })
}

pub fn extension(format: &str) -> Option<&'static str> {
    FORMATS
        .iter()
        .find_map(|&(label, suffixes)| label.eq_ignore_ascii_case(format).then_some(suffixes[0]))
}

pub fn targets<'a>(
    source: &'a str,
    family: Option<Family>,
) -> impl Iterator<Item = &'static str> + 'a {
    FORMATS
        .iter()
        .map(|(format, _)| *format)
        .filter(move |target| route(source, target, family).is_some())
}

pub fn route(source: &str, target: &str, family: Option<Family>) -> Option<Route> {
    use Engine::*;
    use Route::{Convert, Pages, Text};
    let source = source.to_ascii_uppercase();
    let target = target.to_ascii_uppercase();
    let (source, target) = (source.as_str(), target.as_str());
    if source == target || matches!((source, target), ("JPG", "JPEG") | ("JPEG", "JPG")) {
        return None;
    }
    let allowed = |category| family.is_none_or(|value| value == category);
    let word = WORD_INPUT.contains(&source) && WORD_OUTPUT.contains(&target);
    if allowed(Family::Spreadsheet)
        && GRID_INPUT.contains(&source)
        && GRID_OUTPUT.contains(&target)
        && (family == Some(Family::Spreadsheet) || !word)
    {
        return Some(Convert(Grid));
    }
    if allowed(Family::Presentation)
        && DECK_INPUT.contains(&source)
        && DECK_OUTPUT.contains(&target)
    {
        return Some(if target == "PNG" {
            Pages(Deck)
        } else {
            Convert(Deck)
        });
    }
    if allowed(Family::Document) {
        if source == "PDF" {
            return match target {
                "DOCX" => Some(Convert(Pdf)),
                "SVG" => Some(Pages(Vector)),
                "TXT" => Some(Text),
                _ if PDF_IMAGES.contains(&target) => Some(Pages(Pdf)),
                _ => None,
            };
        }
        if word {
            return Some(if target == "PNG" {
                Pages(Word)
            } else {
                Convert(Word)
            });
        }
    }
    if allowed(Family::Image) {
        let photo_target = PHOTO.contains(&target) || target == "PDF";
        if (source == "SVG" && (VECTOR.contains(&target) || photo_target))
            || (VECTOR.contains(&source) && target == "SVG")
        {
            return Some(Convert(Vector));
        }
        if (PHOTO.contains(&source) || matches!(source, "HEIC" | "HEIF")) && photo_target {
            return Some(Convert(Photo));
        }
    }
    None
}

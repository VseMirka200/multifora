"""Поддерживаемые форматы конвертации и команды движков Craft для каждой пары."""

from dataclasses import dataclass

from app.domain.conversion_formats import FORMAT_EXTENSIONS, format_for_path

WORD_INPUTS = ("DOC", "DOCX", "ODT", "RTF", "HTML", "MD", "TXT")
WORD_OUTPUTS = (*WORD_INPUTS[1:], "PDF", "PNG")
DECK_INPUTS = ("PPT", "PPTX")
DECK_OUTPUTS = ("PPTX", "PDF", "PNG", "JPG", "JPEG")
GRID_INPUTS = ("XLS", "XLSX", "XLSM", "ODS", "CSV", "TSV", "HTML")
GRID_OUTPUTS = ("XLSX", "CSV", "TSV", "HTML", "PDF")
PHOTO_COMMON = ("JPG", "JPEG", "PNG", "WEBP", "BMP", "TIFF", "GIF")
PHOTO_INPUTS = (*PHOTO_COMMON, "HEIC", "HEIF")
PHOTO_OUTPUTS = (*PHOTO_COMMON, "PDF")
PDF_IMAGE_OUTPUTS = ("PNG", "JPG", "JPEG", "TIFF", "WEBP", "BMP")
PDF_OUTPUTS = (*PDF_IMAGE_OUTPUTS, "TXT", "DOCX")
PDF_PHOTO_OUTPUTS = frozenset({".webp", ".bmp"})
JPEG_EXTENSIONS = frozenset((*FORMAT_EXTENSIONS["JPG"], *FORMAT_EXTENSIONS["JPEG"]))
IMAGE_QUALITY_EXTENSIONS = JPEG_EXTENSIONS | {".webp"}
IMAGE_COMPRESSION_EXTENSIONS = IMAGE_QUALITY_EXTENSIONS | {".png", *FORMAT_EXTENSIONS["TIFF"]}
COMPRESSION_EXTENSIONS = {
    "image": IMAGE_COMPRESSION_EXTENSIONS,
    "pdf": frozenset({".pdf"}),
}
MERGE_EXTENSIONS = frozenset({".pdf", ".docx"})

SOURCES = {
    "auto_document": (*WORD_INPUTS, "PDF"),
    "presentation": DECK_INPUTS,
    "spreadsheet": GRID_INPUTS,
    "auto_image": PHOTO_INPUTS,
}
TARGETS = {
    "auto_document": tuple(dict.fromkeys((*WORD_OUTPUTS, *PDF_OUTPUTS))),
    "presentation": DECK_OUTPUTS,
    "spreadsheet": GRID_OUTPUTS,
    "auto_image": PHOTO_OUTPUTS,
}


@dataclass(frozen=True)
class Route:
    engine: str
    operation: str = "convert"


def route(source: str, target: str, conversion_type: str | None = None) -> Route | None:
    source, target = source.upper(), target.upper()
    if source == target or {source, target} == {"JPG", "JPEG"}:
        return None
    if (
        conversion_type in (None, "spreadsheet")
        and source in GRID_INPUTS
        and target in GRID_OUTPUTS
        and (conversion_type == "spreadsheet" or source not in WORD_INPUTS or target not in WORD_OUTPUTS)
    ):
        return Route("gridcraft")
    if conversion_type in (None, "presentation") and source in DECK_INPUTS and target in DECK_OUTPUTS:
        return Route("deckcraft", "render_pages" if target == "PNG" else "convert")
    if conversion_type in (None, "auto_document"):
        if source == "PDF":
            if target == "DOCX":
                return Route("pdfcraft", "export_docx")
            if target in PDF_IMAGE_OUTPUTS:
                return Route("pdfcraft", "render_pages")
            if target == "TXT":
                return Route("pdfcraft", "text")
        if source in WORD_INPUTS and target in WORD_OUTPUTS:
            return Route("wordcraft", "render_pages" if target == "PNG" else "convert")
    if conversion_type in (None, "auto_image") and source in PHOTO_INPUTS and target in PHOTO_OUTPUTS:
        return Route("photocraft")
    return None


def route_for_path(path: str, target: str, conversion_type: str | None = None) -> Route | None:
    source = format_for_path(path)
    return route(source, target, conversion_type) if source else None

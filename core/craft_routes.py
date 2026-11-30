"""Маршруты конвертации, поддерживаемые закреплёнными версиями Craft CLI."""

from dataclasses import dataclass

from core.conversion_formats import FORMAT_EXTENSIONS, format_for_path

WORD_INPUTS = ("DOC", "DOCX", "ODT", "RTF", "HTML", "MD", "TEX", "TXT", "JSON", "XML")
WORD_OUTPUTS = (*WORD_INPUTS[1:], "PDF", "PNG")
DECK_INPUTS = ("PPT", "PPTX", "POT", "POTX", "PPS", "PPSX", "DECKCRAFT")
DECK_OUTPUTS = ("PPTX", "POTX", "PPSX", "DECKCRAFT", "PDF", "PNG", "JPG", "JPEG", "GIF", "TXT", "MD", "RTF")
GRID_INPUTS = ("XLS", "XLSX", "XLSM", "XLSB", "ODS", "CSV", "TSV", "HTML", "JSON")
GRID_OUTPUTS = ("XLSX", "CSV", "TSV", "HTML", "PDF", "JSON")
PHOTO_COMMON = (
    "JPG", "JPEG", "PNG", "WEBP", "BMP", "TIFF", "GIF", "ICO", "TGA", "QOI", "PNM", "PSD", "PSB", "ORA", "PCRAFT",
    "DDS", "EXR", "HDR", "FITS", "DPX", "CIN", "IFF",
)
PHOTO_INPUTS = (
    *PHOTO_COMMON, "PPM", "PGM", "PBM", "PAM", "PFM", "XCF", "KRA", "PDN", "HEIC", "HEIF", "SVG",
    "AF", "AFDESIGN", "AFPHOTO", "AFPUB",
)
# PhotoCraft выбирает разновидность Netpbm по данным, поэтому предлагаем общий выход PNM.
PHOTO_OUTPUTS = (*PHOTO_COMMON, "JXL", "PDF")
VECTOR_INPUTS = (
    "VECTORCRAFT", "DRAWCRAFT", "SVG", "SVGZ", "AI", "AIT", "EPS", "DXF", "EMF", "WMF", "VCTEMPLATE",
    "AF", "AFDESIGN", "AFPUB", "PNG", "PNS", "JPG", "JPEG", "GIF", "WEBP", "TIFF", "BMP", "RLE", "TGA", "PCX",
    "PXR", "JP2", "HEIC", "HEIF", "PSD", "PDD", "PSB", "JXL",
)
VECTOR_OUTPUTS = (
    "VECTORCRAFT", "SVG", "SVGZ", "PDF", "AI", "AIT", "PNG", "JPG", "JPEG", "GIF", "WEBP", "TIFF", "BMP",
    "VCTEMPLATE", "TXT", "DXF", "EPS", "EMF", "WMF", "TGA", "PSD",
)
PDF_IMAGE_OUTPUTS = ("PNG", "JPG", "JPEG", "TIFF", "PAM", "WEBP", "BMP")
PDF_OUTPUTS = tuple(dict.fromkeys((*PDF_IMAGE_OUTPUTS, *VECTOR_OUTPUTS)))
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
    "auto_image": tuple(dict.fromkeys((*PHOTO_INPUTS, *VECTOR_INPUTS))),
}
TARGETS = {
    "auto_document": tuple(dict.fromkeys((*WORD_OUTPUTS, *PDF_OUTPUTS))),
    "presentation": DECK_OUTPUTS,
    "spreadsheet": GRID_OUTPUTS,
    "auto_image": tuple(dict.fromkeys((*PHOTO_OUTPUTS, *VECTOR_OUTPUTS))),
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
        conversion_type in (None, "spreadsheet") and source in GRID_INPUTS and target in GRID_OUTPUTS
        and (conversion_type == "spreadsheet" or source not in WORD_INPUTS or target not in WORD_OUTPUTS)
    ):
        return Route("gridcraft")
    if conversion_type in (None, "presentation") and source in DECK_INPUTS and target in DECK_OUTPUTS:
        return Route("deckcraft", "render_pages" if target == "PNG" else "convert")
    if conversion_type in (None, "auto_document"):
        if source == "PDF":
            if target in PDF_IMAGE_OUTPUTS:
                return Route("pdfcraft", "render_pages")
            if target == "TXT":
                return Route("pdfcraft", "text")
            if target in VECTOR_OUTPUTS:
                return Route("vectorcraft")
        if source in WORD_INPUTS and target in WORD_OUTPUTS:
            return Route("wordcraft", "render_pages" if target == "PNG" else "convert")
    if conversion_type in (None, "auto_image"):
        native_vector = source not in PHOTO_INPUTS or source == "SVG"
        if native_vector and source in VECTOR_INPUTS and target in VECTOR_OUTPUTS:
            return Route("vectorcraft")
        if source in PHOTO_INPUTS and target in PHOTO_OUTPUTS:
            return Route("photocraft")
        if source in VECTOR_INPUTS and target in VECTOR_OUTPUTS:
            return Route("vectorcraft")
    return None


def route_for_path(path: str, target: str, conversion_type: str | None = None) -> Route | None:
    source = format_for_path(path)
    return route(source, target, conversion_type) if source else None

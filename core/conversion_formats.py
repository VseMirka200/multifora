"""Форматы файлов и маршруты, доступные движкам обработки."""

import os

FORMAT_EXTENSIONS: dict[str, tuple[str, ...]] = {
    "PPT": (".ppt",),
    "PPTX": (".pptx",),
    "ODP": (".odp",),
    "DOC": (".doc",),
    "DOCX": (".docx",),
    "PDF": (".pdf",),
    "ODT": (".odt",),
    "RTF": (".rtf",),
    "TXT": (".txt",),
    "HTML": (".html", ".htm"),
    "JPG": (".jpg", ".jpe"),
    "JPEG": (".jpeg", ".jfif"),
    "PNG": (".png",),
    "WEBP": (".webp",),
    "BMP": (".bmp", ".dib"),
    "TIFF": (".tif", ".tiff"),
    "GIF": (".gif",),
    "ICO": (".ico",),
    "TGA": (".tga", ".targa", ".vda", ".icb", ".vst"),
    "PCX": (".pcx",),
    "JP2": (".jp2", ".j2k", ".j2c", ".jpf", ".jpx", ".jpc"),
    "QOI": (".qoi",),
    "DDS": (".dds",),
    "EPS": (".eps", ".epsf", ".ps"),
    "ICNS": (".icns",),
    "XBM": (".xbm",),
    "SGI": (".sgi", ".rgb", ".rgba", ".bw"),
    "PPM": (".ppm",),
    "PGM": (".pgm",),
    "PBM": (".pbm",),
    "AVIF": (".avif",),
    "HEIC": (".heic",),
    "HEIF": (".heif", ".hif"),
    "SVG": (".svg",),
    "PSD": (".psd",),
    "FITS": (".fits", ".fit", ".fts"),
    "IFF": (".iff", ".ilbm"),
}

# Дополнительные форматы, которые используют адаптеры Craft.
FORMAT_EXTENSIONS.update({label: ("." + label.lower(),) for label in (
    "MD", "TEX", "XML", "POT", "POTX", "PPS", "PPSX", "DECKCRAFT", "XLS", "XLSX", "XLSM", "XLSB", "ODS",
    "CSV", "TSV", "JSON", "PNM", "PAM", "PFM", "PSB", "PDD", "ORA", "XCF", "KRA", "PDN", "PCRAFT",
    "SVGZ", "AI", "AIT", "VECTORCRAFT", "DRAWCRAFT", "VCTEMPLATE", "DXF", "EMF", "WMF", "PNS", "RLE",
    "PXR", "AF", "AFDESIGN", "AFPHOTO", "AFPUB", "EXR", "HDR", "DPX", "CIN", "JXL",
)})

_CANONICAL_SUFFIXES: dict[str, str] = {
    "JPG": ".jpg",
    "JPEG": ".jpeg",
    "TIFF": ".tiff",
    "HTML": ".html",
    "HEIC": ".heic",
    "HEIF": ".heif",
    "JP2": ".jp2",
}

_EXTENSION_FORMATS = {
    extension: format_label for format_label, extensions in FORMAT_EXTENSIONS.items() for extension in extensions
}


def _normalize_label(value: object) -> str:
    return str(value or "").strip()


def format_for_path(path: str) -> str | None:
    """Определяет формат по расширению пути."""
    extension = os.path.splitext(str(path or ""))[1].lower()
    return _EXTENSION_FORMATS.get(extension)


def suffix_for_format(format_label: str) -> str:
    """Возвращает каноническое расширение выходного файла."""
    label = _normalize_label(format_label)
    if label in _CANONICAL_SUFFIXES:
        return _CANONICAL_SUFFIXES[label]
    extensions = FORMAT_EXTENSIONS.get(label, ())
    return extensions[0] if extensions else ""


def matches_format(path: str, format_label: str) -> bool:
    """Проверяет соответствие расширения пути выбранному формату."""
    extension = os.path.splitext(str(path or ""))[1].lower()
    return extension in FORMAT_EXTENSIONS.get(_normalize_label(format_label), ())

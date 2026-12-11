"""Расширения форматов, доступных для конвертации."""

import os

FORMAT_EXTENSIONS: dict[str, tuple[str, ...]] = {
    "PPT": (".ppt",),
    "PPTX": (".pptx",),
    "DOC": (".doc",),
    "DOCX": (".docx",),
    "PDF": (".pdf",),
    "ODT": (".odt",),
    "RTF": (".rtf",),
    "TXT": (".txt",),
    "HTML": (".html", ".htm"),
    "MD": (".md",),
    "XLS": (".xls",),
    "XLSX": (".xlsx",),
    "XLSM": (".xlsm",),
    "ODS": (".ods",),
    "CSV": (".csv",),
    "TSV": (".tsv",),
    "JPG": (".jpg", ".jpe"),
    "JPEG": (".jpeg", ".jfif"),
    "PNG": (".png",),
    "WEBP": (".webp",),
    "BMP": (".bmp", ".dib"),
    "TIFF": (".tif", ".tiff"),
    "GIF": (".gif",),
    "SVG": (".svg",),
    "SVGZ": (".svgz",),
    "AI": (".ai",),
    "EPS": (".eps", ".epsf"),
    "DXF": (".dxf",),
    "EMF": (".emf",),
    "WMF": (".wmf",),
    "HEIC": (".heic",),
    "HEIF": (".heif", ".hif"),
}

_CANONICAL_SUFFIXES = {"TIFF": ".tiff"}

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
    """Возвращает расширение, которое приложение добавляет к имени результата."""
    label = _normalize_label(format_label)
    if label in _CANONICAL_SUFFIXES:
        return _CANONICAL_SUFFIXES[label]
    extensions = FORMAT_EXTENSIONS.get(label, ())
    return extensions[0] if extensions else ""


def matches_format(path: str, format_label: str) -> bool:
    """Проверяет соответствие расширения пути выбранному формату."""
    extension = os.path.splitext(str(path or ""))[1].lower()
    return extension in FORMAT_EXTENSIONS.get(_normalize_label(format_label), ())

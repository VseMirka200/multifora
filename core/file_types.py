"""Типы файлов, общие для списка файлов и операций."""

from core.conversion_formats import FORMAT_EXTENSIONS
from core.craft_routes import SOURCES, TARGETS


def _extensions(*formats: str) -> tuple[str, ...]:
    return tuple(dict.fromkeys(ext for label in formats for ext in FORMAT_EXTENSIONS[label]))


DOCUMENT_EXTENSIONS = _extensions(*(label for label in SOURCES["auto_document"] if label != "JSON"))
PRESENTATION_EXTENSIONS = _extensions(*SOURCES["presentation"], "ODP")
SPREADSHEET_EXTENSIONS = _extensions(*(label for label in SOURCES["spreadsheet"] if label != "HTML"))
IMAGE_EXTENSIONS = _extensions(
    *SOURCES["auto_image"],
    *(label for label in TARGETS["auto_image"] if label not in {"PDF", "TXT"}),
    "PCX", "ICNS", "XBM", "SGI", "AVIF",
)

FILE_TYPE_EXTENSIONS = {
    "document": frozenset(DOCUMENT_EXTENSIONS),
    "presentation": frozenset(PRESENTATION_EXTENSIONS),
    "spreadsheet": frozenset(SPREADSHEET_EXTENSIONS),
    "image": frozenset(IMAGE_EXTENSIONS),
    "archive": frozenset((".zip", ".rar", ".7z", ".tar", ".gz")),
}
KNOWN_FILE_EXTENSIONS = frozenset().union(*FILE_TYPE_EXTENSIONS.values())

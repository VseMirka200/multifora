"""Типы файлов для очереди, включая расширения, доступные для переименования."""

from app.domain.conversion_formats import FORMAT_EXTENSIONS
from app.domain.craft_routes import SOURCES


def _extensions(*formats: str) -> tuple[str, ...]:
    return tuple(ext for label in formats for ext in FORMAT_EXTENSIONS[label])


# Очередь по-прежнему принимает ранее доступные форматы для переименования.
DOCUMENT_EXTENSIONS = (*_extensions(*SOURCES["auto_document"]), ".tex", ".xml")
PRESENTATION_EXTENSIONS = (
    *_extensions(*SOURCES["presentation"]),
    ".deckcraft",
    ".odp",
    ".pot",
    ".potx",
    ".pps",
    ".ppsx",
)
SPREADSHEET_EXTENSIONS = (
    *_extensions(*(label for label in SOURCES["spreadsheet"] if label != "HTML")),
    ".json",
    ".xlsb",
)
IMAGE_EXTENSIONS = (
    *_extensions(*SOURCES["auto_image"]),
    ".af",
    ".afdesign",
    ".afphoto",
    ".afpub",
    ".ai",
    ".ait",
    ".avif",
    ".bw",
    ".cin",
    ".dds",
    ".dpx",
    ".drawcraft",
    ".dxf",
    ".emf",
    ".eps",
    ".epsf",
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
    ".svg",
    ".svgz",
    ".targa",
    ".tga",
    ".vctemplate",
    ".vda",
    ".vectorcraft",
    ".vst",
    ".wmf",
    ".xbm",
    ".xcf",
)

FILE_TYPE_EXTENSIONS = {
    "document": frozenset(DOCUMENT_EXTENSIONS),
    "presentation": frozenset(PRESENTATION_EXTENSIONS),
    "spreadsheet": frozenset(SPREADSHEET_EXTENSIONS),
    "image": frozenset(IMAGE_EXTENSIONS),
    "archive": frozenset((".zip", ".rar", ".7z", ".tar", ".gz")),
}
KNOWN_FILE_EXTENSIONS = frozenset().union(*FILE_TYPE_EXTENSIONS.values())

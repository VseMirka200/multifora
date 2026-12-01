"""Единый реестр форматов конвертации документов и изображений.

Входные и выходные форматы разделены намеренно: приложение может читать
формат, но не обязано уметь надёжно сохранять данные обратно в него.
"""

from __future__ import annotations

from collections.abc import Iterable

from app.domain.conversion_formats import FORMAT_EXTENSIONS as FORMAT_EXTENSIONS
from app.domain.conversion_formats import format_for_path as format_for_path
from app.domain.conversion_formats import matches_format as matches_format
from app.domain.conversion_formats import suffix_for_format as suffix_for_format
from app.domain.craft_routes import SOURCES, TARGETS, route
from app.domain.file_types import FILE_TYPE_EXTENSIONS as FILE_TYPE_EXTENSIONS
from app.domain.file_types import KNOWN_FILE_EXTENSIONS as KNOWN_FILE_EXTENSIONS

DOCUMENT_CATEGORY = "Документы"
IMAGE_CATEGORY = "Изображения"
PRESENTATION_CATEGORY = "Презентации"
SPREADSHEET_CATEGORY = "Таблицы"
CONVERSION_CATEGORIES = (DOCUMENT_CATEGORY, IMAGE_CATEGORY, PRESENTATION_CATEGORY, SPREADSHEET_CATEGORY)
CATEGORY_FILE_TYPES = {
    DOCUMENT_CATEGORY: "document",
    IMAGE_CATEGORY: "image",
    PRESENTATION_CATEGORY: "presentation",
    SPREADSHEET_CATEGORY: "spreadsheet",
}
_FILE_TYPE_CATEGORIES = {v: k for k, v in CATEGORY_FILE_TYPES.items()}
CATEGORY_CONVERSION_TYPES = {
    DOCUMENT_CATEGORY: "auto_document",
    IMAGE_CATEGORY: "auto_image",
    PRESENTATION_CATEGORY: "presentation",
    SPREADSHEET_CATEGORY: "spreadsheet",
}
CATEGORY_SOURCE_FORMATS = {category: SOURCES[kind] for category, kind in CATEGORY_CONVERSION_TYPES.items()}
CATEGORY_TARGET_FORMATS = {category: TARGETS[kind] for category, kind in CATEGORY_CONVERSION_TYPES.items()}


def conversion_type_for_formats(category: str, source: str, target: str) -> str:
    return CATEGORY_CONVERSION_TYPES.get(category, "auto_document")


def _normalize_label(value: object) -> str:
    return str(value or "").strip()


def _extensions_for_formats(format_labels: Iterable[str]) -> tuple[str, ...]:
    return tuple(extension for format_label in format_labels for extension in FORMAT_EXTENSIONS.get(format_label, ()))


def source_formats_for_category(category: str) -> list[str]:
    """Возвращает поддерживаемые входные форматы категории."""
    return list(CATEGORY_SOURCE_FORMATS.get(_normalize_label(category), ()))


def target_formats_for_category(category: str) -> list[str]:
    """Возвращает поддерживаемые выходные форматы категории."""
    return list(CATEGORY_TARGET_FORMATS.get(_normalize_label(category), ()))


def compatible_targets_for_source(category: str, source_label: str) -> list[str]:
    """Возвращает доступные цели для выбранного исходного формата."""
    category = _normalize_label(category)
    source_label = _normalize_label(source_label).upper()
    if source_label not in CATEGORY_SOURCE_FORMATS.get(category, ()):
        return []
    kind = CATEGORY_CONVERSION_TYPES[category]
    return [
        target for target in target_formats_for_category(category)
        if route(source_label, target, kind)
    ]


def category_for_file_type(file_type: str) -> str | None:
    """Возвращает категорию конвертации по внутреннему типу файла."""
    return _FILE_TYPE_CATEGORIES.get(_normalize_label(file_type).lower())


def extensions_for_category(category: str) -> tuple[str, ...]:
    """Возвращает все входные расширения категории."""
    formats = CATEGORY_SOURCE_FORMATS.get(_normalize_label(category), ())
    return _extensions_for_formats(formats)


def build_file_dialog_filter() -> str:
    supported = " ".join(f"*{extension}" for extension in sorted(KNOWN_FILE_EXTENSIONS))
    filters = [f"Поддерживаемые файлы ({supported})"]
    for category in CONVERSION_CATEGORIES:
        patterns = " ".join(f"*{extension}" for extension in extensions_for_category(category))
        filters.append(f"{category} ({patterns})")
    return ";;".join(filters)

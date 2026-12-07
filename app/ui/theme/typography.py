"""Единая типографика интерфейса. Размеры заданы в логических пикселях Qt."""

from PySide6.QtCore import Qt
from PySide6.QtGui import QFontMetrics

FONT_FAMILY = "Segoe UI"
MONOSPACE_FAMILY = "Consolas"
REGULAR_WEIGHT = 400
SEMIBOLD_WEIGHT = 600

CAPTION_PX = 13
BODY_PX = 14
SECTION_PX = 16
PAGE_TITLE_PX = 22

APPLICATION_TYPOGRAPHY = f"""
QWidget {{
    font-family: "{FONT_FAMILY}";
    font-size: {BODY_PX}px;
    font-weight: {REGULAR_WEIGHT};
}}
QLabel#dialog_heading, QLabel#about_title, QLabel#result_value {{
    font-size: {PAGE_TITLE_PX}px;
    font-weight: {SEMIBOLD_WEIGHT};
}}
QGroupBox, QLabel#settings_group_heading, QLabel#support_title,
QLabel#merge_pages_header, QLabel#queue_filter_heading {{
    font-size: {SECTION_PX}px;
    font-weight: {SEMIBOLD_WEIGHT};
}}
QLabel#page_description, QLabel#dialog_description, QLabel#settings_description,
QLabel#result_caption, QLabel[sectionHint="true"], QLabel[settingsHint="true"], QStatusBar {{
    font-size: {CAPTION_PX}px;
}}
QLabel#settings_option_label, QLabel#progress_percentage,
QTabBar::tab:selected {{
    font-weight: {SEMIBOLD_WEIGHT};
}}
QLabel[aboutVersionBadge="true"] {{
    font-size: {CAPTION_PX}px;
    font-weight: {SEMIBOLD_WEIGHT};
}}
QPlainTextEdit#diagnostic_text {{
    font-family: "{MONOSPACE_FAMILY}";
    font-size: {CAPTION_PX}px;
}}
"""


def fit_caption(text: str, metrics: QFontMetrics, width: int) -> str:
    """Сокращает подпись по ширине без добавления многоточия."""
    if metrics.horizontalAdvance(text) <= width:
        return text
    shortened = metrics.elidedText(text, Qt.TextElideMode.ElideRight, max(0, width))
    return shortened.removesuffix("…").removesuffix("...")

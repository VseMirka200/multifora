"""Проверяет обычное начертание подписей полей и сохранение начертания заголовков и кнопок."""

import unittest

from PySide6.QtWidgets import QApplication, QLabel, QPlainTextEdit, QWidget

from app.ui.theme.application_styles import APPLICATION_STYLES
from app.ui.theme.control_styles import (
    STANDARD_FORM_LABEL_STYLE,
    build_tab_content_style_block,
)
from app.ui.theme.typography import (
    BODY_PX,
    CAPTION_PX,
    FONT_FAMILY,
    MONOSPACE_FAMILY,
    PAGE_TITLE_PX,
    REGULAR_WEIGHT,
    SECTION_PX,
    SEMIBOLD_WEIGHT,
)


class FieldLabelFontWeightTests(unittest.TestCase):
    def test_font_roles_stay_consistent_between_themes(self):
        self.app = QApplication.instance() or QApplication([])
        window = QWidget()
        roles = (
            (QLabel("Параметр", window), "", FONT_FAMILY, BODY_PX, REGULAR_WEIGHT),
            (QLabel("Пояснение", window), "page_description", FONT_FAMILY, CAPTION_PX, REGULAR_WEIGHT),
            (QLabel("Группа", window), "settings_group_heading", FONT_FAMILY, SECTION_PX, SEMIBOLD_WEIGHT),
            (QLabel("Результат", window), "dialog_heading", FONT_FAMILY, PAGE_TITLE_PX, SEMIBOLD_WEIGHT),
            (QPlainTextEdit(window), "diagnostic_text", MONOSPACE_FAMILY, CAPTION_PX, REGULAR_WEIGHT),
        )
        for widget, name, *_font in roles:
            widget.setObjectName(name)

        for theme in ("light", "dark"):
            window.setStyleSheet(APPLICATION_STYLES[theme])
            for widget, name, family, size, weight in roles:
                with self.subTest(theme=theme, role=name):
                    widget.ensurePolished()
                    font = widget.font()
                    self.assertEqual((font.family(), font.pixelSize(), font.weight()), (family, size, weight))
        window.deleteLater()

    def test_shared_form_labels_are_regular(self):
        self.assertIn("font-weight: 400;", STANDARD_FORM_LABEL_STYLE)

    def test_operation_field_captions_are_regular_in_both_themes(self):
        for theme in ("light", "dark"):
            style = build_tab_content_style_block(theme)
            caption = style.split("QLabel#tab_section_label {", 1)[1].split("}", 1)[0]
            self.assertIn("font-weight: 400;", caption)
            self.assertNotIn("font-weight: 700;", caption)


if __name__ == "__main__":
    unittest.main()

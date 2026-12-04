"""Проверяет шрифты общих полей и карточек параметров в обеих темах."""

import unittest

from PySide6.QtWidgets import QApplication, QFrame, QLabel, QLineEdit, QPlainTextEdit, QVBoxLayout, QWidget

from app.ui.operations.layout import add_labeled_field
from app.ui.theme.application_styles import APPLICATION_STYLES
from app.ui.theme.control_styles import build_tab_content_style_block
from app.ui.theme.palette import standard_palette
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
from app.ui.theme.workspace_styles import build_workspace_style
from app.ui.widgets.fields import setup_standard_form_label
from app.ui.window.ribbon import RibbonPage


class FieldLabelFontWeightTests(unittest.TestCase):
    def test_font_roles_stay_consistent_between_themes(self):
        self.app = QApplication.instance() or QApplication([])
        window = QWidget()
        roles = (
            (QLabel("Параметр", window), "", FONT_FAMILY, BODY_PX, REGULAR_WEIGHT),
            (setup_standard_form_label(QLabel("Подпись", window)), "", FONT_FAMILY, BODY_PX, REGULAR_WEIGHT),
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

    def test_operation_cards_share_caption_style_and_border_in_both_themes(self):
        app = QApplication.instance() or QApplication([])
        window = QWidget()
        layout = QVBoxLayout(window)
        cards = {}
        for operation, caption in (
            ("rename", "Правило"),
            ("convert", "Исходный формат"),
            ("compress", "Тип файлов"),
        ):
            page = RibbonPage(operation, with_card=True)
            label = add_labeled_field(page.row, caption, QLineEdit())
            cards[operation] = (label, page.findChild(QFrame, "operation_options"))
            layout.addWidget(page)
        window.resize(900, 240)
        window.show()
        for theme in ("light", "dark"):
            window.setStyleSheet(
                APPLICATION_STYLES[theme] + build_tab_content_style_block(theme) + build_workspace_style(theme)
            )
            app.processEvents()
            colors = standard_palette(theme)
            for operation, (label, card) in cards.items():
                with self.subTest(theme=theme, operation=operation):
                    self.assertEqual((label.font().pixelSize(), label.font().weight()), (CAPTION_PX, SEMIBOLD_WEIGHT))
                    image = card.grab().toImage()
                    self.assertEqual(image.pixelColor(image.width() // 2, 0).name(), colors["border"])
        window.close()
        window.deleteLater()


if __name__ == "__main__":
    unittest.main()

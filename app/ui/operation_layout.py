"""Разметка карточек и подписей на страницах операций."""

from PySide6.QtCore import Qt
from PySide6.QtWidgets import QBoxLayout, QLabel, QVBoxLayout, QWidget

from app.ui.ui_styles import MARGINS_NONE, SPACE_SM
from app.ui.widgets.fields import setup_standard_form_label


def create_operation_label(text: str) -> QLabel:
    label = QLabel(text)
    label.setObjectName("tab_section_label")
    setup_standard_form_label(label)
    label.setAlignment(
        Qt.AlignmentFlag.AlignLeft | Qt.AlignmentFlag.AlignVCenter
    )
    return label


def add_labeled_field(layout: QBoxLayout, label_text: str, field: QWidget) -> QLabel:
    field_layout = QVBoxLayout()
    field_layout.setContentsMargins(*MARGINS_NONE)
    field_layout.setSpacing(SPACE_SM)
    label = create_operation_label(label_text)
    label.setBuddy(field)
    field.setAccessibleName(label_text.rstrip(":"))
    field_layout.addWidget(label)
    field_layout.addWidget(field)
    layout.addLayout(field_layout)
    return label
